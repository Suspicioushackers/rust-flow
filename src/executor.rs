use std::collections::{HashMap, HashSet, VecDeque};
use std::time::{Duration, Instant};

use reqwest::header::{HeaderMap, HeaderName, HeaderValue};
use serde::{Deserialize, Serialize};
use serde_json::{json, Map, Value};

const MAX_EXECUTION_STEPS: usize = 100;
const MAX_DELAY_MS: u64 = 10_000;

fn default_main_port() -> String {
    "main".to_string()
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct WorkflowNode {
    pub id: String,
    #[serde(rename = "type")]
    pub node_type: NodeType,
    #[serde(default)]
    pub name: String,
    #[serde(default)]
    pub x: f64,
    #[serde(default)]
    pub y: f64,
    #[serde(default)]
    pub config: Value,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct WorkflowConnection {
    pub id: String,
    pub from: String,
    #[serde(default = "default_main_port")]
    pub from_port: String,
    pub to: String,
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
#[serde(rename_all = "snake_case")]
pub enum NodeType {
    WebhookTrigger,
    HttpRequest,
    SetJson,
    IfCondition,
    Switch,
    Delay,
    WebhookForward,
    Log,
}

impl NodeType {
    pub fn as_str(&self) -> &'static str {
        match self {
            NodeType::WebhookTrigger => "webhook_trigger",
            NodeType::HttpRequest => "http_request",
            NodeType::SetJson => "set_json",
            NodeType::IfCondition => "if_condition",
            NodeType::Switch => "switch",
            NodeType::Delay => "delay",
            NodeType::WebhookForward => "webhook_forward",
            NodeType::Log => "log",
        }
    }
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct StepResult {
    pub node_id: String,
    pub node_type: String,
    pub node_name: String,
    pub status: String,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub branch: Option<String>,
    pub duration_ms: u64,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub detail: Option<String>,
    pub input: Value,
    pub output: Value,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct ExecutionSummary {
    pub status: String,
    pub stopped_early: bool,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub stopped_at: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub error: Option<String>,
    pub final_output: Value,
    pub steps: Vec<StepResult>,
}

/// Executes a workflow graph starting from its trigger/root node(s), following
/// port-based connections (`main`, `true`/`false`, `case_0`/`default`).
/// If `connections` is empty and no explicit `webhook_trigger` exists, falls back
/// to sequential ordering for backwards compatibility with legacy linear workflows.
pub async fn execute_workflow(
    client: &reqwest::Client,
    nodes: &[WorkflowNode],
    connections: &[WorkflowConnection],
    initial_payload: Value,
) -> ExecutionSummary {
    if nodes.is_empty() {
        return ExecutionSummary {
            status: "success".to_string(),
            stopped_early: false,
            stopped_at: None,
            error: None,
            final_output: initial_payload,
            steps: Vec::new(),
        };
    }

    let node_map: HashMap<&str, &WorkflowNode> =
        nodes.iter().map(|n| (n.id.as_str(), n)).collect();

    // Backwards-compatible linear fallback when connections are omitted
    let effective_connections: Vec<WorkflowConnection> = if connections.is_empty()
        && nodes.len() > 1
        && !nodes.iter().any(|n| n.node_type == NodeType::WebhookTrigger)
    {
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
        if node_map.contains_key(conn.from.as_str()) && node_map.contains_key(conn.to.as_str()) {
            outgoing.entry(conn.from.as_str()).or_default().push(conn);
            incoming_targets.insert(conn.to.as_str());
        }
    }

    // Determine entry nodes: explicit WebhookTrigger first, otherwise root nodes (no incoming edges)
    let mut queue: VecDeque<(String, Value)> = VecDeque::new();
    let triggers: Vec<&WorkflowNode> = nodes
        .iter()
        .filter(|n| n.node_type == NodeType::WebhookTrigger)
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
    let mut node_outputs: HashMap<String, Value> = HashMap::new();
    let mut last_output = initial_payload;

    while let Some((node_id, input_payload)) = queue.pop_front() {
        if steps.len() >= MAX_EXECUTION_STEPS {
            let err_msg = format!(
                "Execution aborted: exceeded maximum step limit ({MAX_EXECUTION_STEPS}), possible cycle"
            );
            return ExecutionSummary {
                status: "error".to_string(),
                stopped_early: false,
                stopped_at: Some(node_id),
                error: Some(err_msg),
                final_output: last_output,
                steps,
            };
        }

        let Some(node) = node_map.get(node_id.as_str()).copied() else {
            continue;
        };

        let started = Instant::now();
        let display_name = if node.name.trim().is_empty() {
            node.node_type.as_str().to_string()
        } else {
            node.name.clone()
        };

        match execute_single_node(client, node, &input_payload, &node_outputs).await {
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

                // Preserve legacy early-stop indicator if an if_condition evaluates false with no false-branch wired
                let stopped_here = node.node_type == NodeType::IfCondition
                    && selected_port == "false"
                    && next_edges.is_empty()
                    && queue.is_empty();

                steps.push(StepResult {
                    node_id: node.id.clone(),
                    node_type: node.node_type.as_str().to_string(),
                    node_name: display_name,
                    status: if stopped_here {
                        "stopped".to_string()
                    } else {
                        "ok".to_string()
                    },
                    branch: branch_label,
                    duration_ms: started.elapsed().as_millis() as u64,
                    detail: outcome.detail,
                    input: input_payload,
                    output: output.clone(),
                });

                if stopped_here {
                    return ExecutionSummary {
                        status: "success".to_string(),
                        stopped_early: true,
                        stopped_at: Some(node.id.clone()),
                        error: None,
                        final_output: last_output,
                        steps,
                    };
                }

                for edge in next_edges {
                    queue.push_back((edge.to.clone(), output.clone()));
                }
            }
            Err(err_msg) => {
                steps.push(StepResult {
                    node_id: node.id.clone(),
                    node_type: node.node_type.as_str().to_string(),
                    node_name: display_name,
                    status: "error".to_string(),
                    branch: None,
                    duration_ms: started.elapsed().as_millis() as u64,
                    detail: Some(err_msg.clone()),
                    input: input_payload,
                    output: json!({ "error": err_msg }),
                });

                return ExecutionSummary {
                    status: "error".to_string(),
                    stopped_early: false,
                    stopped_at: Some(node.id.clone()),
                    error: Some(err_msg),
                    final_output: last_output,
                    steps,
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
    }
}

struct NodeOutcome {
    output: Value,
    port: String,
    detail: Option<String>,
}

async fn execute_single_node(
    client: &reqwest::Client,
    node: &WorkflowNode,
    payload: &Value,
    node_outputs: &HashMap<String, Value>,
) -> Result<NodeOutcome, String> {
    match node.node_type {
        NodeType::WebhookTrigger => Ok(NodeOutcome {
            output: payload.clone(),
            port: "main".to_string(),
            detail: Some("Triggered via webhook".to_string()),
        }),
        NodeType::HttpRequest => run_http_request(client, &node.config, payload, node_outputs).await,
        NodeType::SetJson => run_set_json(&node.config, payload, node_outputs),
        NodeType::IfCondition => run_if_condition(&node.config, payload, node_outputs),
        NodeType::Switch => run_switch(&node.config, payload, node_outputs),
        NodeType::Delay => run_delay(&node.config, payload).await,
        NodeType::WebhookForward => {
            run_webhook_forward(client, &node.config, payload, node_outputs).await
        }
        NodeType::Log => run_log(&node.id, &node.config, payload, node_outputs),
    }
}

async fn run_http_request(
    client: &reqwest::Client,
    config: &Value,
    payload: &Value,
    node_outputs: &HashMap<String, Value>,
) -> Result<NodeOutcome, String> {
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
    let url = interpolate_str(raw_url, payload, node_outputs)
        .trim()
        .to_string();
    validate_http_url(&url)?;

    let mut req = match method_str.as_str() {
        "GET" => client.get(&url),
        "POST" => client.post(&url),
        "PUT" => client.put(&url),
        "PATCH" => client.patch(&url),
        "DELETE" => client.delete(&url),
        other => {
            return Err(format!(
                "Unsupported HTTP method '{other}' (allowed: GET, POST, PUT, PATCH, DELETE)"
            ))
        }
    };

    let headers = build_headers(config.get("headers"), payload, node_outputs)?;
    if !headers.is_empty() {
        req = req.headers(headers);
    }

    if matches!(method_str.as_str(), "POST" | "PUT" | "PATCH") {
        if let Some(body_cfg) = config.get("body") {
            if !body_cfg.is_null() {
                let interpolated = interpolate_value(body_cfg, payload, node_outputs);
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
        json!({
            "status": status.as_u16(),
            "body": text,
        })
    };

    Ok(NodeOutcome {
        output,
        port: "main".to_string(),
        detail: Some(format!("{method_str} {url} -> {}", status.as_u16())),
    })
}

fn run_set_json(
    config: &Value,
    payload: &Value,
    node_outputs: &HashMap<String, Value>,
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

    let interpolated = interpolate_value(raw_fields, payload, node_outputs);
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

fn run_if_condition(
    config: &Value,
    payload: &Value,
    node_outputs: &HashMap<String, Value>,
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
        .map(|v| interpolate_value(v, payload, node_outputs))
        .unwrap_or(Value::Null);

    let actual = resolve_expression_path(field, payload, node_outputs);

    let matched = match operator.as_str() {
        "exists" => actual.is_some_and(|v| !v.is_null()),
        "not_exists" => actual.is_none_or(|v| v.is_null()),
        "equals" => actual.is_some_and(|v| values_equal(v, &expected)),
        "not_equals" => !actual.is_some_and(|v| values_equal(v, &expected)),
        "gt" => compare_numbers(actual, &expected).is_some_and(|ord| ord.is_gt()),
        "lt" => compare_numbers(actual, &expected).is_some_and(|ord| ord.is_lt()),
        "contains" => match actual {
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
) -> Result<NodeOutcome, String> {
    let field = config
        .get("field")
        .and_then(Value::as_str)
        .map(str::trim)
        .filter(|s| !s.is_empty())
        .ok_or_else(|| "switch requires a non-empty 'field'".to_string())?;

    let actual = resolve_expression_path(field, payload, node_outputs);
    let cases = config
        .get("cases")
        .and_then(Value::as_array)
        .cloned()
        .unwrap_or_default();

    let mut matched_port = "default".to_string();
    for (idx, case_val) in cases.iter().enumerate() {
        let expected = case_val.get("value").unwrap_or(case_val);
        let expected_interp = interpolate_value(expected, payload, node_outputs);
        if actual.is_some_and(|v| values_equal(v, &expected_interp)) {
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
    client: &reqwest::Client,
    config: &Value,
    payload: &Value,
    node_outputs: &HashMap<String, Value>,
) -> Result<NodeOutcome, String> {
    let raw_url = config
        .get("url")
        .and_then(Value::as_str)
        .ok_or_else(|| "webhook_forward requires a 'url' field".to_string())?;
    let url = interpolate_str(raw_url, payload, node_outputs)
        .trim()
        .to_string();
    validate_http_url(&url)?;

    let mut req = client.post(&url).json(payload);
    let headers = build_headers(config.get("headers"), payload, node_outputs)?;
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
) -> Result<NodeOutcome, String> {
    let prefix = config
        .get("message")
        .and_then(Value::as_str)
        .map(|m| interpolate_str(m, payload, node_outputs))
        .unwrap_or_default();

    let serialized = serde_json::to_string(payload).unwrap_or_else(|_| "null".to_string());
    if prefix.trim().is_empty() {
        println!("[rust-flow][node:{node_id}] {serialized}");
    } else {
        println!("[rust-flow][node:{node_id}] {prefix}: {serialized}");
    }

    Ok(NodeOutcome {
        output: payload.clone(),
        port: "main".to_string(),
        detail: Some(if prefix.trim().is_empty() {
            "Logged payload to stdout".to_string()
        } else {
            format!("Logged '{prefix}' to stdout")
        }),
    })
}

fn build_headers(
    raw_headers: Option<&Value>,
    payload: &Value,
    node_outputs: &HashMap<String, Value>,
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
        let interpolated = interpolate_str(&raw_val, payload, node_outputs);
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

/// Replaces `{{path}}` and `{{$node.<id>.<path>}}` placeholders in `template`.
pub fn interpolate_str(
    template: &str,
    payload: &Value,
    node_outputs: &HashMap<String, Value>,
) -> String {
    let mut result = String::with_capacity(template.len());
    let mut rest = template;

    while let Some(start) = rest.find("{{") {
        result.push_str(&rest[..start]);
        let after_open = &rest[start + 2..];
        if let Some(end) = after_open.find("}}") {
            let key = after_open[..end].trim();
            if let Some(val) = resolve_expression_path(key, payload, node_outputs) {
                result.push_str(&value_to_scalar_string(val));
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
) -> Value {
    match val {
        Value::String(s) => Value::String(interpolate_str(s, payload, node_outputs)),
        Value::Array(arr) => Value::Array(
            arr.iter()
                .map(|v| interpolate_value(v, payload, node_outputs))
                .collect(),
        ),
        Value::Object(obj) => {
            let mut next = Map::with_capacity(obj.len());
            for (k, v) in obj {
                next.insert(k.clone(), interpolate_value(v, payload, node_outputs));
            }
            Value::Object(next)
        }
        other => other.clone(),
    }
}

fn resolve_expression_path<'a>(
    expr: &str,
    payload: &'a Value,
    node_outputs: &'a HashMap<String, Value>,
) -> Option<&'a Value> {
    if let Some(rest) = expr.strip_prefix("$node.") {
        let mut parts = rest.splitn(2, '.');
        let target_id = parts.next()?.trim();
        let node_val = node_outputs.get(target_id)?;
        return match parts.next() {
            Some(subpath) if !subpath.trim().is_empty() => lookup_path(node_val, subpath),
            _ => Some(node_val),
        };
    }

    let normalized = expr.strip_prefix("$json.").unwrap_or(expr);
    lookup_path(payload, normalized)
}

pub fn lookup_path<'a>(payload: &'a Value, path: &str) -> Option<&'a Value> {
    let mut current = payload;
    for segment in path.split('.').map(str::trim).filter(|s| !s.is_empty()) {
        match current {
            Value::Object(map) => {
                current = map.get(segment)?;
            }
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
            config,
        }
    }

    #[test]
    fn interpolates_nested_and_cross_node_fields() {
        let payload = json!({
            "user": { "name": "Ada", "id": 42 },
            "tags": ["rust", "flow"]
        });
        let mut node_outputs = HashMap::new();
        node_outputs.insert("fetch".to_string(), json!({ "token": "abc123" }));

        assert_eq!(
            interpolate_str(
                "https://api.example.com/u/{{user.id}}/{{user.name}}?t={{$node.fetch.token}}",
                &payload,
                &node_outputs
            ),
            "https://api.example.com/u/42/Ada?t=abc123"
        );
        assert_eq!(
            interpolate_str("tag={{tags.0}}", &payload, &node_outputs),
            "tag=rust"
        );
        assert_eq!(
            interpolate_str("missing={{nope}}", &payload, &node_outputs),
            "missing="
        );
    }

    #[tokio::test]
    async fn routes_true_and_false_branches() {
        let client = reqwest::Client::new();
        let nodes = vec![
            mk_node("t1", NodeType::WebhookTrigger, "Trigger", json!({})),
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
            WorkflowConnection {
                id: "c1".into(),
                from: "t1".into(),
                from_port: "main".into(),
                to: "if1".into(),
            },
            WorkflowConnection {
                id: "c2".into(),
                from: "if1".into(),
                from_port: "true".into(),
                to: "yes1".into(),
            },
            WorkflowConnection {
                id: "c3".into(),
                from: "if1".into(),
                from_port: "false".into(),
                to: "no1".into(),
            },
        ];

        let pro_run = execute_workflow(&client, &nodes, &connections, json!({ "plan": "pro" })).await;
        assert_eq!(pro_run.status, "success");
        assert!(!pro_run.stopped_early);
        assert_eq!(pro_run.final_output["tier"], "vip");
        assert_eq!(pro_run.steps.len(), 3);

        let free_run =
            execute_workflow(&client, &nodes, &connections, json!({ "plan": "free" })).await;
        assert_eq!(free_run.status, "success");
        assert!(!free_run.stopped_early);
        assert_eq!(free_run.final_output["tier"], "starter");
        assert_eq!(free_run.steps.len(), 3);
    }

    #[tokio::test]
    async fn routes_switch_cases_and_default() {
        let client = reqwest::Client::new();
        let nodes = vec![
            mk_node(
                "sw",
                NodeType::Switch,
                "Route Event",
                json!({
                    "field": "event",
                    "cases": [
                        { "value": "signup" },
                        { "value": "cancel" }
                    ]
                }),
            ),
            mk_node(
                "s0",
                NodeType::SetJson,
                "On Signup",
                json!({ "fields": { "routed": "signup" } }),
            ),
            mk_node(
                "sd",
                NodeType::SetJson,
                "On Other",
                json!({ "fields": { "routed": "default" } }),
            ),
        ];
        let connections = vec![
            WorkflowConnection {
                id: "c1".into(),
                from: "sw".into(),
                from_port: "case_0".into(),
                to: "s0".into(),
            },
            WorkflowConnection {
                id: "c2".into(),
                from: "sw".into(),
                from_port: "default".into(),
                to: "sd".into(),
            },
        ];

        let res = execute_workflow(&client, &nodes, &connections, json!({ "event": "other" })).await;
        assert_eq!(res.final_output["routed"], "default");
    }

    #[tokio::test]
    async fn legacy_linear_fallback_stops_early_when_false() {
        let client = reqwest::Client::new();
        let nodes = vec![
            mk_node(
                "n1",
                NodeType::IfCondition,
                "Gate",
                json!({ "field": "plan", "operator": "equals", "value": "pro" }),
            ),
            mk_node(
                "n2",
                NodeType::SetJson,
                "Should skip",
                json!({ "fields": { "reached": true } }),
            ),
        ];

        let summary = execute_workflow(&client, &nodes, &[], json!({ "plan": "free" })).await;
        assert_eq!(summary.status, "success");
        assert!(summary.stopped_early);
        assert_eq!(summary.stopped_at.as_deref(), Some("n1"));
        assert_eq!(summary.steps.len(), 1);
    }
}
