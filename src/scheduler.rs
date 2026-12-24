use std::time::Duration;

use serde_json::json;
use sqlx::FromRow;
use uuid::Uuid;

use crate::{
    billing::{enforce_execution_entitlement, increment_execution_usage},
    executor::{execute_and_record_workflow, ExecutionContext},
    models::{NodeType, WorkflowConnection, WorkflowNode},
    AppState,
};

#[derive(Debug, FromRow)]
struct ScheduledWorkflowRow {
    id: Uuid,
    workspace_id: Uuid,
    nodes: serde_json::Value,
    connections: serde_json::Value,
    last_scheduled_epoch: Option<f64>,
    now_epoch: f64,
}

/// Runs in the background, ticking every 10 seconds to trigger active scheduled
/// workflows (enforcing subscription entitlements and monthly quotas).
pub async fn run_scheduler_loop(state: AppState) {
    let mut ticker = tokio::time::interval(Duration::from_secs(10));
    let mut tick_count: u64 = 0;
    loop {
        ticker.tick().await;
        tick_count += 1;
        if let Err(err) = check_and_fire_schedules(&state).await {
            eprintln!("[rust-flow][scheduler] tick error: {err}");
        }
        // Purge executions past workspace plan retention every ~10 minutes
        if tick_count.is_multiple_of(60) {
            let _ = purge_expired_executions(&state).await;
        }
    }
}

async fn check_and_fire_schedules(state: &AppState) -> Result<(), String> {
    let rows = sqlx::query_as::<_, ScheduledWorkflowRow>(
        r#"
        SELECT
            w.id,
            w.workspace_id,
            w.nodes,
            w.connections,
            EXTRACT(EPOCH FROM w.last_scheduled_at)::double precision AS last_scheduled_epoch,
            EXTRACT(EPOCH FROM NOW())::double precision AS now_epoch
        FROM workflows w
        JOIN workspaces ws ON ws.id = w.workspace_id
        WHERE w.active = TRUE
          AND ws.suspended = FALSE
          AND w.workspace_id IS NOT NULL
        "#,
    )
    .fetch_all(&state.db)
    .await
    .map_err(|e| e.to_string())?;

    for row in rows {
        let Ok(nodes) = serde_json::from_value::<Vec<WorkflowNode>>(row.nodes.clone()) else {
            continue;
        };
        let Ok(connections) =
            serde_json::from_value::<Vec<WorkflowConnection>>(row.connections.clone())
        else {
            continue;
        };

        let Some(sched_node) = nodes
            .iter()
            .find(|n| !n.disabled && n.node_type == NodeType::ScheduleTrigger)
        else {
            continue;
        };

        let interval_sec = sched_node
            .config
            .get("interval_seconds")
            .and_then(|v| v.as_u64())
            .unwrap_or(60)
            .max(15) as f64;

        let due = match row.last_scheduled_epoch {
            None => true,
            Some(prev) => (row.now_epoch - prev) >= interval_sec,
        };
        if !due {
            continue;
        }

        // Enforce plan quota & schedules entitlement server-side before firing
        if enforce_execution_entitlement(&state.db, row.workspace_id, &nodes)
            .await
            .is_err()
        {
            continue;
        }

        let claimed = sqlx::query(
            r#"
            UPDATE workflows
            SET last_scheduled_at = NOW()
            WHERE id = $1
              AND (last_scheduled_at IS NULL OR EXTRACT(EPOCH FROM (NOW() - last_scheduled_at)) >= $2)
            "#,
        )
        .bind(row.id)
        .bind(interval_sec - 1.0)
        .execute(&state.db)
        .await
        .map_err(|e| e.to_string())?;

        if claimed.rows_affected() == 0 {
            continue;
        }

        let state_clone = state.clone();
        let wf_id = row.id;
        let ws_id = row.workspace_id;
        let ai_calls = nodes
            .iter()
            .filter(|n| !n.disabled && matches!(n.node_type, NodeType::AiAgent | NodeType::LlmChat))
            .count() as i32;

        tokio::spawn(async move {
            let _ = increment_execution_usage(&state_clone.db, ws_id, ai_calls).await;
            let ctx = ExecutionContext {
                db: state_clone.db.clone(),
                http: state_clone.http.clone(),
                workspace_id: ws_id,
                workflow_id: wf_id,
                events_tx: state_clone.events_tx.clone(),
            };
            let payload = json!({
                "trigger": "schedule",
                "interval_seconds": interval_sec,
                "workflow_id": wf_id,
            });
            let _ = execute_and_record_workflow(&ctx, &nodes, &connections, payload, "schedule", 0)
                .await;
        });
    }

    Ok(())
}

async fn purge_expired_executions(state: &AppState) -> Result<(), sqlx::Error> {
    sqlx::query(
        r#"
        DELETE FROM executions e
        USING subscriptions s, plans p
        WHERE e.workspace_id = s.workspace_id
          AND p.id = CASE WHEN s.status = 'canceled' THEN 'free' ELSE s.plan_id END
          AND e.created_at < NOW() - make_interval(days => p.retention_days)
        "#,
    )
    .execute(&state.db)
    .await?;
    Ok(())
}
