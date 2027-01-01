use std::collections::HashMap;
use std::pin::Pin;
use std::sync::Arc;

use agent_client_protocol::Result;
use agent_client_protocol::v1::schema::{self as acp, SessionUpdate as Update};
use plif_core::{Conversation, Interface, SessionHandle, spawn_in};
use plif_protocol::{
    AgentRequest, Event, Interaction, Op, Permission, Reply, TurnOutcome, Usage,
};
use serde_json::json;
use tokio::sync::broadcast::{self, error::TryRecvError};
use tokio_util::sync::CancellationToken;
use uuid::Uuid;

use crate::history::Store;
use crate::settings::{Engine, Settings};
use crate::workflow::Board;
use crate::{Connection, content, interaction, internal, tools, unknown, update};

struct Question {
    agent: Option<AgentRequest>,
    answer: Pin<Box<dyn Future<Output = (u64, bool)> + Send>>,
}

async fn answer(question: &mut Option<Question>) -> (u64, bool) {
    match question {
        Some(question) => question.answer.as_mut().await,
        None => std::future::pending().await,
    }
}

fn latest_checkpoint(
    checkpoints: &mut broadcast::Receiver<Arc<Conversation>>,
) -> Option<Arc<Conversation>> {
    loop {
        match checkpoints.try_recv() {
            Ok(conversation) => return Some(conversation),
            Err(TryRecvError::Lagged(_)) => {}
            Err(TryRecvError::Empty | TryRecvError::Closed) => return None,
        }
    }
}

pub(crate) struct Session {
    id: acp::SessionId,
    pub settings: Settings,
    caps: acp::ClientCapabilities,
    engine: Option<Engine>,
    handle: Option<SessionHandle>,
    conversation: Conversation,
    journal: Vec<Update>,
    board: Board,
    store: Option<Store>,
    loaded: bool,
}

impl Session {
    pub fn new(
        id: acp::SessionId,
        settings: Settings,
        caps: acp::ClientCapabilities,
        store: Option<Store>,
    ) -> Self {
        Self {
            store,
            loaded: false,
            id,
            settings,
            caps,
            engine: None,
            handle: None,
            conversation: Conversation::default(),
            journal: Vec::new(),
            board: Board::default(),
        }
    }

    pub fn is_open(&self) -> bool {
        self.handle.is_some()
    }

    fn shows_forms(&self) -> bool {
        self.caps
            .elicitation
            .as_ref()
            .is_some_and(|elicitation| elicitation.form.is_some())
    }

    fn interface(&self) -> Interface {
        if self.shows_forms() {
            Interface::Editor
        } else {
            Interface::EditorWithoutForms
        }
    }

    fn handle(&self) -> Result<&SessionHandle> {
        self.handle.as_ref().ok_or_else(unknown)
    }

    fn engine(&self) -> Result<&Engine> {
        self.engine.as_ref().ok_or_else(unknown)
    }

    pub async fn open(
        &mut self,
        engine: Engine,
        initial: Vec<acp::InitialSessionConfigOption>,
    ) -> Result<()> {
        let mut settings = self.settings.clone();
        settings.initial(initial)?;
        let config = engine.prepare(&settings).await?;
        if !self.loaded
            && let Some(store) = &self.store
            && let Some(history) = store.read(&self.id)?
        {
            self.conversation = history.conversation;
            self.journal = history.journal;
        }
        self.loaded = true;
        self.close().await?;
        self.board = Board::default();
        self.settings = settings;
        self.engine = Some(engine);
        self.handle = Some(spawn_in(
            self.interface(),
            config,
            std::mem::take(&mut self.conversation),
        ));
        Ok(())
    }

    pub async fn close(&mut self) -> Result<()> {
        self.engine = None;
        if let Some(handle) = self.handle.take() {
            self.conversation = handle.into_history().await.map_err(internal)?;
        }
        Ok(())
    }

    async fn restart(&mut self, settings: &Settings) -> Result<()> {
        let config = self.engine()?.prepare(settings).await?;
        let previous = self.handle.take().ok_or_else(unknown)?;
        let conversation = previous.into_history().await.map_err(internal)?;
        self.handle = Some(spawn_in(self.interface(), config, conversation));
        Ok(())
    }

    pub fn replay(&self, cx: &Connection) -> Result<()> {
        for event in &self.journal {
            match event {
                Update::PlanUpdate(_) | Update::PlanRemoved(_) if self.caps.plan.is_none() => {
                    continue;
                }
                Update::CompactionUpdate(_)
                    if !self
                        .caps
                        .session
                        .as_ref()
                        .is_some_and(|s| s.compaction.is_some()) =>
                {
                    continue;
                }
                _ => {}
            }
            update(cx, &self.id, event.clone())?;
        }
        Ok(())
    }

    fn emit(&mut self, cx: &Connection, event: Update) -> Result<()> {
        update(cx, &self.id, event.clone())?;
        self.journal.push(event);
        Ok(())
    }

    fn notice(&self, cx: &Connection, severity: acp::NoticeSeverity, text: String) -> Result<()> {
        let event = if self
            .caps
            .session
            .as_ref()
            .is_some_and(|c| c.notices.is_some())
        {
            Update::Notice(acp::Notice::new(severity, text))
        } else {
            Update::AgentMessageChunk(acp::ContentChunk::new(format!("\n\n{text}\n\n").into()))
        };
        update(cx, &self.id, event)
    }

    fn settings_updated(&self, cx: &Connection, mode: bool) -> Result<()> {
        if mode {
            update(
                cx,
                &self.id,
                Update::CurrentModeUpdate(acp::CurrentModeUpdate::new(self.settings.mode_id())),
            )?;
            update(cx, &self.id, self.settings.commands())?;
        }
        update(
            cx,
            &self.id,
            Update::ConfigOptionUpdate(acp::ConfigOptionUpdate::new(self.settings.options())),
        )
    }

    pub async fn configure(&mut self, cx: &Connection, key: &str, value: &str) -> Result<()> {
        let mut settings = self.settings.clone();
        settings.set(key, value)?;
        if settings.model != self.settings.model {
            self.restart(&settings).await?;
        } else {
            let op = if key == "mode" {
                Op::Permission(settings.mode)
            } else {
                Op::Effort(settings.effort.clone())
            };
            self.handle()?.ops.send(op).await.map_err(internal)?;
        }
        self.settings = settings;
        self.settings_updated(cx, key == "mode")
    }

    pub async fn prompt(
        &mut self,
        req: acp::PromptRequest,
        cx: &Connection,
        cancel: CancellationToken,
    ) -> Result<acp::PromptResponse> {
        let vision = self.engine()?.config.vision_for(&self.settings.model);
        let (task, plan) = content::task(&req.prompt, vision)?;
        if plan && self.settings.mode != Permission::Plan {
            self.configure(cx, "mode", "plan").await?;
        }
        if cancel.is_cancelled() {
            return Ok(acp::PromptResponse::new(acp::StopReason::Cancelled));
        }
        let handle = self.handle()?;
        let mut checkpoints = self.store.as_ref().map(|_| handle.checkpoints());
        handle.ops.send(Op::Task(task)).await.map_err(internal)?;
        self.journal.extend(
            req.prompt
                .into_iter()
                .map(|b| Update::UserMessageChunk(acp::ContentChunk::new(b))),
        );
        let mut calls = HashMap::new();
        let mut usage = Usage::default();
        let mut interrupted = false;
        let mut started = false;
        let mut waiting = false;
        let mut question = None;
        let outcome = loop {
            let handle = self.handle.as_mut().ok_or_else(unknown)?;
            let event = tokio::select! {
                biased;
                _ = cancel.cancelled(), if !interrupted => {
                    interrupted = true;
                    question = None;
                    handle.ops.send(Op::Interrupt).await.map_err(internal)?;
                    continue;
                }
                answer = answer(&mut question) => {
                    question = None;
                    let _ = handle.approvals.send(answer);
                    continue;
                }
                next = handle.events.recv() => next.ok_or_else(|| internal("Plif session stopped"))?,
            };
            match event {
                Event::TurnStarted => {
                    started = true;
                    waiting = false;
                }
                Event::TurnEnded { .. } if !started => {}
                Event::TurnEnded {
                    outcome,
                    armed_monitors,
                } => {
                    let agents = armed_monitors > 0 && self.board.has_agents_at_work();
                    match outcome {
                        TurnOutcome::Completed if armed_monitors > 0 && !interrupted => {
                            waiting = true;
                        }
                        TurnOutcome::Failed(reason) if agents && !interrupted => {
                            waiting = true;
                            self.notice(cx, acp::NoticeSeverity::Warning, reason)?;
                        }
                        outcome => {
                            if waiting && armed_monitors > 0 {
                                let settings = self.settings.clone();
                                self.restart(&settings).await?;
                            }
                            break outcome;
                        }
                    }
                }
                Event::TextDelta(text) => {
                    self.emit(
                        cx,
                        Update::AgentMessageChunk(acp::ContentChunk::new(text.into())),
                    )?;
                }
                Event::ToolStarted {
                    call_id,
                    name,
                    arguments,
                } => {
                    let id = Uuid::new_v4().to_string();
                    let call = tools::call(&self.engine()?.cwd, id, &name, &arguments);
                    calls.insert(call_id, call.tool_call_id.clone());
                    self.emit(cx, Update::ToolCall(call))?;
                }
                Event::ToolRunning { call_id } => {
                    if let Some(id) = calls.get(&call_id) {
                        self.emit(
                            cx,
                            tools::status(id.clone(), acp::ToolCallStatus::InProgress),
                        )?;
                    }
                }
                Event::ToolFinished {
                    call_id,
                    is_error,
                    summary,
                    content,
                    changes,
                    ..
                } => {
                    if let Some(id) = calls.remove(&call_id) {
                        self.emit(cx, tools::finished(id, is_error, summary, content, changes))?;
                    }
                }
                Event::ApprovalRequested {
                    id,
                    call_id,
                    name,
                    arguments,
                    reason,
                } => {
                    let key = call_id
                        .as_ref()
                        .and_then(|k| calls.get(k))
                        .map(ToString::to_string)
                        .unwrap_or_else(|| Uuid::new_v4().to_string());
                    let mut call = tools::call(&self.engine()?.cwd, key, &name, &arguments);
                    if let Some(reason) = reason {
                        call.title = format!("{} · {reason}", call.title);
                    }
                    let (cx, session, cancel) = (cx.clone(), self.id.clone(), cancel.clone());
                    question = Some(Question {
                        agent: AgentRequest::of(call_id.as_deref()),
                        answer: Box::pin(async move {
                            let call = tools::permission(call);
                            (
                                id,
                                interaction::approve(&cx, &session, call, &cancel).await,
                            )
                        }),
                    });
                }
                Event::Interaction { id, request } => {
                    let answer = self.interact(cx, request, &cancel).await?;
                    if !cancel.is_cancelled() {
                        let _ = self.handle()?.replies.send((id, answer));
                    }
                }
                Event::ModeChanged(mode) => {
                    self.settings.mode = mode;
                    self.settings_updated(cx, true)?;
                }
                Event::Notice(text) => self.notice(cx, acp::NoticeSeverity::Info, text)?,
                Event::Warning(text) => self.notice(cx, acp::NoticeSeverity::Warning, text)?,
                Event::Retrying {
                    attempt,
                    max_attempts,
                    delay,
                    reason,
                } => {
                    self.notice(
                        cx,
                        acp::NoticeSeverity::Warning,
                        format!(
                            "Retry {attempt}/{max_attempts} in {}s. {reason}",
                            delay.as_secs()
                        ),
                    )?;
                }
                Event::Workflow(workflow) => {
                    let asker = question
                        .as_mut()
                        .and_then(|question: &mut Question| question.agent.as_mut());
                    if asker.is_some_and(|agent| agent.is_over(&workflow)) {
                        question = None;
                    }
                    if let Some(shown) = self.board.update(&workflow) {
                        let plan = Update::Plan(shown.plan);
                        if shown.is_final {
                            self.emit(cx, plan)?;
                        } else {
                            update(cx, &self.id, plan)?;
                        }
                    }
                }
                Event::SideUsage(u) => usage += u,
                Event::Usage(u) => {
                    usage += u;
                    let used = u.input_tokens + u.output_tokens;
                    if used > 0
                        && let Some(limit) = self.context_limit()
                    {
                        update(
                            cx,
                            &self.id,
                            Update::UsageUpdate(acp::UsageUpdate::new(used, limit)),
                        )?;
                    }
                }
                Event::Compacted {
                    usage: u,
                    estimated_tokens,
                } => {
                    usage += u;
                    if self
                        .caps
                        .session
                        .as_ref()
                        .is_some_and(|s| s.compaction.is_some())
                    {
                        self.emit(
                            cx,
                            Update::CompactionUpdate(acp::CompactionUpdate::new(
                                Uuid::new_v4().to_string(),
                                acp::CompactionStatus::Completed,
                            )),
                        )?;
                    } else {
                        self.notice(
                            cx,
                            acp::NoticeSeverity::Info,
                            format!("Context compacted to about {estimated_tokens} tokens."),
                        )?;
                    }
                }
            }
        };
        for id in calls.into_values() {
            self.emit(cx, tools::status(id, acp::ToolCallStatus::Failed))?;
        }
        if let (Some(store), Some(checkpoints)) = (&self.store, &mut checkpoints)
            && let Some(snapshot) = latest_checkpoint(checkpoints)
            && let Err(e) = store.write(&self.id, &snapshot, &self.journal)
        {
            self.notice(
                cx,
                acp::NoticeSeverity::Warning,
                format!("Could not save ACP history. {e}"),
            )?;
        }
        let reason = match outcome {
            _ if cancel.is_cancelled() => acp::StopReason::Cancelled,
            TurnOutcome::Interrupted => acp::StopReason::Cancelled,
            TurnOutcome::Completed => acp::StopReason::EndTurn,
            TurnOutcome::Failed(err) if err == "The response hit the output token limit." => {
                acp::StopReason::MaxTokens
            }
            TurnOutcome::Failed(err)
                if err == "The provider's content filter stopped the response." =>
            {
                acp::StopReason::Refusal
            }
            TurnOutcome::Failed(err) => return Err(internal(err)),
        };
        let mut response = acp::PromptResponse::new(reason);
        response.meta = Some(serde_json::Map::from_iter([(
            "plif/usage".to_owned(),
            json!({
                "inputTokens":usage.input_tokens, "outputTokens":usage.output_tokens,
                "cachedInputTokens":usage.cached_input_tokens, "reasoningTokens":usage.reasoning_tokens,
            }),
        )]));
        Ok(response)
    }

    fn context_limit(&self) -> Option<u64> {
        match self.settings.model.as_str() {
            "deepseek-flash" | "deepseek-v4-flash" | "deepseek-v4-pro" => Some(1_000_000),
            _ => None,
        }
    }

    async fn interact(
        &mut self,
        cx: &Connection,
        request: Interaction,
        cancel: &CancellationToken,
    ) -> Result<Reply> {
        match request {
            Interaction::Questions(questions) if self.shows_forms() => {
                Ok(interaction::questions(cx, &self.id, questions, cancel).await)
            }
            Interaction::Questions(_) => {
                self.notice(
                    cx,
                    acp::NoticeSeverity::Info,
                    "This client cannot display question forms.".to_owned(),
                )?;
                Ok(Reply::Cancel)
            }
            Interaction::Plan { path, markdown } => {
                let id = Uuid::new_v4().to_string();
                if self.caps.plan.is_some() {
                    let doc = acp::PlanMarkdown::new(id.clone(), markdown.clone())
                        .path(std::path::PathBuf::from(path));
                    self.emit(
                        cx,
                        Update::PlanUpdate(acp::PlanUpdate::new(acp::PlanUpdateContent::Markdown(
                            doc,
                        ))),
                    )?;
                } else {
                    let entries = markdown
                        .lines()
                        .filter_map(|line| {
                            let line = line.trim();
                            let item = line
                                .strip_prefix("- ")
                                .or_else(|| line.strip_prefix("* "))
                                .or_else(|| {
                                    line.split_once(". ")
                                        .and_then(|(n, t)| n.parse::<usize>().ok().map(|_| t))
                                })?;
                            Some(acp::PlanEntry::new(
                                item,
                                acp::PlanEntryPriority::Medium,
                                acp::PlanEntryStatus::Pending,
                            ))
                        })
                        .collect::<Vec<_>>();
                    if !entries.is_empty() {
                        self.emit(cx, Update::Plan(acp::Plan::new(entries)))?;
                    }
                }
                let fields = acp::ToolCallUpdateFields::new()
                    .kind(acp::ToolKind::SwitchMode)
                    .title("Switch to Auto and execute this plan?")
                    .content(vec![acp::ToolCallContent::Content(acp::Content::new(
                        markdown.clone(),
                    ))]);
                let call = acp::ToolCallUpdate::new(id.clone(), fields);
                if interaction::approve(cx, &self.id, call, cancel).await && !cancel.is_cancelled()
                {
                    Ok(Reply::Approve {
                        markdown,
                        clear: false,
                    })
                } else {
                    if self.caps.plan.is_some() {
                        self.emit(cx, Update::PlanRemoved(acp::PlanRemoved::new(id)))?;
                    }
                    Ok(Reply::Cancel)
                }
            }
        }
    }
}
