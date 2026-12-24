use serde::{Deserialize, Serialize};
use serde_json::Value;
use sqlx::FromRow;
use uuid::Uuid;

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
    pub disabled: bool,
    #[serde(default)]
    pub notes: String,
    #[serde(default)]
    pub credential_id: Option<Uuid>,
    #[serde(default)]
    pub retry_on_fail: bool,
    #[serde(default)]
    pub max_retries: u32,
    #[serde(default)]
    pub retry_delay_ms: u64,
    #[serde(default)]
    pub continue_on_fail: bool,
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
    ScheduleTrigger,
    ManualTrigger,
    EventTrigger,
    HttpRequest,
    SetJson,
    CodeTransform,
    IfCondition,
    Switch,
    LoopItems,
    Merge,
    Delay,
    WebhookForward,
    EmitEvent,
    DataTable,
    AiAgent,
    LlmChat,
    Log,
}

impl NodeType {
    pub fn as_str(&self) -> &'static str {
        match self {
            NodeType::WebhookTrigger => "webhook_trigger",
            NodeType::ScheduleTrigger => "schedule_trigger",
            NodeType::ManualTrigger => "manual_trigger",
            NodeType::EventTrigger => "event_trigger",
            NodeType::HttpRequest => "http_request",
            NodeType::SetJson => "set_json",
            NodeType::CodeTransform => "code_transform",
            NodeType::IfCondition => "if_condition",
            NodeType::Switch => "switch",
            NodeType::LoopItems => "loop_items",
            NodeType::Merge => "merge",
            NodeType::Delay => "delay",
            NodeType::WebhookForward => "webhook_forward",
            NodeType::EmitEvent => "emit_event",
            NodeType::DataTable => "data_table",
            NodeType::AiAgent => "ai_agent",
            NodeType::LlmChat => "llm_chat",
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
    pub attempts: u32,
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
    #[serde(default)]
    pub logs: Vec<String>,
}

#[derive(Debug, Clone, Serialize, FromRow)]
pub struct UserRow {
    pub id: Uuid,
    pub email: String,
    pub name: String,
    pub role: String,
    pub created_at: String,
}

#[derive(Debug, Clone, Serialize, FromRow)]
pub struct WorkspaceRow {
    pub id: Uuid,
    pub name: String,
    pub slug: String,
    pub settings: Value,
    pub created_at: String,
}

#[derive(Debug, Clone, Serialize, FromRow)]
pub struct WorkflowRow {
    pub id: Uuid,
    pub workspace_id: Option<Uuid>,
    pub name: String,
    pub description: String,
    pub tags: Value,
    pub active: bool,
    pub nodes: Value,
    pub connections: Value,
    pub settings: Value,
    pub updated_at: String,
}

#[derive(Debug, Clone, Serialize, FromRow)]
pub struct ExecutionRow {
    pub id: Uuid,
    pub workflow_id: Uuid,
    pub workspace_id: Option<Uuid>,
    pub trigger_mode: String,
    pub status: String,
    pub retry_count: i32,
    pub duration_ms: i64,
    pub output: Value,
    pub created_at: String,
}

#[derive(Debug, Clone, Serialize)]
pub struct CredentialSummary {
    pub id: Uuid,
    pub workspace_id: Uuid,
    pub name: String,
    pub cred_type: String,
    pub fields_masked: Value,
    pub updated_at: String,
}

#[derive(Debug, Clone, Serialize, FromRow)]
pub struct VariableRow {
    pub id: Uuid,
    pub workspace_id: Uuid,
    pub key: String,
    pub value: String,
    pub is_secret: bool,
    pub updated_at: String,
}

#[derive(Debug, Clone, Serialize, FromRow)]
pub struct DataTableRow {
    pub id: Uuid,
    pub workspace_id: Uuid,
    pub name: String,
    pub columns: Value,
    pub created_at: String,
}

#[derive(Debug, Clone, Serialize, FromRow)]
pub struct DataRecordRow {
    pub id: Uuid,
    pub table_id: Uuid,
    pub data: Value,
    pub created_at: String,
    pub updated_at: String,
}

#[derive(Debug, Clone, Serialize)]
pub struct LiveEvent {
    #[serde(rename = "type")]
    pub event_type: String,
    pub workflow_id: Uuid,
    pub execution_id: Uuid,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub node_id: Option<String>,
    pub status: String,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub step: Option<StepResult>,
}
