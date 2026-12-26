mod admin;
mod ai;
mod ai_assist;
mod auth;
mod billing;
mod db;
mod executor;
mod integrations;
mod models;
mod scheduler;
mod security;
mod templates;

use std::{convert::Infallible, net::SocketAddr, time::Duration};

use axum::{
    body::Bytes,
    extract::{Path, Query, State},
    http::{HeaderMap, StatusCode},
    response::{
        sse::{Event, KeepAlive, Sse},
        IntoResponse,
    },
    routing::{delete, get, post, put},
    Json, Router,
};
use serde::Deserialize;
use serde_json::{json, Value};
use sqlx::{postgres::PgPoolOptions, PgPool};
use tokio::net::TcpListener;
use tokio::sync::broadcast;
use tokio_stream::{wrappers::BroadcastStream, StreamExt};
use tower_http::{
    cors::CorsLayer,
    services::{ServeDir, ServeFile},
};
use uuid::Uuid;

use crate::{
    auth::require_auth,
    billing::{
        enforce_active_workflow_limit, enforce_execution_entitlement, enforce_nodes_for_plan,
        increment_execution_usage, load_usage_snapshot, load_workspace_plan_and_sub,
    },
    db::{decrypt_secret_json, encrypt_secret_json, init_schema_and_seed, mask_secret_json},
    executor::{execute_and_record_workflow, resume_after_approval, ExecutionContext},
    models::{
        ApprovalRequestRow, CredentialSummary, DataRecordRow, DataTableRow, ExecutionRow,
        LiveEvent, NodeType, VariableRow, WorkflowConnection, WorkflowNode, WorkflowRow,
        WorkflowVersionRow,
    },
};

#[derive(Clone)]
pub struct AppState {
    pub db: PgPool,
    pub http: reqwest::Client,
    pub default_workspace_id: Uuid,
    pub events_tx: broadcast::Sender<LiveEvent>,
}

pub struct ApiError {
    pub status: StatusCode,
    pub code: Option<String>,
    pub message: String,
    pub extra: Option<Value>,
}

impl ApiError {
    pub fn new(status: StatusCode, message: impl Into<String>) -> Self {
        Self {
            status,
            code: None,
            message: message.into(),
            extra: None,
        }
    }

    pub fn with_code(
        status: StatusCode,
        code: impl Into<String>,
        message: impl Into<String>,
    ) -> Self {
        Self {
            status,
            code: Some(code.into()),
            message: message.into(),
            extra: None,
        }
    }

    pub fn with_extra(
        status: StatusCode,
        code: impl Into<String>,
        message: impl Into<String>,
        extra: Value,
    ) -> Self {
        Self {
            status,
            code: Some(code.into()),
            message: message.into(),
            extra: Some(extra),
        }
    }

    pub fn internal(err: impl std::fmt::Display) -> Self {
        eprintln!("[rust-flow] internal error: {err}");
        Self::new(StatusCode::INTERNAL_SERVER_ERROR, err.to_string())
    }
}

impl IntoResponse for ApiError {
    fn into_response(self) -> axum::response::Response {
        let mut obj = serde_json::Map::new();
        obj.insert("error".to_string(), Value::String(self.message));
        if let Some(code) = self.code {
            obj.insert("code".to_string(), Value::String(code));
        }
        if let Some(Value::Object(extra_map)) = self.extra {
            for (k, v) in extra_map {
                obj.insert(k, v);
            }
        }
        (self.status, Json(Value::Object(obj))).into_response()
    }
}

#[derive(Debug, Deserialize)]
struct WorkflowPayload {
    name: String,
    #[serde(default)]
    description: String,
    #[serde(default)]
    tags: Value,
    #[serde(default)]
    active: bool,
    nodes: Vec<WorkflowNode>,
    #[serde(default)]
    connections: Vec<WorkflowConnection>,
    #[serde(default)]
    settings: Value,
    #[serde(default)]
    sticky_notes: Value,
    #[serde(default)]
    error_workflow_id: Option<Uuid>,
}

#[derive(Debug, Deserialize)]
struct TogglePayload {
    active: bool,
}

#[derive(Debug, Deserialize)]
struct CredentialPayload {
    name: String,
    cred_type: String,
    #[serde(default)]
    is_zk: bool,
    data: Value,
}

#[derive(Debug, Deserialize)]
struct VariablePayload {
    key: String,
    value: String,
    #[serde(default)]
    is_secret: bool,
}

#[derive(Debug, Deserialize)]
struct DataTablePayload {
    name: String,
    #[serde(default)]
    columns: Value,
}

#[derive(Debug, Deserialize)]
struct DataRowPayload {
    data: Value,
}

#[derive(Debug, Deserialize)]
struct EmitEventPayload {
    event_name: String,
    #[serde(default)]
    payload: Value,
}

#[derive(Debug, Deserialize)]
struct ExecutionsQuery {
    status: Option<String>,
    workflow_id: Option<Uuid>,
}

#[tokio::main]
async fn main() {
    let database_url = std::env::var("DATABASE_URL").unwrap_or_else(|_| {
        eprintln!("FATAL: DATABASE_URL environment variable is not set.");
        std::process::exit(1);
    });

    let port: u16 = std::env::var("PORT")
        .ok()
        .and_then(|p| p.parse().ok())
        .unwrap_or(8080);

    let db = PgPoolOptions::new()
        .max_connections(5)
        .acquire_timeout(Duration::from_secs(10))
        .connect(&database_url)
        .await
        .unwrap_or_else(|err| {
            eprintln!("FATAL: Failed to connect to PostgreSQL: {err}");
            std::process::exit(1);
        });

    let default_workspace_id = init_schema_and_seed(&db).await.unwrap_or_else(|err| {
        eprintln!("FATAL: Failed to initialize database schema: {err}");
        std::process::exit(1);
    });

    let http = reqwest::Client::builder()
        .timeout(Duration::from_secs(25))
        .pool_max_idle_per_host(4)
        .user_agent("RustFlow/1.0")
        .build()
        .expect("Failed to build reqwest client");

    let (events_tx, _) = broadcast::channel::<LiveEvent>(128);

    let state = AppState {
        db,
        http,
        default_workspace_id,
        events_tx,
    };

    tokio::spawn(scheduler::run_scheduler_loop(state.clone()));

    let app = Router::new()
        .route("/health", get(health))
        .route("/api/plans", get(billing::list_public_plans))
        .route("/api/events", get(sse_events))
        .route("/api/events/emit", post(emit_workspace_event))
        // Auth, Users, Workspaces
        .route("/api/auth/login", post(auth::login))
        .route("/api/auth/register", post(auth::register))
        .route("/api/auth/logout", post(auth::logout))
        .route("/api/auth/me", get(auth::me))
        .route("/api/auth/profile", put(auth::update_profile))
        .route("/api/auth/verify-email", post(auth::verify_email))
        .route("/api/auth/forgot-password", post(auth::request_password_reset))
        .route("/api/auth/reset-password", post(auth::complete_password_reset))
        .route("/api/auth/account", delete(auth::delete_own_account))
        .route("/api/users", get(auth::list_users).post(auth::create_user))
        .route("/api/users/{id}/role", put(auth::update_user_role))
        .route("/api/users/{id}", delete(auth::delete_user))
        .route(
            "/api/workspaces",
            get(auth::list_workspaces).post(auth::create_workspace),
        )
        .route("/api/workspaces/{id}", put(auth::update_workspace))
        // Billing & Subscriptions
        .route("/api/billing/status", get(billing::get_billing_status))
        .route("/api/billing/checkout", post(billing::checkout_subscription))
        .route("/api/billing/cancel", post(billing::cancel_subscription))
        .route("/api/billing/resume", post(billing::resume_subscription))
        .route("/api/billing/renew", post(billing::renew_subscription))
        // Security Dashboard, Zero-Knowledge Keys & Vault, Gamification, AI Assistant
        .route("/api/security/overview", get(security::get_security_overview))
        .route("/api/security/public-key", post(security::register_public_key))
        .route(
            "/api/security/envelopes",
            post(security::save_workspace_envelopes),
        )
        .route("/api/security/vault", post(security::create_vault_item))
        .route(
            "/api/security/vault/{id}",
            delete(security::delete_vault_item),
        )
        .route(
            "/api/security/sessions/{id}",
            delete(security::revoke_session),
        )
        .route(
            "/api/security/sessions/revoke-others",
            post(security::revoke_other_sessions),
        )
        .route("/api/security/export", get(export_workspace_data))
        .route("/api/gamification", get(security::get_gamification))
        .route("/api/ai/assist", post(ai_assist::ai_assistant))
        // Platform Owner Admin Dashboard
        .route("/api/admin/overview", get(admin::get_admin_overview))
        .route("/api/admin/plans", post(admin::upsert_plan))
        .route(
            "/api/admin/workspaces/{id}/suspend",
            post(admin::set_workspace_suspended),
        )
        .route(
            "/api/admin/workspaces/{id}/plan",
            post(admin::assign_workspace_plan),
        )
        // Dashboard
        .route("/api/dashboard", get(dashboard_stats))
        // Workflows & Versions
        .route("/api/workflows", get(list_workflows).post(create_workflow))
        .route("/api/workflows/import", post(import_workflow_json))
        .route(
            "/api/workflows/{id}",
            put(update_workflow).delete(delete_workflow),
        )
        .route("/api/workflows/{id}/toggle", post(toggle_workflow))
        .route("/api/workflows/{id}/versions", get(list_workflow_versions))
        .route(
            "/api/workflows/{id}/versions/{ver}/rollback",
            post(rollback_workflow_version),
        )
        .route("/api/workflows/{id}/execute", post(execute_workflow_manual))
        .route("/api/workflows/{id}/executions", get(list_workflow_executions))
        // Executions & Human Approvals
        .route("/api/executions", get(list_all_executions))
        .route(
            "/api/executions/{id}",
            get(get_execution).delete(delete_execution),
        )
        .route("/api/executions/{id}/retry", post(retry_execution))
        .route("/api/executions/{id}/approve", post(decide_execution_approval))
        .route("/api/approvals", get(list_approvals))
        // Integrations & Credentials
        .route("/api/integrations", get(list_integrations))
        .route(
            "/api/credentials",
            get(list_credentials).post(create_credential),
        )
        .route(
            "/api/credentials/{id}",
            put(update_credential).delete(delete_credential),
        )
        .route("/api/credentials/{id}/test", post(test_credential))
        // Variables
        .route("/api/variables", get(list_variables).post(upsert_variable))
        .route("/api/variables/{id}", delete(delete_variable))
        // Data Tables
        .route("/api/tables", get(list_tables).post(create_table))
        .route("/api/tables/{id}", delete(delete_table))
        .route(
            "/api/tables/{id}/rows",
            get(list_table_rows).post(insert_table_row),
        )
        .route(
            "/api/tables/{id}/rows/{row_id}",
            put(update_table_row).delete(delete_table_row),
        )
        // Templates & Community Submissions
        .route("/api/templates", get(list_templates).post(submit_community_template))
        .route("/api/templates/{id}/use", post(use_template))
        // Public Webhooks
        .route(
            "/webhook/{id}",
            get(trigger_webhook_get)
                .post(trigger_webhook_body)
                .put(trigger_webhook_body),
        )
        .route(
            "/webhook-test/{id}",
            get(trigger_webhook_get)
                .post(trigger_webhook_body)
                .put(trigger_webhook_body),
        )
        // Static UI
        .route_service("/", ServeFile::new("web/index.html"))
        .fallback_service(ServeDir::new("web"))
        .layer(CorsLayer::permissive())
        .with_state(state.clone());

    let addr = SocketAddr::from(([0, 0, 0, 0], port));
    let listener = TcpListener::bind(addr)
        .await
        .unwrap_or_else(|err| {
            eprintln!("FATAL: Failed to bind to {addr}: {err}");
            std::process::exit(1);
        });

    println!("RustFlow SaaS listening on http://{addr}");

    axum::serve(listener, app)
        .with_graceful_shutdown(shutdown_signal())
        .await
        .expect("Server exited with error");

    state.db.close().await;
    println!("RustFlow shut down cleanly.");
}

async fn health() -> impl IntoResponse {
    (StatusCode::OK, Json(json!({ "status": "ok" })))
}

async fn sse_events(
    State(state): State<AppState>,
) -> Sse<impl tokio_stream::Stream<Item = Result<Event, Infallible>>> {
    let rx = state.events_tx.subscribe();
    let stream = BroadcastStream::new(rx).filter_map(|msg| match msg {
        Ok(ev) => {
            let data = serde_json::to_string(&ev).unwrap_or_else(|_| "{}".to_string());
            Some(Ok(Event::default().event("rustflow").data(data)))
        }
        Err(_) => None,
    });
    Sse::new(stream).keep_alive(KeepAlive::default())
}

async fn dashboard_stats(
    State(state): State<AppState>,
    headers: HeaderMap,
) -> Result<Json<Value>, ApiError> {
    let ctx = require_auth(&state.db, state.default_workspace_id, &headers).await?;
    let (plan, sub, _) = load_workspace_plan_and_sub(&state.db, ctx.workspace_id).await?;
    let usage = load_usage_snapshot(&state.db, ctx.workspace_id).await?;

    let (total_execs, success_execs, error_execs, avg_duration): (i64, i64, i64, Option<f64>) =
        sqlx::query_as(
            r#"
            SELECT
                COUNT(*),
                COUNT(*) FILTER (WHERE status = 'success'),
                COUNT(*) FILTER (WHERE status = 'error'),
                AVG(duration_ms)::double precision
            FROM executions
            WHERE workspace_id = $1
              AND created_at >= NOW() - make_interval(days => $2)
            "#,
        )
        .bind(ctx.workspace_id)
        .bind(plan.retention_days)
        .fetch_one(&state.db)
        .await
        .map_err(ApiError::internal)?;

    let (cred_count,): (i64,) =
        sqlx::query_as("SELECT COUNT(*) FROM credentials WHERE workspace_id = $1")
            .bind(ctx.workspace_id)
            .fetch_one(&state.db)
            .await
            .map_err(ApiError::internal)?;

    let (table_count,): (i64,) =
        sqlx::query_as("SELECT COUNT(*) FROM data_tables WHERE workspace_id = $1")
            .bind(ctx.workspace_id)
            .fetch_one(&state.db)
            .await
            .map_err(ApiError::internal)?;

    let recent_executions = sqlx::query_as::<_, ExecutionRow>(
        r#"
        SELECT
            id, workflow_id, workspace_id, trigger_mode, status, retry_count, duration_ms, output,
            to_char(created_at AT TIME ZONE 'UTC', 'YYYY-MM-DD"T"HH24:MI:SS.MS"Z"') AS created_at
        FROM executions
        WHERE workspace_id = $1
          AND created_at >= NOW() - make_interval(days => $2)
        ORDER BY created_at DESC
        LIMIT 8
        "#,
    )
    .bind(ctx.workspace_id)
    .bind(plan.retention_days)
    .fetch_all(&state.db)
    .await
    .map_err(ApiError::internal)?;

    Ok(Json(json!({
        "total_workflows": usage.total_workflows,
        "active_workflows": usage.active_workflows,
        "total_executions": total_execs,
        "success_executions": success_execs,
        "error_executions": error_execs,
        "avg_duration_ms": avg_duration.unwrap_or(0.0).round(),
        "credentials_count": cred_count,
        "tables_count": table_count,
        "recent_executions": recent_executions,
        "plan": plan,
        "subscription": sub,
        "usage": usage,
    })))
}

async fn list_workflows(
    State(state): State<AppState>,
    headers: HeaderMap,
) -> Result<Json<Vec<WorkflowRow>>, ApiError> {
    let ctx = require_auth(&state.db, state.default_workspace_id, &headers).await?;
    let rows = sqlx::query_as::<_, WorkflowRow>(
        r#"
        SELECT
            id, workspace_id, name, description, tags, active, nodes, connections, settings,
            sticky_notes, error_workflow_id, version,
            to_char(updated_at AT TIME ZONE 'UTC', 'YYYY-MM-DD"T"HH24:MI:SS.MS"Z"') AS updated_at
        FROM workflows
        WHERE workspace_id = $1
        ORDER BY updated_at DESC
        "#,
    )
    .bind(ctx.workspace_id)
    .fetch_all(&state.db)
    .await
    .map_err(ApiError::internal)?;

    Ok(Json(rows))
}

async fn save_workflow_version_snapshot(
    db: &PgPool,
    wf: &WorkflowRow,
    workspace_id: Uuid,
    actor_email: &str,
) {
    let _ = sqlx::query(
        r#"
        INSERT INTO workflow_versions (id, workflow_id, workspace_id, version, name, nodes, connections, sticky_notes, created_by_email)
        VALUES ($1, $2, $3, $4, $5, $6, $7, $8, $9)
        "#,
    )
    .bind(Uuid::new_v4())
    .bind(wf.id)
    .bind(workspace_id)
    .bind(wf.version)
    .bind(&wf.name)
    .bind(&wf.nodes)
    .bind(&wf.connections)
    .bind(&wf.sticky_notes)
    .bind(actor_email)
    .execute(db)
    .await;
}

async fn create_workflow(
    State(state): State<AppState>,
    headers: HeaderMap,
    Json(payload): Json<WorkflowPayload>,
) -> Result<impl IntoResponse, ApiError> {
    let ctx = require_auth(&state.db, state.default_workspace_id, &headers).await?;
    if !ctx.can_write() {
        return Err(ApiError::new(
            StatusCode::FORBIDDEN,
            "Viewer role is read-only",
        ));
    }

    let name = payload.name.trim();
    if name.is_empty() {
        return Err(ApiError::new(
            StatusCode::BAD_REQUEST,
            "Workflow name cannot be empty",
        ));
    }

    let (plan, _, _) = load_workspace_plan_and_sub(&state.db, ctx.workspace_id).await?;
    if payload.active {
        enforce_active_workflow_limit(&state.db, ctx.workspace_id, &plan, None).await?;
        enforce_nodes_for_plan(&plan, &payload.nodes)?;
    }

    let id = Uuid::new_v4();
    let tags = if payload.tags.is_array() {
        payload.tags
    } else {
        json!([])
    };
    let settings = if payload.settings.is_object() {
        payload.settings
    } else {
        json!({})
    };
    let sticky_notes = if payload.sticky_notes.is_array() {
        payload.sticky_notes
    } else {
        json!([])
    };
    let nodes_json = serde_json::to_value(&payload.nodes).map_err(ApiError::internal)?;
    let connections_json =
        serde_json::to_value(&payload.connections).map_err(ApiError::internal)?;

    let created = sqlx::query_as::<_, WorkflowRow>(
        r#"
        INSERT INTO workflows (id, workspace_id, name, description, tags, active, nodes, connections, settings, sticky_notes, error_workflow_id, version, updated_at)
        VALUES ($1, $2, $3, $4, $5, $6, $7, $8, $9, $10, $11, 1, NOW())
        RETURNING
            id, workspace_id, name, description, tags, active, nodes, connections, settings,
            sticky_notes, error_workflow_id, version,
            to_char(updated_at AT TIME ZONE 'UTC', 'YYYY-MM-DD"T"HH24:MI:SS.MS"Z"') AS updated_at
        "#,
    )
    .bind(id)
    .bind(ctx.workspace_id)
    .bind(name)
    .bind(payload.description.trim())
    .bind(tags)
    .bind(payload.active)
    .bind(nodes_json)
    .bind(connections_json)
    .bind(settings)
    .bind(sticky_notes)
    .bind(payload.error_workflow_id)
    .fetch_one(&state.db)
    .await
    .map_err(ApiError::internal)?;

    save_workflow_version_snapshot(&state.db, &created, ctx.workspace_id, &ctx.user.email).await;

    Ok((StatusCode::CREATED, Json(created)))
}

async fn update_workflow(
    State(state): State<AppState>,
    headers: HeaderMap,
    Path(id): Path<Uuid>,
    Json(payload): Json<WorkflowPayload>,
) -> Result<Json<WorkflowRow>, ApiError> {
    let ctx = require_auth(&state.db, state.default_workspace_id, &headers).await?;
    if !ctx.can_write() {
        return Err(ApiError::new(
            StatusCode::FORBIDDEN,
            "Viewer role is read-only",
        ));
    }

    let name = payload.name.trim();
    if name.is_empty() {
        return Err(ApiError::new(
            StatusCode::BAD_REQUEST,
            "Workflow name cannot be empty",
        ));
    }

    let (plan, _, _) = load_workspace_plan_and_sub(&state.db, ctx.workspace_id).await?;
    if payload.active {
        enforce_active_workflow_limit(&state.db, ctx.workspace_id, &plan, Some(id)).await?;
        enforce_nodes_for_plan(&plan, &payload.nodes)?;
    }

    let tags = if payload.tags.is_array() {
        payload.tags
    } else {
        json!([])
    };
    let settings = if payload.settings.is_object() {
        payload.settings
    } else {
        json!({})
    };
    let sticky_notes = if payload.sticky_notes.is_array() {
        payload.sticky_notes
    } else {
        json!([])
    };
    let nodes_json = serde_json::to_value(&payload.nodes).map_err(ApiError::internal)?;
    let connections_json =
        serde_json::to_value(&payload.connections).map_err(ApiError::internal)?;

    let updated = sqlx::query_as::<_, WorkflowRow>(
        r#"
        UPDATE workflows
        SET name = $3, description = $4, tags = $5, active = $6, nodes = $7, connections = $8, settings = $9,
            sticky_notes = $10, error_workflow_id = $11, version = version + 1, updated_at = NOW()
        WHERE id = $1 AND workspace_id = $2
        RETURNING
            id, workspace_id, name, description, tags, active, nodes, connections, settings,
            sticky_notes, error_workflow_id, version,
            to_char(updated_at AT TIME ZONE 'UTC', 'YYYY-MM-DD"T"HH24:MI:SS.MS"Z"') AS updated_at
        "#,
    )
    .bind(id)
    .bind(ctx.workspace_id)
    .bind(name)
    .bind(payload.description.trim())
    .bind(tags)
    .bind(payload.active)
    .bind(nodes_json)
    .bind(connections_json)
    .bind(settings)
    .bind(sticky_notes)
    .bind(payload.error_workflow_id)
    .fetch_optional(&state.db)
    .await
    .map_err(ApiError::internal)?
    .ok_or_else(|| ApiError::new(StatusCode::NOT_FOUND, "Workflow not found"))?;

    save_workflow_version_snapshot(&state.db, &updated, ctx.workspace_id, &ctx.user.email).await;

    Ok(Json(updated))
}

async fn import_workflow_json(
    State(state): State<AppState>,
    headers: HeaderMap,
    Json(raw): Json<Value>,
) -> Result<impl IntoResponse, ApiError> {
    let ctx = require_auth(&state.db, state.default_workspace_id, &headers).await?;
    if !ctx.can_write() {
        return Err(ApiError::new(StatusCode::FORBIDDEN, "Viewer role is read-only"));
    }

    let name = raw
        .get("name")
        .and_then(Value::as_str)
        .unwrap_or("Imported Workflow")
        .trim()
        .to_string();

    // Detect either RustFlow format OR n8n exported workflow JSON (`nodes` array + object `connections`)
    let mut nodes: Vec<WorkflowNode> = Vec::new();
    let mut connections: Vec<WorkflowConnection> = Vec::new();

    if let Ok(parsed_nodes) = serde_json::from_value::<Vec<WorkflowNode>>(
        raw.get("nodes").cloned().unwrap_or_else(|| json!([])),
    ) {
        nodes = parsed_nodes;
        if let Some(conns_val) = raw.get("connections") {
            if let Ok(parsed_conns) = serde_json::from_value::<Vec<WorkflowConnection>>(conns_val.clone()) {
                connections = parsed_conns;
            }
        }
    } else if let Some(arr) = raw.get("nodes").and_then(Value::as_array) {
        // Translate external n8n JSON nodes best-effort
        let mut name_to_id = std::collections::HashMap::new();
        for (i, n) in arr.iter().enumerate() {
            let n_id = n
                .get("id")
                .and_then(Value::as_str)
                .map(ToString::to_string)
                .unwrap_or_else(|| format!("imp_{i}"));
            let n_name = n
                .get("name")
                .and_then(Value::as_str)
                .unwrap_or("Imported Step")
                .to_string();
            name_to_id.insert(n_name.clone(), n_id.clone());
            let raw_type = n.get("type").and_then(Value::as_str).unwrap_or("").to_lowercase();
            let node_type = if raw_type.contains("webhook") {
                NodeType::WebhookTrigger
            } else if raw_type.contains("schedule") || raw_type.contains("cron") {
                NodeType::ScheduleTrigger
            } else if raw_type.contains("http") {
                NodeType::HttpRequest
            } else if raw_type.contains("if") {
                NodeType::IfCondition
            } else if raw_type.contains("switch") {
                NodeType::Switch
            } else if raw_type.contains("set") {
                NodeType::SetJson
            } else if raw_type.contains("code") || raw_type.contains("function") {
                NodeType::CodeTransform
            } else if raw_type.contains("agent") || raw_type.contains("langchain") {
                NodeType::AiAgent
            } else {
                NodeType::Log
            };
            let pos = n.get("position").and_then(Value::as_array);
            let x = pos.and_then(|p| p.first()).and_then(Value::as_f64).unwrap_or((i as f64) * 280.0 + 60.0);
            let y = pos.and_then(|p| p.get(1)).and_then(Value::as_f64).unwrap_or(180.0);
            nodes.push(WorkflowNode {
                id: n_id,
                node_type,
                name: n_name,
                x,
                y,
                disabled: n.get("disabled").and_then(Value::as_bool).unwrap_or(false),
                notes: n.get("notes").and_then(Value::as_str).unwrap_or("").to_string(),
                credential_id: None,
                retry_on_fail: false,
                max_retries: 0,
                retry_delay_ms: 0,
                continue_on_fail: false,
                pinned_data: None,
                config: n.get("parameters").cloned().unwrap_or_else(|| json!({})),
            });
        }
        if let Some(conn_obj) = raw.get("connections").and_then(Value::as_object) {
            let mut idx = 0;
            for (src_name, branches) in conn_obj {
                let Some(src_id) = name_to_id.get(src_name) else { continue };
                if let Some(main_arr) = branches.get("main").and_then(Value::as_array) {
                    for (branch_i, group) in main_arr.iter().enumerate() {
                        if let Some(targets) = group.as_array() {
                            for tgt in targets {
                                if let Some(tgt_name) = tgt.get("node").and_then(Value::as_str) {
                                    if let Some(tgt_id) = name_to_id.get(tgt_name) {
                                        connections.push(WorkflowConnection {
                                            id: format!("ic-{idx}"),
                                            from: src_id.clone(),
                                            from_port: if branch_i == 0 { "main".into() } else { format!("case_{branch_i}") },
                                            to: tgt_id.clone(),
                                        });
                                        idx += 1;
                                    }
                                }
                            }
                        }
                    }
                }
            }
        }
    }

    let id = Uuid::new_v4();
    let sticky_notes = raw.get("sticky_notes").cloned().filter(Value::is_array).unwrap_or_else(|| json!([]));
    let created = sqlx::query_as::<_, WorkflowRow>(
        r#"
        INSERT INTO workflows (id, workspace_id, name, description, tags, active, nodes, connections, settings, sticky_notes, error_workflow_id, version, updated_at)
        VALUES ($1, $2, $3, 'Imported JSON workflow', '["imported"]'::jsonb, FALSE, $4, $5, '{}'::jsonb, $6, NULL, 1, NOW())
        RETURNING
            id, workspace_id, name, description, tags, active, nodes, connections, settings,
            sticky_notes, error_workflow_id, version,
            to_char(updated_at AT TIME ZONE 'UTC', 'YYYY-MM-DD"T"HH24:MI:SS.MS"Z"') AS updated_at
        "#,
    )
    .bind(id)
    .bind(ctx.workspace_id)
    .bind(name)
    .bind(serde_json::to_value(&nodes).map_err(ApiError::internal)?)
    .bind(serde_json::to_value(&connections).map_err(ApiError::internal)?)
    .bind(sticky_notes)
    .fetch_one(&state.db)
    .await
    .map_err(ApiError::internal)?;

    save_workflow_version_snapshot(&state.db, &created, ctx.workspace_id, &ctx.user.email).await;
    Ok((StatusCode::CREATED, Json(created)))
}

async fn list_workflow_versions(
    State(state): State<AppState>,
    headers: HeaderMap,
    Path(id): Path<Uuid>,
) -> Result<Json<Vec<WorkflowVersionRow>>, ApiError> {
    let ctx = require_auth(&state.db, state.default_workspace_id, &headers).await?;
    let rows = sqlx::query_as::<_, WorkflowVersionRow>(
        r#"
        SELECT id, workflow_id, version, name, nodes, connections, sticky_notes, created_by_email,
               to_char(created_at AT TIME ZONE 'UTC', 'YYYY-MM-DD"T"HH24:MI:SS"Z"') AS created_at
        FROM workflow_versions
        WHERE workflow_id = $1 AND workspace_id = $2
        ORDER BY version DESC
        LIMIT 30
        "#,
    )
    .bind(id)
    .bind(ctx.workspace_id)
    .fetch_all(&state.db)
    .await
    .map_err(ApiError::internal)?;
    Ok(Json(rows))
}

async fn rollback_workflow_version(
    State(state): State<AppState>,
    headers: HeaderMap,
    Path((id, ver)): Path<(Uuid, i32)>,
) -> Result<Json<WorkflowRow>, ApiError> {
    let ctx = require_auth(&state.db, state.default_workspace_id, &headers).await?;
    if !ctx.can_write() {
        return Err(ApiError::new(StatusCode::FORBIDDEN, "Viewer role is read-only"));
    }
    let snap: Option<WorkflowVersionRow> = sqlx::query_as(
        r#"
        SELECT id, workflow_id, version, name, nodes, connections, sticky_notes, created_by_email,
               to_char(created_at AT TIME ZONE 'UTC', 'YYYY-MM-DD"T"HH24:MI:SS"Z"') AS created_at
        FROM workflow_versions
        WHERE workflow_id = $1 AND workspace_id = $2 AND version = $3
        ORDER BY created_at DESC LIMIT 1
        "#,
    )
    .bind(id)
    .bind(ctx.workspace_id)
    .bind(ver)
    .fetch_optional(&state.db)
    .await
    .map_err(ApiError::internal)?;
    let Some(snap) = snap else {
        return Err(ApiError::new(StatusCode::NOT_FOUND, "Workflow version snapshot not found"));
    };

    let updated = sqlx::query_as::<_, WorkflowRow>(
        r#"
        UPDATE workflows
        SET name = $3, nodes = $4, connections = $5, sticky_notes = $6, version = version + 1, updated_at = NOW()
        WHERE id = $1 AND workspace_id = $2
        RETURNING
            id, workspace_id, name, description, tags, active, nodes, connections, settings,
            sticky_notes, error_workflow_id, version,
            to_char(updated_at AT TIME ZONE 'UTC', 'YYYY-MM-DD"T"HH24:MI:SS.MS"Z"') AS updated_at
        "#,
    )
    .bind(id)
    .bind(ctx.workspace_id)
    .bind(&snap.name)
    .bind(&snap.nodes)
    .bind(&snap.connections)
    .bind(&snap.sticky_notes)
    .fetch_one(&state.db)
    .await
    .map_err(ApiError::internal)?;

    save_workflow_version_snapshot(&state.db, &updated, ctx.workspace_id, &ctx.user.email).await;
    Ok(Json(updated))
}

async fn toggle_workflow(
    State(state): State<AppState>,
    headers: HeaderMap,
    Path(id): Path<Uuid>,
    Json(req): Json<TogglePayload>,
) -> Result<Json<WorkflowRow>, ApiError> {
    let ctx = require_auth(&state.db, state.default_workspace_id, &headers).await?;
    if !ctx.can_write() {
        return Err(ApiError::new(
            StatusCode::FORBIDDEN,
            "Viewer role is read-only",
        ));
    }

    if req.active {
        let existing = sqlx::query_as::<_, WorkflowRow>(
            r#"
            SELECT
                id, workspace_id, name, description, tags, active, nodes, connections, settings,
                sticky_notes, error_workflow_id, version,
                to_char(updated_at AT TIME ZONE 'UTC', 'YYYY-MM-DD"T"HH24:MI:SS.MS"Z"') AS updated_at
            FROM workflows
            WHERE id = $1 AND workspace_id = $2
            "#,
        )
        .bind(id)
        .bind(ctx.workspace_id)
        .fetch_optional(&state.db)
        .await
        .map_err(ApiError::internal)?
        .ok_or_else(|| ApiError::new(StatusCode::NOT_FOUND, "Workflow not found"))?;

        let (plan, _, _) = load_workspace_plan_and_sub(&state.db, ctx.workspace_id).await?;
        enforce_active_workflow_limit(&state.db, ctx.workspace_id, &plan, Some(id)).await?;
        if let Ok(nodes) = serde_json::from_value::<Vec<WorkflowNode>>(existing.nodes) {
            enforce_nodes_for_plan(&plan, &nodes)?;
        }
    }

    let updated = sqlx::query_as::<_, WorkflowRow>(
        r#"
        UPDATE workflows
        SET active = $3, updated_at = NOW()
        WHERE id = $1 AND workspace_id = $2
        RETURNING
            id, workspace_id, name, description, tags, active, nodes, connections, settings,
            sticky_notes, error_workflow_id, version,
            to_char(updated_at AT TIME ZONE 'UTC', 'YYYY-MM-DD"T"HH24:MI:SS.MS"Z"') AS updated_at
        "#,
    )
    .bind(id)
    .bind(ctx.workspace_id)
    .bind(req.active)
    .fetch_optional(&state.db)
    .await
    .map_err(ApiError::internal)?
    .ok_or_else(|| ApiError::new(StatusCode::NOT_FOUND, "Workflow not found"))?;

    Ok(Json(updated))
}

async fn delete_workflow(
    State(state): State<AppState>,
    headers: HeaderMap,
    Path(id): Path<Uuid>,
) -> Result<Json<Value>, ApiError> {
    let ctx = require_auth(&state.db, state.default_workspace_id, &headers).await?;
    if !ctx.can_write() {
        return Err(ApiError::new(
            StatusCode::FORBIDDEN,
            "Viewer role is read-only",
        ));
    }

    let result = sqlx::query("DELETE FROM workflows WHERE id = $1 AND workspace_id = $2")
        .bind(id)
        .bind(ctx.workspace_id)
        .execute(&state.db)
        .await
        .map_err(ApiError::internal)?;

    if result.rows_affected() == 0 {
        return Err(ApiError::new(StatusCode::NOT_FOUND, "Workflow not found"));
    }

    Ok(Json(json!({ "deleted": true, "id": id })))
}

async fn execute_workflow_manual(
    State(state): State<AppState>,
    headers: HeaderMap,
    Path(id): Path<Uuid>,
    body: Bytes,
) -> Result<impl IntoResponse, ApiError> {
    let ctx = require_auth(&state.db, state.default_workspace_id, &headers).await?;
    if !ctx.can_write() {
        return Err(ApiError::new(
            StatusCode::FORBIDDEN,
            "Viewer role is read-only",
        ));
    }

    let input_payload: Value = if body.is_empty() {
        json!({})
    } else {
        serde_json::from_slice(&body)
            .map_err(|e| ApiError::new(StatusCode::BAD_REQUEST, format!("Invalid JSON body: {e}")))?
    };

    run_workflow_by_id(&state, id, Some(ctx.workspace_id), input_payload, "manual", 0).await
}

async fn trigger_webhook_get(
    State(state): State<AppState>,
    Path(id): Path<Uuid>,
    Query(params): Query<Value>,
) -> Result<impl IntoResponse, ApiError> {
    run_workflow_by_id(&state, id, None, params, "webhook", 0).await
}

async fn trigger_webhook_body(
    State(state): State<AppState>,
    Path(id): Path<Uuid>,
    body: Bytes,
) -> Result<impl IntoResponse, ApiError> {
    let input_payload: Value = if body.is_empty() {
        json!({})
    } else {
        serde_json::from_slice(&body)
            .map_err(|e| ApiError::new(StatusCode::BAD_REQUEST, format!("Invalid JSON body: {e}")))?
    };
    run_workflow_by_id(&state, id, None, input_payload, "webhook", 0).await
}

async fn run_workflow_by_id(
    state: &AppState,
    workflow_id: Uuid,
    expected_workspace: Option<Uuid>,
    input_payload: Value,
    trigger_mode: &str,
    retry_count: i32,
) -> Result<(StatusCode, Json<Value>), ApiError> {
    let row = sqlx::query_as::<_, WorkflowRow>(
        r#"
        SELECT
            id, workspace_id, name, description, tags, active, nodes, connections, settings,
            sticky_notes, error_workflow_id, version,
            to_char(updated_at AT TIME ZONE 'UTC', 'YYYY-MM-DD"T"HH24:MI:SS.MS"Z"') AS updated_at
        FROM workflows
        WHERE id = $1
        "#,
    )
    .bind(workflow_id)
    .fetch_optional(&state.db)
    .await
    .map_err(ApiError::internal)?
    .ok_or_else(|| ApiError::new(StatusCode::NOT_FOUND, "Workflow not found"))?;

    let ws_id = row.workspace_id.unwrap_or(state.default_workspace_id);
    if let Some(expected) = expected_workspace {
        if ws_id != expected {
            return Err(ApiError::new(StatusCode::NOT_FOUND, "Workflow not found"));
        }
    }

    let nodes: Vec<WorkflowNode> = serde_json::from_value(row.nodes)
        .map_err(|e| ApiError::internal(format!("Stored workflow nodes are invalid: {e}")))?;
    let connections: Vec<WorkflowConnection> = serde_json::from_value(row.connections)
        .map_err(|e| ApiError::internal(format!("Stored workflow connections are invalid: {e}")))?;

    // SERVER-SIDE PLAN, FEATURE & QUOTA ENFORCEMENT
    enforce_execution_entitlement(&state.db, ws_id, &nodes).await?;

    let ai_calls = nodes
        .iter()
        .filter(|n| !n.disabled && matches!(n.node_type, NodeType::AiAgent | NodeType::LlmChat))
        .count() as i32;
    increment_execution_usage(&state.db, ws_id, ai_calls)
        .await
        .map_err(ApiError::internal)?;

    let exec_ctx = ExecutionContext {
        db: state.db.clone(),
        http: state.http.clone(),
        workspace_id: ws_id,
        workflow_id,
        events_tx: state.events_tx.clone(),
    };

    let (execution_id, summary, duration_ms) = execute_and_record_workflow(
        &exec_ctx,
        &nodes,
        &connections,
        input_payload,
        trigger_mode,
        retry_count,
    )
    .await
    .map_err(ApiError::internal)?;

    // Error Workflow automatic trigger on failure (cycle-safe)
    if summary.status == "error" {
        if let Some(err_wf_id) = row.error_workflow_id {
            if err_wf_id != workflow_id && trigger_mode != "error_workflow" {
                let err_payload = json!({
                    "failed_workflow_id": workflow_id,
                    "failed_workflow_name": row.name,
                    "execution_id": execution_id,
                    "error": summary.error,
                    "stopped_at": summary.stopped_at,
                });
                let state_err = state.clone();
                tokio::spawn(async move {
                    let row: Result<Option<(Value, Value)>, _> = sqlx::query_as(
                        "SELECT nodes, connections FROM workflows WHERE id = $1 AND workspace_id = $2",
                    )
                    .bind(err_wf_id)
                    .bind(ws_id)
                    .fetch_optional(&state_err.db)
                    .await;
                    if let Ok(Some((nodes_val, conns_val))) = row {
                        if let (Ok(e_nodes), Ok(e_conns)) = (
                            serde_json::from_value::<Vec<WorkflowNode>>(nodes_val),
                            serde_json::from_value::<Vec<WorkflowConnection>>(conns_val),
                        ) {
                            let e_ctx = ExecutionContext {
                                db: state_err.db.clone(),
                                http: state_err.http.clone(),
                                workspace_id: ws_id,
                                workflow_id: err_wf_id,
                                events_tx: state_err.events_tx.clone(),
                            };
                            let _ = execute_and_record_workflow(
                                &e_ctx,
                                &e_nodes,
                                &e_conns,
                                err_payload,
                                "error_workflow",
                                0,
                            )
                            .await;
                        }
                    }
                });
            }
        }
    }

    let http_status = if summary.status == "success" || summary.status == "waiting_approval" {
        StatusCode::OK
    } else {
        StatusCode::INTERNAL_SERVER_ERROR
    };

    Ok((
        http_status,
        Json(json!({
            "execution_id": execution_id,
            "workflow_id": workflow_id,
            "trigger_mode": trigger_mode,
            "status": summary.status,
            "duration_ms": duration_ms,
            "stopped_early": summary.stopped_early,
            "stopped_at": summary.stopped_at,
            "error": summary.error,
            "output": summary.final_output,
            "steps": summary.steps,
            "logs": summary.logs,
        })),
    ))
}

async fn list_workflow_executions(
    State(state): State<AppState>,
    headers: HeaderMap,
    Path(id): Path<Uuid>,
) -> Result<Json<Vec<ExecutionRow>>, ApiError> {
    let ctx = require_auth(&state.db, state.default_workspace_id, &headers).await?;
    let (plan, _, _) = load_workspace_plan_and_sub(&state.db, ctx.workspace_id).await?;

    let exists: Option<(Uuid,)> =
        sqlx::query_as("SELECT id FROM workflows WHERE id = $1 AND workspace_id = $2")
            .bind(id)
            .bind(ctx.workspace_id)
            .fetch_optional(&state.db)
            .await
            .map_err(ApiError::internal)?;

    if exists.is_none() {
        return Err(ApiError::new(StatusCode::NOT_FOUND, "Workflow not found"));
    }

    let rows = sqlx::query_as::<_, ExecutionRow>(
        r#"
        SELECT
            id, workflow_id, workspace_id, trigger_mode, status, retry_count, duration_ms, output,
            to_char(created_at AT TIME ZONE 'UTC', 'YYYY-MM-DD"T"HH24:MI:SS.MS"Z"') AS created_at
        FROM executions
        WHERE workflow_id = $1
          AND created_at >= NOW() - make_interval(days => $2)
        ORDER BY created_at DESC
        LIMIT 20
        "#,
    )
    .bind(id)
    .bind(plan.retention_days)
    .fetch_all(&state.db)
    .await
    .map_err(ApiError::internal)?;

    Ok(Json(rows))
}

async fn list_all_executions(
    State(state): State<AppState>,
    headers: HeaderMap,
    Query(q): Query<ExecutionsQuery>,
) -> Result<Json<Vec<ExecutionRow>>, ApiError> {
    let ctx = require_auth(&state.db, state.default_workspace_id, &headers).await?;
    let (plan, _, _) = load_workspace_plan_and_sub(&state.db, ctx.workspace_id).await?;

    let rows = sqlx::query_as::<_, ExecutionRow>(
        r#"
        SELECT
            id, workflow_id, workspace_id, trigger_mode, status, retry_count, duration_ms, output,
            to_char(created_at AT TIME ZONE 'UTC', 'YYYY-MM-DD"T"HH24:MI:SS.MS"Z"') AS created_at
        FROM executions
        WHERE workspace_id = $1
          AND created_at >= NOW() - make_interval(days => $4)
          AND ($2::text IS NULL OR status = $2)
          AND ($3::uuid IS NULL OR workflow_id = $3)
        ORDER BY created_at DESC
        LIMIT 50
        "#,
    )
    .bind(ctx.workspace_id)
    .bind(q.status.filter(|s| !s.is_empty() && s != "all"))
    .bind(q.workflow_id)
    .bind(plan.retention_days)
    .fetch_all(&state.db)
    .await
    .map_err(ApiError::internal)?;

    Ok(Json(rows))
}

async fn get_execution(
    State(state): State<AppState>,
    headers: HeaderMap,
    Path(id): Path<Uuid>,
) -> Result<Json<ExecutionRow>, ApiError> {
    let ctx = require_auth(&state.db, state.default_workspace_id, &headers).await?;
    let row = sqlx::query_as::<_, ExecutionRow>(
        r#"
        SELECT
            id, workflow_id, workspace_id, trigger_mode, status, retry_count, duration_ms, output,
            to_char(created_at AT TIME ZONE 'UTC', 'YYYY-MM-DD"T"HH24:MI:SS.MS"Z"') AS created_at
        FROM executions
        WHERE id = $1 AND workspace_id = $2
        "#,
    )
    .bind(id)
    .bind(ctx.workspace_id)
    .fetch_optional(&state.db)
    .await
    .map_err(ApiError::internal)?
    .ok_or_else(|| ApiError::new(StatusCode::NOT_FOUND, "Execution not found"))?;

    Ok(Json(row))
}

async fn retry_execution(
    State(state): State<AppState>,
    headers: HeaderMap,
    Path(id): Path<Uuid>,
) -> Result<impl IntoResponse, ApiError> {
    let ctx = require_auth(&state.db, state.default_workspace_id, &headers).await?;
    if !ctx.can_write() {
        return Err(ApiError::new(
            StatusCode::FORBIDDEN,
            "Viewer role is read-only",
        ));
    }

    let prev = sqlx::query_as::<_, ExecutionRow>(
        r#"
        SELECT
            id, workflow_id, workspace_id, trigger_mode, status, retry_count, duration_ms, output,
            to_char(created_at AT TIME ZONE 'UTC', 'YYYY-MM-DD"T"HH24:MI:SS.MS"Z"') AS created_at
        FROM executions
        WHERE id = $1 AND workspace_id = $2
        "#,
    )
    .bind(id)
    .bind(ctx.workspace_id)
    .fetch_optional(&state.db)
    .await
    .map_err(ApiError::internal)?
    .ok_or_else(|| ApiError::new(StatusCode::NOT_FOUND, "Execution not found"))?;

    let trigger_input = prev
        .output
        .get("trigger_input")
        .cloned()
        .unwrap_or_else(|| json!({}));

    run_workflow_by_id(
        &state,
        prev.workflow_id,
        Some(ctx.workspace_id),
        trigger_input,
        "retry",
        prev.retry_count + 1,
    )
    .await
}

async fn delete_execution(
    State(state): State<AppState>,
    headers: HeaderMap,
    Path(id): Path<Uuid>,
) -> Result<Json<Value>, ApiError> {
    let ctx = require_auth(&state.db, state.default_workspace_id, &headers).await?;
    if !ctx.can_write() {
        return Err(ApiError::new(
            StatusCode::FORBIDDEN,
            "Viewer role is read-only",
        ));
    }

    let res = sqlx::query("DELETE FROM executions WHERE id = $1 AND workspace_id = $2")
        .bind(id)
        .bind(ctx.workspace_id)
        .execute(&state.db)
        .await
        .map_err(ApiError::internal)?;
    if res.rows_affected() == 0 {
        return Err(ApiError::new(StatusCode::NOT_FOUND, "Execution not found"));
    }
    Ok(Json(json!({ "deleted": true })))
}

async fn list_credentials(
    State(state): State<AppState>,
    headers: HeaderMap,
) -> Result<Json<Vec<CredentialSummary>>, ApiError> {
    let ctx = require_auth(&state.db, state.default_workspace_id, &headers).await?;
    let rows: Vec<(Uuid, Uuid, String, String, bool, String, String)> = sqlx::query_as(
        r#"
        SELECT
            id, workspace_id, name, cred_type, is_zk, encrypted_data,
            to_char(updated_at AT TIME ZONE 'UTC', 'YYYY-MM-DD"T"HH24:MI:SS"Z"') AS updated_at
        FROM credentials
        WHERE workspace_id = $1
        ORDER BY updated_at DESC
        "#,
    )
    .bind(ctx.workspace_id)
    .fetch_all(&state.db)
    .await
    .map_err(ApiError::internal)?;

    let summaries = rows
        .into_iter()
        .map(|(id, workspace_id, name, cred_type, is_zk, enc, updated_at)| {
            let masked = if is_zk {
                json!({ "mode": "Zero-Knowledge E2E" })
            } else {
                decrypt_secret_json(&enc)
                    .map(|v| mask_secret_json(&v))
                    .unwrap_or_else(|_| json!({}))
            };
            CredentialSummary {
                id,
                workspace_id,
                name,
                cred_type,
                is_zk,
                fields_masked: masked,
                updated_at,
            }
        })
        .collect();

    Ok(Json(summaries))
}

async fn create_credential(
    State(state): State<AppState>,
    headers: HeaderMap,
    Json(req): Json<CredentialPayload>,
) -> Result<impl IntoResponse, ApiError> {
    let ctx = require_auth(&state.db, state.default_workspace_id, &headers).await?;
    if !ctx.can_write() {
        return Err(ApiError::new(
            StatusCode::FORBIDDEN,
            "Viewer role is read-only",
        ));
    }
    if req.name.trim().is_empty() || !req.data.is_object() {
        return Err(ApiError::new(
            StatusCode::BAD_REQUEST,
            "Credential name and JSON object data are required",
        ));
    }

    let id = Uuid::new_v4();
    let enc = if req.is_zk {
        serde_json::to_string(&req.data).map_err(ApiError::internal)?
    } else {
        encrypt_secret_json(&req.data).map_err(ApiError::internal)?
    };
    let masked = if req.is_zk {
        json!({ "mode": "Zero-Knowledge E2E" })
    } else {
        mask_secret_json(&req.data)
    };

    let (updated_at,): (String,) = sqlx::query_as(
        r#"
        INSERT INTO credentials (id, workspace_id, name, cred_type, is_zk, encrypted_data, updated_at)
        VALUES ($1, $2, $3, $4, $5, $6, NOW())
        RETURNING to_char(updated_at AT TIME ZONE 'UTC', 'YYYY-MM-DD"T"HH24:MI:SS"Z"')
        "#,
    )
    .bind(id)
    .bind(ctx.workspace_id)
    .bind(req.name.trim())
    .bind(req.cred_type.trim())
    .bind(req.is_zk)
    .bind(enc)
    .fetch_one(&state.db)
    .await
    .map_err(ApiError::internal)?;

    Ok((
        StatusCode::CREATED,
        Json(CredentialSummary {
            id,
            workspace_id: ctx.workspace_id,
            name: req.name.trim().to_string(),
            cred_type: req.cred_type.trim().to_string(),
            is_zk: req.is_zk,
            fields_masked: masked,
            updated_at,
        }),
    ))
}

async fn update_credential(
    State(state): State<AppState>,
    headers: HeaderMap,
    Path(id): Path<Uuid>,
    Json(req): Json<CredentialPayload>,
) -> Result<Json<CredentialSummary>, ApiError> {
    let ctx = require_auth(&state.db, state.default_workspace_id, &headers).await?;
    if !ctx.can_write() {
        return Err(ApiError::new(
            StatusCode::FORBIDDEN,
            "Viewer role is read-only",
        ));
    }
    let enc = if req.is_zk {
        serde_json::to_string(&req.data).map_err(ApiError::internal)?
    } else {
        encrypt_secret_json(&req.data).map_err(ApiError::internal)?
    };
    let masked = if req.is_zk {
        json!({ "mode": "Zero-Knowledge E2E" })
    } else {
        mask_secret_json(&req.data)
    };

    let updated: Option<(String,)> = sqlx::query_as(
        r#"
        UPDATE credentials
        SET name = $3, cred_type = $4, is_zk = $5, encrypted_data = $6, updated_at = NOW()
        WHERE id = $1 AND workspace_id = $2
        RETURNING to_char(updated_at AT TIME ZONE 'UTC', 'YYYY-MM-DD"T"HH24:MI:SS"Z"')
        "#,
    )
    .bind(id)
    .bind(ctx.workspace_id)
    .bind(req.name.trim())
    .bind(req.cred_type.trim())
    .bind(req.is_zk)
    .bind(enc)
    .fetch_optional(&state.db)
    .await
    .map_err(ApiError::internal)?;

    let (updated_at,) =
        updated.ok_or_else(|| ApiError::new(StatusCode::NOT_FOUND, "Credential not found"))?;

    Ok(Json(CredentialSummary {
        id,
        workspace_id: ctx.workspace_id,
        name: req.name.trim().to_string(),
        cred_type: req.cred_type.trim().to_string(),
        is_zk: req.is_zk,
        fields_masked: masked,
        updated_at,
    }))
}

async fn delete_credential(
    State(state): State<AppState>,
    headers: HeaderMap,
    Path(id): Path<Uuid>,
) -> Result<Json<Value>, ApiError> {
    let ctx = require_auth(&state.db, state.default_workspace_id, &headers).await?;
    if !ctx.can_write() {
        return Err(ApiError::new(
            StatusCode::FORBIDDEN,
            "Viewer role is read-only",
        ));
    }
    let res = sqlx::query("DELETE FROM credentials WHERE id = $1 AND workspace_id = $2")
        .bind(id)
        .bind(ctx.workspace_id)
        .execute(&state.db)
        .await
        .map_err(ApiError::internal)?;
    if res.rows_affected() == 0 {
        return Err(ApiError::new(StatusCode::NOT_FOUND, "Credential not found"));
    }
    Ok(Json(json!({ "deleted": true })))
}

async fn list_variables(
    State(state): State<AppState>,
    headers: HeaderMap,
) -> Result<Json<Vec<VariableRow>>, ApiError> {
    let ctx = require_auth(&state.db, state.default_workspace_id, &headers).await?;
    let mut rows = sqlx::query_as::<_, VariableRow>(
        r#"
        SELECT
            id, workspace_id, key, value, is_secret,
            to_char(updated_at AT TIME ZONE 'UTC', 'YYYY-MM-DD"T"HH24:MI:SS"Z"') AS updated_at
        FROM variables
        WHERE workspace_id = $1
        ORDER BY key ASC
        "#,
    )
    .bind(ctx.workspace_id)
    .fetch_all(&state.db)
    .await
    .map_err(ApiError::internal)?;

    for r in &mut rows {
        if r.is_secret {
            r.value = "••••••••".to_string();
        }
    }
    Ok(Json(rows))
}

async fn upsert_variable(
    State(state): State<AppState>,
    headers: HeaderMap,
    Json(req): Json<VariablePayload>,
) -> Result<Json<VariableRow>, ApiError> {
    let ctx = require_auth(&state.db, state.default_workspace_id, &headers).await?;
    if !ctx.can_write() {
        return Err(ApiError::new(
            StatusCode::FORBIDDEN,
            "Viewer role is read-only",
        ));
    }
    let key = req.key.trim();
    if key.is_empty() {
        return Err(ApiError::new(
            StatusCode::BAD_REQUEST,
            "Variable key cannot be empty",
        ));
    }

    let id = Uuid::new_v4();
    let mut row = sqlx::query_as::<_, VariableRow>(
        r#"
        INSERT INTO variables (id, workspace_id, key, value, is_secret, updated_at)
        VALUES ($1, $2, $3, $4, $5, NOW())
        ON CONFLICT (workspace_id, key)
        DO UPDATE SET value = EXCLUDED.value, is_secret = EXCLUDED.is_secret, updated_at = NOW()
        RETURNING
            id, workspace_id, key, value, is_secret,
            to_char(updated_at AT TIME ZONE 'UTC', 'YYYY-MM-DD"T"HH24:MI:SS"Z"') AS updated_at
        "#,
    )
    .bind(id)
    .bind(ctx.workspace_id)
    .bind(key)
    .bind(&req.value)
    .bind(req.is_secret)
    .fetch_one(&state.db)
    .await
    .map_err(ApiError::internal)?;

    if row.is_secret {
        row.value = "••••••••".to_string();
    }
    Ok(Json(row))
}

async fn delete_variable(
    State(state): State<AppState>,
    headers: HeaderMap,
    Path(id): Path<Uuid>,
) -> Result<Json<Value>, ApiError> {
    let ctx = require_auth(&state.db, state.default_workspace_id, &headers).await?;
    if !ctx.can_write() {
        return Err(ApiError::new(
            StatusCode::FORBIDDEN,
            "Viewer role is read-only",
        ));
    }
    let res = sqlx::query("DELETE FROM variables WHERE id = $1 AND workspace_id = $2")
        .bind(id)
        .bind(ctx.workspace_id)
        .execute(&state.db)
        .await
        .map_err(ApiError::internal)?;
    if res.rows_affected() == 0 {
        return Err(ApiError::new(StatusCode::NOT_FOUND, "Variable not found"));
    }
    Ok(Json(json!({ "deleted": true })))
}

async fn list_tables(
    State(state): State<AppState>,
    headers: HeaderMap,
) -> Result<Json<Vec<DataTableRow>>, ApiError> {
    let ctx = require_auth(&state.db, state.default_workspace_id, &headers).await?;
    let rows = sqlx::query_as::<_, DataTableRow>(
        r#"
        SELECT
            id, workspace_id, name, columns,
            to_char(created_at AT TIME ZONE 'UTC', 'YYYY-MM-DD"T"HH24:MI:SS"Z"') AS created_at
        FROM data_tables
        WHERE workspace_id = $1
        ORDER BY created_at DESC
        "#,
    )
    .bind(ctx.workspace_id)
    .fetch_all(&state.db)
    .await
    .map_err(ApiError::internal)?;
    Ok(Json(rows))
}

async fn create_table(
    State(state): State<AppState>,
    headers: HeaderMap,
    Json(req): Json<DataTablePayload>,
) -> Result<impl IntoResponse, ApiError> {
    let ctx = require_auth(&state.db, state.default_workspace_id, &headers).await?;
    if !ctx.can_write() {
        return Err(ApiError::new(
            StatusCode::FORBIDDEN,
            "Viewer role is read-only",
        ));
    }
    let name = req.name.trim();
    if name.is_empty() {
        return Err(ApiError::new(
            StatusCode::BAD_REQUEST,
            "Table name cannot be empty",
        ));
    }
    let cols = if req.columns.is_array() {
        req.columns
    } else {
        json!(["name", "status"])
    };
    let id = Uuid::new_v4();
    let created = sqlx::query_as::<_, DataTableRow>(
        r#"
        INSERT INTO data_tables (id, workspace_id, name, columns)
        VALUES ($1, $2, $3, $4)
        RETURNING
            id, workspace_id, name, columns,
            to_char(created_at AT TIME ZONE 'UTC', 'YYYY-MM-DD"T"HH24:MI:SS"Z"') AS created_at
        "#,
    )
    .bind(id)
    .bind(ctx.workspace_id)
    .bind(name)
    .bind(cols)
    .fetch_one(&state.db)
    .await
    .map_err(|e| ApiError::new(StatusCode::CONFLICT, format!("Could not create table: {e}")))?;

    Ok((StatusCode::CREATED, Json(created)))
}

async fn delete_table(
    State(state): State<AppState>,
    headers: HeaderMap,
    Path(id): Path<Uuid>,
) -> Result<Json<Value>, ApiError> {
    let ctx = require_auth(&state.db, state.default_workspace_id, &headers).await?;
    if !ctx.can_write() {
        return Err(ApiError::new(
            StatusCode::FORBIDDEN,
            "Viewer role is read-only",
        ));
    }
    let res = sqlx::query("DELETE FROM data_tables WHERE id = $1 AND workspace_id = $2")
        .bind(id)
        .bind(ctx.workspace_id)
        .execute(&state.db)
        .await
        .map_err(ApiError::internal)?;
    if res.rows_affected() == 0 {
        return Err(ApiError::new(StatusCode::NOT_FOUND, "Table not found"));
    }
    Ok(Json(json!({ "deleted": true })))
}

async fn list_table_rows(
    State(state): State<AppState>,
    headers: HeaderMap,
    Path(id): Path<Uuid>,
) -> Result<Json<Vec<DataRecordRow>>, ApiError> {
    let ctx = require_auth(&state.db, state.default_workspace_id, &headers).await?;
    let owned: Option<(Uuid,)> =
        sqlx::query_as("SELECT id FROM data_tables WHERE id = $1 AND workspace_id = $2")
            .bind(id)
            .bind(ctx.workspace_id)
            .fetch_optional(&state.db)
            .await
            .map_err(ApiError::internal)?;
    if owned.is_none() {
        return Err(ApiError::new(StatusCode::NOT_FOUND, "Table not found"));
    }

    let rows = sqlx::query_as::<_, DataRecordRow>(
        r#"
        SELECT
            id, table_id, data,
            to_char(created_at AT TIME ZONE 'UTC', 'YYYY-MM-DD"T"HH24:MI:SS"Z"') AS created_at,
            to_char(updated_at AT TIME ZONE 'UTC', 'YYYY-MM-DD"T"HH24:MI:SS"Z"') AS updated_at
        FROM data_rows
        WHERE table_id = $1
        ORDER BY created_at DESC
        LIMIT 200
        "#,
    )
    .bind(id)
    .fetch_all(&state.db)
    .await
    .map_err(ApiError::internal)?;

    Ok(Json(rows))
}

async fn insert_table_row(
    State(state): State<AppState>,
    headers: HeaderMap,
    Path(id): Path<Uuid>,
    Json(req): Json<DataRowPayload>,
) -> Result<impl IntoResponse, ApiError> {
    let ctx = require_auth(&state.db, state.default_workspace_id, &headers).await?;
    if !ctx.can_write() {
        return Err(ApiError::new(
            StatusCode::FORBIDDEN,
            "Viewer role is read-only",
        ));
    }
    let owned: Option<(Uuid,)> =
        sqlx::query_as("SELECT id FROM data_tables WHERE id = $1 AND workspace_id = $2")
            .bind(id)
            .bind(ctx.workspace_id)
            .fetch_optional(&state.db)
            .await
            .map_err(ApiError::internal)?;
    if owned.is_none() {
        return Err(ApiError::new(StatusCode::NOT_FOUND, "Table not found"));
    }

    let row_id = Uuid::new_v4();
    let created = sqlx::query_as::<_, DataRecordRow>(
        r#"
        INSERT INTO data_rows (id, table_id, data)
        VALUES ($1, $2, $3)
        RETURNING
            id, table_id, data,
            to_char(created_at AT TIME ZONE 'UTC', 'YYYY-MM-DD"T"HH24:MI:SS"Z"') AS created_at,
            to_char(updated_at AT TIME ZONE 'UTC', 'YYYY-MM-DD"T"HH24:MI:SS"Z"') AS updated_at
        "#,
    )
    .bind(row_id)
    .bind(id)
    .bind(req.data)
    .fetch_one(&state.db)
    .await
    .map_err(ApiError::internal)?;

    Ok((StatusCode::CREATED, Json(created)))
}

async fn update_table_row(
    State(state): State<AppState>,
    headers: HeaderMap,
    Path((table_id, row_id)): Path<(Uuid, Uuid)>,
    Json(req): Json<DataRowPayload>,
) -> Result<Json<DataRecordRow>, ApiError> {
    let ctx = require_auth(&state.db, state.default_workspace_id, &headers).await?;
    if !ctx.can_write() {
        return Err(ApiError::new(
            StatusCode::FORBIDDEN,
            "Viewer role is read-only",
        ));
    }

    let updated = sqlx::query_as::<_, DataRecordRow>(
        r#"
        UPDATE data_rows r
        SET data = $3, updated_at = NOW()
        FROM data_tables t
        WHERE r.id = $1 AND r.table_id = $2 AND t.id = r.table_id AND t.workspace_id = $4
        RETURNING
            r.id, r.table_id, r.data,
            to_char(r.created_at AT TIME ZONE 'UTC', 'YYYY-MM-DD"T"HH24:MI:SS"Z"') AS created_at,
            to_char(r.updated_at AT TIME ZONE 'UTC', 'YYYY-MM-DD"T"HH24:MI:SS"Z"') AS updated_at
        "#,
    )
    .bind(row_id)
    .bind(table_id)
    .bind(req.data)
    .bind(ctx.workspace_id)
    .fetch_optional(&state.db)
    .await
    .map_err(ApiError::internal)?
    .ok_or_else(|| ApiError::new(StatusCode::NOT_FOUND, "Row not found"))?;

    Ok(Json(updated))
}

async fn delete_table_row(
    State(state): State<AppState>,
    headers: HeaderMap,
    Path((table_id, row_id)): Path<(Uuid, Uuid)>,
) -> Result<Json<Value>, ApiError> {
    let ctx = require_auth(&state.db, state.default_workspace_id, &headers).await?;
    if !ctx.can_write() {
        return Err(ApiError::new(
            StatusCode::FORBIDDEN,
            "Viewer role is read-only",
        ));
    }

    let res = sqlx::query(
        r#"
        DELETE FROM data_rows r
        USING data_tables t
        WHERE r.id = $1 AND r.table_id = $2 AND t.id = r.table_id AND t.workspace_id = $3
        "#,
    )
    .bind(row_id)
    .bind(table_id)
    .bind(ctx.workspace_id)
    .execute(&state.db)
    .await
    .map_err(ApiError::internal)?;
    if res.rows_affected() == 0 {
        return Err(ApiError::new(StatusCode::NOT_FOUND, "Row not found"));
    }
    Ok(Json(json!({ "deleted": true })))
}

async fn list_templates(State(state): State<AppState>) -> Result<Json<Vec<Value>>, ApiError> {
    let counts: Vec<(String, i64)> =
        sqlx::query_as("SELECT template_id, imports_count FROM template_stats")
            .fetch_all(&state.db)
            .await
            .unwrap_or_default();
    let count_map: std::collections::HashMap<String, i64> = counts.into_iter().collect();

    let mut out: Vec<Value> = templates::builtin_templates()
        .into_iter()
        .map(|t| {
            let imports = count_map.get(t.id).copied().unwrap_or(0);
            json!({
                "id": t.id,
                "name": t.name,
                "category": t.category,
                "description": t.description,
                "difficulty": t.difficulty,
                "required_integrations": t.required_integrations,
                "is_premium": t.is_premium,
                "tags": t.tags,
                "nodes": t.nodes,
                "connections": t.connections,
                "imports_count": imports,
                "source": "official",
            })
        })
        .collect();

    let community: Vec<(Uuid, String, String, String, Value, String, Value, Value, Value, String, i32, i32)> =
        sqlx::query_as(
            r#"
            SELECT id, name, category, description, tags, difficulty, integrations, nodes, connections, author_name, rating_sum, rating_count
            FROM community_templates
            WHERE approved = TRUE
            ORDER BY created_at DESC
            LIMIT 100
            "#,
        )
        .fetch_all(&state.db)
        .await
        .unwrap_or_default();

    for (cid, name, cat, desc, tags, diff, ints, nodes, conns, author, r_sum, r_cnt) in community {
        let id_str = cid.to_string();
        let imports = count_map.get(&id_str).copied().unwrap_or(0);
        out.push(json!({
            "id": id_str,
            "name": name,
            "category": cat,
            "description": desc,
            "difficulty": diff,
            "required_integrations": ints,
            "is_premium": false,
            "tags": tags,
            "nodes": nodes,
            "connections": conns,
            "author_name": author,
            "rating_avg": if r_cnt > 0 { Some((r_sum as f64) / (r_cnt as f64)) } else { None },
            "imports_count": imports,
            "source": "community",
        }));
    }

    Ok(Json(out))
}

#[derive(Debug, Deserialize)]
struct CommunityTemplatePayload {
    name: String,
    category: String,
    description: String,
    #[serde(default = "default_diff")]
    difficulty: String,
    #[serde(default)]
    required_integrations: Vec<String>,
    #[serde(default)]
    tags: Vec<String>,
    nodes: Value,
    #[serde(default)]
    connections: Value,
}

fn default_diff() -> String {
    "Intermediate".to_string()
}

async fn submit_community_template(
    State(state): State<AppState>,
    headers: HeaderMap,
    Json(req): Json<CommunityTemplatePayload>,
) -> Result<impl IntoResponse, ApiError> {
    let ctx = require_auth(&state.db, state.default_workspace_id, &headers).await?;
    let name = req.name.trim();
    if name.is_empty() || !req.nodes.is_array() {
        return Err(ApiError::new(
            StatusCode::BAD_REQUEST,
            "Template name and nodes array are required",
        ));
    }
    let id = Uuid::new_v4();
    sqlx::query(
        r#"
        INSERT INTO community_templates (id, name, category, description, tags, difficulty, integrations, nodes, connections, author_name, author_id)
        VALUES ($1, $2, $3, $4, $5, $6, $7, $8, $9, $10, $11)
        "#,
    )
    .bind(id)
    .bind(name)
    .bind(req.category.trim())
    .bind(req.description.trim())
    .bind(json!(req.tags))
    .bind(req.difficulty.trim())
    .bind(json!(req.required_integrations))
    .bind(&req.nodes)
    .bind(if req.connections.is_array() { req.connections } else { json!([]) })
    .bind(&ctx.user.name)
    .bind(ctx.user.id)
    .execute(&state.db)
    .await
    .map_err(ApiError::internal)?;

    Ok((StatusCode::CREATED, Json(json!({ "id": id, "published": true }))))
}

async fn use_template(
    State(state): State<AppState>,
    headers: HeaderMap,
    Path(id): Path<String>,
) -> Result<impl IntoResponse, ApiError> {
    let ctx = require_auth(&state.db, state.default_workspace_id, &headers).await?;
    if !ctx.can_write() {
        return Err(ApiError::new(
            StatusCode::FORBIDDEN,
            "Viewer role is read-only",
        ));
    }

    let (tpl_name, tpl_desc, tpl_tags, tpl_nodes, tpl_conns) =
        if let Some(t) = templates::builtin_templates().into_iter().find(|t| t.id == id) {
            (
                t.name.to_string(),
                t.description.to_string(),
                json!(t.tags),
                t.nodes,
                t.connections,
            )
        } else if let Ok(uuid_id) = Uuid::parse_str(&id) {
            let row: Option<(String, String, Value, Value, Value)> = sqlx::query_as(
                "SELECT name, description, tags, nodes, connections FROM community_templates WHERE id = $1 AND approved = TRUE",
            )
            .bind(uuid_id)
            .fetch_optional(&state.db)
            .await
            .map_err(ApiError::internal)?;
            let Some(r) = row else {
                return Err(ApiError::new(StatusCode::NOT_FOUND, "Template not found"));
            };
            r
        } else {
            return Err(ApiError::new(StatusCode::NOT_FOUND, "Template not found"));
        };

    let _ = sqlx::query(
        r#"
        INSERT INTO template_stats (template_id, imports_count, updated_at)
        VALUES ($1, 1, NOW())
        ON CONFLICT (template_id) DO UPDATE SET imports_count = template_stats.imports_count + 1, updated_at = NOW()
        "#,
    )
    .bind(&id)
    .execute(&state.db)
    .await;

    let wf_id = Uuid::new_v4();
    let created = sqlx::query_as::<_, WorkflowRow>(
        r#"
        INSERT INTO workflows (id, workspace_id, name, description, tags, active, nodes, connections, settings, sticky_notes, error_workflow_id, version, updated_at)
        VALUES ($1, $2, $3, $4, $5, FALSE, $6, $7, '{}'::jsonb, '[]'::jsonb, NULL, 1, NOW())
        RETURNING
            id, workspace_id, name, description, tags, active, nodes, connections, settings,
            sticky_notes, error_workflow_id, version,
            to_char(updated_at AT TIME ZONE 'UTC', 'YYYY-MM-DD"T"HH24:MI:SS.MS"Z"') AS updated_at
        "#,
    )
    .bind(wf_id)
    .bind(ctx.workspace_id)
    .bind(tpl_name)
    .bind(tpl_desc)
    .bind(tpl_tags)
    .bind(tpl_nodes)
    .bind(tpl_conns)
    .fetch_one(&state.db)
    .await
    .map_err(ApiError::internal)?;

    save_workflow_version_snapshot(&state.db, &created, ctx.workspace_id, &ctx.user.email).await;

    Ok((StatusCode::CREATED, Json(created)))
}

async fn list_integrations() -> Json<Vec<integrations::IntegrationCatalogEntry>> {
    Json(integrations::integration_catalog())
}

async fn test_credential(
    State(state): State<AppState>,
    headers: HeaderMap,
    Path(id): Path<Uuid>,
) -> Result<Json<Value>, ApiError> {
    let ctx = require_auth(&state.db, state.default_workspace_id, &headers).await?;
    let row: Option<(String, bool, String)> = sqlx::query_as(
        "SELECT cred_type, is_zk, encrypted_data FROM credentials WHERE id = $1 AND workspace_id = $2",
    )
    .bind(id)
    .bind(ctx.workspace_id)
    .fetch_optional(&state.db)
    .await
    .map_err(ApiError::internal)?;

    let Some((cred_type, is_zk, enc)) = row else {
        return Err(ApiError::new(StatusCode::NOT_FOUND, "Credential not found"));
    };
    if is_zk {
        return Ok(Json(json!({
            "ok": true,
            "mode": "zero_knowledge_client",
            "message": "Zero-Knowledge credential stays encrypted client-side; server cannot decrypt or probe it.",
        })));
    }
    let val = decrypt_secret_json(&enc).map_err(ApiError::internal)?;
    let mut map = std::collections::HashMap::new();
    if let Value::Object(obj) = val {
        for (k, v) in obj {
            let s = match v {
                Value::String(st) => st,
                other => other.to_string(),
            };
            map.insert(k, s);
        }
    }
    let result = integrations::test_integration_credential(&state.http, &cred_type, &map).await;
    Ok(Json(result))
}

async fn list_approvals(
    State(state): State<AppState>,
    headers: HeaderMap,
) -> Result<Json<Vec<ApprovalRequestRow>>, ApiError> {
    let ctx = require_auth(&state.db, state.default_workspace_id, &headers).await?;
    let rows = sqlx::query_as::<_, ApprovalRequestRow>(
        r#"
        SELECT id, execution_id, workflow_id, workspace_id, node_id, title, message, status, payload, decided_by,
               to_char(created_at AT TIME ZONE 'UTC', 'YYYY-MM-DD"T"HH24:MI:SS"Z"') AS created_at
        FROM execution_approvals
        WHERE workspace_id = $1
        ORDER BY created_at DESC
        LIMIT 50
        "#,
    )
    .bind(ctx.workspace_id)
    .fetch_all(&state.db)
    .await
    .map_err(ApiError::internal)?;
    Ok(Json(rows))
}

#[derive(Debug, Deserialize)]
struct ApprovalDecisionPayload {
    approved: bool,
}

async fn decide_execution_approval(
    State(state): State<AppState>,
    headers: HeaderMap,
    Path(exec_id): Path<Uuid>,
    Json(req): Json<ApprovalDecisionPayload>,
) -> Result<Json<Value>, ApiError> {
    let ctx = require_auth(&state.db, state.default_workspace_id, &headers).await?;
    if !ctx.can_write() {
        return Err(ApiError::new(StatusCode::FORBIDDEN, "Viewer role is read-only"));
    }

    let row: Option<(Uuid, Uuid, String, Value)> = sqlx::query_as(
        "SELECT id, workflow_id, status, checkpoint FROM execution_approvals WHERE execution_id = $1 AND workspace_id = $2 ORDER BY created_at DESC LIMIT 1",
    )
    .bind(exec_id)
    .bind(ctx.workspace_id)
    .fetch_optional(&state.db)
    .await
    .map_err(ApiError::internal)?;

    let Some((approval_id, workflow_id, cur_status, checkpoint)) = row else {
        return Err(ApiError::new(StatusCode::NOT_FOUND, "Approval checkpoint not found"));
    };
    if cur_status != "pending" {
        return Err(ApiError::new(StatusCode::BAD_REQUEST, "Approval already decided"));
    }

    let next_status = if req.approved { "approved" } else { "rejected" };
    sqlx::query("UPDATE execution_approvals SET status = $2, decided_by = $3 WHERE id = $1")
        .bind(approval_id)
        .bind(next_status)
        .bind(&ctx.user.email)
        .execute(&state.db)
        .await
        .map_err(ApiError::internal)?;

    if !req.approved {
        sqlx::query("UPDATE executions SET status = 'rejected' WHERE id = $1")
            .bind(exec_id)
            .execute(&state.db)
            .await
            .map_err(ApiError::internal)?;
        return Ok(Json(json!({ "status": "rejected", "execution_id": exec_id })));
    }

    let wf_row: Option<(Value, Value)> = sqlx::query_as(
        "SELECT nodes, connections FROM workflows WHERE id = $1 AND workspace_id = $2",
    )
    .bind(workflow_id)
    .bind(ctx.workspace_id)
    .fetch_optional(&state.db)
    .await
    .map_err(ApiError::internal)?;
    let Some((nodes_val, conns_val)) = wf_row else {
        return Err(ApiError::new(StatusCode::NOT_FOUND, "Parent workflow not found"));
    };
    let nodes: Vec<WorkflowNode> = serde_json::from_value(nodes_val).map_err(ApiError::internal)?;
    let conns: Vec<WorkflowConnection> =
        serde_json::from_value(conns_val).map_err(ApiError::internal)?;
    let next_targets: Vec<String> = checkpoint
        .get("next_targets")
        .and_then(Value::as_array)
        .map(|a| a.iter().filter_map(Value::as_str).map(ToString::to_string).collect())
        .unwrap_or_default();
    let payload = checkpoint.get("payload").cloned().unwrap_or_else(|| json!({}));

    let exec_ctx = ExecutionContext {
        db: state.db.clone(),
        http: state.http.clone(),
        workspace_id: ctx.workspace_id,
        workflow_id,
        events_tx: state.events_tx.clone(),
    };
    let resumed = resume_after_approval(&exec_ctx, &nodes, &conns, &next_targets, payload).await;
    let out_val = serde_json::to_value(&resumed).map_err(ApiError::internal)?;
    sqlx::query("UPDATE executions SET status = $2, output = $3 WHERE id = $1")
        .bind(exec_id)
        .bind(&resumed.status)
        .bind(&out_val)
        .execute(&state.db)
        .await
        .map_err(ApiError::internal)?;

    Ok(Json(json!({
        "status": resumed.status,
        "execution_id": exec_id,
        "output": resumed.final_output,
        "steps": resumed.steps,
    })))
}

async fn export_workspace_data(
    State(state): State<AppState>,
    headers: HeaderMap,
) -> Result<Json<Value>, ApiError> {
    let ctx = require_auth(&state.db, state.default_workspace_id, &headers).await?;
    let workflows = sqlx::query_as::<_, WorkflowRow>(
        r#"
        SELECT id, workspace_id, name, description, tags, active, nodes, connections, settings,
               sticky_notes, error_workflow_id, version,
               to_char(updated_at AT TIME ZONE 'UTC', 'YYYY-MM-DD"T"HH24:MI:SS.MS"Z"') AS updated_at
        FROM workflows WHERE workspace_id = $1
        "#,
    )
    .bind(ctx.workspace_id)
    .fetch_all(&state.db)
    .await
    .map_err(ApiError::internal)?;

    Ok(Json(json!({
        "exported_at_user": ctx.user.email,
        "workspace_id": ctx.workspace_id,
        "workflows": workflows,
        "note": "Private keys are client-side only; unredacted server secrets and credentials are excluded from exports."
    })))
}

async fn emit_workspace_event(
    State(state): State<AppState>,
    headers: HeaderMap,
    Json(req): Json<EmitEventPayload>,
) -> Result<Json<Value>, ApiError> {
    let ctx = require_auth(&state.db, state.default_workspace_id, &headers).await?;
    if !ctx.can_write() {
        return Err(ApiError::new(
            StatusCode::FORBIDDEN,
            "Viewer role is read-only",
        ));
    }
    let event_name = req.event_name.trim().to_string();
    let rows: Vec<(Uuid, Value, Value)> = sqlx::query_as(
        "SELECT id, nodes, connections FROM workflows WHERE workspace_id = $1 AND active = TRUE",
    )
    .bind(ctx.workspace_id)
    .fetch_all(&state.db)
    .await
    .map_err(ApiError::internal)?;

    let mut triggered = 0usize;
    for (wf_id, nodes_val, conns_val) in rows {
        let Ok(nodes) = serde_json::from_value::<Vec<WorkflowNode>>(nodes_val) else {
            continue;
        };
        let Ok(conns) = serde_json::from_value::<Vec<WorkflowConnection>>(conns_val) else {
            continue;
        };
        let listens = nodes.iter().any(|n| {
            !n.disabled
                && n.node_type == NodeType::EventTrigger
                && n.config.get("event_name").and_then(Value::as_str) == Some(event_name.as_str())
        });
        if listens
            && enforce_execution_entitlement(&state.db, ctx.workspace_id, &nodes)
                .await
                .is_ok()
        {
            triggered += 1;
            let _ = increment_execution_usage(&state.db, ctx.workspace_id, 0).await;
            let exec_ctx = ExecutionContext {
                db: state.db.clone(),
                http: state.http.clone(),
                workspace_id: ctx.workspace_id,
                workflow_id: wf_id,
                events_tx: state.events_tx.clone(),
            };
            let payload = json!({ "event": event_name, "data": req.payload });
            tokio::spawn(async move {
                let _ = execute_and_record_workflow(&exec_ctx, &nodes, &conns, payload, "event", 0)
                    .await;
            });
        }
    }

    Ok(Json(
        json!({ "event": event_name, "triggered_workflows": triggered }),
    ))
}

async fn shutdown_signal() {
    let ctrl_c = async {
        tokio::signal::ctrl_c()
            .await
            .expect("Failed to install Ctrl+C handler");
    };

    #[cfg(unix)]
    let terminate = async {
        tokio::signal::unix::signal(tokio::signal::unix::SignalKind::terminate())
            .expect("Failed to install SIGTERM handler")
            .recv()
            .await;
    };

    #[cfg(not(unix))]
    let terminate = std::future::pending::<()>();

    tokio::select! {
        _ = ctrl_c => {},
        _ = terminate => {},
    }
    println!("Shutdown signal received, draining connections...");
}
