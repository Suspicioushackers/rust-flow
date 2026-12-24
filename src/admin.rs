use axum::{
    extract::{Path, State},
    http::{HeaderMap, StatusCode},
    Json,
};
use serde::Deserialize;
use serde_json::{json, Value};
use sqlx::FromRow;
use uuid::Uuid;

use crate::{
    auth::{require_auth, AuthContext},
    models::{InvoiceRow, PlanRow},
    ApiError, AppState,
};

fn require_platform_admin(ctx: &AuthContext) -> Result<(), ApiError> {
    if !ctx.user.is_platform_admin {
        return Err(ApiError::with_code(
            StatusCode::FORBIDDEN,
            "PLATFORM_ADMIN_REQUIRED",
            "Platform owner privileges required.",
        ));
    }
    Ok(())
}

#[derive(Debug, serde::Serialize, FromRow)]
struct AdminAccountRow {
    workspace_id: Uuid,
    workspace_name: String,
    workspace_suspended: bool,
    plan_id: String,
    billing_cycle: String,
    subscription_status: String,
    owner_id: Option<Uuid>,
    owner_email: Option<String>,
    owner_name: Option<String>,
    owner_suspended: Option<bool>,
    is_platform_admin: Option<bool>,
    active_workflows: i64,
    total_workflows: i64,
    executions_this_month: i32,
}

#[derive(Debug, Deserialize)]
pub struct AdminPlanPayload {
    pub id: String,
    pub name: String,
    #[serde(default)]
    pub tagline: String,
    pub price_monthly_cents: i32,
    pub price_annual_cents: i32,
    pub max_active_workflows: i32,
    pub max_monthly_executions: i32,
    pub retention_days: i32,
    pub max_team_members: i32,
    pub features: Value,
    #[serde(default = "default_true")]
    pub is_public: bool,
    #[serde(default)]
    pub sort_order: i32,
}

fn default_true() -> bool {
    true
}

#[derive(Debug, Deserialize)]
pub struct SuspendPayload {
    pub suspended: bool,
}

#[derive(Debug, Deserialize)]
pub struct AssignPlanPayload {
    pub plan_id: String,
    #[serde(default = "default_monthly")]
    pub billing_cycle: String,
}

fn default_monthly() -> String {
    "monthly".to_string()
}

pub async fn get_admin_overview(
    State(state): State<AppState>,
    headers: HeaderMap,
) -> Result<Json<Value>, ApiError> {
    let ctx = require_auth(&state.db, state.default_workspace_id, &headers).await?;
    require_platform_admin(&ctx)?;

    let (total_users,): (i64,) = sqlx::query_as("SELECT COUNT(*) FROM users")
        .fetch_one(&state.db)
        .await
        .map_err(ApiError::internal)?;

    let (total_workspaces, suspended_workspaces): (i64, i64) = sqlx::query_as(
        "SELECT COUNT(*), COUNT(*) FILTER (WHERE suspended = TRUE) FROM workspaces",
    )
    .fetch_one(&state.db)
    .await
    .map_err(ApiError::internal)?;

    let (total_workflows, active_workflows): (i64, i64) = sqlx::query_as(
        "SELECT COUNT(*), COUNT(*) FILTER (WHERE active = TRUE) FROM workflows",
    )
    .fetch_one(&state.db)
    .await
    .map_err(ApiError::internal)?;

    let (total_executions,): (i64,) = sqlx::query_as("SELECT COUNT(*) FROM executions")
        .fetch_one(&state.db)
        .await
        .map_err(ApiError::internal)?;

    let (monthly_executions,): (Option<i64>,) = sqlx::query_as(
        r#"
        SELECT SUM(executions_count)::bigint
        FROM workspace_usage
        WHERE period = to_char(NOW() AT TIME ZONE 'UTC', 'YYYY-MM')
        "#,
    )
    .fetch_one(&state.db)
    .await
    .map_err(ApiError::internal)?;

    let (total_revenue_cents,): (Option<i64>,) = sqlx::query_as(
        "SELECT SUM(amount_cents)::bigint FROM invoices WHERE status = 'paid'",
    )
    .fetch_one(&state.db)
    .await
    .map_err(ApiError::internal)?;

    let (mrr_cents,): (Option<i64>,) = sqlx::query_as(
        r#"
        SELECT SUM(
            CASE WHEN s.billing_cycle = 'annual'
                 THEN (p.price_annual_cents / 12)
                 ELSE p.price_monthly_cents
            END
        )::bigint
        FROM subscriptions s
        JOIN plans p ON p.id = s.plan_id
        WHERE s.status = 'active'
        "#,
    )
    .fetch_one(&state.db)
    .await
    .map_err(ApiError::internal)?;

    let plan_breakdown: Vec<(String, i64)> = sqlx::query_as(
        "SELECT plan_id, COUNT(*) FROM subscriptions GROUP BY plan_id ORDER BY COUNT(*) DESC",
    )
    .fetch_all(&state.db)
    .await
    .map_err(ApiError::internal)?;

    let accounts = sqlx::query_as::<_, AdminAccountRow>(
        r#"
        SELECT
            w.id AS workspace_id,
            w.name AS workspace_name,
            w.suspended AS workspace_suspended,
            COALESCE(s.plan_id, 'free') AS plan_id,
            COALESCE(s.billing_cycle, 'monthly') AS billing_cycle,
            COALESCE(s.status, 'active') AS subscription_status,
            u.id AS owner_id,
            u.email AS owner_email,
            u.name AS owner_name,
            u.suspended AS owner_suspended,
            u.is_platform_admin AS is_platform_admin,
            (SELECT COUNT(*) FROM workflows wf WHERE wf.workspace_id = w.id AND wf.active = TRUE) AS active_workflows,
            (SELECT COUNT(*) FROM workflows wf WHERE wf.workspace_id = w.id) AS total_workflows,
            COALESCE((
                SELECT u2.executions_count
                FROM workspace_usage u2
                WHERE u2.workspace_id = w.id
                  AND u2.period = to_char(NOW() AT TIME ZONE 'UTC', 'YYYY-MM')
            ), 0) AS executions_this_month
        FROM workspaces w
        LEFT JOIN subscriptions s ON s.workspace_id = w.id
        LEFT JOIN LATERAL (
            SELECT usr.id, usr.email, usr.name, usr.suspended, usr.is_platform_admin
            FROM workspace_members wm
            JOIN users usr ON usr.id = wm.user_id
            WHERE wm.workspace_id = w.id
            ORDER BY CASE WHEN wm.role = 'owner' THEN 0 ELSE 1 END, usr.created_at ASC
            LIMIT 1
        ) u ON TRUE
        ORDER BY w.created_at DESC
        "#,
    )
    .fetch_all(&state.db)
    .await
    .map_err(ApiError::internal)?;

    let plans = sqlx::query_as::<_, PlanRow>(
        r#"
        SELECT
            id, name, tagline, price_monthly_cents, price_annual_cents,
            max_active_workflows, max_monthly_executions, retention_days,
            max_team_members, features, is_public, sort_order
        FROM plans
        ORDER BY sort_order ASC, price_monthly_cents ASC
        "#,
    )
    .fetch_all(&state.db)
    .await
    .map_err(ApiError::internal)?;

    let recent_invoices = sqlx::query_as::<_, InvoiceRow>(
        r#"
        SELECT
            id, invoice_number, workspace_id, plan_id, billing_cycle,
            amount_cents, currency, status, description, payment_method,
            to_char(created_at AT TIME ZONE 'UTC', 'YYYY-MM-DD"T"HH24:MI:SS"Z"') AS created_at
        FROM invoices
        ORDER BY created_at DESC
        LIMIT 30
        "#,
    )
    .fetch_all(&state.db)
    .await
    .map_err(ApiError::internal)?;

    let plan_map: serde_json::Map<String, Value> = plan_breakdown
        .into_iter()
        .map(|(k, v)| (k, json!(v)))
        .collect();

    Ok(Json(json!({
        "analytics": {
            "total_users": total_users,
            "total_workspaces": total_workspaces,
            "suspended_workspaces": suspended_workspaces,
            "total_workflows": total_workflows,
            "active_workflows": active_workflows,
            "total_executions": total_executions,
            "monthly_executions": monthly_executions.unwrap_or(0),
            "mrr_cents": mrr_cents.unwrap_or(0),
            "arr_cents": mrr_cents.unwrap_or(0) * 12,
            "total_revenue_cents": total_revenue_cents.unwrap_or(0),
            "plan_breakdown": plan_map,
        },
        "accounts": accounts,
        "plans": plans,
        "invoices": recent_invoices,
    })))
}

pub async fn upsert_plan(
    State(state): State<AppState>,
    headers: HeaderMap,
    Json(req): Json<AdminPlanPayload>,
) -> Result<Json<PlanRow>, ApiError> {
    let ctx = require_auth(&state.db, state.default_workspace_id, &headers).await?;
    require_platform_admin(&ctx)?;

    let id = req.id.trim().to_lowercase();
    if id.is_empty() || req.name.trim().is_empty() {
        return Err(ApiError::new(
            StatusCode::BAD_REQUEST,
            "Plan id and name are required",
        ));
    }

    let row = sqlx::query_as::<_, PlanRow>(
        r#"
        INSERT INTO plans (
            id, name, tagline, price_monthly_cents, price_annual_cents,
            max_active_workflows, max_monthly_executions, retention_days,
            max_team_members, features, is_public, sort_order
        )
        VALUES ($1, $2, $3, $4, $5, $6, $7, $8, $9, $10, $11, $12)
        ON CONFLICT (id) DO UPDATE SET
            name = EXCLUDED.name,
            tagline = EXCLUDED.tagline,
            price_monthly_cents = EXCLUDED.price_monthly_cents,
            price_annual_cents = EXCLUDED.price_annual_cents,
            max_active_workflows = EXCLUDED.max_active_workflows,
            max_monthly_executions = EXCLUDED.max_monthly_executions,
            retention_days = EXCLUDED.retention_days,
            max_team_members = EXCLUDED.max_team_members,
            features = EXCLUDED.features,
            is_public = EXCLUDED.is_public,
            sort_order = EXCLUDED.sort_order
        RETURNING
            id, name, tagline, price_monthly_cents, price_annual_cents,
            max_active_workflows, max_monthly_executions, retention_days,
            max_team_members, features, is_public, sort_order
        "#,
    )
    .bind(id)
    .bind(req.name.trim())
    .bind(req.tagline.trim())
    .bind(req.price_monthly_cents.max(0))
    .bind(req.price_annual_cents.max(0))
    .bind(req.max_active_workflows.max(1))
    .bind(req.max_monthly_executions.max(1))
    .bind(req.retention_days.max(1))
    .bind(req.max_team_members.max(1))
    .bind(req.features)
    .bind(req.is_public)
    .bind(req.sort_order)
    .fetch_one(&state.db)
    .await
    .map_err(ApiError::internal)?;

    Ok(Json(row))
}

pub async fn set_workspace_suspended(
    State(state): State<AppState>,
    headers: HeaderMap,
    Path(ws_id): Path<Uuid>,
    Json(req): Json<SuspendPayload>,
) -> Result<Json<Value>, ApiError> {
    let ctx = require_auth(&state.db, state.default_workspace_id, &headers).await?;
    require_platform_admin(&ctx)?;

    if ws_id == ctx.workspace_id && req.suspended {
        return Err(ApiError::new(
            StatusCode::BAD_REQUEST,
            "Cannot suspend your own active platform workspace",
        ));
    }

    sqlx::query("UPDATE workspaces SET suspended = $2 WHERE id = $1")
        .bind(ws_id)
        .bind(req.suspended)
        .execute(&state.db)
        .await
        .map_err(ApiError::internal)?;

    // Also suspend/restore non-admin owner accounts of that workspace
    sqlx::query(
        r#"
        UPDATE users u
        SET suspended = $2
        FROM workspace_members wm
        WHERE wm.user_id = u.id
          AND wm.workspace_id = $1
          AND wm.role = 'owner'
          AND u.is_platform_admin = FALSE
        "#,
    )
    .bind(ws_id)
    .bind(req.suspended)
    .execute(&state.db)
    .await
    .map_err(ApiError::internal)?;

    Ok(Json(json!({ "workspace_id": ws_id, "suspended": req.suspended })))
}

pub async fn assign_workspace_plan(
    State(state): State<AppState>,
    headers: HeaderMap,
    Path(ws_id): Path<Uuid>,
    Json(req): Json<AssignPlanPayload>,
) -> Result<Json<Value>, ApiError> {
    let ctx = require_auth(&state.db, state.default_workspace_id, &headers).await?;
    require_platform_admin(&ctx)?;

    let plan_exists: Option<(String,)> = sqlx::query_as("SELECT id FROM plans WHERE id = $1")
        .bind(req.plan_id.trim())
        .fetch_optional(&state.db)
        .await
        .map_err(ApiError::internal)?;

    if plan_exists.is_none() {
        return Err(ApiError::new(StatusCode::NOT_FOUND, "Plan not found"));
    }

    let cycle = if req.billing_cycle == "annual" {
        "annual"
    } else {
        "monthly"
    };

    sqlx::query(
        r#"
        INSERT INTO subscriptions (id, workspace_id, plan_id, billing_cycle, status)
        VALUES ($1, $2, $3, $4, 'active')
        ON CONFLICT (workspace_id) DO UPDATE SET
            plan_id = EXCLUDED.plan_id,
            billing_cycle = EXCLUDED.billing_cycle,
            status = 'active',
            cancel_at_period_end = FALSE,
            updated_at = NOW()
        "#,
    )
    .bind(Uuid::new_v4())
    .bind(ws_id)
    .bind(req.plan_id.trim())
    .bind(cycle)
    .execute(&state.db)
    .await
    .map_err(ApiError::internal)?;

    Ok(Json(json!({
        "workspace_id": ws_id,
        "plan_id": req.plan_id.trim(),
        "billing_cycle": cycle,
    })))
}
