use std::ops::AddAssign;
use std::time::Duration;

use crate::{FileChange, Part, WorkflowState};

#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub enum Permission {
    ReadOnly,
    Plan,
    #[default]
    Auto,
    Bypass,
}

#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub enum TaskKind {
    #[default]
    Chat,
    Goal,
    UltraReview,
    Compact,
}

#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct Task {
    pub parts: Vec<Part>,
    pub kind: TaskKind,
    pub skills: Vec<String>,
    pub paths: Vec<String>,
    pub intent: Option<String>,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Op {
    UserInput(Vec<Part>),
    Task(Task),
    Permission(Permission),
    Effort(Option<String>),
    Sandbox(bool),
    StopWorkflow {
        workflow: String,
        agent: Option<String>,
    },
    Interrupt,
    Shutdown,
}

#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub struct Usage {
    pub input_tokens: u64,
    pub cached_input_tokens: u64,
    pub output_tokens: u64,
    pub reasoning_tokens: u64,
}

impl AddAssign for Usage {
    fn add_assign(&mut self, other: Self) {
        self.input_tokens += other.input_tokens;
        self.cached_input_tokens += other.cached_input_tokens;
        self.output_tokens += other.output_tokens;
        self.reasoning_tokens += other.reasoning_tokens;
    }
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum TurnOutcome {
    Completed,
    Interrupted,
    Failed(String),
}

#[derive(Debug, Clone, PartialEq, Eq, serde::Deserialize)]
pub struct Choice {
    pub label: String,
    #[serde(default)]
    pub description: String,
}

#[derive(Debug, Clone, PartialEq, Eq, serde::Deserialize)]
pub struct Question {
    pub question: String,
    pub options: Vec<Choice>,
    #[serde(default, rename = "multiSelect", alias = "multi_select")]
    pub multi_select: bool,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Interaction {
    Questions(Vec<Question>),
    Plan { path: String, markdown: String },
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Reply {
    Cancel,
    Answers(Vec<Vec<String>>),
    Approve { markdown: String, clear: bool },
    Revise(String),
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Event {
    TurnStarted,
    Interaction {
        id: u64,
        request: Interaction,
    },
    ModeChanged(Permission),
    SideUsage(Usage),
    ApprovalRequested {
        id: u64,
        call_id: Option<String>,
        name: String,
        arguments: String,
        reason: Option<String>,
    },
    TextDelta(String),
    Notice(String),
    Retrying {
        attempt: u32,
        max_attempts: u32,
        delay: Duration,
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
        content: Vec<Part>,
        changes: Vec<FileChange>,
    },
    Usage(Usage),
    Compacted {
        usage: Usage,
        estimated_tokens: u64,
    },
    Warning(String),
    Workflow(WorkflowState),
    TurnEnded {
        outcome: TurnOutcome,
        armed_monitors: usize,
    },
}
