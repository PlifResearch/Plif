use std::path::Path;

use plif_protocol as core;

use crate::contract::{
    AgentStatus, Choice, Content, FileChange, Interaction, Outcome, Permission, PhaseStatus,
    PlifEvent, Question, Usage, WorkflowAgent, WorkflowPhase, WorkflowState, WorkflowStatus,
};

pub(crate) fn permission_from_core(mode: core::Permission) -> Permission {
    match mode {
        core::Permission::ReadOnly => Permission::ReadOnly,
        core::Permission::Plan => Permission::Plan,
        core::Permission::Auto => Permission::Auto,
        core::Permission::Bypass => Permission::Bypass,
    }
}

pub(crate) fn permission_to_core(mode: Permission) -> core::Permission {
    match mode {
        Permission::ReadOnly => core::Permission::ReadOnly,
        Permission::Plan => core::Permission::Plan,
        Permission::Auto => core::Permission::Auto,
        Permission::Bypass => core::Permission::Bypass,
    }
}

pub(crate) fn redact(text: String, secret: &str) -> String {
    if secret.is_empty() || !text.contains(secret) {
        text
    } else {
        text.replace(secret, "***")
    }
}

pub(crate) fn convert(event: core::Event, project: &Path, secret: &str) -> PlifEvent {
    match event {
        core::Event::Workflow(state) => PlifEvent::Workflow {
            workflow: workflow(state, secret),
        },
        core::Event::TurnStarted => PlifEvent::TurnStarted,
        core::Event::Interaction { id, request } => PlifEvent::Interaction {
            id,
            request: interaction(request),
        },
        core::Event::ModeChanged(mode) => PlifEvent::ModeChanged {
            permission: permission_from_core(mode),
        },
        core::Event::SideUsage(value) => PlifEvent::SideUsage {
            usage: usage(value),
        },
        core::Event::ApprovalRequested {
            id,
            call_id,
            name,
            arguments,
            reason,
        } => PlifEvent::ApprovalRequested {
            id,
            call_id,
            name,
            arguments,
            reason,
        },
        core::Event::TextDelta(text) => PlifEvent::TextDelta { text },
        core::Event::Notice(text) => PlifEvent::Notice {
            text: redact(text, secret),
        },
        core::Event::Retrying {
            attempt,
            max_attempts,
            delay,
            reason,
        } => PlifEvent::Retrying {
            attempt,
            max_attempts,
            delay_ms: u64::try_from(delay.as_millis()).unwrap_or(u64::MAX),
            reason: redact(reason, secret),
        },
        core::Event::ToolStarted {
            call_id,
            name,
            arguments,
        } => PlifEvent::ToolStarted {
            call_id,
            name,
            arguments,
        },
        core::Event::ToolRunning { call_id } => PlifEvent::ToolRunning { call_id },
        core::Event::ToolFinished {
            call_id,
            name,
            is_error,
            summary,
            content,
            changes,
        } => PlifEvent::ToolFinished {
            call_id,
            name,
            is_error,
            summary,
            content: content.into_iter().map(part).collect(),
            changes: changes
                .into_iter()
                .map(|change| file_change(change, project))
                .collect(),
        },
        core::Event::Usage(value) => PlifEvent::Usage {
            usage: usage(value),
        },
        core::Event::Compacted {
            usage: value,
            estimated_tokens,
        } => PlifEvent::Compacted {
            usage: usage(value),
            estimated_tokens,
        },
        core::Event::Warning(text) => PlifEvent::Warning {
            text: redact(text, secret),
        },
        core::Event::TurnEnded {
            outcome,
            armed_monitors,
        } => PlifEvent::TurnEnded {
            outcome: match outcome {
                core::TurnOutcome::Completed => Outcome::Completed,
                core::TurnOutcome::Interrupted => Outcome::Interrupted,
                core::TurnOutcome::Failed(message) => Outcome::Failed {
                    message: redact(message, secret),
                },
            },
            armed_monitors,
        },
    }
}

fn workflow(state: core::WorkflowState, secret: &str) -> WorkflowState {
    WorkflowState {
        id: state.id,
        name: state.name,
        goal: state.goal,
        status: match state.status {
            core::WorkflowStatus::Running => WorkflowStatus::Running,
            core::WorkflowStatus::Completed => WorkflowStatus::Completed,
            core::WorkflowStatus::Failed => WorkflowStatus::Failed,
            core::WorkflowStatus::Stopped => WorkflowStatus::Stopped,
        },
        phases: state.phases.into_iter().map(phase).collect(),
        agents: state
            .agents
            .into_iter()
            .map(|value| agent(value, secret))
            .collect(),
        note: state.note,
        elapsed_ms: state.elapsed_ms,
    }
}

fn phase(value: core::WorkflowPhase) -> WorkflowPhase {
    WorkflowPhase {
        title: value.title,
        status: match value.status {
            core::PhaseStatus::Pending => PhaseStatus::Pending,
            core::PhaseStatus::Running => PhaseStatus::Running,
            core::PhaseStatus::Completed => PhaseStatus::Completed,
            core::PhaseStatus::Failed => PhaseStatus::Failed,
        },
    }
}

fn agent(value: core::WorkflowAgent, secret: &str) -> WorkflowAgent {
    WorkflowAgent {
        id: value.id,
        label: value.label,
        phase: value.phase,
        task: value.task,
        status: match value.status {
            core::AgentStatus::Queued => AgentStatus::Queued,
            core::AgentStatus::Running => AgentStatus::Running,
            core::AgentStatus::Waiting => AgentStatus::Waiting,
            core::AgentStatus::Completed => AgentStatus::Completed,
            core::AgentStatus::Failed => AgentStatus::Failed,
            core::AgentStatus::Stopped => AgentStatus::Stopped,
        },
        branch: value.branch,
        activity: value.activity.map(|text| redact(text, secret)),
        tool_calls: value.tool_calls,
        input_tokens: value.input_tokens,
        output_tokens: value.output_tokens,
        changed_files: value.changed_files,
        elapsed_ms: value.elapsed_ms,
        summary: value.summary.map(|text| redact(text, secret)),
    }
}

fn usage(value: core::Usage) -> Usage {
    Usage {
        input_tokens: value.input_tokens,
        cached_input_tokens: value.cached_input_tokens,
        output_tokens: value.output_tokens,
        reasoning_tokens: value.reasoning_tokens,
    }
}

fn part(value: core::Part) -> Content {
    match value {
        core::Part::Text(text) => Content::Text { text },
        core::Part::Image(image) => Content::Image {
            media_type: image.media_type,
            data: image.data,
        },
    }
}

pub(crate) fn file_change(change: core::FileChange, project: &Path) -> FileChange {
    let path = change.path.strip_prefix(project).unwrap_or(&change.path);
    FileChange {
        path: path
            .to_string_lossy()
            .replace(std::path::MAIN_SEPARATOR, "/"),
        old: change.old,
        new: change.new,
    }
}

fn interaction(request: core::Interaction) -> Interaction {
    match request {
        core::Interaction::Questions(questions) => Interaction::Questions {
            questions: questions.into_iter().map(question).collect(),
        },
        core::Interaction::Plan { path, markdown } => Interaction::Plan { path, markdown },
    }
}

fn question(value: core::Question) -> Question {
    Question {
        question: value.question,
        options: value
            .options
            .into_iter()
            .map(|choice| Choice {
                label: choice.label,
                description: choice.description,
            })
            .collect(),
        multi_select: value.multi_select,
    }
}

#[cfg(test)]
#[path = "events_tests.rs"]
mod tests;
