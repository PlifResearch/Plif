use std::time::{Duration, Instant};

use plif_protocol::{AgentStatus, PhaseStatus, WorkflowAgent, WorkflowState, WorkflowStatus};

use crate::text::Line;
use crate::theme;

const SHOWN_AGENTS: usize = 4;
const LONGEST_NAME: usize = 26;

pub(crate) struct Workflow {
    state: WorkflowState,
    seen: Instant,
}

impl Workflow {
    pub(crate) fn open(state: WorkflowState) -> Option<Self> {
        (state.status == WorkflowStatus::Running).then(|| Self {
            state,
            seen: Instant::now(),
        })
    }

    fn active(&self) -> impl Iterator<Item = &WorkflowAgent> {
        self.state
            .agents
            .iter()
            .filter(|agent| agent.status.is_active())
    }

    pub(crate) fn active_agents(&self) -> usize {
        self.active().count()
    }

    pub(crate) fn elapsed(&self) -> Duration {
        Duration::from_millis(self.state.elapsed_ms) + self.seen.elapsed()
    }

    pub(crate) fn lines(&self, elapsed: &str, width: usize, rows: usize) -> Vec<Line> {
        let mut lines = vec![self.heading(elapsed)];
        let shown: Vec<&WorkflowAgent> = self.active().take(SHOWN_AGENTS).collect();
        let names: Vec<Line> = shown
            .iter()
            .map(|agent| {
                Line::styled(&agent.id, theme::accent())
                    .with(" ", theme::muted())
                    .with(&agent.label, theme::code_block())
                    .truncate(LONGEST_NAME)
            })
            .collect();
        let column = names.iter().map(Line::width).max().unwrap_or(0);
        for (agent, mut line) in shown.into_iter().zip(names) {
            line.pad_to(column);
            let style = if agent.status == AgentStatus::Waiting {
                theme::warning()
            } else {
                theme::muted()
            };
            let activity = agent.activity.as_deref().unwrap_or("Starting");
            lines.push(line.with("  ", style).with(activity, style));
        }
        let hidden = self.active_agents().saturating_sub(SHOWN_AGENTS);
        if hidden > 0 {
            lines.push(Line::styled(&format!("{hidden} more"), theme::muted()));
        }
        lines.truncate(rows.max(1));
        lines.iter().map(|line| line.truncate(width)).collect()
    }

    fn heading(&self, elapsed: &str) -> Line {
        let mut line = Line::styled("Workflow  ", theme::accent().bold())
            .with(&self.state.name, theme::code_block());
        let phases = &self.state.phases;
        if let Some(at) = phases
            .iter()
            .rposition(|phase| phase.status != PhaseStatus::Pending)
        {
            line.push(
                &format!(
                    " · phase {} of {}, {}",
                    at + 1,
                    phases.len(),
                    phases[at].title
                ),
                theme::muted(),
            );
        }
        for (status, word, style) in [
            (AgentStatus::Completed, "done", theme::muted()),
            (AgentStatus::Failed, "failed", theme::failure()),
            (AgentStatus::Stopped, "stopped", theme::muted()),
        ] {
            let count = self
                .state
                .agents
                .iter()
                .filter(|agent| agent.status == status)
                .count();
            if count > 0 {
                line.push(&format!(" · {count} {word}"), style);
            }
        }
        line.push(&format!(" · {elapsed}"), theme::muted());
        line
    }
}

#[cfg(test)]
#[path = "workflow_tests.rs"]
mod tests;
