use super::desk::Request;
use super::*;
use crate::auto::Decision;
use crate::notice::as_data;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(super) enum Answer {
    Yes,
    No,
    Nobody,
}

pub(super) enum Verdict {
    Run,
    Refuse(ToolOutput),
    Stop(TurnOutcome, Option<ToolOutput>),
}

impl Session {
    pub(super) async fn authorize(
        &mut self,
        call: &ToolCall,
        specs: &[ToolSpec],
        cancel: &CancellationToken,
    ) -> Verdict {
        if cancel.is_cancelled() {
            return Verdict::Stop(TurnOutcome::Interrupted, None);
        }
        self.outside_guard.remove(&call.id);
        if self.permission != Permission::Auto
            || matches!(call.name.as_str(), "finish_goal" | "AskUserQuestion")
            || self.breaker.blocks(call)
            || !specs.iter().any(|spec| spec.name == call.name)
            || self.out_of_reach(call).is_some()
        {
            return Verdict::Run;
        }
        let report;
        let action = if call.name == "finish_review" {
            report = ToolCall {
                name: "write".into(),
                id: call.id.clone(),
                arguments: json!({"path":task::REPORT}).to_string(),
            };
            &report
        } else {
            call
        };
        let mut decision = self.auto.rules(action, &self.hidden_env, cancel).await;
        if call.name == "agent_merge"
            && matches!(decision, Decision::Allow | Decision::Free | Decision::Pass)
            && let Some(crew) = &self.crew
        {
            decision = self.auto.merging(&crew.shown_paths(&call.arguments));
        }
        let refused = match decision {
            Decision::Allow | Decision::Pass => None,
            Decision::Free => {
                self.outside_guard.insert(call.id.clone());
                None
            }
            Decision::Deny(block) => Some(block.explain()),
            Decision::Ask(risk) => {
                let reason = (!risk.line.is_empty()).then(|| risk.line.clone());
                match self
                    .approve(
                        Some(&call.id),
                        &action.name,
                        &action.arguments,
                        reason,
                        cancel,
                    )
                    .await
                {
                    Answer::Yes => {
                        self.outside_guard.insert(call.id.clone());
                        if risk.repeatable {
                            self.auto.remember(action);
                        }
                        None
                    }
                    Answer::No => Some(refusal::denied_by_user()),
                    Answer::Nobody => {
                        let mut refused = refusal::nobody_approves_here();
                        if !risk.line.is_empty() {
                            refused
                                .content
                                .push(Part::text(format!("why: {}", risk.line)));
                        }
                        Some(refused)
                    }
                }
            }
        };
        if cancel.is_cancelled() {
            return Verdict::Stop(TurnOutcome::Interrupted, None);
        }
        if self.auto.record(refused.is_some()) {
            self.auto.reset_blocks();
            let reason = format!(
                "Auto paused after 3 consecutive or 20 total blocks. {}",
                self.interface.after_a_pause()
            );
            return Verdict::Stop(TurnOutcome::Failed(reason), refused);
        }
        refused.map_or(Verdict::Run, Verdict::Refuse)
    }

    pub(super) async fn approve(
        &self,
        call_id: Option<&str>,
        name: &str,
        arguments: &str,
        reason: Option<String>,
        cancel: &CancellationToken,
    ) -> Answer {
        if !self.interactive {
            return Answer::Nobody;
        }
        let mut request = Request {
            call_id: call_id.map(str::to_owned),
            name: name.to_owned(),
            arguments: arguments.to_owned(),
            reason,
        };
        if let Some(seat) = &self.seat {
            request.call_id = Some(AgentRequest::call_id(&seat.id, call_id.unwrap_or_default()));
            request.reason = Some(seat.signed(request.reason));
            seat.waits_for_permission(true);
        }
        let approved = self.desk.approve(request, cancel).await;
        if let Some(seat) = &self.seat {
            seat.waits_for_permission(false);
        }
        if approved { Answer::Yes } else { Answer::No }
    }

    pub(super) async fn ask_questions(
        &self,
        arguments: &str,
        cancel: &CancellationToken,
    ) -> ToolOutput {
        let questions = match task::questions(arguments) {
            Ok(questions) => questions,
            Err(problem) => {
                return refusal::bad_arguments(
                    &format!("AskUserQuestion could not show this: {problem}."),
                    "Send {\"questions\":[…]} with 1 to 4 questions, each with a question text and 2 to 4 options that have a label.",
                );
            }
        };
        let asked: Vec<String> = questions
            .iter()
            .map(|question| question.question.clone())
            .collect();
        match self
            .desk
            .interact(Interaction::Questions(questions), cancel)
            .await
        {
            Reply::Answers(answers) if answers.len() == asked.len() => {
                let mut text = "The user answered.".to_owned();
                for (question, answer) in asked.iter().zip(answers) {
                    text.push_str(&format!(
                        "\nQuestion: {question}\nAnswer: {}",
                        answer.join("; ")
                    ));
                }
                ToolOutput::ok(text, "User answered")
            }
            _ => refusal::questions_cancelled(),
        }
    }

    pub(super) async fn plan(&mut self, cancel: &CancellationToken) -> Result<bool, TurnOutcome> {
        let Some(Message::Assistant(last)) = self.history.last() else {
            return Err(TurnOutcome::Failed(
                "The model did not return a plan.".into(),
            ));
        };
        if last.text.trim().is_empty() {
            return Err(TurnOutcome::Failed("Empty plan.".into()));
        }
        let markdown = last.text.clone();
        let path = self
            .home
            .save_plan(&markdown)
            .map_err(|e| TurnOutcome::Failed(format!("Could not save plan: {e}")))?;
        let path = path.display().to_string();
        self.emit(Event::Notice(format!("Plan saved · {path}")))
            .await;
        if !self.interactive {
            return Ok(false);
        }
        let reply = self
            .desk
            .interact(
                Interaction::Plan {
                    path,
                    markdown: markdown.clone(),
                },
                cancel,
            )
            .await;
        if cancel.is_cancelled() {
            return Err(TurnOutcome::Interrupted);
        }
        match reply {
            Reply::Approve {
                markdown: approved,
                clear,
            } if !approved.trim().is_empty() => {
                if approved != markdown {
                    let path = self
                        .home
                        .save_plan(&approved)
                        .map_err(|e| TurnOutcome::Failed(e.to_string()))?;
                    self.emit(Event::Notice(format!(
                        "Edited plan saved · {}",
                        path.display()
                    )))
                    .await;
                }
                if clear {
                    self.history.clear();
                    self.tokens = 0;
                    self.breaker = Breaker::default();
                    self.start_afresh();
                }
                self.permission = Permission::Auto;
                self.share_policy();
                self.emit(Event::ModeChanged(Permission::Auto)).await;
                self.history.push(Message::User(vec![Part::text(format!(
                    "<approved_plan>\n{}\n</approved_plan>",
                    as_data(&approved)
                ))]));
                self.history.push(notice(if clear {
                    notice::PLAN_APPROVED_ALONE
                } else {
                    notice::PLAN_APPROVED
                }));
                Ok(true)
            }
            Reply::Revise(text) if !text.trim().is_empty() => {
                self.history.push(Message::User(vec![Part::text(text)]));
                Ok(true)
            }
            _ => Ok(false),
        }
    }
}
