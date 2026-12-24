use serde::Serialize;
use serde_json::{json, Value};

#[derive(Debug, Clone, Serialize)]
pub struct WorkflowTemplate {
    pub id: &'static str,
    pub name: &'static str,
    pub category: &'static str,
    pub description: &'static str,
    pub tags: Vec<&'static str>,
    pub nodes: Value,
    pub connections: Value,
}

pub fn builtin_templates() -> Vec<WorkflowTemplate> {
    vec![
        WorkflowTemplate {
            id: "webhook-branch-alert",
            name: "Webhook Triage & HTTP Alert",
            category: "Operations",
            description: "Receives a webhook payload, enriches metadata, branches on plan/priority, and posts high-priority alerts.",
            tags: vec!["webhook", "if", "http"],
            nodes: json!([
                { "id": "t1", "type": "webhook_trigger", "name": "Webhook Trigger", "x": 60, "y": 190, "config": {} },
                { "id": "s1", "type": "set_json", "name": "Enrich Metadata", "x": 340, "y": 190, "config": { "mode": "merge", "fields": { "received_at": "{{$now}}", "trace_id": "{{$uuid}}" } } },
                { "id": "if1", "type": "if_condition", "name": "Is Pro Plan?", "x": 630, "y": 190, "config": { "field": "user.plan", "operator": "equals", "value": "pro" } },
                { "id": "h1", "type": "http_request", "name": "Post VIP Webhook", "x": 940, "y": 90, "config": { "method": "POST", "url": "https://httpbin.org/post", "headers": {}, "body": { "vip": true, "user": "{{user.name}}", "trace": "{{trace_id}}" } } },
                { "id": "l1", "type": "log", "name": "Log Standard", "x": 940, "y": 280, "config": { "message": "Standard event {{trace_id}}" } }
            ]),
            connections: json!([
                { "id": "e1", "from": "t1", "from_port": "main", "to": "s1" },
                { "id": "e2", "from": "s1", "from_port": "main", "to": "if1" },
                { "id": "e3", "from": "if1", "from_port": "true", "to": "h1" },
                { "id": "e4", "from": "if1", "from_port": "false", "to": "l1" }
            ]),
        },
        WorkflowTemplate {
            id: "ai-support-agent",
            name: "AI Support Agent with Memory & Data Table",
            category: "AI Agents",
            description: "Handles incoming support messages using an LLM Agent with persistent Postgres conversation memory and Data Table lookup tools.",
            tags: vec!["ai", "agent", "memory"],
            nodes: json!([
                { "id": "t1", "type": "webhook_trigger", "name": "Chat Webhook", "x": 60, "y": 180, "config": {} },
                { "id": "ai1", "type": "ai_agent", "name": "Support Agent", "x": 360, "y": 180, "config": { "provider": "openai", "model": "gpt-4o-mini", "system_prompt": "You are a concise RustFlow support assistant. Use tools when helpful.", "prompt": "{{message}}", "session_key": "{{session_id}}", "memory_window": 10, "temperature": 0.2, "tools": ["calculator", "current_time", "data_table_lookup", "data_table_insert"] } },
                { "id": "l1", "type": "log", "name": "Audit Reply", "x": 680, "y": 180, "config": { "message": "AI replied" } }
            ]),
            connections: json!([
                { "id": "e1", "from": "t1", "from_port": "main", "to": "ai1" },
                { "id": "e2", "from": "ai1", "from_port": "main", "to": "l1" }
            ]),
        },
        WorkflowTemplate {
            id: "scheduled-health-monitor",
            name: "Scheduled API Health Check",
            category: "Monitoring",
            description: "Periodically checks an API endpoint on a schedule, branches on status, and emits an alert event if needed.",
            tags: vec!["schedule", "monitoring", "events"],
            nodes: json!([
                { "id": "sch1", "type": "schedule_trigger", "name": "Every 5 Minutes", "x": 60, "y": 180, "config": { "interval_seconds": 300 } },
                { "id": "http1", "type": "http_request", "name": "Check Endpoint", "x": 350, "y": 180, "continue_on_fail": true, "config": { "method": "GET", "url": "https://httpbin.org/status/200", "headers": {} } },
                { "id": "if1", "type": "if_condition", "name": "Has Error?", "x": 640, "y": 180, "config": { "field": "error", "operator": "exists", "value": "" } },
                { "id": "ev1", "type": "emit_event", "name": "Emit Outage Event", "x": 940, "y": 90, "config": { "event_name": "api_down" } },
                { "id": "l1", "type": "log", "name": "Log Healthy", "x": 940, "y": 270, "config": { "message": "Service healthy" } }
            ]),
            connections: json!([
                { "id": "e1", "from": "sch1", "from_port": "main", "to": "http1" },
                { "id": "e2", "from": "http1", "from_port": "main", "to": "if1" },
                { "id": "e3", "from": "if1", "from_port": "true", "to": "ev1" },
                { "id": "e4", "from": "if1", "from_port": "false", "to": "l1" }
            ]),
        },
        WorkflowTemplate {
            id: "batch-loop-datatable",
            name: "Batch Item Loop & Data Table Store",
            category: "Data Pipelines",
            description: "Splits an incoming items array, transforms each batch inside a loop, persists to a Data Table, and logs completion.",
            tags: vec!["loop", "data-table", "etl"],
            nodes: json!([
                { "id": "m1", "type": "manual_trigger", "name": "Manual Run", "x": 60, "y": 200, "config": {} },
                { "id": "lp1", "type": "loop_items", "name": "Loop Items", "x": 350, "y": 200, "config": { "items_path": "items", "batch_size": 1 } },
                { "id": "tr1", "type": "set_json", "name": "Tag Item", "x": 660, "y": 100, "config": { "mode": "merge", "fields": { "processed_at": "{{$now}}" } } },
                { "id": "l1", "type": "log", "name": "Done Summary", "x": 660, "y": 300, "config": { "message": "Batch loop complete" } }
            ]),
            connections: json!([
                { "id": "e1", "from": "m1", "from_port": "main", "to": "lp1" },
                { "id": "e2", "from": "lp1", "from_port": "loop", "to": "tr1" },
                { "id": "e3", "from": "lp1", "from_port": "done", "to": "l1" }
            ]),
        },
        WorkflowTemplate {
            id: "switch-event-router",
            name: "Multi-Branch Event Switch Router",
            category: "Flow Control",
            description: "Routes incoming events to dedicated branches using Switch (signup, upgrade, or default fallback).",
            tags: vec!["switch", "routing"],
            nodes: json!([
                { "id": "t1", "type": "webhook_trigger", "name": "Event Webhook", "x": 60, "y": 210, "config": {} },
                { "id": "sw1", "type": "switch", "name": "Route Event", "x": 350, "y": 210, "config": { "field": "event", "cases": [{ "value": "signup" }, { "value": "upgrade" }] } },
                { "id": "s0", "type": "set_json", "name": "Handle Signup", "x": 680, "y": 70, "config": { "mode": "merge", "fields": { "pipeline": "onboarding" } } },
                { "id": "s1", "type": "set_json", "name": "Handle Upgrade", "x": 680, "y": 210, "config": { "mode": "merge", "fields": { "pipeline": "billing_vip" } } },
                { "id": "sd", "type": "log", "name": "Fallback Log", "x": 680, "y": 350, "config": { "message": "Unhandled event {{event}}" } }
            ]),
            connections: json!([
                { "id": "e1", "from": "t1", "from_port": "main", "to": "sw1" },
                { "id": "e2", "from": "sw1", "from_port": "case_0", "to": "s0" },
                { "id": "e3", "from": "sw1", "from_port": "case_1", "to": "s1" },
                { "id": "e4", "from": "sw1", "from_port": "default", "to": "sd" }
            ]),
        },
    ]
}
