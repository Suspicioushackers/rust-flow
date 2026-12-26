use std::collections::{HashMap, HashSet, VecDeque};
use std::future::Future;
use std::pin::Pin;
use std::time::{Duration, Instant, SystemTime, UNIX_EPOCH};

use reqwest::header::{HeaderMap, HeaderName, HeaderValue};
use serde_json::{json, Map, Value};
use sqlx::PgPool;
use tokio::sync::broadcast;
use uuid::Uuid;

use crate::ai::{load_credential_map, run_ai_node, AiCallParams};
use crate::models::{
    ExecutionSummary, LiveEvent, NodeType, StepResult, WorkflowConnection, WorkflowNode,
};

const MAX_EXECUTION_STEPS: usize = 120;
const MAX_DELAY_MS: u64 = 10_000;
const MAX_LOOP_BATCHES: usize = 50;

#[derive(Clone)]
pub struct ExecutionContext {
    pub db: PgPool,
    pub http: reqwest::Client,
    pub workspace_id: Uuid,
    pub workflow_id: Uuid,
    pub events_tx: broadcast::Sender<LiveEvent>,
}

pub async fn execute_and_record_workflow(
    ctx: &ExecutionContext,
    nodes: &[WorkflowNode],
    connections: &[WorkflowConnection],
    initial_payload: Value,
    trigger_mode: &str,
    retry_count: i32,
) -> Result<(Uuid, ExecutionSummary, i64), String> {
    let execution_id = Uuid::new_v4();
    let started = Instant::now();

    let initial_stored = json!({
        "status": "running",
        "trigger_input": initial_payload,
        "steps": [],
        "logs": [],
    });

    sqlx::query(
        r#"
        INSERT INTO executions (id, workflow_id, workspace_id, trigger_mode, status, retry_count, duration_ms, output, created_at)
        VALUES ($1, $2, $3, $4, 'running', $5, 0, $6, NOW())
        "#,
    )
    .bind(execution_id)
    .bind(ctx.workflow_id)
    .bind(ctx.workspace_id)
    .bind(trigger_mode)
    .bind(retry_count)
    .bind(&initial_stored)
    .execute(&ctx.db)
    .await
    .map_err(|e| format!("Failed creating execution record: {e}"))?;

    let _ = ctx.events_tx.send(LiveEvent {
        event_type: "execution_started".to_string(),
        workflow_id: ctx.workflow_id,
        execution_id,
        node_id: None,
        status: "running".to_string(),
        step: None,
    });

    let vars = load_workspace_variables(&ctx.db, ctx.workspace_id).await;
    let mut summary = execute_workflow_graph(
        Some((ctx, execution_id)),
        &ctx.http,
        nodes,
        connections,
        initial_payload.clone(),
        &vars,
    )
    .await;

    // Redact secret workspace variables & sensitive credential keys from persisted execution logs/outputs
    let secret_vals = load_workspace_secret_values(&ctx.db, ctx.workspace_id).await;
    summary.final_output = crate::security::redact_json(&summary.final_output, &secret_vals);
    if let Some(err) = summary.error.take() {
        summary.error = Some(crate::security::redact_string(&err, &secret_vals));
    }
    summary.logs = summary
        .logs
        .into_iter()
        .map(|l| crate::security::redact_string(&l, &secret_vals))
        .collect();
    for s in &mut summary.steps {
        s.input = crate::security::redact_json(&s.input, &secret_vals);
        s.output = crate::security::redact_json(&s.output, &secret_vals);
        if let Some(d) = s.detail.take() {
            s.detail = Some(crate::security::redact_string(&d, &secret_vals));
        }
    }

    let duration_ms = started.elapsed().as_millis() as i64;
    let mut stored_output = serde_json::to_value(&summary).map_err(|e| e.to_string())?;
    if let Some(obj) = stored_output.as_object_mut() {
        obj.insert("trigger_input".to_string(), initial_payload);
    }

    sqlx::query(
        r#"
        UPDATE executions
        SET status = $2, duration_ms = $3, output = $4
        WHERE id = $1
        "#,
    )
    .bind(execution_id)
    .bind(&summary.status)
    .bind(duration_ms)
    .bind(&stored_output)
    .execute(&ctx.db)
    .await
    .map_err(|e| format!("Failed updating execution record: {e}"))?;

    let _ = ctx.events_tx.send(LiveEvent {
        event_type: "execution_finished".to_string(),
        workflow_id: ctx.workflow_id,
        execution_id,
        node_id: None,
        status: summary.status.clone(),
        step: None,
    });

    Ok((execution_id, summary, duration_ms))
}

async fn load_workspace_variables(db: &PgPool, workspace_id: Uuid) -> HashMap<String, String> {
    let rows: Result<Vec<(String, String)>, _> =
        sqlx::query_as("SELECT key, value FROM variables WHERE workspace_id = $1")
            .bind(workspace_id)
            .fetch_all(db)
            .await;

    rows.unwrap_or_default().into_iter().collect()
}

async fn load_workspace_secret_values(db: &PgPool, workspace_id: Uuid) -> Vec<String> {
    let rows: Result<Vec<(String,)>, _> = sqlx::query_as(
        "SELECT value FROM variables WHERE workspace_id = $1 AND is_secret = TRUE",
    )
    .bind(workspace_id)
    .fetch_all(db)
    .await;

    rows.unwrap_or_default().into_iter().map(|r| r.0).collect()
}

pub fn execute_workflow_graph<'a>(
    live: Option<(&'a ExecutionContext, Uuid)>,
    http: &'a reqwest::Client,
    nodes: &'a [WorkflowNode],
    connections: &'a [WorkflowConnection],
    initial_payload: Value,
    vars: &'a HashMap<String, String>,
) -> Pin<Box<dyn Future<Output = ExecutionSummary> + Send + 'a>> {
    Box::pin(async move {
        if nodes.is_empty() {
            return ExecutionSummary {
                status: "success".to_string(),
                stopped_early: false,
                stopped_at: None,
                error: None,
                final_output: initial_payload,
                steps: Vec::new(),
                logs: Vec::new(),
            };
        }

        let node_map: HashMap<&str, &WorkflowNode> =
            nodes.iter().map(|n| (n.id.as_str(), n)).collect();

        let has_trigger = nodes.iter().any(|n| {
            matches!(
                n.node_type,
                NodeType::WebhookTrigger
                    | NodeType::ScheduleTrigger
                    | NodeType::ManualTrigger
                    | NodeType::EventTrigger
            )
        });

        let effective_connections: Vec<WorkflowConnection> =
            if connections.is_empty() && nodes.len() > 1 && !has_trigger {
                nodes
                    .windows(2)
                    .enumerate()
                    .map(|(idx, pair)| WorkflowConnection {
                        id: format!("auto-{idx}"),
                        from: pair[0].id.clone(),
                        from_port: "main".to_string(),
                        to: pair[1].id.clone(),
                    })
                    .collect()
            } else {
                connections.to_vec()
            };

        let mut outgoing: HashMap<&str, Vec<&WorkflowConnection>> = HashMap::new();
        let mut incoming_targets: HashSet<&str> = HashSet::new();
        for conn in &effective_connections {
            if node_map.contains_key(conn.from.as_str()) && node_map.contains_key(conn.to.as_str())
            {
                outgoing.entry(conn.from.as_str()).or_default().push(conn);
                incoming_targets.insert(conn.to.as_str());
            }
        }

        let mut queue: VecDeque<(String, Value)> = VecDeque::new();
        let triggers: Vec<&WorkflowNode> = nodes
            .iter()
            .filter(|n| {
                matches!(
                    n.node_type,
                    NodeType::WebhookTrigger
                        | NodeType::ScheduleTrigger
                        | NodeType::ManualTrigger
                        | NodeType::EventTrigger
                )
            })
            .collect();

        if !triggers.is_empty() {
            for t in triggers {
                queue.push_back((t.id.clone(), initial_payload.clone()));
            }
        } else {
            let roots: Vec<&WorkflowNode> = nodes
                .iter()
                .filter(|n| !incoming_targets.contains(n.id.as_str()))
                .collect();
            if !roots.is_empty() {
                for r in roots {
                    queue.push_back((r.id.clone(), initial_payload.clone()));
                }
            } else {
                queue.push_back((nodes[0].id.clone(), initial_payload.clone()));
            }
        }

        let mut steps = Vec::new();
        let mut logs = Vec::new();
        let mut node_outputs: HashMap<String, Value> = HashMap::new();
        let mut last_output = initial_payload;

        while let Some((node_id, input_payload)) = queue.pop_front() {
            if steps.len() >= MAX_EXECUTION_STEPS {
                let err_msg = format!(
                    "Execution aborted: exceeded maximum step limit ({MAX_EXECUTION_STEPS}), possible cycle"
                );
                logs.push(format!("[error] {err_msg}"));
                return ExecutionSummary {
                    status: "error".to_string(),
                    stopped_early: false,
                    stopped_at: Some(node_id),
                    error: Some(err_msg),
                    final_output: last_output,
                    steps,
                    logs,
                };
            }

            let Some(node) = node_map.get(node_id.as_str()).copied() else {
                continue;
            };

            let display_name = if node.name.trim().is_empty() {
                node.node_type.as_str().to_string()
            } else {
                node.name.clone()
            };

            if node.disabled {
                let step = StepResult {
                    node_id: node.id.clone(),
                    node_type: node.node_type.as_str().to_string(),
                    node_name: display_name,
                    status: "skipped".to_string(),
                    branch: None,
                    attempts: 0,
                    duration_ms: 0,
                    detail: Some("Node disabled; passed input through".to_string()),
                    input: input_payload.clone(),
                    output: input_payload.clone(),
                };
                steps.push(step);
                last_output = input_payload.clone();
                if let Some(edges) = outgoing.get(node.id.as_str()) {
                    for edge in edges {
                        queue.push_back((edge.to.clone(), input_payload.clone()));
                    }
                }
                continue;
            }

            if let Some((ctx, exec_id)) = live {
                let _ = ctx.events_tx.send(LiveEvent {
                    event_type: "node_started".to_string(),
                    workflow_id: ctx.workflow_id,
                    execution_id: exec_id,
                    node_id: Some(node.id.clone()),
                    status: "running".to_string(),
                    step: None,
                });
            }

            let started = Instant::now();

            // Pinned mock data short-circuits execution deterministically for debugging
            if let Some(pinned) = &node.pinned_data {
                if !pinned.is_null() {
                    let output = pinned.clone();
                    node_outputs.insert(node.id.clone(), output.clone());
                    last_output = output.clone();
                    let step = StepResult {
                        node_id: node.id.clone(),
                        node_type: node.node_type.as_str().to_string(),
                        node_name: display_name,
                        status: "ok".to_string(),
                        branch: Some("pinned".to_string()),
                        attempts: 1,
                        duration_ms: 0,
                        detail: Some("Pinned mock data returned (live execution skipped)".to_string()),
                        input: input_payload,
                        output: output.clone(),
                    };
                    emit_node_finished(live, &step);
                    steps.push(step);
                    if let Some(edges) = outgoing.get(node.id.as_str()) {
                        for edge in edges {
                            queue.push_back((edge.to.clone(), output.clone()));
                        }
                    }
                    continue;
                }
            }

            // Human Approval / Resumable Wait node: saves pending approval checkpoint in Postgres
            if node.node_type == NodeType::WaitApproval {
                let title = interpolate_str(
                    node.config
                        .get("title")
                        .and_then(Value::as_str)
                        .unwrap_or("Approval Required"),
                    &input_payload,
                    &node_outputs,
                    vars,
                );
                let message = interpolate_str(
                    node.config
                        .get("message")
                        .and_then(Value::as_str)
                        .unwrap_or("Review payload before continuing downstream automation."),
                    &input_payload,
                    &node_outputs,
                    vars,
                );
                let next_targets: Vec<String> = outgoing
                    .get(node.id.as_str())
                    .map(|edges| edges.iter().map(|e| e.to.clone()).collect())
                    .unwrap_or_default();

                if let Some((ctx, exec_id)) = live {
                    let approval_id = Uuid::new_v4();
                    let checkpoint = json!({
                        "next_targets": next_targets,
                        "payload": input_payload,
                    });
                    let _ = sqlx::query(
                        r#"
                        INSERT INTO execution_approvals
                            (id, execution_id, workflow_id, workspace_id, node_id, title, message, status, payload, checkpoint)
                        VALUES ($1, $2, $3, $4, $5, $6, $7, 'pending', $8, $9)
                        "#,
                    )
                    .bind(approval_id)
                    .bind(exec_id)
                    .bind(ctx.workflow_id)
                    .bind(ctx.workspace_id)
                    .bind(&node.id)
                    .bind(&title)
                    .bind(&message)
                    .bind(&input_payload)
                    .bind(&checkpoint)
                    .execute(&ctx.db)
                    .await;
                    logs.push(format!("[approval] execution paused at node={} ({title})", node.id));
                }

                let step = StepResult {
                    node_id: node.id.clone(),
                    node_type: node.node_type.as_str().to_string(),
                    node_name: display_name,
                    status: "waiting_approval".to_string(),
                    branch: Some("pending".to_string()),
                    attempts: 1,
                    duration_ms: started.elapsed().as_millis() as u64,
                    detail: Some(format!("Paused awaiting human approval: {title}")),
                    input: input_payload.clone(),
                    output: json!({ "waiting_approval": true, "title": title, "payload": input_payload }),
                };
                emit_node_finished(live, &step);
                steps.push(step);

                return ExecutionSummary {
                    status: "waiting_approval".to_string(),
                    stopped_early: true,
                    stopped_at: Some(node.id.clone()),
                    error: None,
                    final_output: input_payload,
                    steps,
                    logs,
                };
            }

            // Special handling for LoopItems node: executes downstream "loop" edges per batch, then routes to "done"
            if node.node_type == NodeType::LoopItems {
                let loop_res = run_loop_items(
                    live,
                    http,
                    node,
                    &input_payload,
                    &outgoing,
                    &node_map,
                    &effective_connections,
                    vars,
                    &mut logs,
                )
                .await;

                match loop_res {
                    Ok((output, detail, loop_steps)) => {
                        steps.extend(loop_steps);
                        node_outputs.insert(node.id.clone(), output.clone());
                        last_output = output.clone();
                        let step = StepResult {
                            node_id: node.id.clone(),
                            node_type: node.node_type.as_str().to_string(),
                            node_name: display_name,
                            status: "ok".to_string(),
                            branch: Some("done".to_string()),
                            attempts: 1,
                            duration_ms: started.elapsed().as_millis() as u64,
                            detail: Some(detail),
                            input: input_payload,
                            output: output.clone(),
                        };
                        emit_node_finished(live, &step);
                        steps.push(step);

                        if let Some(edges) = outgoing.get(node.id.as_str()) {
                            for edge in edges.iter().filter(|e| e.from_port == "done") {
                                queue.push_back((edge.to.clone(), output.clone()));
                            }
                        }
                        continue;
                    }
                    Err(err_msg) => {
                        if node.continue_on_fail {
                            let err_out = json!({ "error": err_msg, "input": input_payload });
                            let step = StepResult {
                                node_id: node.id.clone(),
                                node_type: node.node_type.as_str().to_string(),
                                node_name: display_name,
                                status: "error".to_string(),
                                branch: Some("done".to_string()),
                                attempts: 1,
                                duration_ms: started.elapsed().as_millis() as u64,
                                detail: Some(format!("Continued on fail: {err_msg}")),
                                input: input_payload,
                                output: err_out.clone(),
                            };
                            emit_node_finished(live, &step);
                            steps.push(step);
                            last_output = err_out.clone();
                            if let Some(edges) = outgoing.get(node.id.as_str()) {
                                for edge in edges.iter().filter(|e| e.from_port == "done") {
                                    queue.push_back((edge.to.clone(), err_out.clone()));
                                }
                            }
                            continue;
                        }
                        let step = StepResult {
                            node_id: node.id.clone(),
                            node_type: node.node_type.as_str().to_string(),
                            node_name: display_name,
                            status: "error".to_string(),
                            branch: None,
                            attempts: 1,
                            duration_ms: started.elapsed().as_millis() as u64,
                            detail: Some(err_msg.clone()),
                            input: input_payload,
                            output: json!({ "error": err_msg }),
                        };
                        emit_node_finished(live, &step);
                        steps.push(step);
                        return ExecutionSummary {
                            status: "error".to_string(),
                            stopped_early: false,
                            stopped_at: Some(node.id.clone()),
                            error: Some(err_msg),
                            final_output: last_output,
                            steps,
                            logs,
                        };
                    }
                }
            }

            let max_attempts = if node.retry_on_fail {
                node.max_retries.clamp(1, 5) + 1
            } else {
                1
            };
            let retry_delay = node.retry_delay_ms.clamp(100, 5000);

            let mut attempt = 0u32;
            let mut outcome_res: Result<NodeOutcome, String> = Err("Not executed".to_string());
            while attempt < max_attempts {
                attempt += 1;
                outcome_res = execute_single_node(
                    live.map(|(c, _)| c),
                    http,
                    node,
                    &input_payload,
                    &node_outputs,
                    vars,
                    &mut logs,
                )
                .await;
                if outcome_res.is_ok() || attempt >= max_attempts {
                    break;
                }
                logs.push(format!(
                    "[retry] node={} attempt={}/{} retrying in {}ms",
                    node.id, attempt, max_attempts, retry_delay
                ));
                tokio::time::sleep(Duration::from_millis(retry_delay)).await;
            }

            match outcome_res {
                Ok(outcome) => {
                    let output = outcome.output;
                    let selected_port = outcome.port;
                    let branch_label = if selected_port == "main" {
                        None
                    } else {
                        Some(selected_port.clone())
                    };

                    node_outputs.insert(node.id.clone(), output.clone());
                    last_output = output.clone();

                    let next_edges: Vec<&&WorkflowConnection> = outgoing
                        .get(node.id.as_str())
                        .map(|edges| {
                            edges
                                .iter()
                                .filter(|e| e.from_port == selected_port)
                                .collect()
                        })
                        .unwrap_or_default();

                    let stopped_here = node.node_type == NodeType::IfCondition
                        && selected_port == "false"
                        && next_edges.is_empty()
                        && queue.is_empty();

                    let step = StepResult {
                        node_id: node.id.clone(),
                        node_type: node.node_type.as_str().to_string(),
                        node_name: display_name,
                        status: if stopped_here {
                            "stopped".to_string()
                        } else {
                            "ok".to_string()
                        },
                        branch: branch_label,
                        attempts: attempt,
                        duration_ms: started.elapsed().as_millis() as u64,
                        detail: outcome.detail,
                        input: input_payload,
                        output: output.clone(),
                    };
                    emit_node_finished(live, &step);
                    steps.push(step);

                    if stopped_here {
                        return ExecutionSummary {
                            status: "success".to_string(),
                            stopped_early: true,
                            stopped_at: Some(node.id.clone()),
                            error: None,
                            final_output: last_output,
                            steps,
                            logs,
                        };
                    }

                    for edge in next_edges {
                        queue.push_back((edge.to.clone(), output.clone()));
                    }
                }
                Err(err_msg) => {
                    logs.push(format!("[error] node={} {}", node.id, err_msg));
                    if node.continue_on_fail {
                        let err_out = json!({
                            "error": err_msg,
                            "input": input_payload,
                        });
                        node_outputs.insert(node.id.clone(), err_out.clone());
                        last_output = err_out.clone();
                        let step = StepResult {
                            node_id: node.id.clone(),
                            node_type: node.node_type.as_str().to_string(),
                            node_name: display_name,
                            status: "error".to_string(),
                            branch: Some("continue_on_fail".to_string()),
                            attempts: attempt,
                            duration_ms: started.elapsed().as_millis() as u64,
                            detail: Some(format!("Continued on fail: {err_msg}")),
                            input: input_payload,
                            output: err_out.clone(),
                        };
                        emit_node_finished(live, &step);
                        steps.push(step);

                        if let Some(edges) = outgoing.get(node.id.as_str()) {
                            for edge in edges {
                                queue.push_back((edge.to.clone(), err_out.clone()));
                            }
                        }
                        continue;
                    }

                    let step = StepResult {
                        node_id: node.id.clone(),
                        node_type: node.node_type.as_str().to_string(),
                        node_name: display_name,
                        status: "error".to_string(),
                        branch: None,
                        attempts: attempt,
                        duration_ms: started.elapsed().as_millis() as u64,
                        detail: Some(err_msg.clone()),
                        input: input_payload,
                        output: json!({ "error": err_msg }),
                    };
                    emit_node_finished(live, &step);
                    steps.push(step);

                    return ExecutionSummary {
                        status: "error".to_string(),
                        stopped_early: false,
                        stopped_at: Some(node.id.clone()),
                        error: Some(err_msg),
                        final_output: last_output,
                        steps,
                        logs,
                    };
                }
            }
        }

        ExecutionSummary {
            status: "success".to_string(),
            stopped_early: false,
            stopped_at: None,
            error: None,
            final_output: last_output,
            steps,
            logs,
        }
    })
}

fn emit_node_finished(live: Option<(&ExecutionContext, Uuid)>, step: &StepResult) {
    if let Some((ctx, exec_id)) = live {
        let _ = ctx.events_tx.send(LiveEvent {
            event_type: "node_finished".to_string(),
            workflow_id: ctx.workflow_id,
            execution_id: exec_id,
            node_id: Some(step.node_id.clone()),
            status: step.status.clone(),
            step: Some(step.clone()),
        });
    }
}

#[allow(clippy::too_many_arguments)]
async fn run_loop_items<'a>(
    live: Option<(&'a ExecutionContext, Uuid)>,
    http: &'a reqwest::Client,
    node: &'a WorkflowNode,
    payload: &Value,
    outgoing: &HashMap<&str, Vec<&WorkflowConnection>>,
    node_map: &HashMap<&str, &WorkflowNode>,
    all_connections: &[WorkflowConnection],
    vars: &'a HashMap<String, String>,
    logs: &mut Vec<String>,
) -> Result<(Value, String, Vec<StepResult>), String> {
    let items_path = node
        .config
        .get("items_path")
        .and_then(Value::as_str)
        .unwrap_or("items")
        .trim();
    let batch_size = node
        .config
        .get("batch_size")
        .and_then(Value::as_u64)
        .unwrap_or(1)
        .clamp(1, 50) as usize;

    let items: Vec<Value> = if items_path.is_empty() {
        match payload {
            Value::Array(arr) => arr.clone(),
            other => vec![other.clone()],
        }
    } else {
        match lookup_path(payload, items_path) {
            Some(Value::Array(arr)) => arr.clone(),
            Some(other) => vec![other.clone()],
            None => Vec::new(),
        }
    };

    let loop_start_ids: Vec<String> = outgoing
        .get(node.id.as_str())
        .map(|edges| {
            edges
                .iter()
                .filter(|e| e.from_port == "loop" || e.from_port == "main")
                .map(|e| e.to.clone())
                .collect()
        })
        .unwrap_or_default();

    let mut sub_nodes_owned: Vec<WorkflowNode> = Vec::new();
    let mut visited: HashSet<String> = HashSet::new();
    let mut bfs = VecDeque::from(loop_start_ids.clone());
    while let Some(id) = bfs.pop_front() {
        if id == node.id || !visited.insert(id.clone()) {
            continue;
        }
        if let Some(n) = node_map.get(id.as_str()) {
            sub_nodes_owned.push((*n).clone());
            if let Some(edges) = outgoing.get(id.as_str()) {
                for e in edges {
                    if e.to != node.id {
                        bfs.push_back(e.to.clone());
                    }
                }
            }
        }
    }
    let sub_conns: Vec<WorkflowConnection> = all_connections
        .iter()
        .filter(|c| visited.contains(&c.from) && visited.contains(&c.to))
        .cloned()
        .collect();

    let mut results = Vec::new();
    let mut sub_steps = Vec::new();

    for (batch_idx, chunk) in items.chunks(batch_size).take(MAX_LOOP_BATCHES).enumerate() {
        let batch_payload = if batch_size == 1 {
            json!({
                "item": chunk[0],
                "index": batch_idx,
                "parent": payload,
            })
        } else {
            json!({
                "batch": chunk,
                "index": batch_idx,
                "parent": payload,
            })
        };

        if sub_nodes_owned.is_empty() {
            results.push(batch_payload);
            continue;
        }

        let sub_summary = execute_workflow_graph(
            live,
            http,
            &sub_nodes_owned,
            &sub_conns,
            batch_payload,
            vars,
        )
        .await;
        logs.extend(sub_summary.logs);
        sub_steps.extend(sub_summary.steps);
        if sub_summary.status == "error" {
            return Err(sub_summary
                .error
                .unwrap_or_else(|| "Loop sub-branch failed".to_string()));
        }
        results.push(sub_summary.final_output);
    }

    let detail = format!("Processed {} item(s) in {} batch(es)", items.len(), results.len());
    Ok((
        json!({
            "count": items.len(),
            "batches": results.len(),
            "results": results,
            "items": items,
        }),
        detail,
        sub_steps,
    ))
}

struct NodeOutcome {
    output: Value,
    port: String,
    detail: Option<String>,
}

async fn execute_single_node(
    ctx: Option<&ExecutionContext>,
    http: &reqwest::Client,
    node: &WorkflowNode,
    payload: &Value,
    node_outputs: &HashMap<String, Value>,
    vars: &HashMap<String, String>,
    logs: &mut Vec<String>,
) -> Result<NodeOutcome, String> {
    match node.node_type {
        NodeType::WebhookTrigger
        | NodeType::ScheduleTrigger
        | NodeType::ManualTrigger
        | NodeType::EventTrigger => Ok(NodeOutcome {
            output: payload.clone(),
            port: "main".to_string(),
            detail: Some(format!("Triggered ({})", node.node_type.as_str())),
        }),
        NodeType::HttpRequest => {
            run_http_request(ctx, http, node, payload, node_outputs, vars).await
        }
        NodeType::SetJson => run_set_json(&node.config, payload, node_outputs, vars),
        NodeType::CodeTransform => run_code_transform(&node.config, payload, node_outputs, vars),
        NodeType::FilterSort => run_filter_sort(&node.config, payload),
        NodeType::SplitOut => run_split_out(&node.config, payload),
        NodeType::IfCondition => run_if_condition(&node.config, payload, node_outputs, vars),
        NodeType::Switch => run_switch(&node.config, payload, node_outputs, vars),
        NodeType::Merge => Ok(NodeOutcome {
            output: payload.clone(),
            port: "main".to_string(),
            detail: Some("Merged payload".to_string()),
        }),
        NodeType::LoopItems => Ok(NodeOutcome {
            output: payload.clone(),
            port: "done".to_string(),
            detail: Some("Loop complete".to_string()),
        }),
        NodeType::Delay => run_delay(&node.config, payload).await,
        NodeType::WaitApproval => Ok(NodeOutcome {
            output: payload.clone(),
            port: "main".to_string(),
            detail: Some("Approval passed".to_string()),
        }),
        NodeType::SubWorkflow => run_sub_workflow(ctx, &node.config, payload).await,
        NodeType::WebhookForward => {
            run_webhook_forward(ctx, http, node, payload, node_outputs, vars).await
        }
        NodeType::EmitEvent => run_emit_event(ctx, &node.config, payload, node_outputs, vars, logs).await,
        NodeType::DataTable => run_data_table(ctx, &node.config, payload, node_outputs, vars).await,
        NodeType::VectorMemory => {
            run_vector_memory(ctx, &node.config, payload, node_outputs, vars).await
        }
        NodeType::McpClient => {
            run_mcp_client(ctx, http, node, payload, node_outputs, vars).await
        }
        NodeType::IntegrationAction => {
            run_integration_action(ctx, http, node, payload, node_outputs, vars).await
        }
        NodeType::AiAgent => {
            run_ai_wrapper(ctx, node, payload, node_outputs, vars, true, logs).await
        }
        NodeType::LlmChat => {
            run_ai_wrapper(ctx, node, payload, node_outputs, vars, false, logs).await
        }
        NodeType::Log => run_log(&node.id, &node.config, payload, node_outputs, vars, logs),
    }
}

pub async fn resume_after_approval(
    ctx: &ExecutionContext,
    nodes: &[WorkflowNode],
    connections: &[WorkflowConnection],
    next_targets: &[String],
    payload: Value,
) -> ExecutionSummary {
    let vars = load_workspace_variables(&ctx.db, ctx.workspace_id).await;
    if next_targets.is_empty() {
        return ExecutionSummary {
            status: "success".to_string(),
            stopped_early: false,
            stopped_at: None,
            error: None,
            final_output: payload,
            steps: Vec::new(),
            logs: vec!["[approval] Approved; no further downstream nodes".to_string()],
        };
    }

    // Build a synthetic subset starting directly at approved targets using full graph
    let start_id = format!("__approved_resume_{}", Uuid::new_v4().simple());
    let mut resume_nodes = Vec::with_capacity(nodes.len() + 1);
    resume_nodes.push(WorkflowNode {
        id: start_id.clone(),
        node_type: NodeType::ManualTrigger,
        name: "Approval Resumed".to_string(),
        x: 0.0,
        y: 0.0,
        disabled: false,
        notes: String::new(),
        credential_id: None,
        retry_on_fail: false,
        max_retries: 0,
        retry_delay_ms: 0,
        continue_on_fail: false,
        pinned_data: None,
        config: json!({}),
    });
    for n in nodes {
        // Keep only non-trigger nodes or keep node IDs intact while connecting synthetic resume trigger
        let mut cloned = n.clone();
        if matches!(
            cloned.node_type,
            NodeType::WebhookTrigger
                | NodeType::ScheduleTrigger
                | NodeType::ManualTrigger
                | NodeType::EventTrigger
        ) {
            cloned.node_type = NodeType::Merge;
        }
        resume_nodes.push(cloned);
    }
    let mut resume_conns = connections.to_vec();
    for (idx, t) in next_targets.iter().enumerate() {
        resume_conns.push(WorkflowConnection {
            id: format!("resume-edge-{idx}"),
            from: start_id.clone(),
            from_port: "main".to_string(),
            to: t.clone(),
        });
    }

    execute_workflow_graph(None, &ctx.http, &resume_nodes, &resume_conns, payload, &vars).await
}

fn run_filter_sort(cfg: &Value, payload: &Value) -> Result<NodeOutcome, String> {
    let items_path = cfg
        .get("items_path")
        .and_then(Value::as_str)
        .unwrap_or("items")
        .trim();
    let filter_field = cfg
        .get("filter_field")
        .and_then(Value::as_str)
        .unwrap_or("")
        .trim();
    let filter_op = cfg
        .get("filter_operator")
        .and_then(Value::as_str)
        .unwrap_or("exists");
    let filter_val = cfg.get("filter_value").cloned().unwrap_or(Value::Null);
    let sort_field = cfg
        .get("sort_field")
        .and_then(Value::as_str)
        .unwrap_or("")
        .trim();
    let sort_dir = cfg
        .get("sort_direction")
        .and_then(Value::as_str)
        .unwrap_or("asc");
    let limit = cfg.get("limit").and_then(Value::as_u64).unwrap_or(500) as usize;

    let raw_items: Vec<Value> = if items_path.is_empty() {
        match payload {
            Value::Array(arr) => arr.clone(),
            other => vec![other.clone()],
        }
    } else {
        match lookup_path(payload, items_path) {
            Some(Value::Array(arr)) => arr.clone(),
            Some(other) => vec![other.clone()],
            None => Vec::new(),
        }
    };

    let mut filtered: Vec<Value> = raw_items
        .into_iter()
        .filter(|item| {
            if filter_field.is_empty() {
                return true;
            }
            let actual = lookup_path(item, filter_field);
            match filter_op {
                "equals" => actual.is_some_and(|v| values_equal(v, &filter_val)),
                "not_equals" => !actual.is_some_and(|v| values_equal(v, &filter_val)),
                "contains" => actual.is_some_and(|v| {
                    value_to_scalar_string(v)
                        .to_lowercase()
                        .contains(&value_to_scalar_string(&filter_val).to_lowercase())
                }),
                "greater_than" => {
                    compare_numbers(actual, &filter_val) == Some(std::cmp::Ordering::Greater)
                }
                "less_than" => {
                    compare_numbers(actual, &filter_val) == Some(std::cmp::Ordering::Less)
                }
                _ => actual.is_some_and(|v| !v.is_null()),
            }
        })
        .collect();

    if !sort_field.is_empty() {
        filtered.sort_by(|a, b| {
            let va = lookup_path(a, sort_field);
            let vb = lookup_path(b, sort_field);
            let ord = if let (Some(na), Some(nb)) = (
                va.and_then(|x| x.as_f64()),
                vb.and_then(|x| x.as_f64()),
            ) {
                na.partial_cmp(&nb).unwrap_or(std::cmp::Ordering::Equal)
            } else {
                let sa = va.map(value_to_scalar_string).unwrap_or_default();
                let sb = vb.map(value_to_scalar_string).unwrap_or_default();
                sa.cmp(&sb)
            };
            if sort_dir.eq_ignore_ascii_case("desc") {
                ord.reverse()
            } else {
                ord
            }
        });
    }

    filtered.truncate(limit);
    let count = filtered.len();
    Ok(NodeOutcome {
        output: json!({ "items": filtered, "count": count }),
        port: "main".to_string(),
        detail: Some(format!("Filtered/sorted -> {count} item(s)")),
    })
}

fn run_split_out(cfg: &Value, payload: &Value) -> Result<NodeOutcome, String> {
    let field_path = cfg
        .get("field_path")
        .and_then(Value::as_str)
        .unwrap_or("items")
        .trim();
    let items: Vec<Value> = match lookup_path(payload, field_path) {
        Some(Value::Array(arr)) => arr.clone(),
        Some(other) => vec![other.clone()],
        None => Vec::new(),
    };
    let count = items.len();
    Ok(NodeOutcome {
        output: json!({
            "items": items,
            "count": count,
            "first": items.first().cloned().unwrap_or(Value::Null),
        }),
        port: "main".to_string(),
        detail: Some(format!("Split out {count} item(s) from '{field_path}'")),
    })
}

async fn run_sub_workflow(
    ctx: Option<&ExecutionContext>,
    cfg: &Value,
    payload: &Value,
) -> Result<NodeOutcome, String> {
    let ctx = ctx.ok_or_else(|| "Sub-Workflow requires live database context".to_string())?;
    let wf_str = cfg
        .get("workflow_id")
        .and_then(Value::as_str)
        .unwrap_or("")
        .trim();
    let target_id = Uuid::parse_str(wf_str)
        .map_err(|_| format!("Invalid target workflow_id '{wf_str}'"))?;

    let depth = payload
        .get("__sub_depth")
        .and_then(Value::as_u64)
        .unwrap_or(0);
    if depth >= 4 {
        return Err("Sub-workflow recursion depth limit (4) reached".to_string());
    }

    let row: Option<(Value, Value)> = sqlx::query_as(
        "SELECT nodes, connections FROM workflows WHERE id = $1 AND workspace_id = $2",
    )
    .bind(target_id)
    .bind(ctx.workspace_id)
    .fetch_optional(&ctx.db)
    .await
    .map_err(|e| format!("Failed loading sub-workflow: {e}"))?;

    let Some((nodes_val, conns_val)) = row else {
        return Err(format!("Sub-workflow {target_id} not found in workspace"));
    };

    let sub_nodes: Vec<WorkflowNode> =
        serde_json::from_value(nodes_val).map_err(|e| format!("Invalid sub-workflow nodes: {e}"))?;
    let sub_conns: Vec<WorkflowConnection> =
        serde_json::from_value(conns_val).map_err(|e| format!("Invalid sub-workflow edges: {e}"))?;

    let mut sub_input = payload.clone();
    if let Some(obj) = sub_input.as_object_mut() {
        obj.insert("__sub_depth".to_string(), json!(depth + 1));
    }

    let vars = load_workspace_variables(&ctx.db, ctx.workspace_id).await;
    let summary = execute_workflow_graph(
        Some((ctx, Uuid::new_v4())),
        &ctx.http,
        &sub_nodes,
        &sub_conns,
        sub_input,
        &vars,
    )
    .await;

    if summary.status == "error" {
        return Err(summary
            .error
            .unwrap_or_else(|| "Sub-workflow failed".to_string()));
    }

    Ok(NodeOutcome {
        output: summary.final_output,
        port: "main".to_string(),
        detail: Some(format!(
            "Sub-workflow {target_id} finished ({} step(s))",
            summary.steps.len()
        )),
    })
}

fn tokenize_sparse(text: &str) -> HashMap<String, f64> {
    let mut counts: HashMap<String, f64> = HashMap::new();
    let mut total = 0.0;
    for raw in text
        .to_lowercase()
        .split(|c: char| !c.is_alphanumeric())
        .filter(|w| w.len() >= 2)
    {
        *counts.entry(raw.to_string()).or_insert(0.0) += 1.0;
        total += 1.0;
    }
    if total > 0.0 {
        for v in counts.values_mut() {
            *v /= total;
        }
    }
    counts
}

fn sparse_cosine(a: &HashMap<String, f64>, b: &HashMap<String, f64>) -> f64 {
    let mut dot = 0.0;
    let mut norm_a = 0.0;
    let mut norm_b = 0.0;
    for (k, va) in a {
        norm_a += va * va;
        if let Some(vb) = b.get(k) {
            dot += va * vb;
        }
    }
    for vb in b.values() {
        norm_b += vb * vb;
    }
    if norm_a == 0.0 || norm_b == 0.0 {
        0.0
    } else {
        dot / (norm_a.sqrt() * norm_b.sqrt())
    }
}

async fn run_vector_memory(
    ctx: Option<&ExecutionContext>,
    cfg: &Value,
    payload: &Value,
    node_outputs: &HashMap<String, Value>,
    vars: &HashMap<String, String>,
) -> Result<NodeOutcome, String> {
    let ctx = ctx.ok_or_else(|| "Vector Memory node requires live database context".to_string())?;
    let operation = cfg
        .get("operation")
        .and_then(Value::as_str)
        .unwrap_or("query");
    let namespace = interpolate_str(
        cfg.get("namespace")
            .and_then(Value::as_str)
            .unwrap_or("default"),
        payload,
        node_outputs,
        vars,
    );

    match operation {
        "upsert" => {
            let content = interpolate_str(
                cfg.get("text")
                    .and_then(Value::as_str)
                    .unwrap_or("{{text}}"),
                payload,
                node_outputs,
                vars,
            );
            let doc_key = interpolate_str(
                cfg.get("doc_key")
                    .and_then(Value::as_str)
                    .unwrap_or("doc-{{$uuid}}"),
                payload,
                node_outputs,
                vars,
            );
            let tokens = tokenize_sparse(&content);
            let id = Uuid::new_v4();
            sqlx::query(
                r#"
                INSERT INTO vector_documents (id, workspace_id, namespace, doc_key, content, metadata, tokens)
                VALUES ($1, $2, $3, $4, $5, $6, $7)
                "#,
            )
            .bind(id)
            .bind(ctx.workspace_id)
            .bind(&namespace)
            .bind(&doc_key)
            .bind(&content)
            .bind(payload)
            .bind(json!(tokens))
            .execute(&ctx.db)
            .await
            .map_err(|e| format!("Failed indexing vector document: {e}"))?;

            Ok(NodeOutcome {
                output: json!({ "indexed": true, "id": id, "namespace": namespace, "doc_key": doc_key }),
                port: "main".to_string(),
                detail: Some(format!("Indexed document '{doc_key}' in '{namespace}'")),
            })
        }
        "clear" => {
            let res = sqlx::query(
                "DELETE FROM vector_documents WHERE workspace_id = $1 AND namespace = $2",
            )
            .bind(ctx.workspace_id)
            .bind(&namespace)
            .execute(&ctx.db)
            .await
            .map_err(|e| format!("Failed clearing namespace: {e}"))?;
            Ok(NodeOutcome {
                output: json!({ "cleared": res.rows_affected(), "namespace": namespace }),
                port: "main".to_string(),
                detail: Some(format!("Cleared {} document(s)", res.rows_affected())),
            })
        }
        _ => {
            let query_text = interpolate_str(
                cfg.get("query")
                    .and_then(Value::as_str)
                    .unwrap_or("{{query}}"),
                payload,
                node_outputs,
                vars,
            );
            let top_k = cfg.get("top_k").and_then(Value::as_u64).unwrap_or(4).clamp(1, 20) as usize;
            let q_tokens = tokenize_sparse(&query_text);

            let rows: Vec<(Uuid, String, String, Value, Value)> = sqlx::query_as(
                r#"
                SELECT id, doc_key, content, metadata, tokens
                FROM vector_documents
                WHERE workspace_id = $1 AND namespace = $2
                ORDER BY created_at DESC
                LIMIT 400
                "#,
            )
            .bind(ctx.workspace_id)
            .bind(&namespace)
            .fetch_all(&ctx.db)
            .await
            .map_err(|e| format!("Failed querying vector memory: {e}"))?;

            let mut scored: Vec<(f64, Value)> = rows
                .into_iter()
                .map(|(id, doc_key, content, metadata, tok_val)| {
                    let doc_toks: HashMap<String, f64> =
                        serde_json::from_value(tok_val).unwrap_or_default();
                    let score = sparse_cosine(&q_tokens, &doc_toks);
                    (
                        score,
                        json!({
                            "id": id,
                            "doc_key": doc_key,
                            "score": (score * 1000.0).round() / 1000.0,
                            "content": content,
                            "metadata": metadata,
                        }),
                    )
                })
                .collect();

            scored.sort_by(|a, b| b.0.partial_cmp(&a.0).unwrap_or(std::cmp::Ordering::Equal));
            let matches: Vec<Value> = scored.into_iter().take(top_k).map(|(_, v)| v).collect();
            let context_text = matches
                .iter()
                .filter_map(|m| m.get("content").and_then(Value::as_str))
                .collect::<Vec<_>>()
                .join("\n---\n");

            Ok(NodeOutcome {
                output: json!({
                    "namespace": namespace,
                    "query": query_text,
                    "matches": matches,
                    "context": context_text,
                }),
                port: "main".to_string(),
                detail: Some(format!("Retrieved top {} vector match(es)", top_k)),
            })
        }
    }
}

async fn run_mcp_client(
    ctx: Option<&ExecutionContext>,
    http: &reqwest::Client,
    node: &WorkflowNode,
    payload: &Value,
    node_outputs: &HashMap<String, Value>,
    vars: &HashMap<String, String>,
) -> Result<NodeOutcome, String> {
    let cfg = &node.config;
    let endpoint = interpolate_str(
        cfg.get("server_url")
            .and_then(Value::as_str)
            .unwrap_or(""),
        payload,
        node_outputs,
        vars,
    );
    validate_http_url(&endpoint)?;

    let method_name = cfg
        .get("rpc_method")
        .and_then(Value::as_str)
        .unwrap_or("tools/call");
    let tool_name = interpolate_str(
        cfg.get("tool_name")
            .and_then(Value::as_str)
            .unwrap_or(""),
        payload,
        node_outputs,
        vars,
    );
    let args = match cfg.get("arguments") {
        Some(v) if !v.is_null() => interpolate_value(v, payload, node_outputs, vars),
        _ => payload.clone(),
    };

    let rpc_params = if method_name == "tools/call" {
        json!({ "name": tool_name, "arguments": args })
    } else {
        json!({})
    };

    let mut headers = HeaderMap::new();
    if let (Some(ctx), Some(cred_id)) = (ctx, node.credential_id) {
        if let Ok(Some((_, val))) = load_credential_map(&ctx.db, ctx.workspace_id, Some(cred_id)).await {
            let map = credential_value_to_map(&val);
            if let Some(tok) = map.get("api_key").or_else(|| map.get("token")) {
                if let Ok(hv) = HeaderValue::from_str(&format!("Bearer {}", tok.trim())) {
                    headers.insert(HeaderName::from_static("authorization"), hv);
                }
            }
        }
    }

    let body = json!({
        "jsonrpc": "2.0",
        "id": Uuid::new_v4().to_string(),
        "method": method_name,
        "params": rpc_params,
    });

    let resp = http
        .post(&endpoint)
        .headers(headers)
        .json(&body)
        .timeout(Duration::from_secs(20))
        .send()
        .await
        .map_err(|e| format!("MCP request failed: {e}"))?;
    let status = resp.status();
    let parsed: Value = resp
        .json()
        .await
        .map_err(|e| format!("Invalid MCP JSON-RPC response: {e}"))?;

    if !status.is_success() {
        return Err(format!("MCP server returned HTTP {}", status.as_u16()));
    }
    if let Some(err) = parsed.get("error") {
        return Err(format!("MCP JSON-RPC error: {err}"));
    }

    Ok(NodeOutcome {
        output: parsed.get("result").cloned().unwrap_or(parsed),
        port: "main".to_string(),
        detail: Some(format!("MCP {method_name} succeeded")),
    })
}

fn credential_value_to_map(val: &Value) -> HashMap<String, String> {
    let mut map = HashMap::new();
    if let Value::Object(obj) = val {
        for (k, v) in obj {
            map.insert(k.clone(), value_to_scalar_string(v));
        }
    }
    map
}

async fn run_integration_action(
    ctx: Option<&ExecutionContext>,
    http: &reqwest::Client,
    node: &WorkflowNode,
    payload: &Value,
    node_outputs: &HashMap<String, Value>,
    vars: &HashMap<String, String>,
) -> Result<NodeOutcome, String> {
    let ctx = ctx.ok_or_else(|| "Integration node requires live database context".to_string())?;
    let cfg = &node.config;
    let integration_id = cfg
        .get("integration_id")
        .and_then(Value::as_str)
        .unwrap_or("slack");
    let operation_id = cfg
        .get("operation_id")
        .and_then(Value::as_str)
        .unwrap_or("post_message");

    let cred = match load_credential_map(&ctx.db, ctx.workspace_id, node.credential_id).await? {
        Some((_, val)) => credential_value_to_map(&val),
        None => HashMap::new(),
    };

    let custom_body = cfg
        .get("body")
        .map(|b| interpolate_value(b, payload, node_outputs, vars));
    let path_params = cfg
        .get("params")
        .map(|p| interpolate_value(p, payload, node_outputs, vars))
        .unwrap_or_else(|| json!({}));

    let result = crate::integrations::execute_integration_operation(
        http,
        integration_id,
        operation_id,
        &cred,
        payload,
        custom_body.as_ref(),
        &path_params,
    )
    .await?;

    Ok(NodeOutcome {
        output: result,
        port: "main".to_string(),
        detail: Some(format!("Executed {integration_id}.{operation_id}")),
    })
}

async fn run_ai_wrapper(
    ctx: Option<&ExecutionContext>,
    node: &WorkflowNode,
    payload: &Value,
    node_outputs: &HashMap<String, Value>,
    vars: &HashMap<String, String>,
    enable_tools: bool,
    logs: &mut Vec<String>,
) -> Result<NodeOutcome, String> {
    let ctx = ctx.ok_or_else(|| "AI node requires live database context".to_string())?;
    let http = &ctx.http;
    let cfg = &node.config;

    let provider = cfg
        .get("provider")
        .and_then(Value::as_str)
        .unwrap_or("openai")
        .to_string();
    let model = cfg
        .get("model")
        .and_then(Value::as_str)
        .unwrap_or("")
        .to_string();
    let base_url = cfg
        .get("base_url")
        .and_then(Value::as_str)
        .map(|s| interpolate_str(s, payload, node_outputs, vars));
    let api_key = cfg
        .get("api_key")
        .and_then(Value::as_str)
        .map(|s| interpolate_str(s, payload, node_outputs, vars));
    let system_prompt = interpolate_str(
        cfg.get("system_prompt")
            .and_then(Value::as_str)
            .unwrap_or("You are a helpful workflow assistant."),
        payload,
        node_outputs,
        vars,
    );
    let raw_prompt = cfg
        .get("prompt")
        .and_then(Value::as_str)
        .unwrap_or("{{message}}");
    let mut user_prompt = interpolate_str(raw_prompt, payload, node_outputs, vars);
    if user_prompt.trim().is_empty() {
        user_prompt = serde_json::to_string(payload).unwrap_or_default();
    }
    let temperature = cfg
        .get("temperature")
        .and_then(Value::as_f64)
        .unwrap_or(0.2);
    let session_key = cfg
        .get("session_key")
        .and_then(Value::as_str)
        .map(|s| interpolate_str(s, payload, node_outputs, vars))
        .filter(|s| !s.trim().is_empty());
    let memory_window = cfg
        .get("memory_window")
        .and_then(Value::as_i64)
        .unwrap_or(10);
    let tools: Vec<String> = cfg
        .get("tools")
        .and_then(Value::as_array)
        .map(|arr| {
            arr.iter()
                .filter_map(Value::as_str)
                .map(ToString::to_string)
                .collect()
        })
        .unwrap_or_default();

    let (output, ai_logs) = run_ai_node(
        &ctx.db,
        http,
        ctx.workspace_id,
        node.credential_id,
        AiCallParams {
            provider: provider.clone(),
            model,
            base_url,
            api_key,
            system_prompt,
            user_prompt,
            temperature,
            session_key,
            memory_window,
            tools,
        },
        enable_tools,
    )
    .await?;

    logs.extend(ai_logs);
    Ok(NodeOutcome {
        detail: Some(format!("AI ({provider}) completed")),
        output,
        port: "main".to_string(),
    })
}

async fn run_data_table(
    ctx: Option<&ExecutionContext>,
    config: &Value,
    payload: &Value,
    node_outputs: &HashMap<String, Value>,
    vars: &HashMap<String, String>,
) -> Result<NodeOutcome, String> {
    let ctx = ctx.ok_or_else(|| "data_table node requires database context".to_string())?;
    let table_name = interpolate_str(
        config
            .get("table_name")
            .and_then(Value::as_str)
            .ok_or_else(|| "data_table requires 'table_name'".to_string())?,
        payload,
        node_outputs,
        vars,
    );
    let operation = config
        .get("operation")
        .and_then(Value::as_str)
        .unwrap_or("list")
        .trim()
        .to_lowercase();

    let table_id: Option<Uuid> = sqlx::query_as::<_, (Uuid,)>(
        "SELECT id FROM data_tables WHERE workspace_id = $1 AND LOWER(name) = LOWER($2)",
    )
    .bind(ctx.workspace_id)
    .bind(table_name.trim())
    .fetch_optional(&ctx.db)
    .await
    .map_err(|e| e.to_string())?
    .map(|r| r.0);

    let table_id = match table_id {
        Some(id) => id,
        None if operation == "insert" => {
            let new_id = Uuid::new_v4();
            sqlx::query(
                "INSERT INTO data_tables (id, workspace_id, name, columns) VALUES ($1, $2, $3, '[]'::jsonb)",
            )
            .bind(new_id)
            .bind(ctx.workspace_id)
            .bind(table_name.trim())
            .execute(&ctx.db)
            .await
            .map_err(|e| e.to_string())?;
            new_id
        }
        None => return Err(format!("Data table '{table_name}' not found")),
    };

    match operation.as_str() {
        "insert" => {
            let row_cfg = config.get("row").cloned().unwrap_or_else(|| payload.clone());
            let row_val = interpolate_value(&row_cfg, payload, node_outputs, vars);
            let row_id = Uuid::new_v4();
            sqlx::query("INSERT INTO data_rows (id, table_id, data) VALUES ($1, $2, $3)")
                .bind(row_id)
                .bind(table_id)
                .bind(&row_val)
                .execute(&ctx.db)
                .await
                .map_err(|e| e.to_string())?;
            Ok(NodeOutcome {
                output: json!({ "inserted": true, "id": row_id, "table": table_name, "data": row_val }),
                port: "main".to_string(),
                detail: Some(format!("Inserted row into '{table_name}'")),
            })
        }
        "list" | "find" => {
            let limit = config.get("limit").and_then(Value::as_i64).unwrap_or(50).clamp(1, 200);
            let rows: Vec<(Uuid, Value)> = sqlx::query_as(
                "SELECT id, data FROM data_rows WHERE table_id = $1 ORDER BY created_at DESC LIMIT $2",
            )
            .bind(table_id)
            .bind(limit)
            .fetch_all(&ctx.db)
            .await
            .map_err(|e| e.to_string())?;

            let filter_field = config
                .get("filter_field")
                .and_then(Value::as_str)
                .map(str::trim)
                .unwrap_or("");
            let filter_val = config
                .get("filter_value")
                .map(|v| interpolate_value(v, payload, node_outputs, vars));

            let matched: Vec<Value> = rows
                .into_iter()
                .filter(|(_, data)| {
                    if operation == "list" || filter_field.is_empty() {
                        return true;
                    }
                    let actual = lookup_path(data, filter_field);
                    match (&actual, &filter_val) {
                        (Some(a), Some(b)) => values_equal(a, b),
                        _ => false,
                    }
                })
                .map(|(id, data)| json!({ "id": id, "data": data }))
                .collect();

            let count = matched.len();
            Ok(NodeOutcome {
                output: json!({ "table": table_name, "count": count, "rows": matched }),
                port: "main".to_string(),
                detail: Some(format!("Fetched {count} row(s) from '{table_name}'")),
            })
        }
        "delete" => {
            let row_id_str = interpolate_str(
                config.get("row_id").and_then(Value::as_str).unwrap_or(""),
                payload,
                node_outputs,
                vars,
            );
            let row_id = Uuid::parse_str(row_id_str.trim())
                .map_err(|_| "data_table delete requires a valid UUID 'row_id'".to_string())?;
            let res = sqlx::query("DELETE FROM data_rows WHERE id = $1 AND table_id = $2")
                .bind(row_id)
                .bind(table_id)
                .execute(&ctx.db)
                .await
                .map_err(|e| e.to_string())?;
            Ok(NodeOutcome {
                output: json!({ "deleted": res.rows_affected() > 0, "id": row_id }),
                port: "main".to_string(),
                detail: Some(format!("Deleted {} row(s)", res.rows_affected())),
            })
        }
        other => Err(format!("Unsupported data_table operation '{other}'")),
    }
}

async fn run_emit_event(
    ctx: Option<&ExecutionContext>,
    config: &Value,
    payload: &Value,
    node_outputs: &HashMap<String, Value>,
    vars: &HashMap<String, String>,
    logs: &mut Vec<String>,
) -> Result<NodeOutcome, String> {
    let event_name = interpolate_str(
        config
            .get("event_name")
            .and_then(Value::as_str)
            .ok_or_else(|| "emit_event requires 'event_name'".to_string())?,
        payload,
        node_outputs,
        vars,
    );
    let event_name = event_name.trim().to_string();
    let mut triggered_count = 0usize;

    if let Some(ctx) = ctx {
        let rows: Vec<(Uuid, Value, Value)> = sqlx::query_as(
            "SELECT id, nodes, connections FROM workflows WHERE workspace_id = $1 AND active = TRUE AND id <> $2",
        )
        .bind(ctx.workspace_id)
        .bind(ctx.workflow_id)
        .fetch_all(&ctx.db)
        .await
        .map_err(|e| e.to_string())?;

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
                && crate::billing::enforce_execution_entitlement(&ctx.db, ctx.workspace_id, &nodes)
                    .await
                    .is_ok()
            {
                triggered_count += 1;
                let _ = crate::billing::increment_execution_usage(&ctx.db, ctx.workspace_id, 0).await;
                let sub_ctx = ExecutionContext {
                    db: ctx.db.clone(),
                    http: ctx.http.clone(),
                    workspace_id: ctx.workspace_id,
                    workflow_id: wf_id,
                    events_tx: ctx.events_tx.clone(),
                };
                let ev_payload = json!({
                    "event": event_name,
                    "source_workflow_id": ctx.workflow_id,
                    "data": payload,
                });
                tokio::spawn(async move {
                    let _ = execute_and_record_workflow(
                        &sub_ctx,
                        &nodes,
                        &conns,
                        ev_payload,
                        "event",
                        0,
                    )
                    .await;
                });
            }
        }
    }

    logs.push(format!(
        "[event] emitted '{event_name}' -> triggered {triggered_count} workflow(s)"
    ));

    Ok(NodeOutcome {
        output: json!({
            "event": event_name,
            "triggered_workflows": triggered_count,
            "payload": payload,
        }),
        port: "main".to_string(),
        detail: Some(format!("Emitted '{event_name}' ({triggered_count} listener(s))")),
    })
}

async fn run_http_request(
    ctx: Option<&ExecutionContext>,
    http: &reqwest::Client,
    node: &WorkflowNode,
    payload: &Value,
    node_outputs: &HashMap<String, Value>,
    vars: &HashMap<String, String>,
) -> Result<NodeOutcome, String> {
    let config = &node.config;
    let method_str = config
        .get("method")
        .and_then(Value::as_str)
        .unwrap_or("GET")
        .trim()
        .to_uppercase();

    let raw_url = config
        .get("url")
        .and_then(Value::as_str)
        .ok_or_else(|| "http_request requires a 'url' field".to_string())?;
    let url = interpolate_str(raw_url, payload, node_outputs, vars)
        .trim()
        .to_string();
    validate_http_url(&url)?;

    let mut req = match method_str.as_str() {
        "GET" => http.get(&url),
        "POST" => http.post(&url),
        "PUT" => http.put(&url),
        "PATCH" => http.patch(&url),
        "DELETE" => http.delete(&url),
        other => {
            return Err(format!(
                "Unsupported HTTP method '{other}' (allowed: GET, POST, PUT, PATCH, DELETE)"
            ))
        }
    };

    let mut headers = build_headers(config.get("headers"), payload, node_outputs, vars)?;
    if let Some(ctx) = ctx {
        req = apply_http_credential(req, &mut headers, &ctx.db, ctx.workspace_id, node.credential_id).await?;
    }
    if !headers.is_empty() {
        req = req.headers(headers);
    }

    if matches!(method_str.as_str(), "POST" | "PUT" | "PATCH") {
        if let Some(body_cfg) = config.get("body") {
            if !body_cfg.is_null() {
                let interpolated = interpolate_value(body_cfg, payload, node_outputs, vars);
                match interpolated {
                    Value::String(s) => {
                        let trimmed = s.trim();
                        if !trimmed.is_empty() {
                            if let Ok(parsed_json) = serde_json::from_str::<Value>(trimmed) {
                                req = req.json(&parsed_json);
                            } else {
                                req = req.body(s);
                            }
                        }
                    }
                    other => {
                        req = req.json(&other);
                    }
                }
            }
        }
    }

    let response = req
        .send()
        .await
        .map_err(|e| format!("HTTP request failed: {e}"))?;
    let status = response.status();
    let text = response
        .text()
        .await
        .map_err(|e| format!("Failed reading HTTP response body: {e}"))?;

    if !status.is_success() {
        return Err(format!(
            "HTTP {} from {}: {}",
            status.as_u16(),
            url,
            truncate_str(&text, 400)
        ));
    }

    let output = if text.trim().is_empty() {
        json!({ "status": status.as_u16() })
    } else if let Ok(parsed) = serde_json::from_str::<Value>(&text) {
        parsed
    } else {
        json!({ "status": status.as_u16(), "body": text })
    };

    Ok(NodeOutcome {
        output,
        port: "main".to_string(),
        detail: Some(format!("{method_str} {url} -> {}", status.as_u16())),
    })
}

async fn apply_http_credential(
    mut req: reqwest::RequestBuilder,
    headers: &mut HeaderMap,
    db: &PgPool,
    workspace_id: Uuid,
    credential_id: Option<Uuid>,
) -> Result<reqwest::RequestBuilder, String> {
    let Some((cred_type, creds)) = load_credential_map(db, workspace_id, credential_id).await?
    else {
        return Ok(req);
    };

    match cred_type.as_str() {
        "http_bearer" => {
            if let Some(tok) = creds.get("token").and_then(Value::as_str) {
                req = req.bearer_auth(tok);
            }
        }
        "http_basic" => {
            let user = creds.get("username").and_then(Value::as_str).unwrap_or("");
            let pass = creds.get("password").and_then(Value::as_str);
            req = req.basic_auth(user, pass);
        }
        "api_key" | "webhook_secret" => {
            let hdr = creds
                .get("headerName")
                .and_then(Value::as_str)
                .unwrap_or("x-api-key");
            let val = creds
                .get("apiKey")
                .or_else(|| creds.get("secret"))
                .and_then(Value::as_str)
                .unwrap_or("");
            if let (Ok(hn), Ok(hv)) = (
                HeaderName::from_bytes(hdr.as_bytes()),
                HeaderValue::from_str(val),
            ) {
                headers.insert(hn, hv);
            }
        }
        _ => {}
    }
    Ok(req)
}

fn run_set_json(
    config: &Value,
    payload: &Value,
    node_outputs: &HashMap<String, Value>,
    vars: &HashMap<String, String>,
) -> Result<NodeOutcome, String> {
    let raw_fields = config
        .get("fields")
        .ok_or_else(|| "set_json requires a 'fields' JSON object".to_string())?;

    let mode = config
        .get("mode")
        .and_then(Value::as_str)
        .unwrap_or("merge")
        .trim()
        .to_lowercase();

    let interpolated = interpolate_value(raw_fields, payload, node_outputs, vars);
    let updates = interpolated
        .as_object()
        .ok_or_else(|| "set_json 'fields' must be a JSON object".to_string())?;

    let updated_count = updates.len();
    let mut map = if mode == "replace" {
        Map::new()
    } else {
        match payload {
            Value::Object(existing) => existing.clone(),
            Value::Null => Map::new(),
            other => {
                let mut m = Map::new();
                m.insert("input".to_string(), other.clone());
                m
            }
        }
    };

    for (k, v) in updates {
        map.insert(k.clone(), v.clone());
    }

    Ok(NodeOutcome {
        output: Value::Object(map),
        port: "main".to_string(),
        detail: Some(format!("{mode} {updated_count} field(s)")),
    })
}

fn run_code_transform(
    config: &Value,
    payload: &Value,
    node_outputs: &HashMap<String, Value>,
    vars: &HashMap<String, String>,
) -> Result<NodeOutcome, String> {
    let op = config
        .get("operation")
        .and_then(Value::as_str)
        .unwrap_or("pick")
        .trim()
        .to_lowercase();

    match op.as_str() {
        "pick" => {
            let keys: Vec<String> = config
                .get("keys")
                .and_then(Value::as_array)
                .map(|a| a.iter().filter_map(Value::as_str).map(ToString::to_string).collect())
                .unwrap_or_default();
            let mut out = Map::new();
            for k in &keys {
                if let Some(v) = lookup_path(payload, k) {
                    out.insert(k.clone(), v.clone());
                }
            }
            Ok(NodeOutcome {
                output: Value::Object(out),
                port: "main".to_string(),
                detail: Some(format!("Picked {} key(s)", keys.len())),
            })
        }
        "omit" => {
            let keys: HashSet<String> = config
                .get("keys")
                .and_then(Value::as_array)
                .map(|a| a.iter().filter_map(Value::as_str).map(ToString::to_string).collect())
                .unwrap_or_default();
            let mut out = payload.as_object().cloned().unwrap_or_default();
            for k in &keys {
                out.remove(k);
            }
            Ok(NodeOutcome {
                output: Value::Object(out),
                port: "main".to_string(),
                detail: Some(format!("Omitted {} key(s)", keys.len())),
            })
        }
        "template" => {
            let tpl = config.get("template").cloned().unwrap_or_else(|| json!({}));
            let out = interpolate_value(&tpl, payload, node_outputs, vars);
            Ok(NodeOutcome {
                output: out,
                port: "main".to_string(),
                detail: Some("Rendered JSON template".to_string()),
            })
        }
        "filter_array" => {
            let array_path = config.get("array_path").and_then(Value::as_str).unwrap_or("items");
            let field = config.get("field").and_then(Value::as_str).unwrap_or("");
            let expected = config
                .get("value")
                .map(|v| interpolate_value(v, payload, node_outputs, vars))
                .unwrap_or(Value::Null);
            let arr = lookup_path(payload, array_path)
                .and_then(Value::as_array)
                .cloned()
                .unwrap_or_default();
            let filtered: Vec<Value> = arr
                .into_iter()
                .filter(|item| {
                    if field.is_empty() {
                        values_equal(item, &expected)
                    } else {
                        lookup_path(item, field).is_some_and(|v| values_equal(v, &expected))
                    }
                })
                .collect();
            let count = filtered.len();
            Ok(NodeOutcome {
                output: json!({ "items": filtered, "count": count }),
                port: "main".to_string(),
                detail: Some(format!("Filtered to {count} item(s)")),
            })
        }
        other => Err(format!("Unsupported code_transform operation '{other}'")),
    }
}

fn run_if_condition(
    config: &Value,
    payload: &Value,
    node_outputs: &HashMap<String, Value>,
    vars: &HashMap<String, String>,
) -> Result<NodeOutcome, String> {
    let field = config
        .get("field")
        .and_then(Value::as_str)
        .map(str::trim)
        .filter(|s| !s.is_empty())
        .ok_or_else(|| "if_condition requires a non-empty 'field'".to_string())?;

    let operator = config
        .get("operator")
        .and_then(Value::as_str)
        .unwrap_or("equals")
        .trim()
        .to_lowercase();

    let expected = config
        .get("value")
        .map(|v| interpolate_value(v, payload, node_outputs, vars))
        .unwrap_or(Value::Null);

    let actual = resolve_expression_path(field, payload, node_outputs, vars);

    let matched = match operator.as_str() {
        "exists" => actual.is_some_and(|v| !v.is_null()),
        "not_exists" => actual.is_none_or(|v| v.is_null()),
        "equals" => actual.as_ref().is_some_and(|v| values_equal(v, &expected)),
        "not_equals" => !actual.as_ref().is_some_and(|v| values_equal(v, &expected)),
        "gt" => compare_numbers(actual.as_ref(), &expected).is_some_and(|ord| ord.is_gt()),
        "lt" => compare_numbers(actual.as_ref(), &expected).is_some_and(|ord| ord.is_lt()),
        "contains" => match actual.as_ref() {
            Some(Value::String(haystack)) => {
                let needle = value_to_scalar_string(&expected);
                haystack.contains(&needle)
            }
            Some(Value::Array(items)) => items.iter().any(|item| values_equal(item, &expected)),
            _ => false,
        },
        other => return Err(format!("Unsupported if_condition operator '{other}'")),
    };

    let port = if matched { "true" } else { "false" }.to_string();
    Ok(NodeOutcome {
        output: payload.clone(),
        detail: Some(format!("'{field} {operator}' -> {port}")),
        port,
    })
}

fn run_switch(
    config: &Value,
    payload: &Value,
    node_outputs: &HashMap<String, Value>,
    vars: &HashMap<String, String>,
) -> Result<NodeOutcome, String> {
    let field = config
        .get("field")
        .and_then(Value::as_str)
        .map(str::trim)
        .filter(|s| !s.is_empty())
        .ok_or_else(|| "switch requires a non-empty 'field'".to_string())?;

    let actual = resolve_expression_path(field, payload, node_outputs, vars);
    let cases = config
        .get("cases")
        .and_then(Value::as_array)
        .cloned()
        .unwrap_or_default();

    let mut matched_port = "default".to_string();
    for (idx, case_val) in cases.iter().enumerate() {
        let expected = case_val.get("value").unwrap_or(case_val);
        let expected_interp = interpolate_value(expected, payload, node_outputs, vars);
        if actual.as_ref().is_some_and(|v| values_equal(v, &expected_interp)) {
            matched_port = format!("case_{idx}");
            break;
        }
    }

    Ok(NodeOutcome {
        output: payload.clone(),
        detail: Some(format!("Switch '{field}' -> {matched_port}")),
        port: matched_port,
    })
}

async fn run_delay(config: &Value, payload: &Value) -> Result<NodeOutcome, String> {
    let ms = config
        .get("ms")
        .and_then(Value::as_u64)
        .unwrap_or(500)
        .min(MAX_DELAY_MS);
    tokio::time::sleep(Duration::from_millis(ms)).await;
    Ok(NodeOutcome {
        output: payload.clone(),
        port: "main".to_string(),
        detail: Some(format!("Waited {ms}ms")),
    })
}

async fn run_webhook_forward(
    ctx: Option<&ExecutionContext>,
    http: &reqwest::Client,
    node: &WorkflowNode,
    payload: &Value,
    node_outputs: &HashMap<String, Value>,
    vars: &HashMap<String, String>,
) -> Result<NodeOutcome, String> {
    let config = &node.config;
    let raw_url = config
        .get("url")
        .and_then(Value::as_str)
        .ok_or_else(|| "webhook_forward requires a 'url' field".to_string())?;
    let url = interpolate_str(raw_url, payload, node_outputs, vars)
        .trim()
        .to_string();
    validate_http_url(&url)?;

    let mut req = http.post(&url).json(payload);
    let mut headers = build_headers(config.get("headers"), payload, node_outputs, vars)?;
    if let Some(ctx) = ctx {
        req = apply_http_credential(req, &mut headers, &ctx.db, ctx.workspace_id, node.credential_id).await?;
    }
    if !headers.is_empty() {
        req = req.headers(headers);
    }

    let response = req
        .send()
        .await
        .map_err(|e| format!("Webhook forward failed: {e}"))?;
    let status = response.status();
    if !status.is_success() {
        let body = response.text().await.unwrap_or_default();
        return Err(format!(
            "Forward HTTP {} from {}: {}",
            status.as_u16(),
            url,
            truncate_str(&body, 400)
        ));
    }

    Ok(NodeOutcome {
        output: payload.clone(),
        port: "main".to_string(),
        detail: Some(format!("Forwarded POST {url} -> {}", status.as_u16())),
    })
}

fn run_log(
    node_id: &str,
    config: &Value,
    payload: &Value,
    node_outputs: &HashMap<String, Value>,
    vars: &HashMap<String, String>,
    logs: &mut Vec<String>,
) -> Result<NodeOutcome, String> {
    let prefix = config
        .get("message")
        .and_then(Value::as_str)
        .map(|m| interpolate_str(m, payload, node_outputs, vars))
        .unwrap_or_default();

    let serialized = serde_json::to_string(payload).unwrap_or_else(|_| "null".to_string());
    let line = if prefix.trim().is_empty() {
        format!("[node:{node_id}] {serialized}")
    } else {
        format!("[node:{node_id}] {prefix}: {serialized}")
    };
    println!("[rust-flow]{line}");
    logs.push(line);

    Ok(NodeOutcome {
        output: payload.clone(),
        port: "main".to_string(),
        detail: Some(if prefix.trim().is_empty() {
            "Logged payload".to_string()
        } else {
            format!("Logged '{prefix}'")
        }),
    })
}

fn build_headers(
    raw_headers: Option<&Value>,
    payload: &Value,
    node_outputs: &HashMap<String, Value>,
    vars: &HashMap<String, String>,
) -> Result<HeaderMap, String> {
    let mut map = HeaderMap::new();
    let Some(val) = raw_headers else {
        return Ok(map);
    };
    if val.is_null() {
        return Ok(map);
    }
    let obj = val
        .as_object()
        .ok_or_else(|| "'headers' must be a JSON object".to_string())?;

    for (k, v) in obj {
        let header_name = HeaderName::from_bytes(k.trim().as_bytes())
            .map_err(|e| format!("Invalid header name '{k}': {e}"))?;
        let raw_val = value_to_scalar_string(v);
        let interpolated = interpolate_str(&raw_val, payload, node_outputs, vars);
        let header_val = HeaderValue::from_str(interpolated.trim())
            .map_err(|e| format!("Invalid header value for '{k}': {e}"))?;
        map.insert(header_name, header_val);
    }
    Ok(map)
}

fn validate_http_url(url: &str) -> Result<(), String> {
    if url.starts_with("http://") || url.starts_with("https://") {
        Ok(())
    } else {
        Err(format!(
            "URL must start with http:// or https:// (got '{url}')"
        ))
    }
}

pub fn interpolate_str(
    template: &str,
    payload: &Value,
    node_outputs: &HashMap<String, Value>,
    vars: &HashMap<String, String>,
) -> String {
    let mut result = String::with_capacity(template.len());
    let mut rest = template;

    while let Some(start) = rest.find("{{") {
        result.push_str(&rest[..start]);
        let after_open = &rest[start + 2..];
        if let Some(end) = after_open.find("}}") {
            let key = after_open[..end].trim();
            if let Some(val) = resolve_expression_path(key, payload, node_outputs, vars) {
                result.push_str(&value_to_scalar_string(&val));
            }
            rest = &after_open[end + 2..];
        } else {
            result.push_str("{{");
            rest = after_open;
        }
    }
    result.push_str(rest);
    result
}

pub fn interpolate_value(
    val: &Value,
    payload: &Value,
    node_outputs: &HashMap<String, Value>,
    vars: &HashMap<String, String>,
) -> Value {
    match val {
        Value::String(s) => Value::String(interpolate_str(s, payload, node_outputs, vars)),
        Value::Array(arr) => Value::Array(
            arr.iter()
                .map(|v| interpolate_value(v, payload, node_outputs, vars))
                .collect(),
        ),
        Value::Object(obj) => {
            let mut next = Map::with_capacity(obj.len());
            for (k, v) in obj {
                next.insert(k.clone(), interpolate_value(v, payload, node_outputs, vars));
            }
            Value::Object(next)
        }
        other => other.clone(),
    }
}

fn resolve_expression_path(
    expr: &str,
    payload: &Value,
    node_outputs: &HashMap<String, Value>,
    vars: &HashMap<String, String>,
) -> Option<Value> {
    if expr == "$now" {
        let secs = SystemTime::now()
            .duration_since(UNIX_EPOCH)
            .map(|d| d.as_secs())
            .unwrap_or(0);
        return Some(Value::String(secs.to_string()));
    }
    if expr == "$uuid" {
        return Some(Value::String(Uuid::new_v4().to_string()));
    }
    if let Some(var_key) = expr.strip_prefix("$vars.") {
        return vars.get(var_key.trim()).cloned().map(Value::String);
    }
    if let Some(rest) = expr.strip_prefix("$node.") {
        let mut parts = rest.splitn(2, '.');
        let target_id = parts.next()?.trim();
        let node_val = node_outputs.get(target_id)?;
        return match parts.next() {
            Some(subpath) if !subpath.trim().is_empty() => lookup_path(node_val, subpath).cloned(),
            _ => Some(node_val.clone()),
        };
    }

    let normalized = expr.strip_prefix("$json.").unwrap_or(expr);
    lookup_path(payload, normalized).cloned()
}

pub fn lookup_path<'a>(payload: &'a Value, path: &str) -> Option<&'a Value> {
    let mut current = payload;
    for segment in path.split('.').map(str::trim).filter(|s| !s.is_empty()) {
        match current {
            Value::Object(map) => current = map.get(segment)?,
            Value::Array(arr) => {
                let idx: usize = segment.parse().ok()?;
                current = arr.get(idx)?;
            }
            _ => return None,
        }
    }
    Some(current)
}

fn compare_numbers(actual: Option<&Value>, expected: &Value) -> Option<std::cmp::Ordering> {
    let a = match actual? {
        Value::Number(n) => n.as_f64()?,
        Value::String(s) => s.trim().parse::<f64>().ok()?,
        _ => return None,
    };
    let b = match expected {
        Value::Number(n) => n.as_f64()?,
        Value::String(s) => s.trim().parse::<f64>().ok()?,
        _ => return None,
    };
    a.partial_cmp(&b)
}

fn values_equal(actual: &Value, expected: &Value) -> bool {
    if actual == expected {
        return true;
    }
    match (actual, expected) {
        (Value::Number(n), Value::String(s)) | (Value::String(s), Value::Number(n)) => {
            n.to_string() == s.trim()
        }
        (Value::Bool(b), Value::String(s)) | (Value::String(s), Value::Bool(b)) => {
            b.to_string().eq_ignore_ascii_case(s.trim())
        }
        _ => false,
    }
}

fn value_to_scalar_string(v: &Value) -> String {
    match v {
        Value::String(s) => s.clone(),
        Value::Number(n) => n.to_string(),
        Value::Bool(b) => b.to_string(),
        Value::Null => String::new(),
        other => serde_json::to_string(other).unwrap_or_default(),
    }
}

fn truncate_str(s: &str, max_len: usize) -> String {
    if s.chars().count() <= max_len {
        s.to_string()
    } else {
        let truncated: String = s.chars().take(max_len).collect();
        format!("{truncated}...")
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn mk_node(id: &str, node_type: NodeType, name: &str, config: Value) -> WorkflowNode {
        WorkflowNode {
            id: id.into(),
            node_type,
            name: name.into(),
            x: 0.0,
            y: 0.0,
            disabled: false,
            notes: String::new(),
            credential_id: None,
            retry_on_fail: false,
            max_retries: 0,
            retry_delay_ms: 0,
            continue_on_fail: false,
            pinned_data: None,
            config,
        }
    }

    #[test]
    fn interpolates_vars_nested_and_cross_node_fields() {
        let payload = json!({
            "user": { "name": "Ada", "id": 42 },
            "tags": ["rust", "flow"]
        });
        let mut node_outputs = HashMap::new();
        node_outputs.insert("fetch".to_string(), json!({ "token": "abc123" }));
        let mut vars = HashMap::new();
        vars.insert("ENV".to_string(), "prod".to_string());

        assert_eq!(
            interpolate_str(
                "https://api.example.com/{{$vars.ENV}}/u/{{user.id}}/{{user.name}}?t={{$node.fetch.token}}",
                &payload,
                &node_outputs,
                &vars
            ),
            "https://api.example.com/prod/u/42/Ada?t=abc123"
        );
        assert_eq!(
            interpolate_str("tag={{tags.0}}", &payload, &node_outputs, &vars),
            "tag=rust"
        );
    }

    #[tokio::test]
    async fn routes_true_false_and_skips_disabled_nodes() {
        let client = reqwest::Client::new();
        let vars = HashMap::new();
        let mut disabled_node = mk_node(
            "skip1",
            NodeType::SetJson,
            "Disabled",
            json!({ "fields": { "should_not_exist": true } }),
        );
        disabled_node.disabled = true;

        let nodes = vec![
            mk_node("t1", NodeType::WebhookTrigger, "Trigger", json!({})),
            disabled_node,
            mk_node(
                "if1",
                NodeType::IfCondition,
                "Is Pro?",
                json!({ "field": "plan", "operator": "equals", "value": "pro" }),
            ),
            mk_node(
                "yes1",
                NodeType::SetJson,
                "Pro Tag",
                json!({ "fields": { "tier": "vip" } }),
            ),
            mk_node(
                "no1",
                NodeType::SetJson,
                "Free Tag",
                json!({ "fields": { "tier": "starter" } }),
            ),
        ];
        let connections = vec![
            WorkflowConnection { id: "c0".into(), from: "t1".into(), from_port: "main".into(), to: "skip1".into() },
            WorkflowConnection { id: "c1".into(), from: "skip1".into(), from_port: "main".into(), to: "if1".into() },
            WorkflowConnection { id: "c2".into(), from: "if1".into(), from_port: "true".into(), to: "yes1".into() },
            WorkflowConnection { id: "c3".into(), from: "if1".into(), from_port: "false".into(), to: "no1".into() },
        ];

        let pro_run =
            execute_workflow_graph(None, &client, &nodes, &connections, json!({ "plan": "pro" }), &vars).await;
        assert_eq!(pro_run.status, "success");
        assert_eq!(pro_run.final_output["tier"], "vip");
        assert!(pro_run.final_output.get("should_not_exist").is_none());
    }

    #[tokio::test]
    async fn executes_loop_items_and_done_branch() {
        let client = reqwest::Client::new();
        let vars = HashMap::new();
        let nodes = vec![
            mk_node("m1", NodeType::ManualTrigger, "Start", json!({})),
            mk_node(
                "lp",
                NodeType::LoopItems,
                "Loop",
                json!({ "items_path": "nums", "batch_size": 1 }),
            ),
            mk_node(
                "tr",
                NodeType::SetJson,
                "Tag",
                json!({ "mode": "merge", "fields": { "seen": true } }),
            ),
            mk_node(
                "dn",
                NodeType::Log,
                "Done",
                json!({ "message": "Finished {{count}}" }),
            ),
        ];
        let conns = vec![
            WorkflowConnection { id: "e1".into(), from: "m1".into(), from_port: "main".into(), to: "lp".into() },
            WorkflowConnection { id: "e2".into(), from: "lp".into(), from_port: "loop".into(), to: "tr".into() },
            WorkflowConnection { id: "e3".into(), from: "lp".into(), from_port: "done".into(), to: "dn".into() },
        ];

        let res = execute_workflow_graph(
            None,
            &client,
            &nodes,
            &conns,
            json!({ "nums": [10, 20, 30] }),
            &vars,
        )
        .await;
        assert_eq!(res.status, "success");
        assert_eq!(res.final_output["count"], 3);
        assert_eq!(res.final_output["results"].as_array().unwrap().len(), 3);
        assert_eq!(res.final_output["results"][0]["seen"], true);
    }

    #[tokio::test]
    async fn filter_sort_and_pinned_data_work() {
        let client = reqwest::Client::new();
        let vars = HashMap::new();
        let mut http_pinned = mk_node(
            "h1",
            NodeType::HttpRequest,
            "Mocked API",
            json!({ "url": "https://does-not-get-called.invalid" }),
        );
        http_pinned.pinned_data = Some(json!({
            "rows": [
                { "name": "Alpha", "score": 10 },
                { "name": "Beta", "score": 95 },
                { "name": "Gamma", "score": 60 }
            ]
        }));
        let nodes = vec![
            mk_node("t1", NodeType::ManualTrigger, "Start", json!({})),
            http_pinned,
            mk_node(
                "f1",
                NodeType::FilterSort,
                "Top Leads",
                json!({
                    "items_path": "rows",
                    "filter_field": "score",
                    "filter_operator": "greater_than",
                    "filter_value": 50,
                    "sort_field": "score",
                    "sort_direction": "desc"
                }),
            ),
        ];
        let conns = vec![
            WorkflowConnection { id: "c1".into(), from: "t1".into(), from_port: "main".into(), to: "h1".into() },
            WorkflowConnection { id: "c2".into(), from: "h1".into(), from_port: "main".into(), to: "f1".into() },
        ];
        let res = execute_workflow_graph(None, &client, &nodes, &conns, json!({}), &vars).await;
        assert_eq!(res.status, "success");
        assert_eq!(res.final_output["count"], 2);
        assert_eq!(res.final_output["items"][0]["name"], "Beta");
    }
}
