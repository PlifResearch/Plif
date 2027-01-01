use serde::{Deserialize, Serialize};

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum AgentStatus {
    Queued,
    Running,
    Waiting,
    Completed,
    Failed,
    Stopped,
}

impl AgentStatus {
    pub fn is_active(self) -> bool {
        matches!(self, Self::Queued | Self::Running | Self::Waiting)
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum PhaseStatus {
    Pending,
    Running,
    Completed,
    Failed,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum WorkflowStatus {
    Running,
    Completed,
    Failed,
    Stopped,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct WorkflowPhase {
    pub title: String,
    pub status: PhaseStatus,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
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

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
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

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct AgentRequest {
    agent: String,
    waited: bool,
}

impl AgentRequest {
    pub fn call_id(agent: &str, call: &str) -> String {
        format!("{agent}/{call}")
    }

    pub fn of(call_id: Option<&str>) -> Option<Self> {
        let (agent, _) = call_id?.split_once('/')?;
        let number = agent.strip_prefix('a')?;
        let is_agent = !number.is_empty() && number.bytes().all(|digit| digit.is_ascii_digit());
        is_agent.then(|| Self {
            agent: agent.to_owned(),
            waited: false,
        })
    }

    pub fn is_over(&mut self, workflow: &WorkflowState) -> bool {
        let status = workflow
            .agents
            .iter()
            .find(|agent| agent.id == self.agent)
            .map(|agent| agent.status);
        let waits = status == Some(AgentStatus::Waiting);
        let gave_up = status.is_some_and(|status| !status.is_active());
        let over = gave_up || (self.waited && !waits);
        self.waited |= waits;
        over
    }
}

#[cfg(test)]
#[path = "workflow_tests.rs"]
mod tests;
