use axum::{
    extract::State,
    http::{HeaderMap, StatusCode},
    Json,
};
use serde::{Deserialize, Serialize};
use serde_json::{json, Value};
use sqlx::PgPool;
use uuid::Uuid;

use crate::{
    auth::require_auth,
    models::{InvoiceRow, PlanRow, SubscriptionRow, WorkflowNode},
    ApiError, AppState,
};

#[derive(Debug, Clone, Serialize)]
pub struct UsageSnapshot {
    pub period: String,
    pub executions_count: i32,
    pub ai_calls_count: i32,
    pub active_workflows: i64,
    pub total_workflows: i64,
    pub team_members: i64,
}

#[derive(Debug, Deserialize)]
pub struct CheckoutRequest {
    pub plan_id: String,
    #[serde(default = "default_monthly")]
    pub billing_cycle: String,
    #[serde(default)]
    pub card_number: String,
    #[serde(default)]
    pub card_exp: String,
    #[serde(default)]
    pub card_cvc: String,
    #[serde(default)]
    pub card_name: String,
    #[serde(default)]
    pub coupon_code: String,
}

fn default_monthly() -> String {
    "monthly".to_string()
}

pub fn plan_has_feature(plan: &PlanRow, feature: &str) -> bool {
    plan.features
        .get(feature)
        .and_then(Value::as_bool)
        .unwrap_or(false)
}

pub async fn load_workspace_plan_and_sub(
    db: &PgPool,
    workspace_id: Uuid,
) -> Result<(PlanRow, SubscriptionRow, bool), ApiError> {
    let ws_state: Option<(bool,)> =
        sqlx::query_as("SELECT suspended FROM workspaces WHERE id = $1")
            .bind(workspace_id)
            .fetch_optional(db)
            .await
            .map_err(ApiError::internal)?;

    let (ws_suspended,) =
        ws_state.ok_or_else(|| ApiError::new(StatusCode::NOT_FOUND, "Workspace not found"))?;
    if ws_suspended {
        return Err(ApiError::with_code(
            StatusCode::FORBIDDEN,
            "ACCOUNT_SUSPENDED",
            "This workspace has been suspended by the platform administrator.",
        ));
    }

    // Ensure subscription row exists
    sqlx::query(
        r#"
        INSERT INTO subscriptions (id, workspace_id, plan_id, billing_cycle, status)
        VALUES ($1, $2, 'free', 'monthly', 'active')
        ON CONFLICT (workspace_id) DO NOTHING
        "#,
    )
    .bind(Uuid::new_v4())
    .bind(workspace_id)
    .execute(db)
    .await
    .map_err(ApiError::internal)?;

    let sub = sqlx::query_as::<_, SubscriptionRow>(
        r#"
        SELECT
            id, workspace_id, plan_id, billing_cycle, status, cancel_at_period_end,
            to_char(current_period_start AT TIME ZONE 'UTC', 'YYYY-MM-DD"T"HH24:MI:SS"Z"') AS current_period_start,
            to_char(current_period_end AT TIME ZONE 'UTC', 'YYYY-MM-DD"T"HH24:MI:SS"Z"') AS current_period_end,
            payment_method_last4, payment_brand,
            to_char(updated_at AT TIME ZONE 'UTC', 'YYYY-MM-DD"T"HH24:MI:SS"Z"') AS updated_at
        FROM subscriptions
        WHERE workspace_id = $1
        "#,
    )
    .bind(workspace_id)
    .fetch_one(db)
    .await
    .map_err(ApiError::internal)?;

    let effective_plan_id = if sub.status == "canceled" {
        "free".to_string()
    } else {
        sub.plan_id.clone()
    };

    let plan = sqlx::query_as::<_, PlanRow>(
        r#"
        SELECT
            id, name, tagline, price_monthly_cents, price_annual_cents,
            max_active_workflows, max_monthly_executions, retention_days,
            max_team_members, features, is_public, sort_order
        FROM plans
        WHERE id = $1
        "#,
    )
    .bind(&effective_plan_id)
    .fetch_one(db)
    .await
    .map_err(ApiError::internal)?;

    Ok((plan, sub, ws_suspended))
}

pub async fn load_usage_snapshot(db: &PgPool, workspace_id: Uuid) -> Result<UsageSnapshot, ApiError> {
    let (period,): (String,) = sqlx::query_as(
        "SELECT to_char(NOW() AT TIME ZONE 'UTC', 'YYYY-MM')",
    )
    .fetch_one(db)
    .await
    .map_err(ApiError::internal)?;

    let usage_row: Option<(i32, i32)> = sqlx::query_as(
        "SELECT executions_count, ai_calls_count FROM workspace_usage WHERE workspace_id = $1 AND period = $2",
    )
    .bind(workspace_id)
    .bind(&period)
    .fetch_optional(db)
    .await
    .map_err(ApiError::internal)?;

    let (executions_count, ai_calls_count) = usage_row.unwrap_or((0, 0));

    let (total_workflows, active_workflows): (i64, i64) = sqlx::query_as(
        r#"
        SELECT COUNT(*), COUNT(*) FILTER (WHERE active = TRUE)
        FROM workflows
        WHERE workspace_id = $1
        "#,
    )
    .bind(workspace_id)
    .fetch_one(db)
    .await
    .map_err(ApiError::internal)?;

    let (team_members,): (i64,) = sqlx::query_as(
        "SELECT COUNT(*) FROM workspace_members WHERE workspace_id = $1",
    )
    .bind(workspace_id)
    .fetch_one(db)
    .await
    .map_err(ApiError::internal)?;

    Ok(UsageSnapshot {
        period,
        executions_count,
        ai_calls_count,
        active_workflows,
        total_workflows,
        team_members,
    })
}

pub fn enforce_nodes_for_plan(plan: &PlanRow, nodes: &[WorkflowNode]) -> Result<(), ApiError> {
    for node in nodes {
        if node.disabled {
            continue;
        }
        if let Some(req_feat) = node.node_type.required_feature() {
            if !plan_has_feature(plan, req_feat) {
                let feature_label = match req_feat {
                    "ai_nodes" => "AI Agent & LLM nodes",
                    "schedules" => "Schedule & Event triggers",
                    "advanced_nodes" => "Loops, Switch, Data Table & Transform nodes",
                    other => other,
                };
                return Err(ApiError::with_extra(
                    StatusCode::PAYMENT_REQUIRED,
                    "PLAN_FEATURE_REQUIRED",
                    format!(
                        "{} require a paid plan ({} is unavailable on {}).",
                        feature_label,
                        node.node_type.as_str(),
                        plan.name
                    ),
                    json!({
                        "required_feature": req_feat,
                        "node_type": node.node_type.as_str(),
                        "plan_id": plan.id,
                    }),
                ));
            }
        }
    }
    Ok(())
}

pub async fn enforce_active_workflow_limit(
    db: &PgPool,
    workspace_id: Uuid,
    plan: &PlanRow,
    excluding_workflow_id: Option<Uuid>,
) -> Result<(), ApiError> {
    let (active_count,): (i64,) = sqlx::query_as(
        r#"
        SELECT COUNT(*)
        FROM workflows
        WHERE workspace_id = $1
          AND active = TRUE
          AND ($2::uuid IS NULL OR id <> $2)
        "#,
    )
    .bind(workspace_id)
    .bind(excluding_workflow_id)
    .fetch_one(db)
    .await
    .map_err(ApiError::internal)?;

    if active_count >= i64::from(plan.max_active_workflows) {
        return Err(ApiError::with_extra(
            StatusCode::PAYMENT_REQUIRED,
            "PLAN_LIMIT_ACTIVE_WORKFLOWS",
            format!(
                "Active workflow limit reached ({}/{}) on {} plan. Upgrade to activate more workflows.",
                active_count, plan.max_active_workflows, plan.name
            ),
            json!({
                "current": active_count,
                "limit": plan.max_active_workflows,
                "plan_id": plan.id,
            }),
        ));
    }
    Ok(())
}

pub async fn enforce_execution_entitlement(
    db: &PgPool,
    workspace_id: Uuid,
    nodes: &[WorkflowNode],
) -> Result<PlanRow, ApiError> {
    let (plan, _sub, _) = load_workspace_plan_and_sub(db, workspace_id).await?;
    enforce_nodes_for_plan(&plan, nodes)?;

    let usage = load_usage_snapshot(db, workspace_id).await?;
    if usage.executions_count >= plan.max_monthly_executions {
        return Err(ApiError::with_extra(
            StatusCode::PAYMENT_REQUIRED,
            "PLAN_LIMIT_EXECUTIONS",
            format!(
                "Monthly execution limit reached ({}/{}) on {} plan. Upgrade to continue running workflows.",
                usage.executions_count, plan.max_monthly_executions, plan.name
            ),
            json!({
                "current": usage.executions_count,
                "limit": plan.max_monthly_executions,
                "plan_id": plan.id,
            }),
        ));
    }

    Ok(plan)
}

pub async fn increment_execution_usage(
    db: &PgPool,
    workspace_id: Uuid,
    ai_calls: i32,
) -> Result<(), sqlx::Error> {
    sqlx::query(
        r#"
        INSERT INTO workspace_usage (workspace_id, period, executions_count, ai_calls_count)
        VALUES ($1, to_char(NOW() AT TIME ZONE 'UTC', 'YYYY-MM'), 1, $2)
        ON CONFLICT (workspace_id, period)
        DO UPDATE SET
            executions_count = workspace_usage.executions_count + 1,
            ai_calls_count = workspace_usage.ai_calls_count + EXCLUDED.ai_calls_count
        "#,
    )
    .bind(workspace_id)
    .bind(ai_calls)
    .execute(db)
    .await?;
    Ok(())
}

pub async fn enforce_team_invite_entitlement(
    db: &PgPool,
    workspace_id: Uuid,
) -> Result<PlanRow, ApiError> {
    let (plan, _, _) = load_workspace_plan_and_sub(db, workspace_id).await?;
    if !plan_has_feature(&plan, "team_collab") {
        return Err(ApiError::with_extra(
            StatusCode::PAYMENT_REQUIRED,
            "PLAN_FEATURE_REQUIRED",
            format!(
                "Team collaboration requires Business or Enterprise plan (current plan: {}).",
                plan.name
            ),
            json!({ "required_feature": "team_collab", "plan_id": plan.id }),
        ));
    }
    let usage = load_usage_snapshot(db, workspace_id).await?;
    if usage.team_members >= i64::from(plan.max_team_members) {
        return Err(ApiError::with_extra(
            StatusCode::PAYMENT_REQUIRED,
            "PLAN_LIMIT_TEAM_MEMBERS",
            format!(
                "Team member limit reached ({}/{}) on {} plan.",
                usage.team_members, plan.max_team_members, plan.name
            ),
            json!({ "current": usage.team_members, "limit": plan.max_team_members, "plan_id": plan.id }),
        ));
    }
    Ok(plan)
}

// ---------------- PUBLIC & BILLING ROUTES ----------------

pub async fn list_public_plans(State(state): State<AppState>) -> Result<Json<Vec<PlanRow>>, ApiError> {
    let rows = sqlx::query_as::<_, PlanRow>(
        r#"
        SELECT
            id, name, tagline, price_monthly_cents, price_annual_cents,
            max_active_workflows, max_monthly_executions, retention_days,
            max_team_members, features, is_public, sort_order
        FROM plans
        WHERE is_public = TRUE
        ORDER BY sort_order ASC, price_monthly_cents ASC
        "#,
    )
    .fetch_all(&state.db)
    .await
    .map_err(ApiError::internal)?;

    Ok(Json(rows))
}

pub async fn get_billing_status(
    State(state): State<AppState>,
    headers: HeaderMap,
) -> Result<Json<Value>, ApiError> {
    let ctx = require_auth(&state.db, state.default_workspace_id, &headers).await?;
    let (plan, sub, _) = load_workspace_plan_and_sub(&state.db, ctx.workspace_id).await?;
    let usage = load_usage_snapshot(&state.db, ctx.workspace_id).await?;

    let invoices = sqlx::query_as::<_, InvoiceRow>(
        r#"
        SELECT
            id, invoice_number, workspace_id, plan_id, billing_cycle,
            amount_cents, currency, status, description, payment_method,
            to_char(created_at AT TIME ZONE 'UTC', 'YYYY-MM-DD"T"HH24:MI:SS"Z"') AS created_at
        FROM invoices
        WHERE workspace_id = $1
        ORDER BY created_at DESC
        LIMIT 30
        "#,
    )
    .bind(ctx.workspace_id)
    .fetch_all(&state.db)
    .await
    .map_err(ApiError::internal)?;

    let stripe_configured = std::env::var("STRIPE_SECRET_KEY")
        .map(|s| !s.trim().is_empty())
        .unwrap_or(false);

    Ok(Json(json!({
        "plan": plan,
        "subscription": sub,
        "usage": usage,
        "invoices": invoices,
        "stripe_configured": stripe_configured,
    })))
}

pub async fn checkout_subscription(
    State(state): State<AppState>,
    headers: HeaderMap,
    Json(req): Json<CheckoutRequest>,
) -> Result<Json<Value>, ApiError> {
    let ctx = require_auth(&state.db, state.default_workspace_id, &headers).await?;
    if !ctx.is_admin() {
        return Err(ApiError::new(
            StatusCode::FORBIDDEN,
            "Only workspace owners or admins can manage billing",
        ));
    }

    let target_plan = sqlx::query_as::<_, PlanRow>(
        r#"
        SELECT
            id, name, tagline, price_monthly_cents, price_annual_cents,
            max_active_workflows, max_monthly_executions, retention_days,
            max_team_members, features, is_public, sort_order
        FROM plans
        WHERE id = $1
        "#,
    )
    .bind(req.plan_id.trim())
    .fetch_optional(&state.db)
    .await
    .map_err(ApiError::internal)?
    .ok_or_else(|| ApiError::new(StatusCode::NOT_FOUND, "Selected plan not found"))?;

    let cycle = match req.billing_cycle.trim().to_lowercase().as_str() {
        "annual" | "yearly" => "annual",
        _ => "monthly",
    };

    let mut amount_cents = if cycle == "annual" {
        target_plan.price_annual_cents
    } else {
        target_plan.price_monthly_cents
    };

    let mut applied_coupon: Option<(String, i32)> = None;
    let coupon_trim = req.coupon_code.trim().to_uppercase();
    if amount_cents > 0 && !coupon_trim.is_empty() {
        let coupon_row: Option<(i32,)> = sqlx::query_as(
            "SELECT discount_percent FROM coupons WHERE code = $1 AND active = TRUE AND used_count < max_uses",
        )
        .bind(&coupon_trim)
        .fetch_optional(&state.db)
        .await
        .map_err(ApiError::internal)?;
        let Some((pct,)) = coupon_row else {
            return Err(ApiError::new(
                StatusCode::BAD_REQUEST,
                "Invalid or exhausted promotional coupon code",
            ));
        };
        let clamped_pct = pct.clamp(1, 100);
        amount_cents = (amount_cents * (100 - clamped_pct)) / 100;
        sqlx::query("UPDATE coupons SET used_count = used_count + 1 WHERE code = $1")
            .bind(&coupon_trim)
            .execute(&state.db)
            .await
            .map_err(ApiError::internal)?;
        applied_coupon = Some((coupon_trim, clamped_pct));
    }

    let mut brand = "Card".to_string();
    let mut last4 = None;

    if amount_cents > 0 {
        let digits: String = req.card_number.chars().filter(|c| c.is_ascii_digit()).collect();
        if digits.len() < 12 || digits.len() > 19 || !luhn_valid(&digits) {
            return Err(ApiError::new(
                StatusCode::BAD_REQUEST,
                "Please enter a valid payment card number",
            ));
        }
        if req.card_name.trim().is_empty() {
            return Err(ApiError::new(
                StatusCode::BAD_REQUEST,
                "Cardholder name is required",
            ));
        }
        if req.card_exp.trim().len() < 4 || req.card_cvc.trim().len() < 3 {
            return Err(ApiError::new(
                StatusCode::BAD_REQUEST,
                "Valid expiration date (MM/YY) and CVC are required",
            ));
        }
        brand = detect_card_brand(&digits).to_string();
        last4 = Some(digits[digits.len() - 4..].to_string());
    }

    let period_days = if cycle == "annual" { 365 } else { 30 };

    let sub = sqlx::query_as::<_, SubscriptionRow>(
        r#"
        UPDATE subscriptions
        SET
            plan_id = $2,
            billing_cycle = $3,
            status = 'active',
            cancel_at_period_end = FALSE,
            current_period_start = NOW(),
            current_period_end = NOW() + make_interval(days => $4),
            payment_method_last4 = COALESCE($5, payment_method_last4),
            payment_brand = COALESCE($6, payment_brand),
            updated_at = NOW()
        WHERE workspace_id = $1
        RETURNING
            id, workspace_id, plan_id, billing_cycle, status, cancel_at_period_end,
            to_char(current_period_start AT TIME ZONE 'UTC', 'YYYY-MM-DD"T"HH24:MI:SS"Z"') AS current_period_start,
            to_char(current_period_end AT TIME ZONE 'UTC', 'YYYY-MM-DD"T"HH24:MI:SS"Z"') AS current_period_end,
            payment_method_last4, payment_brand,
            to_char(updated_at AT TIME ZONE 'UTC', 'YYYY-MM-DD"T"HH24:MI:SS"Z"') AS updated_at
        "#,
    )
    .bind(ctx.workspace_id)
    .bind(&target_plan.id)
    .bind(cycle)
    .bind(period_days)
    .bind(last4.as_deref())
    .bind(if amount_cents > 0 { Some(brand.as_str()) } else { None })
    .fetch_one(&state.db)
    .await
    .map_err(ApiError::internal)?;

    // Enforce active workflow cap when downgrading
    let deactivated_count = enforce_downgrade_active_cap(
        &state.db,
        ctx.workspace_id,
        target_plan.max_active_workflows,
    )
    .await?;

    let inv_num = format!(
        "INV-{}",
        Uuid::new_v4().simple().to_string()[..8].to_uppercase()
    );
    let payment_desc = match (&last4, &applied_coupon) {
        (Some(l4), Some((code, pct))) => format!("{brand} •••• {l4} (Coupon {code} -{pct}%)"),
        (Some(l4), None) => format!("{brand} •••• {l4}"),
        (None, Some((code, pct))) => format!("Coupon {code} (-{pct}%)"),
        (None, None) => "Free Tier".to_string(),
    };
    let invoice = sqlx::query_as::<_, InvoiceRow>(
        r#"
        INSERT INTO invoices (
            id, invoice_number, workspace_id, subscription_id, plan_id,
            billing_cycle, amount_cents, currency, status, description, payment_method
        )
        VALUES ($1, $2, $3, $4, $5, $6, $7, 'usd', 'paid', $8, $9)
        RETURNING
            id, invoice_number, workspace_id, plan_id, billing_cycle,
            amount_cents, currency, status, description, payment_method,
            to_char(created_at AT TIME ZONE 'UTC', 'YYYY-MM-DD"T"HH24:MI:SS"Z"') AS created_at
        "#,
    )
    .bind(Uuid::new_v4())
    .bind(inv_num)
    .bind(ctx.workspace_id)
    .bind(sub.id)
    .bind(&target_plan.id)
    .bind(cycle)
    .bind(amount_cents)
    .bind(format!("RustFlow {} Plan ({} billing)", target_plan.name, cycle))
    .bind(payment_desc)
    .fetch_one(&state.db)
    .await
    .map_err(ApiError::internal)?;

    Ok(Json(json!({
        "plan": target_plan,
        "subscription": sub,
        "invoice": invoice,
        "deactivated_workflows": deactivated_count,
    })))
}

async fn enforce_downgrade_active_cap(
    db: &PgPool,
    workspace_id: Uuid,
    max_active: i32,
) -> Result<u64, ApiError> {
    let res = sqlx::query(
        r#"
        UPDATE workflows
        SET active = FALSE
        WHERE id IN (
            SELECT id FROM workflows
            WHERE workspace_id = $1 AND active = TRUE
            ORDER BY updated_at DESC
            OFFSET $2
        )
        "#,
    )
    .bind(workspace_id)
    .bind(i64::from(max_active.max(0)))
    .execute(db)
    .await
    .map_err(ApiError::internal)?;
    Ok(res.rows_affected())
}

pub async fn cancel_subscription(
    State(state): State<AppState>,
    headers: HeaderMap,
) -> Result<Json<SubscriptionRow>, ApiError> {
    let ctx = require_auth(&state.db, state.default_workspace_id, &headers).await?;
    if !ctx.is_admin() {
        return Err(ApiError::new(
            StatusCode::FORBIDDEN,
            "Only workspace owners or admins can cancel subscriptions",
        ));
    }
    let sub = sqlx::query_as::<_, SubscriptionRow>(
        r#"
        UPDATE subscriptions
        SET cancel_at_period_end = TRUE, updated_at = NOW()
        WHERE workspace_id = $1
        RETURNING
            id, workspace_id, plan_id, billing_cycle, status, cancel_at_period_end,
            to_char(current_period_start AT TIME ZONE 'UTC', 'YYYY-MM-DD"T"HH24:MI:SS"Z"') AS current_period_start,
            to_char(current_period_end AT TIME ZONE 'UTC', 'YYYY-MM-DD"T"HH24:MI:SS"Z"') AS current_period_end,
            payment_method_last4, payment_brand,
            to_char(updated_at AT TIME ZONE 'UTC', 'YYYY-MM-DD"T"HH24:MI:SS"Z"') AS updated_at
        "#,
    )
    .bind(ctx.workspace_id)
    .fetch_one(&state.db)
    .await
    .map_err(ApiError::internal)?;
    Ok(Json(sub))
}

pub async fn resume_subscription(
    State(state): State<AppState>,
    headers: HeaderMap,
) -> Result<Json<SubscriptionRow>, ApiError> {
    let ctx = require_auth(&state.db, state.default_workspace_id, &headers).await?;
    if !ctx.is_admin() {
        return Err(ApiError::new(
            StatusCode::FORBIDDEN,
            "Only workspace owners or admins can resume subscriptions",
        ));
    }
    let sub = sqlx::query_as::<_, SubscriptionRow>(
        r#"
        UPDATE subscriptions
        SET cancel_at_period_end = FALSE, status = 'active', updated_at = NOW()
        WHERE workspace_id = $1
        RETURNING
            id, workspace_id, plan_id, billing_cycle, status, cancel_at_period_end,
            to_char(current_period_start AT TIME ZONE 'UTC', 'YYYY-MM-DD"T"HH24:MI:SS"Z"') AS current_period_start,
            to_char(current_period_end AT TIME ZONE 'UTC', 'YYYY-MM-DD"T"HH24:MI:SS"Z"') AS current_period_end,
            payment_method_last4, payment_brand,
            to_char(updated_at AT TIME ZONE 'UTC', 'YYYY-MM-DD"T"HH24:MI:SS"Z"') AS updated_at
        "#,
    )
    .bind(ctx.workspace_id)
    .fetch_one(&state.db)
    .await
    .map_err(ApiError::internal)?;
    Ok(Json(sub))
}

pub async fn renew_subscription(
    State(state): State<AppState>,
    headers: HeaderMap,
) -> Result<Json<Value>, ApiError> {
    let ctx = require_auth(&state.db, state.default_workspace_id, &headers).await?;
    if !ctx.is_admin() {
        return Err(ApiError::new(
            StatusCode::FORBIDDEN,
            "Only workspace owners or admins can renew subscriptions",
        ));
    }

    let (plan, current_sub, _) = load_workspace_plan_and_sub(&state.db, ctx.workspace_id).await?;
    let days = if current_sub.billing_cycle == "annual" {
        365
    } else {
        30
    };
    let amount_cents = if current_sub.billing_cycle == "annual" {
        plan.price_annual_cents
    } else {
        plan.price_monthly_cents
    };

    let sub = sqlx::query_as::<_, SubscriptionRow>(
        r#"
        UPDATE subscriptions
        SET
            status = 'active',
            cancel_at_period_end = FALSE,
            current_period_start = NOW(),
            current_period_end = NOW() + make_interval(days => $2),
            updated_at = NOW()
        WHERE workspace_id = $1
        RETURNING
            id, workspace_id, plan_id, billing_cycle, status, cancel_at_period_end,
            to_char(current_period_start AT TIME ZONE 'UTC', 'YYYY-MM-DD"T"HH24:MI:SS"Z"') AS current_period_start,
            to_char(current_period_end AT TIME ZONE 'UTC', 'YYYY-MM-DD"T"HH24:MI:SS"Z"') AS current_period_end,
            payment_method_last4, payment_brand,
            to_char(updated_at AT TIME ZONE 'UTC', 'YYYY-MM-DD"T"HH24:MI:SS"Z"') AS updated_at
        "#,
    )
    .bind(ctx.workspace_id)
    .bind(days)
    .fetch_one(&state.db)
    .await
    .map_err(ApiError::internal)?;

    let inv_num = format!(
        "INV-{}",
        Uuid::new_v4().simple().to_string()[..8].to_uppercase()
    );
    let payment_desc = match (&sub.payment_brand, &sub.payment_method_last4) {
        (Some(b), Some(l4)) => format!("{b} •••• {l4}"),
        _ => "Stored Payment Method".to_string(),
    };

    let invoice = sqlx::query_as::<_, InvoiceRow>(
        r#"
        INSERT INTO invoices (
            id, invoice_number, workspace_id, subscription_id, plan_id,
            billing_cycle, amount_cents, currency, status, description, payment_method
        )
        VALUES ($1, $2, $3, $4, $5, $6, $7, 'usd', 'paid', $8, $9)
        RETURNING
            id, invoice_number, workspace_id, plan_id, billing_cycle,
            amount_cents, currency, status, description, payment_method,
            to_char(created_at AT TIME ZONE 'UTC', 'YYYY-MM-DD"T"HH24:MI:SS"Z"') AS created_at
        "#,
    )
    .bind(Uuid::new_v4())
    .bind(inv_num)
    .bind(ctx.workspace_id)
    .bind(sub.id)
    .bind(&plan.id)
    .bind(&sub.billing_cycle)
    .bind(amount_cents)
    .bind(format!("RustFlow {} Renewal ({})", plan.name, sub.billing_cycle))
    .bind(payment_desc)
    .fetch_one(&state.db)
    .await
    .map_err(ApiError::internal)?;

    Ok(Json(json!({ "subscription": sub, "invoice": invoice })))
}

pub fn luhn_valid(digits: &str) -> bool {
    let mut sum = 0u32;
    let mut dbl = false;
    for ch in digits.chars().rev() {
        let Some(mut d) = ch.to_digit(10) else {
            return false;
        };
        if dbl {
            d *= 2;
            if d > 9 {
                d -= 9;
            }
        }
        sum += d;
        dbl = !dbl;
    }
    sum.is_multiple_of(10)
}

fn detect_card_brand(digits: &str) -> &'static str {
    if digits.starts_with('4') {
        "Visa"
    } else if digits.starts_with("51")
        || digits.starts_with("52")
        || digits.starts_with("53")
        || digits.starts_with("54")
        || digits.starts_with("55")
    {
        "Mastercard"
    } else if digits.starts_with("34") || digits.starts_with("37") {
        "Amex"
    } else {
        "Card"
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::models::NodeType;

    #[test]
    fn enforces_free_vs_pro_node_features() {
        let free = PlanRow {
            id: "free".into(),
            name: "Free".into(),
            tagline: "".into(),
            price_monthly_cents: 0,
            price_annual_cents: 0,
            max_active_workflows: 3,
            max_monthly_executions: 500,
            retention_days: 7,
            max_team_members: 1,
            features: json!({ "ai_nodes": false, "schedules": false, "advanced_nodes": false }),
            is_public: true,
            sort_order: 1,
        };
        let ai_node = WorkflowNode {
            id: "n1".into(),
            node_type: NodeType::AiAgent,
            name: "AI".into(),
            x: 0.0,
            y: 0.0,
            disabled: false,
            notes: String::new(),
            credential_id: None,
            retry_on_fail: false,
            max_retries: 0,
            retry_delay_ms: 0,
            continue_on_fail: false,
            config: json!({}),
        };
        assert!(enforce_nodes_for_plan(&free, &[ai_node.clone()]).is_err());

        let mut pro = free;
        pro.id = "pro".into();
        pro.features = json!({ "ai_nodes": true, "schedules": true, "advanced_nodes": true });
        assert!(enforce_nodes_for_plan(&pro, &[ai_node]).is_ok());
    }

    #[test]
    fn luhn_validation_works() {
        assert!(luhn_valid("4242424242424242"));
        assert!(!luhn_valid("4242424242424243"));
    }
}
