use super::control::Verdict;
use super::*;
use crate::{help, workflow};

impl Session {
    pub(super) async fn run_calls(
        &mut self,
        calls: &[ToolCall],
        specs: &[ToolSpec],
        cancel: &CancellationToken,
    ) -> Option<TurnOutcome> {
        let mut start = 0;
        while start < calls.len() {
            if cancel.is_cancelled() {
                self.leave_unrun(&calls[start..], &refusal::interrupted());
                return Some(TurnOutcome::Interrupted);
            }
            let end = if Toolset::runs_in_parallel(&calls[start].name) {
                start
                    + calls[start..]
                        .iter()
                        .take_while(|call| Toolset::runs_in_parallel(&call.name))
                        .count()
            } else {
                start + 1
            };
            let batch = &calls[start..end];
            for call in batch {
                self.emit(Event::ToolStarted {
                    call_id: call.id.clone(),
                    name: call.name.clone(),
                    arguments: call.arguments.clone(),
                })
                .await;
            }
            let mut verdicts = Vec::with_capacity(batch.len());
            for call in batch {
                match self.authorize(call, specs, cancel).await {
                    Verdict::Stop(outcome, refused) => {
                        verdicts.push(refused);
                        self.stop_batch(&calls[start..], verdicts, &outcome).await;
                        return Some(outcome);
                    }
                    Verdict::Refuse(output) => verdicts.push(Some(output)),
                    Verdict::Run => verdicts.push(None),
                }
            }
            let outputs = join_all(batch.iter().zip(verdicts).map(|(call, refused)| async {
                match refused {
                    Some(output) => output,
                    None => {
                        self.emit(Event::ToolRunning {
                            call_id: call.id.clone(),
                        })
                        .await;
                        self.execute(call, specs, calls.len(), cancel).await
                    }
                }
            }))
            .await;
            for (call, output) in batch.iter().zip(outputs) {
                let output = if cancel.is_cancelled() {
                    output
                } else {
                    self.breaker.record(call, output)
                };
                for change in output.changes.iter().filter(|c| c.old.is_none()) {
                    self.auto.created(&change.path);
                }
                let finished = !output.is_error
                    && !cancel.is_cancelled()
                    && matches!(call.name.as_str(), "finish_goal" | "finish_review");
                let blocked = output.text() == GOAL_BLOCKED;
                let answer = output.summary.clone();
                self.deliver(call, output).await;
                if finished {
                    self.close_task(answer, blocked).await;
                    return Some(TurnOutcome::Completed);
                }
            }
            if let Some(name) = self.breaker.stuck_on().map(str::to_owned) {
                self.leave_unrun(&calls[end..], &refusal::turn_stopped());
                return Some(TurnOutcome::Failed(format!(
                    "Stopped: the model kept repeating a {name} call that had already failed several times in a row."
                )));
            }
            start = end;
        }
        cancel.is_cancelled().then_some(TurnOutcome::Interrupted)
    }

    async fn stop_batch(
        &mut self,
        calls: &[ToolCall],
        verdicts: Vec<Option<ToolOutput>>,
        outcome: &TurnOutcome,
    ) {
        let not_run = if *outcome == TurnOutcome::Interrupted {
            refusal::interrupted()
        } else {
            refusal::auto_paused()
        };
        let judged = verdicts.len();
        for (call, refused) in calls.iter().zip(verdicts) {
            match refused {
                Some(output) => self.deliver(call, output).await,
                None => self.leave_unrun(std::slice::from_ref(call), &not_run),
            }
        }
        self.leave_unrun(&calls[judged..], &not_run);
    }

    async fn deliver(&mut self, call: &ToolCall, output: ToolOutput) {
        self.emit(Event::ToolFinished {
            call_id: call.id.clone(),
            name: call.name.clone(),
            is_error: output.is_error,
            summary: output.summary,
            content: output.content.clone(),
            changes: output.changes,
        })
        .await;
        self.tokens += compact::estimate(&output.content);
        self.history.push(Message::Tool(ToolResult {
            call_id: call.id.clone(),
            content: output.content,
        }));
    }

    fn leave_unrun(&mut self, calls: &[ToolCall], reason: &ToolOutput) {
        for call in calls {
            self.history.push(Message::Tool(ToolResult {
                call_id: call.id.clone(),
                content: reason.content.clone(),
            }));
        }
    }

    async fn close_task(&mut self, answer: String, blocked: bool) {
        self.emit(Event::TextDelta(answer.clone())).await;
        if blocked {
            self.emit(Event::Warning("The goal was not reached.".to_owned()))
                .await;
        }
        self.history
            .push(Message::Assistant(plif_protocol::AssistantMessage {
                text: answer,
                ..Default::default()
            }));
    }

    async fn execute(
        &self,
        call: &ToolCall,
        specs: &[ToolSpec],
        count: usize,
        cancel: &CancellationToken,
    ) -> ToolOutput {
        if self.breaker.blocks(call) {
            return Breaker::blocked_output();
        }
        let name = call.name.as_str();
        if !specs.iter().any(|spec| spec.name == name) {
            let exists = self.specs.iter().any(|spec| spec.name == name)
                || self.leads_workflows() && workflow::is_tool(name);
            return refusal::unavailable(self.place(), name, specs, exists);
        }
        if let Some(refused) = self.out_of_reach(call) {
            return refused;
        }
        match name {
            "plif_help" => help::lookup(&call.arguments),
            "AskUserQuestion" if !self.user_present => refusal::nobody_answers_here(),
            "AskUserQuestion" => self.ask_questions(&call.arguments, cancel).await,
            "finish_goal" | "finish_review" => {
                self.finish(name, &call.arguments, count, cancel).await
            }
            _ if workflow::is_tool(name) => self.run_crew_tool(call, cancel).await,
            _ if name.starts_with("mcp__") => {
                self.mcp
                    .call(name, &call.arguments, self.vision, cancel)
                    .await
            }
            _ if self.outside_guard.contains(&call.id) => {
                self.toolset
                    .call_outside_guard(name, &call.arguments, cancel)
                    .await
            }
            _ => self.toolset.call(name, &call.arguments, cancel).await,
        }
    }

    pub(super) fn out_of_reach(&self, call: &ToolCall) -> Option<ToolOutput> {
        if let Some(refused) = self.out_of_bounds(call) {
            return Some(refused);
        }
        let (name, arguments) = (call.name.as_str(), call.arguments.as_str());
        if matches!(self.permission, Permission::Bypass | Permission::Auto)
            || !Toolset::is_file_tool(name)
            || self.toolset.in_project(name, arguments)
            || self.toolset.inspects_session_files(name, arguments)
        {
            return None;
        }
        let named_inside = |path: &str| {
            plif_tools::resolve_path(&self.cwd, path)
                .ok()
                .filter(|named| named.starts_with(&self.cwd))
        };
        let outside: Vec<String> = Toolset::call_paths(name, arguments)
            .into_iter()
            .filter(|path| {
                !self
                    .toolset
                    .in_project("read", &json!({ "path": path }).to_string())
            })
            .collect();
        if outside.is_empty() {
            let shape = self
                .specs
                .iter()
                .find(|spec| spec.name == name)
                .map_or_else(String::new, plif_tools::describe_arguments);
            return Some(refusal::without_a_path(name, &shape));
        }
        let cannot_be_opened = |path: &String| {
            named_inside(path).is_some_and(|named| std::fs::metadata(named).is_err())
        };
        if outside.iter().all(cannot_be_opened) {
            return None;
        }
        let outside: Vec<String> = outside
            .into_iter()
            .map(|path| match named_inside(&path) {
                Some(_) => format!("{path} (a link that leads elsewhere)"),
                None => path,
            })
            .collect();
        Some(refusal::out_of_project(self.place(), &outside))
    }

    async fn finish(
        &self,
        name: &str,
        arguments: &str,
        count: usize,
        cancel: &CancellationToken,
    ) -> ToolOutput {
        if count != 1 {
            return refusal::finish_rejected(
                format!("{name} came together with other calls."),
                format!("Wait for their results, check them, then call {name} alone."),
            );
        }
        let input: serde_json::Value = serde_json::from_str(arguments).unwrap_or_default();
        let Some(content) = input["content"]
            .as_str()
            .filter(|text| !text.trim().is_empty())
        else {
            return refusal::finish_rejected(
                format!("{name} got no content."),
                "Send one JSON object whose content is the final text: the result and the evidence for it.",
            );
        };
        if name == "finish_goal" {
            return match input["outcome"].as_str() {
                None | Some("achieved") => ToolOutput::ok("Goal finished.", content),
                Some("blocked") => ToolOutput::ok(GOAL_BLOCKED, content),
                Some(other) => refusal::finish_rejected(
                    format!("finish_goal does not know the outcome {other:?}."),
                    "Use achieved when every check passed, or blocked when something you cannot change stands in the way.",
                ),
            };
        }
        let report = json!({"path": task::REPORT, "content": content}).to_string();
        if !self.toolset.in_project("write", &report) {
            return refusal::finish_rejected(
                format!("{} leads outside the project through a link.", task::REPORT),
                "Tell the user about the link and give the findings in your reply.",
            );
        }
        let mut output = self.toolset.call("write", &report, cancel).await;
        if !output.is_error {
            output.summary = task::REPORT.to_owned();
        }
        output
    }
}
