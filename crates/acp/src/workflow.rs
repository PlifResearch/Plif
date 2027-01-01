use agent_client_protocol::v1::schema::{
    Plan, PlanEntry, PlanEntryPriority, PlanEntryStatus as Entry,
};
use plif_protocol::{AgentStatus, PhaseStatus, WorkflowState, WorkflowStatus};

#[derive(Default)]
pub struct Board {
    shown: Vec<PlanEntry>,
    active_agents: usize,
}

pub struct Shown {
    pub plan: Plan,
    pub is_final: bool,
}

impl Board {
    pub fn update(&mut self, workflow: &WorkflowState) -> Option<Shown> {
        self.active_agents = workflow
            .agents
            .iter()
            .filter(|agent| agent.status.is_active())
            .count();
        let entries = entries(workflow);
        if entries == self.shown {
            return None;
        }
        self.shown.clone_from(&entries);
        Some(Shown {
            plan: Plan::new(entries),
            is_final: workflow.status != WorkflowStatus::Running,
        })
    }

    pub fn has_agents_at_work(&self) -> bool {
        self.active_agents > 0
    }
}

fn entry(text: String, status: Entry) -> PlanEntry {
    PlanEntry::new(text, PlanEntryPriority::Medium, status)
}

fn entries(workflow: &WorkflowState) -> Vec<PlanEntry> {
    let mut entries = Vec::new();
    for (index, phase) in workflow.phases.iter().enumerate() {
        let (note, status) = match phase.status {
            PhaseStatus::Pending => ("", Entry::Pending),
            PhaseStatus::Running => ("", Entry::InProgress),
            PhaseStatus::Completed => ("", Entry::Completed),
            PhaseStatus::Failed => (" · failed", Entry::Completed),
        };
        entries.push(entry(format!("{}{note}", phase.title), status));
        for agent in workflow.agents.iter().filter(|agent| agent.phase == index) {
            let (note, status) = match agent.status {
                AgentStatus::Queued => ("", Entry::Pending),
                AgentStatus::Running | AgentStatus::Waiting => ("", Entry::InProgress),
                AgentStatus::Completed => ("", Entry::Completed),
                AgentStatus::Failed => (" · failed", Entry::Completed),
                AgentStatus::Stopped => (" · stopped", Entry::Completed),
            };
            entries.push(entry(
                format!("{} · {} ({}){note}", phase.title, agent.label, agent.id),
                status,
            ));
        }
    }
    entries
}

#[cfg(test)]
#[path = "workflow_tests.rs"]
mod tests;
