use axum::{
    extract::State,
    http::{HeaderMap, StatusCode},
    Json,
};
use serde::Deserialize;
use serde_json::{json, Value};

use crate::{auth::require_auth, ApiError, AppState};

#[derive(Debug, Deserialize)]
pub struct AiAssistRequest {
    pub action: String,
    #[serde(default)]
    pub prompt: String,
    #[serde(default)]
    pub nodes: Vec<Value>,
    #[serde(default)]
    pub connections: Vec<Value>,
    #[serde(default)]
    pub selected_node_type: String,
    #[serde(default)]
    pub error_message: String,
}

pub async fn ai_assistant(
    State(state): State<AppState>,
    headers: HeaderMap,
    Json(req): Json<AiAssistRequest>,
) -> Result<Json<Value>, ApiError> {
    let _ctx = require_auth(&state.db, state.default_workspace_id, &headers).await?;

    match req.action.as_str() {
        "generate_workflow" => {
            if req.prompt.trim().is_empty() {
                return Err(ApiError::new(
                    StatusCode::BAD_REQUEST,
                    "Describe the workflow you want to build",
                ));
            }
            Ok(Json(generate_workflow_from_nl(&req.prompt)))
        }
        "recommend_nodes" => Ok(Json(recommend_next_nodes(&req.selected_node_type))),
        "optimize_workflow" => Ok(Json(analyze_workflow(&req.nodes, &req.connections))),
        "explain_error" => Ok(Json(explain_execution_error(&req.error_message))),
        "generate_docs" => Ok(Json(generate_markdown_docs(&req.nodes, &req.connections))),
        other => Err(ApiError::new(
            StatusCode::BAD_REQUEST,
            format!("Unknown AI assistant action '{other}'"),
        )),
    }
}

fn generate_workflow_from_nl(prompt: &str) -> Value {
    let lower = prompt.to_lowercase();
    let mut nodes: Vec<Value> = Vec::new();
    let mut connections: Vec<Value> = Vec::new();
    let mut x = 80.0;

    let trigger_type =
        if lower.contains("schedule") || lower.contains("every") || lower.contains("cron") {
            "schedule_trigger"
        } else if lower.contains("event") {
            "event_trigger"
        } else {
            "webhook_trigger"
        };
    let trig_cfg = if trigger_type == "schedule_trigger" {
        json!({ "interval_seconds": 300 })
    } else if trigger_type == "event_trigger" {
        json!({ "event_name": "custom_event" })
    } else {
        json!({})
    };

    nodes.push(json!({
        "id": "ai-t1",
        "type": trigger_type,
        "name": if trigger_type == "schedule_trigger" { "Schedule Trigger" } else { "Webhook Trigger" },
        "x": x,
        "y": 190,
        "config": trig_cfg
    }));
    let mut prev_id = "ai-t1".to_string();
    x += 290.0;

    if lower.contains("enrich")
        || lower.contains("set")
        || lower.contains("tag")
        || lower.contains("transform")
    {
        nodes.push(json!({
            "id": "ai-set",
            "type": "set_json",
            "name": "Prepare Payload",
            "x": x,
            "y": 190,
            "config": { "mode": "merge", "fields": { "processed_at": "{{$now}}", "trace_id": "{{$uuid}}" } }
        }));
        connections.push(json!({ "id": "ac-1", "from": prev_id, "from_port": "main", "to": "ai-set" }));
        prev_id = "ai-set".to_string();
        x += 290.0;
    }

    if lower.contains("ai")
        || lower.contains("summar")
        || lower.contains("classify")
        || lower.contains("gpt")
        || lower.contains("llm")
    {
        nodes.push(json!({
            "id": "ai-llm",
            "type": "ai_agent",
            "name": "AI Analyzer",
            "x": x,
            "y": 190,
            "config": {
                "provider": "openai",
                "model": "gpt-4o-mini",
                "system_prompt": "Analyze the incoming payload concisely.",
                "prompt": "{{message}}",
                "session_key": "{{session_id}}",
                "memory_window": 10,
                "temperature": 0.2,
                "tools": ["calculator", "current_time"]
            }
        }));
        connections.push(json!({ "id": "ac-llm", "from": prev_id, "from_port": "main", "to": "ai-llm" }));
        prev_id = "ai-llm".to_string();
        x += 290.0;
    }

    if lower.contains("if")
        || lower.contains("check")
        || lower.contains("filter")
        || lower.contains("greater")
        || lower.contains("pro")
    {
        nodes.push(json!({
            "id": "ai-if",
            "type": "if_condition",
            "name": "Evaluate Condition",
            "x": x,
            "y": 190,
            "config": { "field": "status", "operator": "equals", "value": "urgent" }
        }));
        connections.push(json!({ "id": "ac-if", "from": prev_id, "from_port": "main", "to": "ai-if" }));
        x += 300.0;

        let true_action = if lower.contains("slack")
            || lower.contains("notify")
            || lower.contains("http")
            || lower.contains("api")
            || lower.contains("post")
        {
            json!({
                "id": "ai-http",
                "type": "http_request",
                "name": "Notify Endpoint",
                "x": x,
                "y": 90,
                "config": { "method": "POST", "url": "https://httpbin.org/post", "headers": {}, "body": { "alert": true, "source": "rustflow" } }
            })
        } else {
            json!({
                "id": "ai-http",
                "type": "log",
                "name": "Log Match",
                "x": x,
                "y": 90,
                "config": { "message": "Condition matched" }
            })
        };
        nodes.push(true_action);
        nodes.push(json!({
            "id": "ai-false-log",
            "type": "log",
            "name": "Log Skipped",
            "x": x,
            "y": 290,
            "config": { "message": "Condition did not match" }
        }));
        connections.push(json!({ "id": "ac-t", "from": "ai-if", "from_port": "true", "to": "ai-http" }));
        connections.push(json!({ "id": "ac-f", "from": "ai-if", "from_port": "false", "to": "ai-false-log" }));
    } else if lower.contains("http")
        || lower.contains("api")
        || lower.contains("fetch")
        || lower.contains("slack")
        || lower.contains("webhook")
    {
        nodes.push(json!({
            "id": "ai-http",
            "type": "http_request",
            "name": "HTTP Request",
            "x": x,
            "y": 190,
            "config": { "method": "POST", "url": "https://httpbin.org/post", "headers": {}, "body": { "payload": "{{$json}}" } }
        }));
        connections.push(json!({ "id": "ac-h", "from": prev_id, "from_port": "main", "to": "ai-http" }));
        x += 290.0;
        nodes.push(json!({
            "id": "ai-log",
            "type": "log",
            "name": "Log Result",
            "x": x,
            "y": 190,
            "config": { "message": "Completed" }
        }));
        connections.push(json!({ "id": "ac-l", "from": "ai-http", "from_port": "main", "to": "ai-log" }));
    } else {
        nodes.push(json!({
            "id": "ai-log",
            "type": "log",
            "name": "Log Output",
            "x": x,
            "y": 190,
            "config": { "message": "Workflow complete" }
        }));
        connections.push(json!({ "id": "ac-l", "from": prev_id, "from_port": "main", "to": "ai-log" }));
    }

    json!({
        "name": format!("AI: {}", prompt.chars().take(36).collect::<String>()),
        "nodes": nodes,
        "connections": connections,
        "explanation": "Generated workflow graph from your natural-language description. Double-click nodes to customize URLs, conditions, and credentials."
    })
}

fn recommend_next_nodes(selected_type: &str) -> Value {
    let recs = match selected_type {
        "webhook_trigger" | "schedule_trigger" => vec![
            json!({ "type": "set_json", "reason": "Normalize or enrich incoming fields with {{$uuid}} and {{$now}}" }),
            json!({ "type": "if_condition", "reason": "Filter payloads before calling downstream APIs" }),
            json!({ "type": "http_request", "reason": "Fetch additional context from an external REST endpoint" }),
        ],
        "http_request" => vec![
            json!({ "type": "if_condition", "reason": "Branch on API response fields or status" }),
            json!({ "type": "code_transform", "reason": "Pick or filter only the JSON keys you need" }),
            json!({ "type": "data_table", "reason": "Persist API records into a workspace Data Table" }),
        ],
        "if_condition" => vec![
            json!({ "type": "http_request", "reason": "Send notification or alert on the TRUE branch" }),
            json!({ "type": "log", "reason": "Audit skipped payloads on the FALSE branch" }),
        ],
        "ai_agent" | "llm_chat" => vec![
            json!({ "type": "data_table", "reason": "Archive AI responses and classifications" }),
            json!({ "type": "webhook_forward", "reason": "Forward structured AI output to your app" }),
        ],
        _ => vec![
            json!({ "type": "set_json", "reason": "Format output fields" }),
            json!({ "type": "log", "reason": "Inspect payload in execution console" }),
        ],
    };
    json!({ "recommendations": recs })
}

fn analyze_workflow(nodes: &[Value], connections: &[Value]) -> Value {
    let mut tips = Vec::new();
    if nodes.is_empty() {
        tips.push("Add a trigger node (Webhook, Schedule, or Manual) to start your workflow.");
    }
    let has_retry_http = nodes.iter().any(|n| {
        n.get("type").and_then(Value::as_str) == Some("http_request")
            && n.get("retry_on_fail").and_then(Value::as_bool) != Some(true)
    });
    if has_retry_http {
        tips.push("Enable 'Retry On Fail' on HTTP Request nodes so transient network blips automatically recover.");
    }
    if nodes.len() > 2 && connections.is_empty() {
        tips.push("You have unconnected nodes on the canvas — wire output ports to define execution order.");
    }
    let uncred_ai = nodes.iter().any(|n| {
        matches!(n.get("type").and_then(Value::as_str), Some("ai_agent" | "llm_chat"))
            && n.get("credential_id").is_none_or(Value::is_null)
    });
    if uncred_ai {
        tips.push("Attach an encrypted Credential to AI Agent / LLM nodes instead of hardcoding API keys.");
    }
    if tips.is_empty() {
        tips.push("Workflow structure looks clean: triggers, connections, and error resilience are configured.");
    }
    json!({ "suggestions": tips })
}

fn explain_execution_error(err: &str) -> Value {
    let lower = err.to_lowercase();
    let (cause, fix) = if lower.contains("api key") || lower.contains("401") || lower.contains("unauthorized") {
        (
            "Authentication or API key was missing/rejected by the target service.",
            "Open the failing node, attach a valid encrypted Credential in the Parameters tab, and re-run.",
        )
    } else if lower.contains("url must start with http") {
        (
            "The target URL is empty or missing the http:// / https:// scheme.",
            "Edit the node URL field and ensure it begins with https://.",
        )
    } else if lower.contains("plan_limit") || lower.contains("upgrade") || lower.contains("402") {
        (
            "The workflow hit a workspace subscription limit or tried to run a Pro/Business node on Free.",
            "Upgrade your plan under Plan & Billing, or remove gated nodes.",
        )
    } else if lower.contains("timed out") || lower.contains("timeout") {
        (
            "The external HTTP server took longer than 25 seconds to respond.",
            "Enable Retry On Fail in node Settings, or target a faster endpoint.",
        )
    } else {
        (
            "A node returned an unexpected error during execution.",
            "Inspect the failing node's Input JSON in the 3-pane editor and verify {{expression}} paths.",
        )
    };
    json!({ "error": err, "likely_cause": cause, "recommended_fix": fix })
}

fn generate_markdown_docs(nodes: &[Value], connections: &[Value]) -> Value {
    let mut md = String::from("# Workflow Documentation\n\n## Nodes\n");
    for (i, n) in nodes.iter().enumerate() {
        let name = n.get("name").and_then(Value::as_str).unwrap_or("Node");
        let ntype = n.get("type").and_then(Value::as_str).unwrap_or("unknown");
        let id = n.get("id").and_then(Value::as_str).unwrap_or("");
        md.push_str(&format!("{}. **{}** (`{}` · `{}`)\n", i + 1, name, ntype, id));
    }
    md.push_str("\n## Connections\n");
    if connections.is_empty() {
        md.push_str("- Sequential execution (no explicit wires)\n");
    } else {
        for c in connections {
            let from = c.get("from").and_then(Value::as_str).unwrap_or("?");
            let port = c.get("from_port").and_then(Value::as_str).unwrap_or("main");
            let to = c.get("to").and_then(Value::as_str).unwrap_or("?");
            md.push_str(&format!("- `{from}` --(`{port}`)--> `{to}`\n"));
        }
    }
    json!({ "markdown": md })
}
