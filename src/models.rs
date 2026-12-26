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
    pub pinned_data: Option<Value>,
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
    FilterSort,
    SplitOut,
    IfCondition,
    Switch,
    LoopItems,
    Merge,
    Delay,
    WaitApproval,
    SubWorkflow,
    WebhookForward,
    EmitEvent,
    DataTable,
    VectorMemory,
    McpClient,
    IntegrationAction,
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
            NodeType::FilterSort => "filter_sort",
            NodeType::SplitOut => "split_out",
            NodeType::IfCondition => "if_condition",
            NodeType::Switch => "switch",
            NodeType::LoopItems => "loop_items",
            NodeType::Merge => "merge",
            NodeType::Delay => "delay",
            NodeType::WaitApproval => "wait_approval",
            NodeType::SubWorkflow => "sub_workflow",
            NodeType::WebhookForward => "webhook_forward",
            NodeType::EmitEvent => "emit_event",
            NodeType::DataTable => "data_table",
            NodeType::VectorMemory => "vector_memory",
            NodeType::McpClient => "mcp_client",
            NodeType::IntegrationAction => "integration_action",
            NodeType::AiAgent => "ai_agent",
            NodeType::LlmChat => "llm_chat",
            NodeType::Log => "log",
        }
    }

    pub fn required_feature(&self) -> Option<&'static str> {
        match self {
            NodeType::AiAgent
            | NodeType::LlmChat
            | NodeType::VectorMemory
            | NodeType::McpClient => Some("ai_nodes"),
            NodeType::ScheduleTrigger | NodeType::EventTrigger | NodeType::EmitEvent => {
                Some("schedules")
            }
            NodeType::LoopItems
            | NodeType::Switch
            | NodeType::CodeTransform
            | NodeType::FilterSort
            | NodeType::SplitOut
            | NodeType::SubWorkflow
            | NodeType::WaitApproval
            | NodeType::Merge
            | NodeType::DataTable => Some("advanced_nodes"),
            _ => None,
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
    pub is_platform_admin: bool,
    pub suspended: bool,
    pub public_key: Option<String>,
    pub key_fingerprint: Option<String>,
    pub key_version: i32,
    pub created_at: String,
}

#[derive(Debug, Clone, Serialize, FromRow)]
pub struct WorkspaceRow {
    pub id: Uuid,
    pub name: String,
    pub slug: String,
    pub settings: Value,
    pub suspended: bool,
    pub zk_key_version: i32,
    pub created_at: String,
}

#[derive(Debug, Clone, Serialize, FromRow)]
pub struct PlanRow {
    pub id: String,
    pub name: String,
    pub tagline: String,
    pub price_monthly_cents: i32,
    pub price_annual_cents: i32,
    pub max_active_workflows: i32,
    pub max_monthly_executions: i32,
    pub retention_days: i32,
    pub max_team_members: i32,
    pub features: Value,
    pub is_public: bool,
    pub sort_order: i32,
}

#[derive(Debug, Clone, Serialize, FromRow)]
pub struct SubscriptionRow {
    pub id: Uuid,
    pub workspace_id: Uuid,
    pub plan_id: String,
    pub billing_cycle: String,
    pub status: String,
    pub cancel_at_period_end: bool,
    pub current_period_start: String,
    pub current_period_end: String,
    pub payment_method_last4: Option<String>,
    pub payment_brand: Option<String>,
    pub updated_at: String,
}

#[derive(Debug, Clone, Serialize, FromRow)]
pub struct InvoiceRow {
    pub id: Uuid,
    pub workspace_id: Uuid,
    pub plan_id: String,
    pub amount_cents: i32,
    pub currency: String,
    pub status: String,
    pub description: String,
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
    pub sticky_notes: Value,
    pub error_workflow_id: Option<Uuid>,
    pub version: i32,
    pub updated_at: String,
}

#[derive(Debug, Clone, Serialize, FromRow)]
pub struct WorkflowVersionRow {
    pub id: Uuid,
    pub workflow_id: Uuid,
    pub version: i32,
    pub name: String,
    pub nodes: Value,
    pub connections: Value,
    pub sticky_notes: Value,
    pub created_by_email: String,
    pub created_at: String,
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

#[derive(Debug, Clone, Serialize, FromRow)]
pub struct ApprovalRequestRow {
    pub id: Uuid,
    pub execution_id: Uuid,
    pub workflow_id: Uuid,
    pub workspace_id: Uuid,
    pub node_id: String,
    pub title: String,
    pub message: String,
    pub status: String,
    pub payload: Value,
    pub decided_by: Option<String>,
    pub created_at: String,
}

#[derive(Debug, Clone, Serialize, FromRow)]
pub struct CredentialSummary {
    pub id: Uuid,
    pub workspace_id: Uuid,
    pub name: String,
    pub cred_type: String,
    pub is_zk: bool,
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

#[derive(Debug, Clone, Serialize, FromRow)]
pub struct SessionInfoRow {
    pub id: Uuid,
    pub user_agent: String,
    pub ip_hint: String,
    pub is_current: bool,
    pub created_at: String,
    pub expires_at: String,
}

#[derive(Debug, Clone, Serialize, FromRow)]
pub struct SecurityEventRow {
    pub id: Uuid,
    pub event_type: String,
    pub severity: String,
    pub summary: String,
    pub actor_email: String,
    pub created_at: String,
}

#[derive(Debug, Clone, Serialize, FromRow)]
pub struct ZkVaultItemRow {
    pub id: Uuid,
    pub workspace_id: Uuid,
    pub label: String,
    pub item_type: String,
    pub key_version: i32,
    pub ciphertext: String,
    pub iv: String,
    pub updated_at: String,
}

#[derive(Debug, Clone, Serialize, FromRow)]
pub struct WorkspaceKeyEnvelopeRow {
    pub workspace_id: Uuid,
    pub user_id: Uuid,
    pub user_email: String,
    pub user_name: String,
    pub public_key: Option<String>,
    pub key_fingerprint: Option<String>,
    pub key_version: i32,
    pub wrapped_key: Option<String>,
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
