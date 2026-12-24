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
    db::{hash_password, verify_password},
    models::{UserRow, WorkspaceRow},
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
        matches!(
            self.effective_role.as_str(),
            "owner" | "admin" | "editor"
        )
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

fn extract_token(headers: &HeaderMap) -> Option<String> {
    if let Some(auth) = headers
        .get(header::AUTHORIZATION)
        .and_then(|v| v.to_str().ok())
    {
        if let Some(tok) = auth.strip_prefix("Bearer ").or_else(|| auth.strip_prefix("bearer ")) {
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
            u.id,
            u.email,
            u.name,
            u.role,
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

    let requested_ws = extract_requested_workspace(headers).unwrap_or(default_workspace_id);
    let ws_exists: Option<(Uuid,)> =
        sqlx::query_as("SELECT id FROM workspaces WHERE id = $1")
            .bind(requested_ws)
            .fetch_optional(db)
            .await
            .map_err(ApiError::internal)?;

    let workspace_id = ws_exists.map(|x| x.0).unwrap_or(default_workspace_id);

    let member_role: Option<(String,)> = sqlx::query_as(
        "SELECT role FROM workspace_members WHERE workspace_id = $1 AND user_id = $2",
    )
    .bind(workspace_id)
    .bind(user.id)
    .fetch_optional(db)
    .await
    .map_err(ApiError::internal)?;

    let effective_role = if matches!(user.role.as_str(), "owner" | "admin") {
        user.role.clone()
    } else {
        member_role.map(|r| r.0).unwrap_or_else(|| user.role.clone())
    };

    Ok(AuthContext {
        user,
        workspace_id,
        effective_role,
    })
}

async fn create_session(db: &PgPool, user_id: Uuid) -> Result<String, ApiError> {
    let token = format!("{}{}", Uuid::new_v4().simple(), Uuid::new_v4().simple());
    sqlx::query(
        r#"
        INSERT INTO sessions (token, user_id, expires_at)
        VALUES ($1, $2, NOW() + INTERVAL '14 days')
        "#,
    )
    .bind(&token)
    .bind(user_id)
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
    Json(req): Json<LoginRequest>,
) -> Result<impl IntoResponse, ApiError> {
    let email = req.email.trim().to_lowercase();
    let user = sqlx::query_as::<_, UserAuthRow>(
        r#"
        SELECT
            id, email, name, password_hash, role,
            to_char(created_at AT TIME ZONE 'UTC', 'YYYY-MM-DD"T"HH24:MI:SS"Z"') AS created_at
        FROM users
        WHERE LOWER(email) = $1
        "#,
    )
    .bind(&email)
    .fetch_optional(&state.db)
    .await
    .map_err(ApiError::internal)?
    .ok_or_else(|| ApiError::new(StatusCode::UNAUTHORIZED, "Invalid email or password"))?;

    if !verify_password(&req.password, &user.password_hash) {
        return Err(ApiError::new(
            StatusCode::UNAUTHORIZED,
            "Invalid email or password",
        ));
    }

    let token = create_session(&state.db, user.id).await?;
    let safe_user = UserRow {
        id: user.id,
        email: user.email,
        name: user.name,
        role: user.role,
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
        INSERT INTO users (id, email, name, password_hash, role)
        VALUES ($1, $2, $3, $4, 'editor')
        RETURNING
            id, email, name, role,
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

    sqlx::query(
        "INSERT INTO workspace_members (workspace_id, user_id, role) VALUES ($1, $2, 'editor') ON CONFLICT DO NOTHING",
    )
    .bind(state.default_workspace_id)
    .bind(user_id)
    .execute(&state.db)
    .await
    .map_err(ApiError::internal)?;

    let token = create_session(&state.db, user.id).await?;
    Ok((
        StatusCode::CREATED,
        [(header::SET_COOKIE, session_cookie_header(&token))],
        Json(json!({ "token": token, "user": user })),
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
            id, name, slug, settings,
            to_char(created_at AT TIME ZONE 'UTC', 'YYYY-MM-DD"T"HH24:MI:SS"Z"') AS created_at
        FROM workspaces
        ORDER BY created_at ASC
        "#,
    )
    .fetch_all(&state.db)
    .await
    .map_err(ApiError::internal)?;

    Ok(Json(json!({
        "user": ctx.user,
        "workspace_id": ctx.workspace_id,
        "effective_role": ctx.effective_role,
        "workspaces": workspaces,
    })))
}

pub async fn list_users(
    State(state): State<AppState>,
    headers: HeaderMap,
) -> Result<Json<Vec<UserRow>>, ApiError> {
    let _ctx = require_auth(&state.db, state.default_workspace_id, &headers).await?;
    let rows = sqlx::query_as::<_, UserRow>(
        r#"
        SELECT
            id, email, name, role,
            to_char(created_at AT TIME ZONE 'UTC', 'YYYY-MM-DD"T"HH24:MI:SS"Z"') AS created_at
        FROM users
        ORDER BY created_at ASC
        "#,
    )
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
            "Only owners/admins can create users",
        ));
    }

    let role = req.role.trim().to_lowercase();
    if !matches!(role.as_str(), "owner" | "admin" | "editor" | "viewer") {
        return Err(ApiError::new(
            StatusCode::BAD_REQUEST,
            "Role must be owner, admin, editor, or viewer",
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

    let id = Uuid::new_v4();
    let hash = hash_password(&req.password);
    let user = sqlx::query_as::<_, UserRow>(
        r#"
        INSERT INTO users (id, email, name, password_hash, role)
        VALUES ($1, $2, $3, $4, $5)
        RETURNING
            id, email, name, role,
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
    .map_err(|e| ApiError::new(StatusCode::CONFLICT, format!("Could not create user: {e}")))?;

    sqlx::query(
        "INSERT INTO workspace_members (workspace_id, user_id, role) VALUES ($1, $2, $3) ON CONFLICT DO NOTHING",
    )
    .bind(ctx.workspace_id)
    .bind(id)
    .bind(&role)
    .execute(&state.db)
    .await
    .map_err(ApiError::internal)?;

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
            "Only owners/admins can update roles",
        ));
    }

    let role = req.role.trim().to_lowercase();
    if !matches!(role.as_str(), "owner" | "admin" | "editor" | "viewer") {
        return Err(ApiError::new(StatusCode::BAD_REQUEST, "Invalid role"));
    }

    let updated = sqlx::query_as::<_, UserRow>(
        r#"
        UPDATE users SET role = $2 WHERE id = $1
        RETURNING
            id, email, name, role,
            to_char(created_at AT TIME ZONE 'UTC', 'YYYY-MM-DD"T"HH24:MI:SS"Z"') AS created_at
        "#,
    )
    .bind(id)
    .bind(&role)
    .fetch_optional(&state.db)
    .await
    .map_err(ApiError::internal)?
    .ok_or_else(|| ApiError::new(StatusCode::NOT_FOUND, "User not found"))?;

    sqlx::query(
        "UPDATE workspace_members SET role = $3 WHERE workspace_id = $1 AND user_id = $2",
    )
    .bind(ctx.workspace_id)
    .bind(id)
    .bind(&role)
    .execute(&state.db)
    .await
    .map_err(ApiError::internal)?;

    Ok(Json(updated))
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
            "Only owners/admins can delete users",
        ));
    }
    if ctx.user.id == id {
        return Err(ApiError::new(
            StatusCode::BAD_REQUEST,
            "Cannot delete currently signed-in user",
        ));
    }
    let res = sqlx::query("DELETE FROM users WHERE id = $1")
        .bind(id)
        .execute(&state.db)
        .await
        .map_err(ApiError::internal)?;
    if res.rows_affected() == 0 {
        return Err(ApiError::new(StatusCode::NOT_FOUND, "User not found"));
    }
    Ok(Json(json!({ "deleted": true })))
}

pub async fn list_workspaces(
    State(state): State<AppState>,
    headers: HeaderMap,
) -> Result<Json<Vec<WorkspaceRow>>, ApiError> {
    let _ctx = require_auth(&state.db, state.default_workspace_id, &headers).await?;
    let rows = sqlx::query_as::<_, WorkspaceRow>(
        r#"
        SELECT
            id, name, slug, settings,
            to_char(created_at AT TIME ZONE 'UTC', 'YYYY-MM-DD"T"HH24:MI:SS"Z"') AS created_at
        FROM workspaces
        ORDER BY created_at ASC
        "#,
    )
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
    if !ctx.can_write() {
        return Err(ApiError::new(StatusCode::FORBIDDEN, "Read-only role"));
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
        INSERT INTO workspaces (id, name, slug, settings)
        VALUES ($1, $2, $3, $4)
        RETURNING
            id, name, slug, settings,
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
        "INSERT INTO workspace_members (workspace_id, user_id, role) VALUES ($1, $2, 'owner') ON CONFLICT DO NOTHING",
    )
    .bind(ws_id)
    .bind(ctx.user.id)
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
    if !ctx.is_admin() {
        return Err(ApiError::new(
            StatusCode::FORBIDDEN,
            "Only owners/admins can update workspace settings",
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
            id, name, slug, settings,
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
