use std::io::Write;
use std::time::Instant;

use plif_protocol::{AgentRequest, Event, TurnOutcome, WorkflowState};
use plif_tools::call_preview;

use super::{ANSWER_GUARD, App, Approval, Retry, Screen, Turn, compact_count};
use crate::commands;
use crate::dialog::Dialog;
use crate::transcript::NoteKind;
use crate::workflow::Workflow;

impl<W: Write> App<W> {
    pub(super) fn on_event(&mut self, event: Option<Event>) {
        self.dirty = true;
        let Some(event) = event else {
            self.approval = None;
            self.dialog = None;
            self.session = None;
            self.turn = None;
            self.workflow = None;
            self.monitors = 0;
            self.transcript.end_turn();
            self.flash(
                NoteKind::Error,
                "The session stopped unexpectedly. Use /clear to start again.",
            );
            return;
        };
        match event {
            Event::ApprovalRequested {
                id,
                call_id,
                name,
                arguments,
                reason,
            } => {
                self.answers_from = Instant::now() + ANSWER_GUARD;
                self.approval = Some(Approval {
                    id,
                    agent: AgentRequest::of(call_id.as_deref()),
                    name,
                    arguments,
                    reason,
                    scroll: 0,
                });
            }
            Event::Interaction { id, request } => {
                self.answers_from = Instant::now() + ANSWER_GUARD;
                self.dialog = Some(Dialog::new(id, request));
            }
            Event::SideUsage(usage) => self.usage += usage,
            Event::ModeChanged(permission) => {
                self.permission = permission;
                self.transcript.note(
                    NoteKind::Notice,
                    format!("Plan approved · {}", commands::mode_name(permission)),
                );
            }
            Event::Compacted {
                usage,
                estimated_tokens,
            } => {
                self.usage += usage;
                self.context_tokens = estimated_tokens;
                self.transcript.note(
                    NoteKind::Notice,
                    format!(
                        "Context compacted · about {} tokens",
                        compact_count(estimated_tokens)
                    ),
                );
            }
            Event::TurnStarted => {
                let turn = self.turn.get_or_insert_with(Turn::start);
                turn.interrupting = false;
                turn.retry = None;
                self.monitors = 0;
                self.chatted = true;
                if matches!(self.screen, Screen::Home) {
                    self.screen = Screen::Chat;
                }
            }
            Event::TextDelta(text) => {
                self.clear_retry();
                self.transcript.text(&text);
            }
            Event::Notice(text) => self.transcript.note(NoteKind::Notice, text),
            Event::Warning(text) => self.transcript.note(NoteKind::Warning, text),
            Event::Retrying {
                attempt,
                max_attempts,
                delay,
                reason,
            } => {
                self.transcript.drop_open_reply();
                self.revealed_at = None;
                if let Some(turn) = self.turn.as_mut() {
                    turn.retry = Some(Retry {
                        until: Instant::now() + delay,
                        attempt,
                        max_attempts,
                        reason,
                    });
                }
            }
            Event::ToolStarted {
                call_id,
                name,
                arguments,
            } => {
                self.clear_retry();
                let preview = call_preview(&name, &arguments);
                self.transcript.tool_started(call_id, name, preview);
            }
            Event::ToolRunning { call_id } => self.transcript.tool_running(&call_id),
            Event::ToolFinished {
                call_id,
                is_error,
                summary,
                content,
                changes,
                ..
            } => self
                .transcript
                .tool_finished(&call_id, is_error, &summary, &content, &changes),
            Event::Usage(usage) => {
                self.clear_retry();
                self.context_tokens = usage.input_tokens + usage.output_tokens;
                self.usage += usage;
            }
            Event::TurnEnded {
                outcome,
                armed_monitors,
            } => self.on_turn_ended(outcome, armed_monitors),
            Event::Workflow(state) => self.on_workflow(state),
        }
    }

    fn on_workflow(&mut self, state: WorkflowState) {
        let asker = self
            .approval
            .as_mut()
            .and_then(|approval| approval.agent.as_mut());
        if asker.is_some_and(|agent| agent.is_over(&state)) {
            self.approval = None;
        }
        self.workflow = Workflow::open(state);
    }

    fn clear_retry(&mut self) {
        if let Some(turn) = self.turn.as_mut() {
            turn.retry = None;
        }
    }

    fn on_turn_ended(&mut self, outcome: TurnOutcome, armed_monitors: usize) {
        self.turn = None;
        let from_an_agent = self
            .approval
            .as_ref()
            .is_some_and(|approval| approval.agent.is_some());
        if !from_an_agent || outcome == TurnOutcome::Interrupted {
            self.approval = None;
        }
        self.dialog = None;
        self.monitors = armed_monitors;
        self.transcript.end_turn();
        match outcome {
            TurnOutcome::Completed => {
                if let Some(next) = self.queued.pop_front() {
                    self.send(next);
                }
                return;
            }
            TurnOutcome::Interrupted => self.transcript.note(NoteKind::Notice, "Interrupted."),
            TurnOutcome::Failed(reason) => self.transcript.note(NoteKind::Error, reason),
        }
        if !self.queued.is_empty() {
            let queued = std::mem::take(&mut self.queued);
            self.composer.restore(queued);
            self.sync_popup();
        }
    }
}
