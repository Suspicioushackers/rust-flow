use axum::{
    extract::{Path, State},
    http::{HeaderMap, StatusCode},
    Json,
};
use serde::Deserialize;
use serde_json::{json, Value};
use sha2::{Digest, Sha256};
use sqlx::PgPool;
use uuid::Uuid;

use crate::{
    auth::{extract_token, require_auth},
    models::{
        SecurityEventRow, SessionInfoRow, WorkspaceKeyEnvelopeRow, ZkVaultItemRow,
    },
    ApiError, AppState,
};

#[derive(Debug, Deserialize)]
pub struct RegisterPublicKeyRequest {
    pub public_key: String,
    #[serde(default)]
    pub rotated: bool,
}

#[derive(Debug, Deserialize)]
pub struct EnvelopeInput {
    pub user_id: Uuid,
    pub wrapped_key: String,
}

#[derive(Debug, Deserialize)]
pub struct SaveEnvelopesRequest {
    pub key_version: i32,
    pub envelopes: Vec<EnvelopeInput>,
}

#[derive(Debug, Deserialize)]
pub struct CreateVaultItemRequest {
    pub label: String,
    #[serde(default = "default_item_type")]
    pub item_type: String,
    #[serde(default = "default_key_version")]
    pub key_version: i32,
    pub ciphertext: String,
    pub iv: String,
}

fn default_item_type() -> String {
    "secret".to_string()
}

fn default_key_version() -> i32 {
    1
}

/// Records an audit event without leaking secret payloads.
pub async fn record_security_event(
    db: &PgPool,
    workspace_id: Option<Uuid>,
    user_id: Option<Uuid>,
    actor_email: &str,
    event_type: &str,
    severity: &str,
    summary: &str,
) {
    let id = Uuid::new_v4();
    let _ = sqlx::query(
        r#"
        INSERT INTO security_events (id, workspace_id, user_id, actor_email, event_type, severity, summary)
        VALUES ($1, $2, $3, $4, $5, $6, $7)
        "#,
    )
    .bind(id)
    .bind(workspace_id)
    .bind(user_id)
    .bind(actor_email)
    .bind(event_type)
    .bind(severity)
    .bind(summary)
    .execute(db)
    .await;
}

/// Redacts known secret values from plain strings before persistence or display.
pub fn redact_string(input: &str, secrets: &[String]) -> String {
    let mut out = input.to_string();
    for secret in secrets {
        let trimmed = secret.trim();
        if trimmed.len() >= 4 && out.contains(trimmed) {
            out = out.replace(trimmed, "[REDACTED]");
        }
    }
    out
}

fn is_sensitive_key(key: &str) -> bool {
    let k = key.to_ascii_lowercase();
    k.contains("secret")
        || k.contains("password")
        || k.contains("passphrase")
        || k.contains("private_key")
        || k.contains("api_key")
        || k == "apikey"
        || k == "token"
        || k == "access_token"
        || k == "refresh_token"
        || k == "authorization"
        || k == "x-api-key"
}

/// Recursively redacts secret string values and sensitive JSON keys.
pub fn redact_json(val: &Value, secrets: &[String]) -> Value {
    match val {
        Value::String(s) => Value::String(redact_string(s, secrets)),
        Value::Array(items) => Value::Array(items.iter().map(|v| redact_json(v, secrets)).collect()),
        Value::Object(map) => {
            let mut next = serde_json::Map::with_capacity(map.len());
            for (k, v) in map {
                if is_sensitive_key(k) {
                    match v {
                        Value::String(s) if !s.is_empty() => {
                            next.insert(k.clone(), Value::String("[REDACTED]".to_string()));
                        }
                        Value::Null => {
                            next.insert(k.clone(), Value::Null);
                        }
                        _ => {
                            next.insert(k.clone(), redact_json(v, secrets));
                        }
                    }
                } else {
                    next.insert(k.clone(), redact_json(v, secrets));
                }
            }
            Value::Object(next)
        }
        other => other.clone(),
    }
}

fn looks_like_private_key(input: &str) -> bool {
    let upper = input.to_ascii_uppercase();
    upper.contains("PRIVATE KEY")
        || upper.contains("BEGIN RSA PRIVATE")
        || upper.contains("BEGIN EC PRIVATE")
        || upper.contains("BEGIN OPENSSH PRIVATE")
        || input.contains("\"d\":")
        || input.contains("\"dp\":")
        || input.contains("\"dq\":")
}

fn compute_fingerprint(public_key: &str) -> String {
    let mut hasher = Sha256::new();
    hasher.update(public_key.trim().as_bytes());
    let digest = hex::encode(hasher.finalize());
    digest.chars().take(16).collect()
}

pub async fn get_security_overview(
    State(state): State<AppState>,
    headers: HeaderMap,
) -> Result<Json<Value>, ApiError> {
    let ctx = require_auth(&state.db, state.default_workspace_id, &headers).await?;
    let current_token = extract_token(&headers).unwrap_or_default();

    let ws_zk_version: i32 = sqlx::query_scalar(
        "SELECT zk_key_version FROM workspaces WHERE id = $1",
    )
    .bind(ctx.workspace_id)
    .fetch_optional(&state.db)
    .await
    .map_err(ApiError::internal)?
    .unwrap_or(1);

    let vault_items: Vec<ZkVaultItemRow> = sqlx::query_as(
        r#"
        SELECT id, workspace_id, label, item_type, key_version, ciphertext, iv,
               to_char(updated_at AT TIME ZONE 'UTC', 'YYYY-MM-DD"T"HH24:MI:SS"Z"') AS updated_at
        FROM zk_vault
        WHERE workspace_id = $1
        ORDER BY updated_at DESC
        "#,
    )
    .bind(ctx.workspace_id)
    .fetch_all(&state.db)
    .await
    .map_err(ApiError::internal)?;

    let envelopes: Vec<WorkspaceKeyEnvelopeRow> = sqlx::query_as(
        r#"
        SELECT $1::uuid AS workspace_id,
               u.id AS user_id,
               u.email AS user_email,
               u.name AS user_name,
               u.public_key,
               u.key_fingerprint,
               COALESCE(e.key_version, $2) AS key_version,
               e.wrapped_key
        FROM workspace_members wm
        JOIN users u ON u.id = wm.user_id
        LEFT JOIN workspace_key_envelopes e
          ON e.workspace_id = wm.workspace_id AND e.user_id = wm.user_id
        WHERE wm.workspace_id = $1
        ORDER BY u.email ASC
        "#,
    )
    .bind(ctx.workspace_id)
    .bind(ws_zk_version)
    .fetch_all(&state.db)
    .await
    .map_err(ApiError::internal)?;

    let sessions: Vec<SessionInfoRow> = sqlx::query_as(
        r#"
        SELECT id,
               user_agent,
               ip_hint,
               (token = $2) AS is_current,
               to_char(created_at AT TIME ZONE 'UTC', 'YYYY-MM-DD"T"HH24:MI:SS"Z"') AS created_at,
               to_char(expires_at AT TIME ZONE 'UTC', 'YYYY-MM-DD"T"HH24:MI:SS"Z"') AS expires_at
        FROM sessions
        WHERE user_id = $1 AND expires_at > NOW()
        ORDER BY created_at DESC
        "#,
    )
    .bind(ctx.user.id)
    .bind(&current_token)
    .fetch_all(&state.db)
    .await
    .map_err(ApiError::internal)?;

    let events: Vec<SecurityEventRow> = sqlx::query_as(
        r#"
        SELECT id,
               event_type,
               severity,
               summary,
               actor_email,
               to_char(created_at AT TIME ZONE 'UTC', 'YYYY-MM-DD"T"HH24:MI:SS"Z"') AS created_at
        FROM security_events
        WHERE workspace_id = $1 OR (workspace_id IS NULL AND user_id = $2)
        ORDER BY created_at DESC
        LIMIT 50
        "#,
    )
    .bind(ctx.workspace_id)
    .bind(ctx.user.id)
    .fetch_all(&state.db)
    .await
    .map_err(ApiError::internal)?;

    Ok(Json(json!({
        "encryption_status": {
            "user_has_keypair": ctx.user.public_key.as_deref().is_some_and(|s| !s.is_empty()),
            "key_fingerprint": ctx.user.key_fingerprint,
            "key_version": ctx.user.key_version,
            "workspace_zk_version": ws_zk_version,
            "client_zk_cipher": "RSA-OAEP-2048 + AES-256-GCM",
            "server_cipher": "AES-256-GCM + Argon2id",
        },
        "vault_items": vault_items,
        "envelopes": envelopes,
        "sessions": sessions,
        "events": events,
    })))
}

pub async fn register_public_key(
    State(state): State<AppState>,
    headers: HeaderMap,
    Json(req): Json<RegisterPublicKeyRequest>,
) -> Result<Json<Value>, ApiError> {
    let ctx = require_auth(&state.db, state.default_workspace_id, &headers).await?;
    let pub_key = req.public_key.trim();
    if pub_key.len() < 32 || pub_key.len() > 8192 {
        return Err(ApiError::new(
            StatusCode::BAD_REQUEST,
            "Invalid public key length",
        ));
    }
    if looks_like_private_key(pub_key) {
        return Err(ApiError::new(
            StatusCode::BAD_REQUEST,
            "Private keys must never be transmitted to RustFlow servers",
        ));
    }

    let fingerprint = compute_fingerprint(pub_key);
    let next_version = if req.rotated {
        ctx.user.key_version + 1
    } else {
        ctx.user.key_version.max(1)
    };

    sqlx::query(
        r#"
        UPDATE users
        SET public_key = $2, key_fingerprint = $3, key_version = $4
        WHERE id = $1
        "#,
    )
    .bind(ctx.user.id)
    .bind(pub_key)
    .bind(&fingerprint)
    .bind(next_version)
    .execute(&state.db)
    .await
    .map_err(ApiError::internal)?;

    record_security_event(
        &state.db,
        Some(ctx.workspace_id),
        Some(ctx.user.id),
        &ctx.user.email,
        if req.rotated { "zk_key_rotated" } else { "zk_key_registered" },
        "info",
        &format!("Registered public key fingerprint {fingerprint} (v{next_version})"),
    )
    .await;

    Ok(Json(json!({
        "public_key": pub_key,
        "key_fingerprint": fingerprint,
        "key_version": next_version,
    })))
}

pub async fn save_workspace_envelopes(
    State(state): State<AppState>,
    headers: HeaderMap,
    Json(req): Json<SaveEnvelopesRequest>,
) -> Result<Json<Value>, ApiError> {
    let ctx = require_auth(&state.db, state.default_workspace_id, &headers).await?;
    if !ctx.can_write() {
        return Err(ApiError::new(
            StatusCode::FORBIDDEN,
            "Read-only members cannot update workspace key envelopes",
        ));
    }
    if req.envelopes.len() > 1 && !ctx.is_admin() {
        return Err(ApiError::new(
            StatusCode::FORBIDDEN,
            "Only workspace owners or admins can distribute keys to other members",
        ));
    }

    let key_version = req.key_version.max(1);
    let mut saved = 0usize;

    for env in &req.envelopes {
        if looks_like_private_key(&env.wrapped_key) {
            return Err(ApiError::new(
                StatusCode::BAD_REQUEST,
                "Refusing plaintext private key material in envelope payload",
            ));
        }
        let is_member: Option<i64> = sqlx::query_scalar(
            "SELECT 1::bigint FROM workspace_members WHERE workspace_id = $1 AND user_id = $2",
        )
        .bind(ctx.workspace_id)
        .bind(env.user_id)
        .fetch_optional(&state.db)
        .await
        .map_err(ApiError::internal)?;

        if is_member.is_none() {
            continue;
        }
        if !ctx.is_admin() && env.user_id != ctx.user.id {
            continue;
        }

        sqlx::query(
            r#"
            INSERT INTO workspace_key_envelopes (workspace_id, user_id, key_version, wrapped_key, updated_at)
            VALUES ($1, $2, $3, $4, NOW())
            ON CONFLICT (workspace_id, user_id)
            DO UPDATE SET key_version = EXCLUDED.key_version,
                          wrapped_key = EXCLUDED.wrapped_key,
                          updated_at = NOW()
            "#,
        )
        .bind(ctx.workspace_id)
        .bind(env.user_id)
        .bind(key_version)
        .bind(env.wrapped_key.trim())
        .execute(&state.db)
        .await
        .map_err(ApiError::internal)?;
        saved += 1;
    }

    sqlx::query("UPDATE workspaces SET zk_key_version = $2 WHERE id = $1")
        .bind(ctx.workspace_id)
        .bind(key_version)
        .execute(&state.db)
        .await
        .map_err(ApiError::internal)?;

    record_security_event(
        &state.db,
        Some(ctx.workspace_id),
        Some(ctx.user.id),
        &ctx.user.email,
        "zk_envelopes_updated",
        "info",
        &format!("Updated {saved} workspace key envelope(s) for key version v{key_version}"),
    )
    .await;

    Ok(Json(json!({ "saved": saved, "key_version": key_version })))
}

pub async fn create_vault_item(
    State(state): State<AppState>,
    headers: HeaderMap,
    Json(req): Json<CreateVaultItemRequest>,
) -> Result<(StatusCode, Json<ZkVaultItemRow>), ApiError> {
    let ctx = require_auth(&state.db, state.default_workspace_id, &headers).await?;
    if !ctx.can_write() {
        return Err(ApiError::new(
            StatusCode::FORBIDDEN,
            "Read-only members cannot write to the Zero-Knowledge Vault",
        ));
    }

    let label = req.label.trim();
    if label.is_empty() || req.ciphertext.trim().is_empty() || req.iv.trim().is_empty() {
        return Err(ApiError::new(
            StatusCode::BAD_REQUEST,
            "Label, ciphertext, and iv are required",
        ));
    }
    if looks_like_private_key(&req.ciphertext) {
        return Err(ApiError::new(
            StatusCode::BAD_REQUEST,
            "Plaintext private keys are rejected",
        ));
    }

    let id = Uuid::new_v4();
    let row: ZkVaultItemRow = sqlx::query_as(
        r#"
        INSERT INTO zk_vault (id, workspace_id, label, item_type, key_version, ciphertext, iv, updated_at)
        VALUES ($1, $2, $3, $4, $5, $6, $7, NOW())
        RETURNING id, workspace_id, label, item_type, key_version, ciphertext, iv,
                  to_char(updated_at AT TIME ZONE 'UTC', 'YYYY-MM-DD"T"HH24:MI:SS"Z"') AS updated_at
        "#,
    )
    .bind(id)
    .bind(ctx.workspace_id)
    .bind(label)
    .bind(req.item_type.trim())
    .bind(req.key_version.max(1))
    .bind(req.ciphertext.trim())
    .bind(req.iv.trim())
    .fetch_one(&state.db)
    .await
    .map_err(ApiError::internal)?;

    record_security_event(
        &state.db,
        Some(ctx.workspace_id),
        Some(ctx.user.id),
        &ctx.user.email,
        "zk_vault_created",
        "info",
        &format!("Stored client-encrypted vault item '{label}' (v{})", row.key_version),
    )
    .await;

    Ok((StatusCode::CREATED, Json(row)))
}

pub async fn delete_vault_item(
    State(state): State<AppState>,
    headers: HeaderMap,
    Path(id): Path<Uuid>,
) -> Result<Json<Value>, ApiError> {
    let ctx = require_auth(&state.db, state.default_workspace_id, &headers).await?;
    if !ctx.can_write() {
        return Err(ApiError::new(
            StatusCode::FORBIDDEN,
            "Read-only members cannot delete Zero-Knowledge Vault items",
        ));
    }

    let deleted: Option<String> = sqlx::query_scalar(
        "DELETE FROM zk_vault WHERE id = $1 AND workspace_id = $2 RETURNING label",
    )
    .bind(id)
    .bind(ctx.workspace_id)
    .fetch_optional(&state.db)
    .await
    .map_err(ApiError::internal)?;

    let Some(label) = deleted else {
        return Err(ApiError::new(StatusCode::NOT_FOUND, "Vault item not found"));
    };

    record_security_event(
        &state.db,
        Some(ctx.workspace_id),
        Some(ctx.user.id),
        &ctx.user.email,
        "zk_vault_deleted",
        "warn",
        &format!("Deleted vault item '{label}'"),
    )
    .await;

    Ok(Json(json!({ "deleted": true, "id": id })))
}

pub async fn revoke_session(
    State(state): State<AppState>,
    headers: HeaderMap,
    Path(id): Path<Uuid>,
) -> Result<Json<Value>, ApiError> {
    let ctx = require_auth(&state.db, state.default_workspace_id, &headers).await?;
    let current_token = extract_token(&headers).unwrap_or_default();

    let res = sqlx::query(
        "DELETE FROM sessions WHERE id = $1 AND user_id = $2 AND token <> $3",
    )
    .bind(id)
    .bind(ctx.user.id)
    .bind(&current_token)
    .execute(&state.db)
    .await
    .map_err(ApiError::internal)?;

    if res.rows_affected() == 0 {
        return Err(ApiError::new(
            StatusCode::BAD_REQUEST,
            "Session not found or cannot revoke active current session",
        ));
    }

    record_security_event(
        &state.db,
        Some(ctx.workspace_id),
        Some(ctx.user.id),
        &ctx.user.email,
        "session_revoked",
        "warn",
        &format!("Revoked device session {id}"),
    )
    .await;

    Ok(Json(json!({ "revoked": true, "id": id })))
}

pub async fn revoke_other_sessions(
    State(state): State<AppState>,
    headers: HeaderMap,
) -> Result<Json<Value>, ApiError> {
    let ctx = require_auth(&state.db, state.default_workspace_id, &headers).await?;
    let current_token = extract_token(&headers).unwrap_or_default();

    let res = sqlx::query(
        "DELETE FROM sessions WHERE user_id = $1 AND token <> $2",
    )
    .bind(ctx.user.id)
    .bind(&current_token)
    .execute(&state.db)
    .await
    .map_err(ApiError::internal)?;

    let count = res.rows_affected();
    record_security_event(
        &state.db,
        Some(ctx.workspace_id),
        Some(ctx.user.id),
        &ctx.user.email,
        "other_sessions_revoked",
        "warn",
        &format!("Revoked {count} other active session(s)"),
    )
    .await;

    Ok(Json(json!({ "revoked_count": count })))
}

pub async fn get_gamification(
    State(state): State<AppState>,
    headers: HeaderMap,
) -> Result<Json<Value>, ApiError> {
    let ctx = require_auth(&state.db, state.default_workspace_id, &headers).await?;

    let workflow_count: i64 = sqlx::query_scalar(
        "SELECT COUNT(*) FROM workflows WHERE workspace_id = $1",
    )
    .bind(ctx.workspace_id)
    .fetch_one(&state.db)
    .await
    .map_err(ApiError::internal)?;

    let active_workflows: i64 = sqlx::query_scalar(
        "SELECT COUNT(*) FROM workflows WHERE workspace_id = $1 AND active = TRUE",
    )
    .bind(ctx.workspace_id)
    .fetch_one(&state.db)
    .await
    .map_err(ApiError::internal)?;

    let total_executions: i64 = sqlx::query_scalar(
        "SELECT COUNT(*) FROM executions WHERE workspace_id = $1",
    )
    .bind(ctx.workspace_id)
    .fetch_one(&state.db)
    .await
    .map_err(ApiError::internal)?;

    let success_executions: i64 = sqlx::query_scalar(
        "SELECT COUNT(*) FROM executions WHERE workspace_id = $1 AND status = 'success'",
    )
    .bind(ctx.workspace_id)
    .fetch_one(&state.db)
    .await
    .map_err(ApiError::internal)?;

    let weekly_executions: i64 = sqlx::query_scalar(
        "SELECT COUNT(*) FROM executions WHERE workspace_id = $1 AND created_at >= NOW() - INTERVAL '7 days'",
    )
    .bind(ctx.workspace_id)
    .fetch_one(&state.db)
    .await
    .map_err(ApiError::internal)?;

    let vault_count: i64 = sqlx::query_scalar(
        "SELECT COUNT(*) FROM zk_vault WHERE workspace_id = $1",
    )
    .bind(ctx.workspace_id)
    .fetch_one(&state.db)
    .await
    .map_err(ApiError::internal)?;

    let has_zk_key = ctx
        .user
        .public_key
        .as_deref()
        .is_some_and(|k| !k.is_empty());

    let milestones = vec![
        json!({
            "id": "first_workflow",
            "title": "Architect",
            "desc": "Create your first workflow",
            "unlocked": workflow_count >= 1,
        }),
        json!({
            "id": "first_success",
            "title": "Ignition",
            "desc": "Complete a workflow run successfully",
            "unlocked": success_executions >= 1,
        }),
        json!({
            "id": "live_pipeline",
            "title": "Always On",
            "desc": "Activate a live automation pipeline",
            "unlocked": active_workflows >= 1,
        }),
        json!({
            "id": "ten_runs",
            "title": "Momentum",
            "desc": "Execute 10 workflow runs",
            "unlocked": total_executions >= 10,
        }),
        json!({
            "id": "zk_guardian",
            "title": "Zero-Knowledge",
            "desc": "Activate device keypair & encrypt a secret",
            "unlocked": has_zk_key && vault_count >= 1,
        }),
        json!({
            "id": "power_builder",
            "title": "Orchestrator",
            "desc": "Build 5 or more workflows",
            "unlocked": workflow_count >= 5,
        }),
    ];

    let unlocked_count = milestones
        .iter()
        .filter(|m| m.get("unlocked").and_then(|v| v.as_bool()).unwrap_or(false))
        .count();

    let xp = (workflow_count * 40)
        + (success_executions * 15)
        + (active_workflows * 50)
        + (unlocked_count as i64 * 100);
    let level = (xp / 250) + 1;

    Ok(Json(json!({
        "level": level,
        "xp": xp,
        "weekly_executions": weekly_executions,
        "total_executions": total_executions,
        "unlocked_count": unlocked_count,
        "total_milestones": milestones.len(),
        "milestones": milestones,
    })))
}
