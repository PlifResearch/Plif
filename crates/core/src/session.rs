use std::collections::{BTreeMap, HashSet, VecDeque};
use std::path::PathBuf;
use std::sync::Arc;
use std::time::Duration;

use futures_util::future::join_all;
use plif_config::{McpServer, PlifHome};
use plif_protocol::{
    AgentRequest, Event, Interaction, Message, Op, Part, Permission, Reply, Task, TaskKind,
    ToolCall, ToolOutput, ToolResult, ToolSpec, TurnOutcome,
};
use plif_provider::{Client, Finish, ProviderError, Request};
use plif_tools::{Guard, TaskNotice, Toolset, ToolsetConfig};
use serde_json::json;
use tokio::sync::{broadcast, mpsc, watch};
use tokio::task::JoinHandle;
use tokio_util::sync::CancellationToken;

use crate::auto::Auto;
use crate::breaker::Breaker;
use crate::context::{self, Environment};
use crate::interface::Interface;
use crate::mcp::Mcp;
use crate::notice::{self, notice};
use crate::workflow::{Crew, DIGEST_EVERY, Kit, Leash, Policy, Seat};
use crate::{compact, refusal, task};

mod agent;
mod calls;
mod control;
mod crew;
mod desk;
mod inbox;
mod prepare;

#[cfg(test)]
pub(crate) use crew::INSTRUCTIONS;
pub(crate) use desk::Desk;
pub(crate) use inbox::Inbox;
use inbox::Item;

const OP_QUEUE: usize = 64;
const EVENT_QUEUE: usize = 256;
const IDLE_REPLIES: usize = 3;

pub const GOAL_BLOCKED: &str = "Goal ended as blocked.";

pub struct SessionConfig {
    pub cwd: PathBuf,
    pub client: Client,
    pub user_instructions: Option<String>,
    pub vision: bool,
    pub hidden_env: Vec<String>,
    pub home: PlifHome,
    pub permission: Permission,
    pub mcp_servers: BTreeMap<String, McpServer>,
    pub auto_compact_tokens: Option<u64>,
    pub interactive: bool,
    pub permissions: plif_config::Permissions,
}

#[derive(Default, serde::Serialize, serde::Deserialize)]
pub struct Conversation {
    history: Vec<Message>,
    tokens: u64,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    kept: Vec<String>,
}

impl Conversation {
    pub fn kept_work(&self) -> &[String] {
        &self.kept
    }

    pub fn kept_note(&self) -> Option<String> {
        (!self.kept.is_empty()).then(|| {
            format!(
                "The agents left work that was not merged. It is kept:\n- {}",
                self.kept.join("\n- ")
            )
        })
    }
}

pub struct SessionHandle {
    pub ops: mpsc::Sender<Op>,
    pub events: mpsc::Receiver<Event>,
    pub approvals: watch::Sender<(u64, bool)>,
    pub replies: watch::Sender<(u64, Reply)>,
    checkpoints: broadcast::Sender<Arc<Conversation>>,
    task: JoinHandle<Conversation>,
}

impl SessionHandle {
    pub fn checkpoints(&self) -> broadcast::Receiver<Arc<Conversation>> {
        self.checkpoints.subscribe()
    }

    pub async fn shutdown(self) {
        let _ = self.into_history().await;
    }

    pub async fn into_history(self) -> Result<Conversation, tokio::task::JoinError> {
        let _ = self.ops.send(Op::Shutdown).await;
        drop(self.events);
        self.task.await
    }
}

pub fn spawn(config: SessionConfig) -> SessionHandle {
    spawn_with_history(config, Conversation::default())
}

pub fn spawn_with_history(config: SessionConfig, conversation: Conversation) -> SessionHandle {
    spawn_in(Interface::default(), config, conversation)
}

pub fn spawn_in(
    interface: Interface,
    config: SessionConfig,
    conversation: Conversation,
) -> SessionHandle {
    launch(interface, config, conversation, DIGEST_EVERY)
}

fn launch(
    interface: Interface,
    config: SessionConfig,
    conversation: Conversation,
    digest_every: Duration,
) -> SessionHandle {
    let warnings = context::instruction_warning(config.user_instructions.as_deref())
        .into_iter()
        .collect();
    let (ops, ops_receiver) = mpsc::channel(OP_QUEUE);
    let (events_sender, events) = mpsc::channel(EVENT_QUEUE);
    let (approvals, answers) = watch::channel((0, false));
    let (replies, reply_rx) = watch::channel((0, Reply::Cancel));
    let desk = Desk::new(events_sender.clone(), answers, reply_rx);
    let kit = Kit {
        cwd: config.cwd.clone(),
        instructions: config.user_instructions.clone(),
        vision: config.vision,
        hidden_env: config.hidden_env.clone(),
        home: config.home.clone(),
        servers: config.mcp_servers.clone(),
        auto_compact_tokens: config.auto_compact_tokens,
        permissions: config.permissions.clone(),
        interactive: config.interactive,
        desk: desk.clone(),
        session_dir: plif_tools::scratch_dir("session"),
        digest_every,
    };
    let (mut session, notices) = Session::assemble(Parts {
        interface,
        client: config.client.clone(),
        instructions: config.user_instructions.as_deref(),
        vision: config.vision,
        hidden_env: config.hidden_env,
        home: config.home,
        permission: config.permission,
        servers: config.mcp_servers,
        auto_compact_tokens: config.auto_compact_tokens,
        permissions: config.permissions,
        interactive: config.interactive,
        events: events_sender,
        desk,
        conversation,
        session_dir: kit.session_dir.clone(),
        cwd: config.cwd,
    });
    let crew = Crew::new(kit, config.client, session.policy());
    session.leash = Some(Leash::of(&crew));
    session.crew = Some(crew);
    let checkpoints = session.checkpoints.clone();
    let task = tokio::spawn(session.run(ops_receiver, Inbox::of_the_main(notices), warnings));
    SessionHandle {
        checkpoints,
        ops,
        events,
        approvals,
        replies,
        task,
    }
}

struct Parts<'a> {
    interface: Interface,
    cwd: PathBuf,
    client: Client,
    instructions: Option<&'a str>,
    vision: bool,
    hidden_env: Vec<String>,
    home: PlifHome,
    permission: Permission,
    servers: BTreeMap<String, McpServer>,
    auto_compact_tokens: Option<u64>,
    permissions: plif_config::Permissions,
    interactive: bool,
    events: mpsc::Sender<Event>,
    desk: Desk,
    conversation: Conversation,
    session_dir: PathBuf,
}

pub(crate) struct Session {
    checkpoints: broadcast::Sender<Arc<Conversation>>,
    auto: Auto,
    interface: Interface,
    interactive: bool,
    vision: bool,
    desk: Desk,
    seat: Option<Seat>,
    crew: Option<Crew>,
    leash: Option<Leash>,
    briefed: bool,
    threshold: u64,
    tokens: u64,
    permission: Permission,
    kind: TaskKind,
    user_present: bool,
    worked: bool,
    resumed: bool,
    announced: Option<String>,
    last_reply: String,
    cwd: PathBuf,
    home: PlifHome,
    hidden_env: Vec<String>,
    servers: BTreeMap<String, McpServer>,
    mcp: Mcp,
    connected: bool,
    client: Client,
    toolset: Toolset,
    specs: Vec<ToolSpec>,
    system: String,
    history: Vec<Message>,
    events: mpsc::Sender<Event>,
    breaker: Breaker,
    session_dir: PathBuf,
    outside_guard: HashSet<String>,
    probed_guard: Option<Option<(Guard, Option<Guard>)>>,
}

impl Session {
    fn assemble(parts: Parts<'_>) -> (Self, mpsc::Receiver<TaskNotice>) {
        let (toolset, notices) = Toolset::new(ToolsetConfig {
            cwd: parts.cwd.clone(),
            session_dir: parts.session_dir.clone(),
            vision: parts.vision,
            hidden_env: parts.hidden_env.clone(),
        });
        let environment = Environment {
            cwd: parts.cwd.clone(),
            shell: toolset.shell().describe(),
            model: parts.client.model().to_owned(),
            vision: parts.vision,
            interface: parts.interface,
        };
        let mut auto = Auto::new(&parts.cwd, parts.permissions);
        auto.places(parts.home.root().to_owned(), parts.session_dir.clone());
        let history = parts.conversation.history;
        let session = Self {
            checkpoints: broadcast::channel(1).0,
            auto,
            interface: parts.interface,
            interactive: parts.interactive,
            vision: parts.vision,
            desk: parts.desk,
            seat: None,
            crew: None,
            leash: None,
            briefed: Self::was_briefed(&history),
            threshold: compact::threshold(parts.client.model(), parts.auto_compact_tokens),
            tokens: parts.conversation.tokens,
            permission: parts.permission,
            kind: TaskKind::Chat,
            user_present: false,
            worked: false,
            resumed: !history.is_empty(),
            announced: None,
            last_reply: String::new(),
            system: context::system_prompt(&environment, parts.instructions),
            cwd: parts.cwd,
            home: parts.home,
            hidden_env: parts.hidden_env,
            servers: parts.servers,
            mcp: Mcp::default(),
            connected: false,
            client: parts.client,
            specs: toolset.specs(),
            toolset,
            history,
            events: parts.events,
            breaker: Breaker::default(),
            session_dir: parts.session_dir,
            outside_guard: HashSet::new(),
            probed_guard: None,
        };
        (session, notices)
    }
}

impl Session {
    async fn run(
        mut self,
        mut ops: mpsc::Receiver<Op>,
        mut inbox: Inbox,
        warnings: Vec<String>,
    ) -> Conversation {
        for warning in warnings {
            self.emit(Event::Warning(warning)).await;
        }
        self.tell_what_was_kept().await;
        let crew = self.crew.clone();
        let mut queued: VecDeque<Op> = VecDeque::new();
        let mut open = true;
        let mut waiting = false;
        while open {
            let next = match queued.pop_front() {
                Some(op) => Some(op),
                None => tokio::select! {
                    op = ops.recv() => Some(op.unwrap_or(Op::Shutdown)),
                    () = inbox.arrived() => {
                        self.read(&mut inbox).await;
                        None
                    }
                    () = crew::news_of(crew.as_ref()) => None,
                },
            };
            let input = match next {
                Some(Op::Shutdown) => break,
                Some(Op::UserInput(parts)) => Task {
                    parts,
                    ..Task::default()
                },
                Some(Op::Task(task)) => task,
                None => Task::default(),
                Some(op) => {
                    let interrupted = op == Op::Interrupt;
                    self.adjust(op).await;
                    if waiting && (interrupted || self.armed(&inbox) == 0) {
                        waiting = self.end_turn(TurnOutcome::Interrupted, &inbox).await;
                    }
                    continue;
                }
            };
            let cancel = CancellationToken::new();
            let outcome = {
                let turn = self.turn(input, &cancel, &mut inbox);
                tokio::pin!(turn);
                loop {
                    tokio::select! {
                        outcome = &mut turn => break outcome,
                        op = ops.recv(), if open => match op {
                            Some(op @ (Op::Interrupt | Op::StopWorkflow { .. })) => {
                                stop_agents(crew.as_ref(), &op);
                                if op == Op::Interrupt {
                                    cancel.cancel();
                                }
                            }
                            Some(Op::Shutdown) | None => {
                                open = false;
                                stop_agents(crew.as_ref(), &Op::Interrupt);
                                cancel.cancel();
                            }
                            Some(op) => queued.push_back(op),
                        },
                    }
                }
            };
            if self.worked && outcome == TurnOutcome::Interrupted {
                self.history.push(notice(notice::INTERRUPTED));
            }
            if self.checkpoints.receiver_count() > 0 {
                let _ = self.checkpoints.send(Arc::new(Conversation {
                    history: self.history.clone(),
                    tokens: self.tokens,
                    kept: Vec::new(),
                }));
            }
            waiting = self.end_turn(outcome, &inbox).await;
        }
        self.toolset.shutdown().await;
        let kept = match &crew {
            Some(crew) => crew.leave().await,
            None => Vec::new(),
        };
        self.mcp.shutdown().await;
        let _ = tokio::fs::remove_dir_all(&self.session_dir).await;
        if !kept.is_empty() {
            self.history.push(notice(&crew::kept_work(&kept)));
        }
        Conversation {
            history: self.history,
            tokens: self.tokens,
            kept,
        }
    }

    async fn adjust(&mut self, op: Op) {
        match op {
            Op::Interrupt | Op::StopWorkflow { .. } => stop_agents(self.crew.as_ref(), &op),
            Op::Sandbox(enabled) => {
                self.auto.settings.sandbox = enabled;
                self.share_policy();
            }
            Op::Permission(mode) => {
                self.auto.reset_blocks();
                if mode != self.permission {
                    self.permission = mode;
                    self.share_policy();
                    if task::restricted(mode) {
                        self.stop_background_work().await;
                    }
                }
            }
            Op::Effort(effort) => {
                self.client.set_effort(effort);
                if let Some(crew) = &self.crew {
                    crew.set_client(self.client.clone());
                }
                if !self.client.wants_workflows() {
                    self.leave_the_effort().await;
                }
            }
            Op::Task(_) | Op::UserInput(_) | Op::Shutdown => {}
        }
    }

    fn armed(&self, inbox: &Inbox) -> usize {
        self.toolset.armed_monitors() + inbox.len() + self.crew.as_ref().map_or(0, Crew::pending)
    }

    async fn end_turn(&self, outcome: TurnOutcome, inbox: &Inbox) -> bool {
        if let Some(crew) = &self.crew {
            crew.publish().await;
        }
        let armed_monitors = self.armed(inbox);
        self.emit(Event::TurnEnded {
            outcome,
            armed_monitors,
        })
        .await;
        armed_monitors > 0
    }

    pub(crate) async fn turn(
        &mut self,
        mut input: Task,
        cancel: &CancellationToken,
        inbox: &mut Inbox,
    ) -> TurnOutcome {
        self.emit(Event::TurnStarted).await;
        self.follow_the_main();
        self.kind = input.kind;
        self.worked = false;
        self.user_present = self.interactive && !input.parts.is_empty();
        if self.kind == TaskKind::Compact {
            return self.compact_on_request(cancel).await;
        }
        if self.kind == TaskKind::UltraReview && task::restricted(self.permission) {
            return TurnOutcome::Failed(format!(
                "UltraReview needs permission to save the report. Switch to Auto {}.",
                self.interface.switch_mode()
            ));
        }
        let skills = match self.attach(&mut input, cancel).await {
            Ok(skills) => skills,
            Err(_) if cancel.is_cancelled() => return TurnOutcome::Interrupted,
            Err(reason) => return TurnOutcome::Failed(reason),
        };
        let mut policy = self.policy();
        let mut specs = match self.open(input, skills, cancel).await {
            Ok(specs) => specs,
            Err(outcome) => return outcome,
        };
        let mut compaction_failed = false;
        let mut idle = 0;
        loop {
            self.follow_the_main();
            if self.policy() != policy {
                policy = self.policy();
                specs = match self.prepare(cancel).await {
                    Some(specs) => specs,
                    None => return TurnOutcome::Interrupted,
                };
                self.push_state();
            }
            self.read(inbox).await;
            self.hear_from_the_crew().await;
            let request = Request {
                system: &self.system,
                messages: &self.history,
                tools: &specs,
            };
            let response = match self.client.complete(&request, &self.events, cancel).await {
                Ok(response) => response,
                Err(ProviderError::Cancelled(partial)) => {
                    if !partial.text.is_empty() {
                        self.history.push(Message::Assistant(partial));
                    }
                    return TurnOutcome::Interrupted;
                }
                Err(error) => return TurnOutcome::Failed(error.to_string()),
            };
            self.emit(Event::Usage(response.usage)).await;
            if response.usage.input_tokens > 0 {
                self.tokens = response.usage.input_tokens + response.usage.output_tokens;
            }
            let mut message = response.message;
            let cut_short = match response.finish {
                Finish::Length => Some((
                    "The response hit the output token limit.",
                    notice::CUT_BY_LENGTH,
                )),
                Finish::ContentFilter => Some((
                    "The provider's content filter stopped the response.",
                    notice::CUT_BY_FILTER,
                )),
                Finish::Stop | Finish::ToolCalls => None,
            };
            if cut_short.is_some() {
                message.tool_calls.clear();
            }
            let calls = message.tool_calls.clone();
            if calls.is_empty() {
                self.last_reply.clone_from(&message.text);
            }
            if !message.text.is_empty() || !calls.is_empty() {
                self.history.push(Message::Assistant(message));
            }
            if let Some((reason, explanation)) = cut_short {
                self.history.push(notice(explanation));
                return TurnOutcome::Failed(reason.to_owned());
            }
            if !calls.is_empty()
                && let Some(outcome) = self.run_calls(&calls, &specs, cancel).await
            {
                return outcome;
            }
            if calls.is_empty() && self.waits_for_the_crew() {
                if self.wait_for_the_crew(inbox, cancel).await {
                    continue;
                }
                return TurnOutcome::Interrupted;
            }
            if calls.is_empty() && self.permission == Permission::Plan {
                if self.interactive && !self.user_present {
                    return TurnOutcome::Completed;
                }
                match self.plan(cancel).await {
                    Ok(true) => continue,
                    Ok(false) => return TurnOutcome::Completed,
                    Err(reason) => return reason,
                }
            }
            let done = calls.is_empty() && self.kind == TaskKind::Chat;
            if self.threshold > 0 && self.tokens >= self.threshold && !compaction_failed {
                match self.compact_or_warn(cancel).await {
                    Ok(true) if !done => {
                        self.push_state();
                        self.history.push(notice(notice::CONTINUE));
                    }
                    Ok(true) => {}
                    Ok(false) => compaction_failed = true,
                    Err(outcome) => return outcome,
                }
            }
            if done {
                return TurnOutcome::Completed;
            }
            if !calls.is_empty() {
                idle = 0;
                continue;
            }
            if idle == IDLE_REPLIES {
                return TurnOutcome::Failed(format!(
                    "Stopped: the model replied {} times in a row without taking a step or finishing. Send a message to go on.",
                    idle + 1
                ));
            }
            idle += 1;
            self.history.push(notice(task::keep_going(self.kind)));
        }
    }

    async fn open(
        &mut self,
        input: Task,
        skills: Vec<Message>,
        cancel: &CancellationToken,
    ) -> Result<Vec<ToolSpec>, TurnOutcome> {
        self.worked = true;
        let incoming = compact::estimate(&input.parts);
        let prepared = match self.prepare(cancel).await {
            Some(specs) => self.make_room(incoming, cancel).await.map(|()| specs),
            None => Err(TurnOutcome::Interrupted),
        };
        if std::mem::take(&mut self.resumed) {
            self.history.push(notice(notice::RESUMED));
        }
        if prepared.is_ok() {
            self.push_state();
        }
        self.history.extend(skills);
        if !input.parts.is_empty() {
            self.tokens += incoming;
            self.history.push(Message::User(input.parts));
        }
        prepared
    }

    async fn make_room(
        &mut self,
        incoming: u64,
        cancel: &CancellationToken,
    ) -> Result<(), TurnOutcome> {
        let overflows = self.threshold > 0
            && self.tokens < self.threshold
            && self.tokens + incoming >= self.threshold;
        if incoming > 0 && overflows && !self.history.is_empty() {
            self.compact_or_warn(cancel).await?;
        }
        Ok(())
    }

    async fn compact_on_request(&mut self, cancel: &CancellationToken) -> TurnOutcome {
        if self.history.is_empty() {
            self.emit(Event::Notice("Nothing to compact yet.".to_owned()))
                .await;
            return TurnOutcome::Completed;
        }
        match self.compact(cancel, false).await {
            Ok(()) => TurnOutcome::Completed,
            Err(outcome) => outcome,
        }
    }

    async fn compact_or_warn(&mut self, cancel: &CancellationToken) -> Result<bool, TurnOutcome> {
        match self.compact(cancel, true).await {
            Ok(()) => Ok(true),
            Err(TurnOutcome::Failed(message)) => {
                self.emit(Event::Warning(message)).await;
                Ok(false)
            }
            Err(outcome) => Err(outcome),
        }
    }

    async fn compact(
        &mut self,
        cancel: &CancellationToken,
        automatic: bool,
    ) -> Result<(), TurnOutcome> {
        self.tokens = compact::compact(
            &self.client,
            &mut self.history,
            &self.events,
            cancel,
            automatic,
        )
        .await?;
        self.start_afresh();
        Ok(())
    }

    fn start_afresh(&mut self) {
        self.announced = None;
        self.briefed = false;
        self.toolset.forget_reads();
    }

    async fn stop_background_work(&mut self) {
        let running = self.toolset.running_tasks();
        self.toolset.shutdown().await;
        self.mcp.shutdown().await;
        self.connected = false;
        if !running.is_empty() {
            self.history.push(notice(&format!(
                "The user switched to {}, and that stopped the background tasks: {}.",
                refusal::mode_name(self.permission),
                running.join(", ")
            )));
        }
    }

    async fn read(&mut self, inbox: &mut Inbox) {
        while let Some(item) = inbox.next() {
            match item {
                Item::Task(finished) => self.announce(&finished).await,
                Item::Mail(mail) => {
                    let text = self.in_the_copy(mail.text());
                    self.history.push(Message::User(vec![Part::text(text)]));
                }
            }
        }
    }

    async fn announce(&mut self, finished: &TaskNotice) {
        let headline = finished.text.lines().next().unwrap_or_default().to_owned();
        self.emit(Event::Notice(headline)).await;
        self.history.push(notice(&finished.text));
    }

    async fn emit(&self, event: Event) {
        let _ = self.events.send(event).await;
    }
}

fn stop_agents(crew: Option<&Crew>, op: &Op) {
    match (crew, op) {
        (Some(crew), Op::StopWorkflow { workflow, agent }) => {
            crew.stop_for_the_user(workflow, agent.as_deref());
        }
        (Some(crew), _) => crew.interrupt(),
        (None, _) => {}
    }
}

#[cfg(test)]
#[path = "session_tests.rs"]
mod tests;
