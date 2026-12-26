use axum::{
    extract::State,
    http::{header, HeaderMap, StatusCode},
    response::IntoResponse,
    Json,
};
use serde::Deserialize;
use serde_json::{json, Value};
use sqlx::{FromRow, PgPool};
use uuid::Uuid;

use crate::{
    billing::{
        enforce_team_invite_entitlement, load_usage_snapshot, load_workspace_plan_and_sub,
        plan_has_feature,
    },
    db::{hash_password, verify_password},
    models::{UserRow, WorkspaceRow},
    security::record_security_event,
    ApiError, AppState,
};

#[derive(Debug, Clone)]
pub struct AuthContext {
    pub user: UserRow,
    pub workspace_id: Uuid,
    pub effective_role: String,
}

impl AuthContext {
    pub fn can_write(&self) -> bool {
        matches!(self.effective_role.as_str(), "owner" | "admin" | "editor")
    }

    pub fn is_admin(&self) -> bool {
        matches!(self.effective_role.as_str(), "owner" | "admin")
    }
}

#[derive(Debug, FromRow)]
struct UserAuthRow {
    id: Uuid,
    email: String,
    name: String,
    password_hash: String,
    role: String,
    is_platform_admin: bool,
    suspended: bool,
    public_key: Option<String>,
    key_fingerprint: Option<String>,
    key_version: i32,
    created_at: String,
}

#[derive(Debug, Deserialize)]
pub struct LoginRequest {
    pub email: String,
    pub password: String,
}

#[derive(Debug, Deserialize)]
pub struct RegisterRequest {
    pub email: String,
    pub name: String,
    pub password: String,
}

#[derive(Debug, Deserialize)]
pub struct CreateUserRequest {
    pub email: String,
    pub name: String,
    pub password: String,
    #[serde(default = "default_editor_role")]
    pub role: String,
}

#[derive(Debug, Deserialize)]
pub struct UpdateUserRoleRequest {
    pub role: String,
}

#[derive(Debug, Deserialize)]
pub struct WorkspacePayload {
    pub name: String,
    #[serde(default)]
    pub settings: Option<Value>,
}

fn default_editor_role() -> String {
    "editor".to_string()
}

pub fn extract_token(headers: &HeaderMap) -> Option<String> {
    if let Some(auth) = headers
        .get(header::AUTHORIZATION)
        .and_then(|v| v.to_str().ok())
    {
        if let Some(tok) = auth
            .strip_prefix("Bearer ")
            .or_else(|| auth.strip_prefix("bearer "))
        {
            let trimmed = tok.trim();
            if !trimmed.is_empty() {
                return Some(trimmed.to_string());
            }
        }
    }

    if let Some(cookie_hdr) = headers.get(header::COOKIE).and_then(|v| v.to_str().ok()) {
        for part in cookie_hdr.split(';') {
            let trimmed = part.trim();
            if let Some(val) = trimmed.strip_prefix("rf_session=") {
                if !val.is_empty() {
                    return Some(val.to_string());
                }
            }
        }
    }

    None
}

fn extract_requested_workspace(headers: &HeaderMap) -> Option<Uuid> {
    headers
        .get("x-workspace-id")
        .and_then(|v| v.to_str().ok())
        .and_then(|s| Uuid::parse_str(s.trim()).ok())
}

fn extract_device_meta(headers: &HeaderMap) -> (String, String) {
    let ua = headers
        .get(header::USER_AGENT)
        .and_then(|v| v.to_str().ok())
        .unwrap_or("Web Browser")
        .chars()
        .take(120)
        .collect();
    let ip = headers
        .get("x-forwarded-for")
        .and_then(|v| v.to_str().ok())
        .and_then(|s| s.split(',').next())
        .unwrap_or("direct")
        .trim()
        .chars()
        .take(45)
        .collect();
    (ua, ip)
}

pub async fn require_auth(
    db: &PgPool,
    default_workspace_id: Uuid,
    headers: &HeaderMap,
) -> Result<AuthContext, ApiError> {
    let token = extract_token(headers)
        .ok_or_else(|| ApiError::new(StatusCode::UNAUTHORIZED, "Authentication required"))?;

    let user = sqlx::query_as::<_, UserRow>(
        r#"
        SELECT
            u.id, u.email, u.name, u.role, u.is_platform_admin, u.suspended,
            u.public_key, u.key_fingerprint, u.key_version,
            to_char(u.created_at AT TIME ZONE 'UTC', 'YYYY-MM-DD"T"HH24:MI:SS"Z"') AS created_at
        FROM sessions s
        JOIN users u ON u.id = s.user_id
        WHERE s.token = $1 AND s.expires_at > NOW()
        "#,
    )
    .bind(&token)
    .fetch_optional(db)
    .await
    .map_err(ApiError::internal)?
    .ok_or_else(|| ApiError::new(StatusCode::UNAUTHORIZED, "Session expired or invalid"))?;

    if user.suspended {
        return Err(ApiError::with_code(
            StatusCode::FORBIDDEN,
            "ACCOUNT_SUSPENDED",
            "Your account has been suspended. Contact support.",
        ));
    }

    let requested_ws = extract_requested_workspace(headers);

    let (workspace_id, effective_role) = if let Some(req_ws) = requested_ws {
        let membership: Option<(String, bool)> = sqlx::query_as(
            r#"
            SELECT wm.role, w.suspended
            FROM workspace_members wm
            JOIN workspaces w ON w.id = wm.workspace_id
            WHERE wm.workspace_id = $1 AND wm.user_id = $2
            "#,
        )
        .bind(req_ws)
        .bind(user.id)
        .fetch_optional(db)
        .await
        .map_err(ApiError::internal)?;

        if let Some((role, ws_suspended)) = membership {
            if ws_suspended && !user.is_platform_admin {
                return Err(ApiError::with_code(
                    StatusCode::FORBIDDEN,
                    "ACCOUNT_SUSPENDED",
                    "This workspace has been suspended.",
                ));
            }
            (req_ws, role)
        } else {
            resolve_primary_workspace(db, user.id, default_workspace_id).await?
        }
    } else {
        resolve_primary_workspace(db, user.id, default_workspace_id).await?
    };

    Ok(AuthContext {
        user,
        workspace_id,
        effective_role,
    })
}

async fn resolve_primary_workspace(
    db: &PgPool,
    user_id: Uuid,
    default_workspace_id: Uuid,
) -> Result<(Uuid, String), ApiError> {
    let primary: Option<(Uuid, String, bool)> = sqlx::query_as(
        r#"
        SELECT wm.workspace_id, wm.role, w.suspended
        FROM workspace_members wm
        JOIN workspaces w ON w.id = wm.workspace_id
        WHERE wm.user_id = $1
        ORDER BY CASE WHEN wm.role = 'owner' THEN 0 ELSE 1 END, w.created_at ASC
        LIMIT 1
        "#,
    )
    .bind(user_id)
    .fetch_optional(db)
    .await
    .map_err(ApiError::internal)?;

    if let Some((ws_id, role, ws_suspended)) = primary {
        if ws_suspended {
            return Err(ApiError::with_code(
                StatusCode::FORBIDDEN,
                "ACCOUNT_SUSPENDED",
                "This workspace has been suspended.",
            ));
        }
        return Ok((ws_id, role));
    }

    Ok((default_workspace_id, "viewer".to_string()))
}

async fn create_session(
    db: &PgPool,
    user_id: Uuid,
    headers: &HeaderMap,
) -> Result<String, ApiError> {
    let token = format!("{}{}", Uuid::new_v4().simple(), Uuid::new_v4().simple());
    let (ua, ip) = extract_device_meta(headers);
    sqlx::query(
        r#"
        INSERT INTO sessions (token, id, user_id, user_agent, ip_hint, expires_at)
        VALUES ($1, $2, $3, $4, $5, NOW() + INTERVAL '14 days')
        "#,
    )
    .bind(&token)
    .bind(Uuid::new_v4())
    .bind(user_id)
    .bind(ua)
    .bind(ip)
    .execute(db)
    .await
    .map_err(ApiError::internal)?;
    Ok(token)
}

fn session_cookie_header(token: &str) -> String {
    format!("rf_session={token}; Path=/; HttpOnly; SameSite=Lax; Max-Age=1209600")
}

pub async fn login(
    State(state): State<AppState>,
    headers: HeaderMap,
    Json(req): Json<LoginRequest>,
) -> Result<impl IntoResponse, ApiError> {
    let email = req.email.trim().to_lowercase();
    let user = sqlx::query_as::<_, UserAuthRow>(
        r#"
        SELECT
            id, email, name, password_hash, role, is_platform_admin, suspended,
            public_key, key_fingerprint, key_version,
            to_char(created_at AT TIME ZONE 'UTC', 'YYYY-MM-DD"T"HH24:MI:SS"Z"') AS created_at
        FROM users
        WHERE LOWER(email) = $1
        "#,
    )
    .bind(&email)
    .fetch_optional(&state.db)
    .await
    .map_err(ApiError::internal)?;

    let Some(user) = user else {
        record_security_event(
            &state.db,
            None,
            None,
            &email,
            "login_failed",
            "warn",
            &format!("Failed sign-in attempt for {email}"),
        )
        .await;
        return Err(ApiError::new(
            StatusCode::UNAUTHORIZED,
            "Invalid email or password",
        ));
    };

    if user.suspended {
        return Err(ApiError::with_code(
            StatusCode::FORBIDDEN,
            "ACCOUNT_SUSPENDED",
            "This account has been suspended.",
        ));
    }

    if !verify_password(&req.password, &user.password_hash) {
        record_security_event(
            &state.db,
            None,
            Some(user.id),
            &email,
            "login_failed",
            "warn",
            "Invalid password attempt",
        )
        .await;
        return Err(ApiError::new(
            StatusCode::UNAUTHORIZED,
            "Invalid email or password",
        ));
    }

    let token = create_session(&state.db, user.id, &headers).await?;
    record_security_event(
        &state.db,
        None,
        Some(user.id),
        &user.email,
        "login_success",
        "info",
        "Signed in to new session",
    )
    .await;

    let safe_user = UserRow {
        id: user.id,
        email: user.email,
        name: user.name,
        role: user.role,
        is_platform_admin: user.is_platform_admin,
        suspended: user.suspended,
        public_key: user.public_key,
        key_fingerprint: user.key_fingerprint,
        key_version: user.key_version,
        created_at: user.created_at,
    };

    Ok((
        StatusCode::OK,
        [(header::SET_COOKIE, session_cookie_header(&token))],
        Json(json!({ "token": token, "user": safe_user })),
    ))
}

pub async fn register(
    State(state): State<AppState>,
    headers: HeaderMap,
    Json(req): Json<RegisterRequest>,
) -> Result<impl IntoResponse, ApiError> {
    let email = req.email.trim().to_lowercase();
    let name = req.name.trim();
    if email.is_empty() || !email.contains('@') || name.is_empty() || req.password.len() < 6 {
        return Err(ApiError::new(
            StatusCode::BAD_REQUEST,
            "Valid email, name, and password (min 6 chars) are required",
        ));
    }

    let existing: Option<(Uuid,)> =
        sqlx::query_as("SELECT id FROM users WHERE LOWER(email) = $1")
            .bind(&email)
            .fetch_optional(&state.db)
            .await
            .map_err(ApiError::internal)?;
    if existing.is_some() {
        return Err(ApiError::new(
            StatusCode::CONFLICT,
            "An account with this email already exists",
        ));
    }

    let user_id = Uuid::new_v4();
    let hash = hash_password(&req.password);
    let user = sqlx::query_as::<_, UserRow>(
        r#"
        INSERT INTO users (id, email, name, password_hash, role, is_platform_admin, suspended)
        VALUES ($1, $2, $3, $4, 'owner', FALSE, FALSE)
        RETURNING
            id, email, name, role, is_platform_admin, suspended,
            public_key, key_fingerprint, key_version,
            to_char(created_at AT TIME ZONE 'UTC', 'YYYY-MM-DD"T"HH24:MI:SS"Z"') AS created_at
        "#,
    )
    .bind(user_id)
    .bind(&email)
    .bind(name)
    .bind(hash)
    .fetch_one(&state.db)
    .await
    .map_err(ApiError::internal)?;

    let personal_ws_id = Uuid::new_v4();
    let slug = format!("ws-{}", &personal_ws_id.simple().to_string()[..8]);
    let ws_name = format!("{name}'s Workspace");

    sqlx::query(
        r#"
        INSERT INTO workspaces (id, name, slug, settings, suspended)
        VALUES ($1, $2, $3, '{"timezone":"UTC"}'::jsonb, FALSE)
        "#,
    )
    .bind(personal_ws_id)
    .bind(&ws_name)
    .bind(slug)
    .execute(&state.db)
    .await
    .map_err(ApiError::internal)?;

    sqlx::query(
        "INSERT INTO workspace_members (workspace_id, user_id, role) VALUES ($1, $2, 'owner')",
    )
    .bind(personal_ws_id)
    .bind(user_id)
    .execute(&state.db)
    .await
    .map_err(ApiError::internal)?;

    sqlx::query(
        r#"
        INSERT INTO subscriptions (id, workspace_id, plan_id, billing_cycle, status)
        VALUES ($1, $2, 'free', 'monthly', 'active')
        "#,
    )
    .bind(Uuid::new_v4())
    .bind(personal_ws_id)
    .execute(&state.db)
    .await
    .map_err(ApiError::internal)?;

    let token = create_session(&state.db, user.id, &headers).await?;
    record_security_event(
        &state.db,
        Some(personal_ws_id),
        Some(user.id),
        &user.email,
        "account_registered",
        "info",
        "Registered free account & isolated personal workspace",
    )
    .await;

    Ok((
        StatusCode::CREATED,
        [(header::SET_COOKIE, session_cookie_header(&token))],
        Json(json!({
            "token": token,
            "user": user,
            "workspace_id": personal_ws_id,
        })),
    ))
}

pub async fn logout(
    State(state): State<AppState>,
    headers: HeaderMap,
) -> Result<impl IntoResponse, ApiError> {
    if let Some(token) = extract_token(&headers) {
        sqlx::query("DELETE FROM sessions WHERE token = $1")
            .bind(token)
            .execute(&state.db)
            .await
            .map_err(ApiError::internal)?;
    }

    Ok((
        StatusCode::OK,
        [(
            header::SET_COOKIE,
            "rf_session=; Path=/; HttpOnly; SameSite=Lax; Max-Age=0".to_string(),
        )],
        Json(json!({ "ok": true })),
    ))
}

pub async fn me(
    State(state): State<AppState>,
    headers: HeaderMap,
) -> Result<Json<Value>, ApiError> {
    let ctx = require_auth(&state.db, state.default_workspace_id, &headers).await?;
    let workspaces = sqlx::query_as::<_, WorkspaceRow>(
        r#"
        SELECT
            w.id, w.name, w.slug, w.settings, w.suspended, w.zk_key_version,
            to_char(w.created_at AT TIME ZONE 'UTC', 'YYYY-MM-DD"T"HH24:MI:SS"Z"') AS created_at
        FROM workspaces w
        JOIN workspace_members wm ON wm.workspace_id = w.id
        WHERE wm.user_id = $1
        ORDER BY w.created_at ASC
        "#,
    )
    .bind(ctx.user.id)
    .fetch_all(&state.db)
    .await
    .map_err(ApiError::internal)?;

    let (plan, sub, _) = load_workspace_plan_and_sub(&state.db, ctx.workspace_id).await?;
    let usage = load_usage_snapshot(&state.db, ctx.workspace_id).await?;

    Ok(Json(json!({
        "user": ctx.user,
        "workspace_id": ctx.workspace_id,
        "effective_role": ctx.effective_role,
        "workspaces": workspaces,
        "plan": plan,
        "subscription": sub,
        "usage": usage,
    })))
}

pub async fn list_users(
    State(state): State<AppState>,
    headers: HeaderMap,
) -> Result<Json<Vec<UserRow>>, ApiError> {
    let ctx = require_auth(&state.db, state.default_workspace_id, &headers).await?;
    let rows = sqlx::query_as::<_, UserRow>(
        r#"
        SELECT
            u.id, u.email, u.name, wm.role AS role, u.is_platform_admin, u.suspended,
            u.public_key, u.key_fingerprint, u.key_version,
            to_char(u.created_at AT TIME ZONE 'UTC', 'YYYY-MM-DD"T"HH24:MI:SS"Z"') AS created_at
        FROM workspace_members wm
        JOIN users u ON u.id = wm.user_id
        WHERE wm.workspace_id = $1
        ORDER BY u.created_at ASC
        "#,
    )
    .bind(ctx.workspace_id)
    .fetch_all(&state.db)
    .await
    .map_err(ApiError::internal)?;
    Ok(Json(rows))
}

pub async fn create_user(
    State(state): State<AppState>,
    headers: HeaderMap,
    Json(req): Json<CreateUserRequest>,
) -> Result<impl IntoResponse, ApiError> {
    let ctx = require_auth(&state.db, state.default_workspace_id, &headers).await?;
    if !ctx.is_admin() {
        return Err(ApiError::new(
            StatusCode::FORBIDDEN,
            "Only workspace owners/admins can invite team members",
        ));
    }

    let plan = enforce_team_invite_entitlement(&state.db, ctx.workspace_id).await?;

    let role = req.role.trim().to_lowercase();
    if !matches!(role.as_str(), "owner" | "admin" | "editor" | "viewer") {
        return Err(ApiError::new(
            StatusCode::BAD_REQUEST,
            "Role must be owner, admin, editor, or viewer",
        ));
    }
    if role == "viewer" && !plan_has_feature(&plan, "advanced_permissions") {
        return Err(ApiError::with_extra(
            StatusCode::PAYMENT_REQUIRED,
            "PLAN_FEATURE_REQUIRED",
            "Granular Viewer permissions require Business or Enterprise plan.",
            json!({ "required_feature": "advanced_permissions", "plan_id": plan.id }),
        ));
    }

    let email = req.email.trim().to_lowercase();
    let name = req.name.trim();
    if email.is_empty() || name.is_empty() || req.password.len() < 6 {
        return Err(ApiError::new(
            StatusCode::BAD_REQUEST,
            "Valid email, name, and password (min 6 chars) are required",
        ));
    }

    let existing_user: Option<UserRow> = sqlx::query_as(
        r#"
        SELECT
            id, email, name, role, is_platform_admin, suspended,
            public_key, key_fingerprint, key_version,
            to_char(created_at AT TIME ZONE 'UTC', 'YYYY-MM-DD"T"HH24:MI:SS"Z"') AS created_at
        FROM users WHERE LOWER(email) = $1
        "#,
    )
    .bind(&email)
    .fetch_optional(&state.db)
    .await
    .map_err(ApiError::internal)?;

    let user = if let Some(u) = existing_user {
        u
    } else {
        let id = Uuid::new_v4();
        let hash = hash_password(&req.password);
        sqlx::query_as::<_, UserRow>(
            r#"
            INSERT INTO users (id, email, name, password_hash, role, is_platform_admin, suspended)
            VALUES ($1, $2, $3, $4, $5, FALSE, FALSE)
            RETURNING
                id, email, name, role, is_platform_admin, suspended,
                public_key, key_fingerprint, key_version,
                to_char(created_at AT TIME ZONE 'UTC', 'YYYY-MM-DD"T"HH24:MI:SS"Z"') AS created_at
            "#,
        )
        .bind(id)
        .bind(&email)
        .bind(name)
        .bind(hash)
        .bind(&role)
        .fetch_one(&state.db)
        .await
        .map_err(ApiError::internal)?
    };

    sqlx::query(
        r#"
        INSERT INTO workspace_members (workspace_id, user_id, role)
        VALUES ($1, $2, $3)
        ON CONFLICT (workspace_id, user_id) DO UPDATE SET role = EXCLUDED.role
        "#,
    )
    .bind(ctx.workspace_id)
    .bind(user.id)
    .bind(&role)
    .execute(&state.db)
    .await
    .map_err(ApiError::internal)?;

    record_security_event(
        &state.db,
        Some(ctx.workspace_id),
        Some(ctx.user.id),
        &ctx.user.email,
        "member_added",
        "info",
        &format!("Added {} with role '{}'", user.email, role),
    )
    .await;

    Ok((StatusCode::CREATED, Json(user)))
}

pub async fn update_user_role(
    State(state): State<AppState>,
    headers: HeaderMap,
    axum::extract::Path(id): axum::extract::Path<Uuid>,
    Json(req): Json<UpdateUserRoleRequest>,
) -> Result<Json<UserRow>, ApiError> {
    let ctx = require_auth(&state.db, state.default_workspace_id, &headers).await?;
    if !ctx.is_admin() {
        return Err(ApiError::new(
            StatusCode::FORBIDDEN,
            "Only workspace owners/admins can update roles",
        ));
    }

    let role = req.role.trim().to_lowercase();
    if !matches!(role.as_str(), "owner" | "admin" | "editor" | "viewer") {
        return Err(ApiError::new(StatusCode::BAD_REQUEST, "Invalid role"));
    }

    let res = sqlx::query(
        "UPDATE workspace_members SET role = $3 WHERE workspace_id = $1 AND user_id = $2",
    )
    .bind(ctx.workspace_id)
    .bind(id)
    .bind(&role)
    .execute(&state.db)
    .await
    .map_err(ApiError::internal)?;

    if res.rows_affected() == 0 {
        return Err(ApiError::new(StatusCode::NOT_FOUND, "Team member not found"));
    }

    let user = sqlx::query_as::<_, UserRow>(
        r#"
        SELECT
            u.id, u.email, u.name, wm.role AS role, u.is_platform_admin, u.suspended,
            u.public_key, u.key_fingerprint, u.key_version,
            to_char(u.created_at AT TIME ZONE 'UTC', 'YYYY-MM-DD"T"HH24:MI:SS"Z"') AS created_at
        FROM users u
        JOIN workspace_members wm ON wm.user_id = u.id
        WHERE u.id = $1 AND wm.workspace_id = $2
        "#,
    )
    .bind(id)
    .bind(ctx.workspace_id)
    .fetch_one(&state.db)
    .await
    .map_err(ApiError::internal)?;

    Ok(Json(user))
}

pub async fn delete_user(
    State(state): State<AppState>,
    headers: HeaderMap,
    axum::extract::Path(id): axum::extract::Path<Uuid>,
) -> Result<Json<Value>, ApiError> {
    let ctx = require_auth(&state.db, state.default_workspace_id, &headers).await?;
    if !ctx.is_admin() {
        return Err(ApiError::new(
            StatusCode::FORBIDDEN,
            "Only workspace owners/admins can remove members",
        ));
    }
    if ctx.user.id == id {
        return Err(ApiError::new(
            StatusCode::BAD_REQUEST,
            "Cannot remove currently signed-in user",
        ));
    }
    let res = sqlx::query(
        "DELETE FROM workspace_members WHERE workspace_id = $1 AND user_id = $2",
    )
    .bind(ctx.workspace_id)
    .bind(id)
    .execute(&state.db)
    .await
    .map_err(ApiError::internal)?;
    if res.rows_affected() == 0 {
        return Err(ApiError::new(StatusCode::NOT_FOUND, "Member not found"));
    }
    // Also revoke their wrapped zero-knowledge key envelope
    let _ = sqlx::query(
        "DELETE FROM workspace_key_envelopes WHERE workspace_id = $1 AND user_id = $2",
    )
    .bind(ctx.workspace_id)
    .bind(id)
    .execute(&state.db)
    .await;

    record_security_event(
        &state.db,
        Some(ctx.workspace_id),
        Some(ctx.user.id),
        &ctx.user.email,
        "member_revoked",
        "warn",
        &format!("Removed member {id} and revoked ZK workspace key envelope"),
    )
    .await;

    Ok(Json(json!({ "deleted": true })))
}

pub async fn list_workspaces(
    State(state): State<AppState>,
    headers: HeaderMap,
) -> Result<Json<Vec<WorkspaceRow>>, ApiError> {
    let ctx = require_auth(&state.db, state.default_workspace_id, &headers).await?;
    let rows = sqlx::query_as::<_, WorkspaceRow>(
        r#"
        SELECT
            w.id, w.name, w.slug, w.settings, w.suspended, w.zk_key_version,
            to_char(w.created_at AT TIME ZONE 'UTC', 'YYYY-MM-DD"T"HH24:MI:SS"Z"') AS created_at
        FROM workspaces w
        JOIN workspace_members wm ON wm.workspace_id = w.id
        WHERE wm.user_id = $1
        ORDER BY w.created_at ASC
        "#,
    )
    .bind(ctx.user.id)
    .fetch_all(&state.db)
    .await
    .map_err(ApiError::internal)?;
    Ok(Json(rows))
}

pub async fn create_workspace(
    State(state): State<AppState>,
    headers: HeaderMap,
    Json(req): Json<WorkspacePayload>,
) -> Result<impl IntoResponse, ApiError> {
    let ctx = require_auth(&state.db, state.default_workspace_id, &headers).await?;
    let (plan, _, _) = load_workspace_plan_and_sub(&state.db, ctx.workspace_id).await?;
    if !plan_has_feature(&plan, "team_collab") && !ctx.user.is_platform_admin {
        return Err(ApiError::with_extra(
            StatusCode::PAYMENT_REQUIRED,
            "PLAN_FEATURE_REQUIRED",
            "Additional workspaces require Business or Enterprise plan.",
            json!({ "required_feature": "team_collab", "plan_id": plan.id }),
        ));
    }

    let name = req.name.trim();
    if name.is_empty() {
        return Err(ApiError::new(
            StatusCode::BAD_REQUEST,
            "Workspace name is required",
        ));
    }
    let slug_base: String = name
        .to_lowercase()
        .chars()
        .map(|c| if c.is_ascii_alphanumeric() { c } else { '-' })
        .collect();
    let slug = format!(
        "{}-{}",
        slug_base.trim_matches('-'),
        &Uuid::new_v4().simple().to_string()[..6]
    );
    let ws_id = Uuid::new_v4();
    let settings = req.settings.unwrap_or_else(|| json!({ "timezone": "UTC" }));

    let created = sqlx::query_as::<_, WorkspaceRow>(
        r#"
        INSERT INTO workspaces (id, name, slug, settings, suspended)
        VALUES ($1, $2, $3, $4, FALSE)
        RETURNING
            id, name, slug, settings, suspended, zk_key_version,
            to_char(created_at AT TIME ZONE 'UTC', 'YYYY-MM-DD"T"HH24:MI:SS"Z"') AS created_at
        "#,
    )
    .bind(ws_id)
    .bind(name)
    .bind(slug)
    .bind(settings)
    .fetch_one(&state.db)
    .await
    .map_err(ApiError::internal)?;

    sqlx::query(
        "INSERT INTO workspace_members (workspace_id, user_id, role) VALUES ($1, $2, 'owner')",
    )
    .bind(ws_id)
    .bind(ctx.user.id)
    .execute(&state.db)
    .await
    .map_err(ApiError::internal)?;

    sqlx::query(
        "INSERT INTO subscriptions (id, workspace_id, plan_id, billing_cycle, status) VALUES ($1, $2, 'free', 'monthly', 'active')",
    )
    .bind(Uuid::new_v4())
    .bind(ws_id)
    .execute(&state.db)
    .await
    .map_err(ApiError::internal)?;

    Ok((StatusCode::CREATED, Json(created)))
}

pub async fn update_workspace(
    State(state): State<AppState>,
    headers: HeaderMap,
    axum::extract::Path(id): axum::extract::Path<Uuid>,
    Json(req): Json<WorkspacePayload>,
) -> Result<Json<WorkspaceRow>, ApiError> {
    let ctx = require_auth(&state.db, state.default_workspace_id, &headers).await?;
    if !ctx.is_admin() || ctx.workspace_id != id {
        return Err(ApiError::new(
            StatusCode::FORBIDDEN,
            "Only workspace owners/admins can update this workspace",
        ));
    }
    let name = req.name.trim();
    if name.is_empty() {
        return Err(ApiError::new(
            StatusCode::BAD_REQUEST,
            "Workspace name is required",
        ));
    }
    let settings = req.settings.unwrap_or_else(|| json!({}));
    let updated = sqlx::query_as::<_, WorkspaceRow>(
        r#"
        UPDATE workspaces SET name = $2, settings = $3 WHERE id = $1
        RETURNING
            id, name, slug, settings, suspended, zk_key_version,
            to_char(created_at AT TIME ZONE 'UTC', 'YYYY-MM-DD"T"HH24:MI:SS"Z"') AS created_at
        "#,
    )
    .bind(id)
    .bind(name)
    .bind(settings)
    .fetch_optional(&state.db)
    .await
    .map_err(ApiError::internal)?
    .ok_or_else(|| ApiError::new(StatusCode::NOT_FOUND, "Workspace not found"))?;

    Ok(Json(updated))
}

#[derive(Debug, Deserialize)]
pub struct UpdateProfileRequest {
    pub name: String,
}

#[derive(Debug, Deserialize)]
pub struct ForgotPasswordRequest {
    pub email: String,
}

#[derive(Debug, Deserialize)]
pub struct ResetPasswordRequest {
    pub token: String,
    pub new_password: String,
}

pub async fn update_profile(
    State(state): State<AppState>,
    headers: HeaderMap,
    Json(req): Json<UpdateProfileRequest>,
) -> Result<Json<UserRow>, ApiError> {
    let ctx = require_auth(&state.db, state.default_workspace_id, &headers).await?;
    let name = req.name.trim();
    if name.is_empty() {
        return Err(ApiError::new(StatusCode::BAD_REQUEST, "Name is required"));
    }
    let row = sqlx::query_as::<_, UserRow>(
        r#"
        UPDATE users SET name = $2 WHERE id = $1
        RETURNING
            id, email, name, role, is_platform_admin, suspended,
            public_key, key_fingerprint, key_version,
            to_char(created_at AT TIME ZONE 'UTC', 'YYYY-MM-DD"T"HH24:MI:SS"Z"') AS created_at
        "#,
    )
    .bind(ctx.user.id)
    .bind(name)
    .fetch_one(&state.db)
    .await
    .map_err(ApiError::internal)?;
    Ok(Json(row))
}

pub async fn verify_email(
    State(state): State<AppState>,
    headers: HeaderMap,
) -> Result<Json<Value>, ApiError> {
    let ctx = require_auth(&state.db, state.default_workspace_id, &headers).await?;
    sqlx::query("UPDATE users SET email_verified = TRUE WHERE id = $1")
        .bind(ctx.user.id)
        .execute(&state.db)
        .await
        .map_err(ApiError::internal)?;
    record_security_event(
        &state.db,
        Some(ctx.workspace_id),
        Some(ctx.user.id),
        &ctx.user.email,
        "email_verified",
        "info",
        "Marked account email address verified",
    )
    .await;
    Ok(Json(json!({ "email_verified": true })))
}

pub async fn request_password_reset(
    State(state): State<AppState>,
    Json(req): Json<ForgotPasswordRequest>,
) -> Result<Json<Value>, ApiError> {
    let email = req.email.trim().to_lowercase();
    let token = format!("rst_{}", Uuid::new_v4().simple());
    let updated: Option<(Uuid,)> = sqlx::query_as(
        r#"
        UPDATE users
        SET password_reset_token = $2,
            password_reset_expires = NOW() + INTERVAL '1 hour'
        WHERE LOWER(email) = $1
        RETURNING id
        "#,
    )
    .bind(&email)
    .bind(&token)
    .fetch_optional(&state.db)
    .await
    .map_err(ApiError::internal)?;

    if let Some((uid,)) = updated {
        record_security_event(
            &state.db,
            None,
            Some(uid),
            &email,
            "password_reset_requested",
            "info",
            "Generated password recovery token",
        )
        .await;
    }

    // Without an external SMTP server configured, return recovery notice cleanly
    let smtp_configured = std::env::var("SMTP_HOST").is_ok();
    Ok(Json(json!({
        "sent": true,
        "delivery": if smtp_configured { "email" } else { "local_token_preview" },
        "preview_token": if !smtp_configured && updated.is_some() { Some(token) } else { None },
    })))
}

pub async fn complete_password_reset(
    State(state): State<AppState>,
    Json(req): Json<ResetPasswordRequest>,
) -> Result<Json<Value>, ApiError> {
    let tok = req.token.trim();
    if tok.is_empty() || req.new_password.len() < 6 {
        return Err(ApiError::new(
            StatusCode::BAD_REQUEST,
            "Valid reset token and new password (min 6 chars) are required",
        ));
    }
    let hash = hash_password(&req.new_password);
    let updated: Option<(Uuid, String)> = sqlx::query_as(
        r#"
        UPDATE users
        SET password_hash = $2, password_reset_token = NULL, password_reset_expires = NULL
        WHERE password_reset_token = $1 AND password_reset_expires > NOW()
        RETURNING id, email
        "#,
    )
    .bind(tok)
    .bind(hash)
    .fetch_optional(&state.db)
    .await
    .map_err(ApiError::internal)?;

    let Some((uid, email)) = updated else {
        return Err(ApiError::new(
            StatusCode::BAD_REQUEST,
            "Invalid or expired password reset token",
        ));
    };

    sqlx::query("DELETE FROM sessions WHERE user_id = $1")
        .bind(uid)
        .execute(&state.db)
        .await
        .map_err(ApiError::internal)?;

    record_security_event(
        &state.db,
        None,
        Some(uid),
        &email,
        "password_reset_completed",
        "warn",
        "Password updated via recovery token; old sessions invalidated",
    )
    .await;

    Ok(Json(json!({ "reset": true })))
}

pub async fn delete_own_account(
    State(state): State<AppState>,
    headers: HeaderMap,
) -> Result<impl IntoResponse, ApiError> {
    let ctx = require_auth(&state.db, state.default_workspace_id, &headers).await?;
    sqlx::query("DELETE FROM users WHERE id = $1")
        .bind(ctx.user.id)
        .execute(&state.db)
        .await
        .map_err(ApiError::internal)?;

    Ok((
        StatusCode::OK,
        [(
            header::SET_COOKIE,
            "rf_session=; Path=/; HttpOnly; SameSite=Lax; Max-Age=0".to_string(),
        )],
        Json(json!({ "deleted": true })),
    ))
}
