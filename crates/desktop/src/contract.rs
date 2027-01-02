use serde::{Deserialize, Serialize};

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Permission {
    ReadOnly,
    Plan,
    Auto,
    Bypass,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum TaskKind {
    Chat,
    Goal,
    UltraReview,
    Compact,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
pub struct Usage {
    pub input_tokens: u64,
    pub cached_input_tokens: u64,
    pub output_tokens: u64,
    pub reasoning_tokens: u64,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
#[serde(rename_all = "lowercase")]
pub enum Platform {
    Linux,
    Macos,
    Windows,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct ProviderInfo {
    pub id: String,
    pub label: String,
    pub needs_base_url: bool,
    pub models: Vec<String>,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct AppState {
    pub version: String,
    pub platform: Platform,
    pub needs_setup: bool,
    pub provider: String,
    pub model: String,
    pub models: Vec<String>,
    pub effort: Option<String>,
    pub efforts: Vec<String>,
    pub sandbox: bool,
    pub providers: Vec<ProviderInfo>,
    pub recent_projects: Vec<String>,
    pub key_saved: bool,
    pub key_location: String,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(default)]
pub struct Preferences {
    pub palette: String,
    pub text_size: String,
    pub sidebar_open: Option<bool>,
    pub expanded_projects: Vec<String>,
    pub permission: Permission,
    pub last_project: Option<String>,
}

impl Default for Preferences {
    fn default() -> Self {
        Self {
            palette: "graphite".to_owned(),
            text_size: "normal".to_owned(),
            sidebar_open: None,
            expanded_projects: Vec::new(),
            permission: Permission::Auto,
            last_project: None,
        }
    }
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct SkillInfo {
    pub id: String,
    pub name: String,
    pub description: String,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct ChatInfo {
    pub id: String,
    pub title: String,
    pub updated_ms: u64,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct ProjectInfo {
    pub path: String,
    pub name: String,
    pub chats: Vec<ChatInfo>,
}

#[derive(Debug, Clone, PartialEq, Serialize)]
pub struct ChatOpened {
    pub session: SessionInfo,
    pub history: Vec<serde_json::Value>,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct ChatStorage {
    pub location: String,
    pub count: usize,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct ServerInfo {
    pub name: String,
    pub enabled: bool,
    pub detail: Option<String>,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct PluginList {
    pub skills: Vec<SkillInfo>,
    pub servers: Vec<ServerInfo>,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
#[serde(rename_all = "snake_case")]
pub enum AgentStatus {
    Queued,
    Running,
    Waiting,
    Completed,
    Failed,
    Stopped,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct WorkflowAgent {
    pub id: String,
    pub label: String,
    pub phase: usize,
    pub task: String,
    pub status: AgentStatus,
    pub branch: Option<String>,
    pub activity: Option<String>,
    pub tool_calls: u64,
    pub input_tokens: u64,
    pub output_tokens: u64,
    pub changed_files: u64,
    pub elapsed_ms: u64,
    pub summary: Option<String>,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
#[serde(rename_all = "snake_case")]
pub enum PhaseStatus {
    Pending,
    Running,
    Completed,
    Failed,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct WorkflowPhase {
    pub title: String,
    pub status: PhaseStatus,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
#[serde(rename_all = "snake_case")]
pub enum WorkflowStatus {
    Running,
    Completed,
    Failed,
    Stopped,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct WorkflowState {
    pub id: String,
    pub name: String,
    pub goal: String,
    pub status: WorkflowStatus,
    pub phases: Vec<WorkflowPhase>,
    pub agents: Vec<WorkflowAgent>,
    pub note: Option<String>,
    pub elapsed_ms: u64,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct SessionInfo {
    pub id: String,
    pub chat: String,
    pub project: String,
    pub branch: Option<String>,
    pub model: String,
    pub effort: Option<String>,
    pub permission: Permission,
    pub sandbox: bool,
    pub skills: Vec<SkillInfo>,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct BranchInfo {
    pub name: String,
    pub label: Option<String>,
    pub worktree: bool,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct FileChange {
    pub path: String,
    pub old: Option<String>,
    pub new: String,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
#[serde(tag = "type", rename_all = "snake_case")]
pub enum Content {
    Text { text: String },
    Image { media_type: String, data: String },
}

#[derive(Clone, Serialize, Deserialize)]
pub struct ImageInput {
    pub media_type: String,
    pub data: String,
}

#[derive(Debug, Clone, PartialEq, Eq, Deserialize)]
#[serde(tag = "type", rename_all = "snake_case")]
pub enum Reply {
    Cancel,
    Answers { answers: Vec<Vec<String>> },
    Approve { markdown: String, clear: bool },
    Revise { text: String },
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct Choice {
    pub label: String,
    pub description: String,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct Question {
    pub question: String,
    pub options: Vec<Choice>,
    pub multi_select: bool,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
#[serde(tag = "type", rename_all = "snake_case")]
pub enum Interaction {
    Questions { questions: Vec<Question> },
    Plan { path: String, markdown: String },
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
#[serde(tag = "type", rename_all = "snake_case")]
pub enum Outcome {
    Completed,
    Interrupted,
    Failed { message: String },
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
#[serde(tag = "type", rename_all = "snake_case")]
pub enum PlifEvent {
    Workflow {
        workflow: WorkflowState,
    },
    TurnStarted,
    Interaction {
        id: u64,
        request: Interaction,
    },
    ModeChanged {
        permission: Permission,
    },
    SideUsage {
        usage: Usage,
    },
    ApprovalRequested {
        id: u64,
        call_id: Option<String>,
        name: String,
        arguments: String,
        reason: Option<String>,
    },
    TextDelta {
        text: String,
    },
    Notice {
        text: String,
    },
    Retrying {
        attempt: u32,
        max_attempts: u32,
        delay_ms: u64,
        reason: String,
    },
    ToolStarted {
        call_id: String,
        name: String,
        arguments: String,
    },
    ToolRunning {
        call_id: String,
    },
    ToolFinished {
        call_id: String,
        name: String,
        is_error: bool,
        summary: String,
        content: Vec<Content>,
        changes: Vec<FileChange>,
    },
    Usage {
        usage: Usage,
    },
    Compacted {
        usage: Usage,
        estimated_tokens: u64,
    },
    Warning {
        text: String,
    },
    TurnEnded {
        outcome: Outcome,
        armed_monitors: usize,
    },
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct Envelope {
    pub session: String,
    pub event: PlifEvent,
}
