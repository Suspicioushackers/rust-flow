use std::time::Instant;

use reqwest::header::{HeaderMap, HeaderName, HeaderValue};
use serde::{Deserialize, Serialize};
use serde_json::{json, Map, Value};

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct WorkflowNode {
    pub id: String,
    #[serde(rename = "type")]
    pub node_type: NodeType,
    #[serde(default)]
    pub name: String,
    #[serde(default)]
    pub config: Value,
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
#[serde(rename_all = "snake_case")]
pub enum NodeType {
    HttpRequest,
    SetJson,
    IfCondition,
    WebhookForward,
    Log,
}

impl NodeType {
    pub fn as_str(&self) -> &'static str {
        match self {
            NodeType::HttpRequest => "http_request",
            NodeType::SetJson => "set_json",
            NodeType::IfCondition => "if_condition",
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
    pub duration_ms: u64,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub detail: Option<String>,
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

/// Executes a workflow's nodes sequentially against an initial JSON payload.
pub async fn execute_workflow(
    client: &reqwest::Client,
    nodes: &[WorkflowNode],
    initial_payload: Value,
) -> ExecutionSummary {
    let mut payload = initial_payload;
    let mut steps = Vec::with_capacity(nodes.len());

    for node in nodes {
        let started = Instant::now();
        let display_name = if node.name.trim().is_empty() {
            node.node_type.as_str().to_string()
        } else {
            node.name.clone()
        };

        match execute_single_node(client, node, payload.clone()).await {
            Ok(NodeOutcome::Continue { output, detail }) => {
                payload = output.clone();
                steps.push(StepResult {
                    node_id: node.id.clone(),
                    node_type: node.node_type.as_str().to_string(),
                    node_name: display_name,
                    status: "ok".to_string(),
                    duration_ms: started.elapsed().as_millis() as u64,
                    detail,
                    output,
                });
            }
            Ok(NodeOutcome::StopEarly { output, detail }) => {
                payload = output.clone();
                steps.push(StepResult {
                    node_id: node.id.clone(),
                    node_type: node.node_type.as_str().to_string(),
                    node_name: display_name,
                    status: "stopped".to_string(),
                    duration_ms: started.elapsed().as_millis() as u64,
                    detail: Some(detail),
                    output,
                });
                return ExecutionSummary {
                    status: "success".to_string(),
                    stopped_early: true,
                    stopped_at: Some(node.id.clone()),
                    error: None,
                    final_output: payload,
                    steps,
                };
            }
            Err(err_msg) => {
                steps.push(StepResult {
                    node_id: node.id.clone(),
                    node_type: node.node_type.as_str().to_string(),
                    node_name: display_name,
                    status: "error".to_string(),
                    duration_ms: started.elapsed().as_millis() as u64,
                    detail: Some(err_msg.clone()),
                    output: json!({ "error": err_msg }),
                });
                return ExecutionSummary {
                    status: "error".to_string(),
                    stopped_early: false,
                    stopped_at: Some(node.id.clone()),
                    error: Some(err_msg),
                    final_output: payload,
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
        final_output: payload,
        steps,
    }
}

enum NodeOutcome {
    Continue {
        output: Value,
        detail: Option<String>,
    },
    StopEarly {
        output: Value,
        detail: String,
    },
}

async fn execute_single_node(
    client: &reqwest::Client,
    node: &WorkflowNode,
    payload: Value,
) -> Result<NodeOutcome, String> {
    match node.node_type {
        NodeType::HttpRequest => run_http_request(client, &node.config, &payload).await,
        NodeType::SetJson => run_set_json(&node.config, payload),
        NodeType::IfCondition => run_if_condition(&node.config, payload),
        NodeType::WebhookForward => run_webhook_forward(client, &node.config, payload).await,
        NodeType::Log => run_log(&node.id, &node.config, payload),
    }
}

async fn run_http_request(
    client: &reqwest::Client,
    config: &Value,
    payload: &Value,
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
    let url = interpolate_str(raw_url, payload).trim().to_string();
    validate_http_url(&url)?;

    let mut req = match method_str.as_str() {
        "GET" => client.get(&url),
        "POST" => client.post(&url),
        "PUT" => client.put(&url),
        other => {
            return Err(format!(
                "Unsupported HTTP method '{other}' (allowed: GET, POST, PUT)"
            ))
        }
    };

    let headers = build_headers(config.get("headers"), payload)?;
    if !headers.is_empty() {
        req = req.headers(headers);
    }

    if matches!(method_str.as_str(), "POST" | "PUT") {
        if let Some(body_cfg) = config.get("body") {
            if !body_cfg.is_null() {
                let interpolated = interpolate_value(body_cfg, payload);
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

    Ok(NodeOutcome::Continue {
        output,
        detail: Some(format!("{method_str} {url} -> {}", status.as_u16())),
    })
}

fn run_set_json(config: &Value, payload: Value) -> Result<NodeOutcome, String> {
    let raw_fields = config
        .get("fields")
        .ok_or_else(|| "set_json requires a 'fields' JSON object".to_string())?;

    let interpolated = interpolate_value(raw_fields, &payload);
    let updates = interpolated
        .as_object()
        .ok_or_else(|| "set_json 'fields' must be a JSON object".to_string())?;

    let updated_count = updates.len();
    let mut map = match payload {
        Value::Object(existing) => existing,
        Value::Null => Map::new(),
        other => {
            let mut m = Map::new();
            m.insert("input".to_string(), other);
            m
        }
    };

    for (k, v) in updates {
        map.insert(k.clone(), v.clone());
    }

    Ok(NodeOutcome::Continue {
        output: Value::Object(map),
        detail: Some(format!("Set {updated_count} field(s)")),
    })
}

fn run_if_condition(config: &Value, payload: Value) -> Result<NodeOutcome, String> {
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
        .map(|v| interpolate_value(v, &payload))
        .unwrap_or(Value::Null);

    let actual = lookup_path(&payload, field);

    let matched = match operator.as_str() {
        "exists" => actual.is_some_and(|v| !v.is_null()),
        "not_exists" => actual.is_none_or(|v| v.is_null()),
        "equals" => actual.is_some_and(|v| values_equal(v, &expected)),
        "not_equals" => !actual.is_some_and(|v| values_equal(v, &expected)),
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

    if matched {
        Ok(NodeOutcome::Continue {
            output: payload,
            detail: Some(format!("Condition '{field} {operator}' matched")),
        })
    } else {
        Ok(NodeOutcome::StopEarly {
            output: payload,
            detail: format!("Condition '{field} {operator}' evaluated false; stopped early"),
        })
    }
}

async fn run_webhook_forward(
    client: &reqwest::Client,
    config: &Value,
    payload: Value,
) -> Result<NodeOutcome, String> {
    let raw_url = config
        .get("url")
        .and_then(Value::as_str)
        .ok_or_else(|| "webhook_forward requires a 'url' field".to_string())?;
    let url = interpolate_str(raw_url, &payload).trim().to_string();
    validate_http_url(&url)?;

    let mut req = client.post(&url).json(&payload);
    let headers = build_headers(config.get("headers"), &payload)?;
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

    Ok(NodeOutcome::Continue {
        output: payload,
        detail: Some(format!("Forwarded POST {url} -> {}", status.as_u16())),
    })
}

fn run_log(node_id: &str, config: &Value, payload: Value) -> Result<NodeOutcome, String> {
    let prefix = config
        .get("message")
        .and_then(Value::as_str)
        .map(|m| interpolate_str(m, &payload))
        .unwrap_or_default();

    let serialized = serde_json::to_string(&payload).unwrap_or_else(|_| "null".to_string());
    if prefix.trim().is_empty() {
        println!("[rust-flow][node:{node_id}] {serialized}");
    } else {
        println!("[rust-flow][node:{node_id}] {prefix}: {serialized}");
    }

    Ok(NodeOutcome::Continue {
        output: payload,
        detail: Some(if prefix.trim().is_empty() {
            "Logged payload to stdout".to_string()
        } else {
            format!("Logged '{prefix}' to stdout")
        }),
    })
}

fn build_headers(raw_headers: Option<&Value>, payload: &Value) -> Result<HeaderMap, String> {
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
        let interpolated = interpolate_str(&raw_val, payload);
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
        Err(format!("URL must start with http:// or https:// (got '{url}')"))
    }
}

/// Replaces `{{path}}` placeholders in `template` using values looked up from `payload`.
pub fn interpolate_str(template: &str, payload: &Value) -> String {
    let mut result = String::with_capacity(template.len());
    let mut rest = template;

    while let Some(start) = rest.find("{{") {
        result.push_str(&rest[..start]);
        let after_open = &rest[start + 2..];
        if let Some(end) = after_open.find("}}") {
            let key = after_open[..end].trim();
            let normalized = key.strip_prefix("$json.").unwrap_or(key);
            if let Some(val) = lookup_path(payload, normalized) {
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

pub fn interpolate_value(val: &Value, payload: &Value) -> Value {
    match val {
        Value::String(s) => Value::String(interpolate_str(s, payload)),
        Value::Array(arr) => Value::Array(arr.iter().map(|v| interpolate_value(v, payload)).collect()),
        Value::Object(obj) => {
            let mut next = Map::with_capacity(obj.len());
            for (k, v) in obj {
                next.insert(k.clone(), interpolate_value(v, payload));
            }
            Value::Object(next)
        }
        other => other.clone(),
    }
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

    #[test]
    fn interpolates_nested_fields() {
        let payload = json!({
            "user": { "name": "Ada", "id": 42 },
            "tags": ["rust", "flow"]
        });
        assert_eq!(
            interpolate_str("https://api.example.com/u/{{user.id}}/{{user.name}}", &payload),
            "https://api.example.com/u/42/Ada"
        );
        assert_eq!(interpolate_str("tag={{tags.0}}", &payload), "tag=rust");
        assert_eq!(interpolate_str("missing={{nope}}", &payload), "missing=");
    }

    #[tokio::test]
    async fn executes_set_json_if_condition_and_log() {
        let client = reqwest::Client::new();
        let nodes = vec![
            WorkflowNode {
                id: "n1".into(),
                node_type: NodeType::SetJson,
                name: "Enrich".into(),
                config: json!({
                    "fields": {
                        "greeting": "Hello {{name}}",
                        "active": true
                    }
                }),
            },
            WorkflowNode {
                id: "n2".into(),
                node_type: NodeType::IfCondition,
                name: "Check active".into(),
                config: json!({
                    "field": "active",
                    "operator": "equals",
                    "value": true
                }),
            },
            WorkflowNode {
                id: "n3".into(),
                node_type: NodeType::Log,
                name: "Print".into(),
                config: json!({ "message": "Audit" }),
            },
        ];

        let summary = execute_workflow(&client, &nodes, json!({ "name": "Grace" })).await;
        assert_eq!(summary.status, "success");
        assert!(!summary.stopped_early);
        assert_eq!(summary.steps.len(), 3);
        assert_eq!(summary.final_output["greeting"], "Hello Grace");
        assert_eq!(summary.final_output["active"], true);
    }

    #[tokio::test]
    async fn stops_early_when_condition_is_false() {
        let client = reqwest::Client::new();
        let nodes = vec![
            WorkflowNode {
                id: "n1".into(),
                node_type: NodeType::IfCondition,
                name: "Gate".into(),
                config: json!({
                    "field": "plan",
                    "operator": "equals",
                    "value": "pro"
                }),
            },
            WorkflowNode {
                id: "n2".into(),
                node_type: NodeType::SetJson,
                name: "Should skip".into(),
                config: json!({ "fields": { "reached": true } }),
            },
        ];

        let summary = execute_workflow(&client, &nodes, json!({ "plan": "free" })).await;
        assert_eq!(summary.status, "success");
        assert!(summary.stopped_early);
        assert_eq!(summary.stopped_at.as_deref(), Some("n1"));
        assert_eq!(summary.steps.len(), 1);
        assert!(summary.final_output.get("reached").is_none());
    }
}
