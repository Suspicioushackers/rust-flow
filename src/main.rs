mod executor;

use std::{net::SocketAddr, time::Duration};

use axum::{
    body::Bytes,
    extract::{Path, State},
    http::StatusCode,
    response::IntoResponse,
    routing::{get, post, put},
    Json, Router,
};
use serde::{Deserialize, Serialize};
use serde_json::{json, Value};
use sqlx::{postgres::PgPoolOptions, FromRow, PgPool};
use tokio::net::TcpListener;
use tower_http::{
    cors::CorsLayer,
    services::{ServeDir, ServeFile},
};
use uuid::Uuid;

use crate::executor::{execute_workflow, WorkflowConnection, WorkflowNode};

#[derive(Clone)]
struct AppState {
    db: PgPool,
    http: reqwest::Client,
}

#[derive(Debug, Serialize, FromRow)]
struct WorkflowRow {
    id: Uuid,
    name: String,
    nodes: Value,
    connections: Value,
    updated_at: String,
}

#[derive(Debug, Serialize, FromRow)]
struct ExecutionRow {
    id: Uuid,
    workflow_id: Uuid,
    status: String,
    output: Value,
    created_at: String,
}

#[derive(Debug, Deserialize)]
struct WorkflowPayload {
    name: String,
    nodes: Vec<WorkflowNode>,
    #[serde(default)]
    connections: Vec<WorkflowConnection>,
}

struct ApiError {
    status: StatusCode,
    message: String,
}

impl ApiError {
    fn new(status: StatusCode, message: impl Into<String>) -> Self {
        Self {
            status,
            message: message.into(),
        }
    }

    fn internal(err: impl std::fmt::Display) -> Self {
        eprintln!("[rust-flow] internal error: {err}");
        Self::new(StatusCode::INTERNAL_SERVER_ERROR, err.to_string())
    }
}

impl IntoResponse for ApiError {
    fn into_response(self) -> axum::response::Response {
        (self.status, Json(json!({ "error": self.message }))).into_response()
    }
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

    init_schema(&db).await.unwrap_or_else(|err| {
        eprintln!("FATAL: Failed to initialize database schema: {err}");
        std::process::exit(1);
    });

    let http = reqwest::Client::builder()
        .timeout(Duration::from_secs(15))
        .pool_max_idle_per_host(2)
        .user_agent("rust-flow/0.2")
        .build()
        .expect("Failed to build reqwest client");

    let state = AppState { db, http };

    let app = Router::new()
        .route("/health", get(health))
        .route("/api/workflows", get(list_workflows).post(create_workflow))
        .route(
            "/api/workflows/{id}",
            put(update_workflow).delete(delete_workflow),
        )
        .route("/api/workflows/{id}/executions", get(list_executions))
        .route("/webhook/{id}", post(trigger_webhook))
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

    println!("rust-flow listening on http://{addr}");

    axum::serve(listener, app)
        .with_graceful_shutdown(shutdown_signal())
        .await
        .expect("Server exited with error");

    state.db.close().await;
    println!("rust-flow shut down cleanly.");
}

async fn init_schema(db: &PgPool) -> Result<(), sqlx::Error> {
    sqlx::query(
        r#"
        CREATE TABLE IF NOT EXISTS workflows (
            id UUID PRIMARY KEY,
            name TEXT NOT NULL,
            nodes JSONB NOT NULL,
            connections JSONB NOT NULL DEFAULT '[]'::jsonb,
            updated_at TIMESTAMPTZ NOT NULL DEFAULT NOW()
        )
        "#,
    )
    .execute(db)
    .await?;

    sqlx::query(
        r#"
        ALTER TABLE workflows
        ADD COLUMN IF NOT EXISTS connections JSONB NOT NULL DEFAULT '[]'::jsonb
        "#,
    )
    .execute(db)
    .await?;

    sqlx::query(
        r#"
        CREATE TABLE IF NOT EXISTS executions (
            id UUID PRIMARY KEY,
            workflow_id UUID NOT NULL REFERENCES workflows(id) ON DELETE CASCADE,
            status TEXT NOT NULL,
            output JSONB NOT NULL,
            created_at TIMESTAMPTZ NOT NULL DEFAULT NOW()
        )
        "#,
    )
    .execute(db)
    .await?;

    sqlx::query(
        r#"
        CREATE INDEX IF NOT EXISTS idx_executions_workflow_created
            ON executions (workflow_id, created_at DESC)
        "#,
    )
    .execute(db)
    .await?;

    Ok(())
}

async fn health() -> impl IntoResponse {
    (StatusCode::OK, Json(json!({ "status": "ok" })))
}

async fn list_workflows(State(state): State<AppState>) -> Result<Json<Vec<WorkflowRow>>, ApiError> {
    let rows = sqlx::query_as::<_, WorkflowRow>(
        r#"
        SELECT
            id,
            name,
            nodes,
            connections,
            to_char(updated_at AT TIME ZONE 'UTC', 'YYYY-MM-DD"T"HH24:MI:SS.MS"Z"') AS updated_at
        FROM workflows
        ORDER BY updated_at DESC
        "#,
    )
    .fetch_all(&state.db)
    .await
    .map_err(ApiError::internal)?;

    Ok(Json(rows))
}

async fn create_workflow(
    State(state): State<AppState>,
    Json(payload): Json<WorkflowPayload>,
) -> Result<impl IntoResponse, ApiError> {
    let name = payload.name.trim();
    if name.is_empty() {
        return Err(ApiError::new(
            StatusCode::BAD_REQUEST,
            "Workflow name cannot be empty",
        ));
    }

    let id = Uuid::new_v4();
    let nodes_json = serde_json::to_value(&payload.nodes).map_err(ApiError::internal)?;
    let connections_json =
        serde_json::to_value(&payload.connections).map_err(ApiError::internal)?;

    let created = sqlx::query_as::<_, WorkflowRow>(
        r#"
        INSERT INTO workflows (id, name, nodes, connections, updated_at)
        VALUES ($1, $2, $3, $4, NOW())
        RETURNING
            id,
            name,
            nodes,
            connections,
            to_char(updated_at AT TIME ZONE 'UTC', 'YYYY-MM-DD"T"HH24:MI:SS.MS"Z"') AS updated_at
        "#,
    )
    .bind(id)
    .bind(name)
    .bind(nodes_json)
    .bind(connections_json)
    .fetch_one(&state.db)
    .await
    .map_err(ApiError::internal)?;

    Ok((StatusCode::CREATED, Json(created)))
}

async fn update_workflow(
    State(state): State<AppState>,
    Path(id): Path<Uuid>,
    Json(payload): Json<WorkflowPayload>,
) -> Result<Json<WorkflowRow>, ApiError> {
    let name = payload.name.trim();
    if name.is_empty() {
        return Err(ApiError::new(
            StatusCode::BAD_REQUEST,
            "Workflow name cannot be empty",
        ));
    }

    let nodes_json = serde_json::to_value(&payload.nodes).map_err(ApiError::internal)?;
    let connections_json =
        serde_json::to_value(&payload.connections).map_err(ApiError::internal)?;

    let updated = sqlx::query_as::<_, WorkflowRow>(
        r#"
        UPDATE workflows
        SET name = $2, nodes = $3, connections = $4, updated_at = NOW()
        WHERE id = $1
        RETURNING
            id,
            name,
            nodes,
            connections,
            to_char(updated_at AT TIME ZONE 'UTC', 'YYYY-MM-DD"T"HH24:MI:SS.MS"Z"') AS updated_at
        "#,
    )
    .bind(id)
    .bind(name)
    .bind(nodes_json)
    .bind(connections_json)
    .fetch_optional(&state.db)
    .await
    .map_err(ApiError::internal)?
    .ok_or_else(|| ApiError::new(StatusCode::NOT_FOUND, "Workflow not found"))?;

    Ok(Json(updated))
}

async fn delete_workflow(
    State(state): State<AppState>,
    Path(id): Path<Uuid>,
) -> Result<Json<Value>, ApiError> {
    let result = sqlx::query("DELETE FROM workflows WHERE id = $1")
        .bind(id)
        .execute(&state.db)
        .await
        .map_err(ApiError::internal)?;

    if result.rows_affected() == 0 {
        return Err(ApiError::new(StatusCode::NOT_FOUND, "Workflow not found"));
    }

    Ok(Json(json!({ "deleted": true, "id": id })))
}

async fn list_executions(
    State(state): State<AppState>,
    Path(id): Path<Uuid>,
) -> Result<Json<Vec<ExecutionRow>>, ApiError> {
    let exists: Option<(Uuid,)> = sqlx::query_as("SELECT id FROM workflows WHERE id = $1")
        .bind(id)
        .fetch_optional(&state.db)
        .await
        .map_err(ApiError::internal)?;

    if exists.is_none() {
        return Err(ApiError::new(StatusCode::NOT_FOUND, "Workflow not found"));
    }

    let rows = sqlx::query_as::<_, ExecutionRow>(
        r#"
        SELECT
            id,
            workflow_id,
            status,
            output,
            to_char(created_at AT TIME ZONE 'UTC', 'YYYY-MM-DD"T"HH24:MI:SS.MS"Z"') AS created_at
        FROM executions
        WHERE workflow_id = $1
        ORDER BY created_at DESC
        LIMIT 20
        "#,
    )
    .bind(id)
    .fetch_all(&state.db)
    .await
    .map_err(ApiError::internal)?;

    Ok(Json(rows))
}

async fn trigger_webhook(
    State(state): State<AppState>,
    Path(id): Path<Uuid>,
    body: Bytes,
) -> Result<impl IntoResponse, ApiError> {
    let row = sqlx::query_as::<_, WorkflowRow>(
        r#"
        SELECT
            id,
            name,
            nodes,
            connections,
            to_char(updated_at AT TIME ZONE 'UTC', 'YYYY-MM-DD"T"HH24:MI:SS.MS"Z"') AS updated_at
        FROM workflows
        WHERE id = $1
        "#,
    )
    .bind(id)
    .fetch_optional(&state.db)
    .await
    .map_err(ApiError::internal)?
    .ok_or_else(|| ApiError::new(StatusCode::NOT_FOUND, "Workflow not found"))?;

    let input_payload: Value = if body.is_empty() {
        json!({})
    } else {
        serde_json::from_slice(&body)
            .map_err(|e| ApiError::new(StatusCode::BAD_REQUEST, format!("Invalid JSON body: {e}")))?
    };

    let nodes: Vec<WorkflowNode> = serde_json::from_value(row.nodes)
        .map_err(|e| ApiError::internal(format!("Stored workflow nodes are invalid: {e}")))?;
    let connections: Vec<WorkflowConnection> = serde_json::from_value(row.connections)
        .map_err(|e| ApiError::internal(format!("Stored workflow connections are invalid: {e}")))?;

    let summary = execute_workflow(&state.http, &nodes, &connections, input_payload).await;
    let execution_id = Uuid::new_v4();
    let stored_output = serde_json::to_value(&summary).map_err(ApiError::internal)?;

    sqlx::query(
        r#"
        INSERT INTO executions (id, workflow_id, status, output, created_at)
        VALUES ($1, $2, $3, $4, NOW())
        "#,
    )
    .bind(execution_id)
    .bind(id)
    .bind(&summary.status)
    .bind(&stored_output)
    .execute(&state.db)
    .await
    .map_err(ApiError::internal)?;

    let http_status = if summary.status == "success" {
        StatusCode::OK
    } else {
        StatusCode::INTERNAL_SERVER_ERROR
    };

    Ok((
        http_status,
        Json(json!({
            "execution_id": execution_id,
            "workflow_id": id,
            "status": summary.status,
            "stopped_early": summary.stopped_early,
            "stopped_at": summary.stopped_at,
            "error": summary.error,
            "output": summary.final_output,
            "steps": summary.steps,
        })),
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
