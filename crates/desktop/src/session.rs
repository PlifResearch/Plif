use std::collections::HashSet;
use std::path::PathBuf;
use std::sync::Arc;
use std::time::Duration;

use plif_config::{Config, PlifHome};
use plif_core::{Conversation, SessionConfig, SessionHandle, spawn_with_history};
use plif_protocol as core;
use plif_provider::Client;
use tokio::sync::{broadcast, mpsc, oneshot};

use crate::contract::{Envelope, Outcome, Permission, PlifEvent, Reply, SessionInfo};
use crate::engine::Sink;
use crate::events::{convert, permission_to_core, redact};
use crate::journal::Journal;
use crate::outgoing::Message;
use crate::{messages, plugins, project, setup};

const COMMAND_QUEUE: usize = 32;
const SHUTDOWN_LIMIT: Duration = Duration::from_secs(10);
pub(crate) struct Settings {
    pub model: String,
    pub effort: Option<String>,
    pub permission: Permission,
    pub sandbox: bool,
}

pub(crate) struct Blueprint {
    pub home: PlifHome,
    pub config: Config,
    pub key: String,
    pub project: PathBuf,
}

impl Blueprint {
    fn session_config(&self, settings: &Settings) -> Result<SessionConfig, String> {
        let unavailable = |error: String| {
            format!(
                "{}: {}",
                messages::PROVIDER_UNAVAILABLE,
                redact(error, &self.key)
            )
        };
        let config = &self.config;
        let mut provider = config
            .provider_config(self.key.clone(), &settings.model)
            .map_err(|error| unavailable(format!("{error:#}")))?;
        provider.reasoning_effort.clone_from(&settings.effort);
        let mut permissions = config.permissions.clone();
        permissions.sandbox = settings.sandbox;
        Ok(SessionConfig {
            client: Client::new(provider).map_err(|error| unavailable(error.to_string()))?,
            cwd: self.project.clone(),
            home: self.home.clone(),
            user_instructions: self
                .home
                .instructions()
                .map_err(|error| format!("{}: {error:#}", messages::CONFIG_UNREADABLE))?,
            vision: config.vision_for(&settings.model),
            hidden_env: config.hidden_env(),
            auto_compact_tokens: config.auto_compact_tokens,
            mcp_servers: config.mcp_servers.clone(),
            permissions,
            permission: permission_to_core(settings.permission),
            interactive: true,
        })
    }
}

type Answer<T> = oneshot::Sender<Result<T, String>>;

pub(crate) enum Command {
    Send(Message, Answer<()>),
    Interrupt(Answer<()>),
    Permission(Permission, Answer<()>),
    Effort(Option<String>, Answer<()>),
    Sandbox(bool, Answer<()>),
    Model(Box<Blueprint>, String, Answer<SessionInfo>),
    Approval(u64, bool, Answer<()>),
    Interaction(u64, Reply, Answer<()>),
    Close(Answer<()>),
}

pub(crate) struct Session {
    id: String,
    blueprint: Blueprint,
    settings: Settings,
    handle: Option<SessionHandle>,
    checkpoints: Option<broadcast::Receiver<Arc<Conversation>>>,
    journal: Journal,
    sink: Sink,
    running: bool,
    armed_monitors: usize,
    approvals: HashSet<u64>,
    interactions: HashSet<u64>,
}

enum Input {
    Command(Option<Command>),
    Event(Option<core::Event>),
}

impl Session {
    pub(crate) fn start(
        id: String,
        blueprint: Blueprint,
        settings: Settings,
        journal: Journal,
        conversation: Conversation,
        sink: Sink,
    ) -> Result<(mpsc::Sender<Command>, SessionInfo), String> {
        let config = blueprint.session_config(&settings)?;
        let handle = spawn_with_history(config, conversation);
        let session = Self {
            id,
            blueprint,
            settings,
            checkpoints: Some(handle.checkpoints()),
            handle: Some(handle),
            journal,
            sink,
            running: false,
            armed_monitors: 0,
            approvals: HashSet::new(),
            interactions: HashSet::new(),
        };
        let info = session.info();
        let (commands, inbox) = mpsc::channel(COMMAND_QUEUE);
        tokio::spawn(session.run(inbox));
        Ok((commands, info))
    }

    fn info(&self) -> SessionInfo {
        SessionInfo {
            id: self.id.clone(),
            chat: self.journal.chat().to_owned(),
            project: self.blueprint.project.display().to_string(),
            branch: project::branch(&self.blueprint.project),
            model: self.settings.model.clone(),
            effort: self.settings.effort.clone(),
            permission: self.settings.permission,
            sandbox: self.settings.sandbox,
            skills: plugins::skills(&self.blueprint.home),
        }
    }

    async fn run(mut self, mut inbox: mpsc::Receiver<Command>) {
        loop {
            let input = match self.handle.as_mut() {
                Some(handle) => tokio::select! {
                    command = inbox.recv() => Input::Command(command),
                    event = handle.events.recv() => Input::Event(event),
                },
                None => Input::Command(inbox.recv().await),
            };
            match input {
                Input::Event(Some(event)) => self.observe(event),
                Input::Event(None) => self.lose_engine().await,
                Input::Command(Some(Command::Close(answer))) => {
                    self.stop().await;
                    let _ = answer.send(Ok(()));
                    return;
                }
                Input::Command(Some(command)) => self.obey(command).await,
                Input::Command(None) => {
                    self.stop().await;
                    return;
                }
            }
        }
    }

    fn observe(&mut self, event: core::Event) {
        match &event {
            core::Event::TurnStarted => self.running = true,
            core::Event::TurnEnded { armed_monitors, .. } => {
                self.running = false;
                self.armed_monitors = *armed_monitors;
                self.approvals.clear();
                self.interactions.clear();
            }
            core::Event::ApprovalRequested { id, .. } => {
                self.approvals.insert(*id);
            }
            core::Event::Interaction { id, .. } => {
                self.interactions.insert(*id);
            }
            core::Event::ModeChanged(mode) => {
                self.settings.permission = crate::events::permission_from_core(*mode);
            }
            _ => {}
        }
        let ended = matches!(event, core::Event::TurnEnded { .. });
        let event = convert(event, &self.blueprint.project, &self.blueprint.key);
        self.journal.saw(&event);
        if ended {
            self.checkpoint();
            self.persist();
        }
        self.emit(event);
    }

    fn checkpoint(&mut self) {
        let Some(checkpoints) = self.checkpoints.as_mut() else {
            return;
        };
        loop {
            match checkpoints.try_recv() {
                Ok(conversation) => self.journal.keep(&conversation),
                Err(broadcast::error::TryRecvError::Lagged(_)) => {}
                Err(_) => return,
            }
        }
    }

    fn persist(&mut self) {
        if let Err(text) = self.journal.save(&self.blueprint.key) {
            self.emit(PlifEvent::Warning { text });
        }
    }

    fn emit(&self, event: PlifEvent) {
        (self.sink)(Envelope {
            session: self.id.clone(),
            event,
        });
    }

    async fn lose_engine(&mut self) {
        self.handle = None;
        self.checkpoints = None;
        self.running = false;
        let event = PlifEvent::TurnEnded {
            outcome: Outcome::Failed {
                message: messages::SESSION_CLOSED.to_owned(),
            },
            armed_monitors: 0,
        };
        self.journal.saw(&event);
        self.persist();
        self.emit(event);
    }

    async fn stop(&mut self) {
        let Some(handle) = self.handle.take() else {
            return;
        };
        if let Ok(Ok(history)) = tokio::time::timeout(SHUTDOWN_LIMIT, handle.into_history()).await {
            self.journal.keep(&history);
        }
        if self.running {
            self.journal.saw(&PlifEvent::TurnEnded {
                outcome: Outcome::Interrupted,
                armed_monitors: 0,
            });
        }
        self.persist();
    }

    async fn obey(&mut self, command: Command) {
        match command {
            Command::Send(message, answer) => {
                let _ = answer.send(self.submit(message));
            }
            Command::Interrupt(answer) => {
                let _ = answer.send(self.interrupt().await);
            }
            Command::Permission(mode, answer) => {
                let sent = self.operate(core::Op::Permission(permission_to_core(mode)));
                if sent.is_ok() {
                    self.settings.permission = mode;
                }
                let _ = answer.send(sent);
            }
            Command::Effort(effort, answer) => {
                let sent = self.operate(core::Op::Effort(effort.clone()));
                if sent.is_ok() {
                    self.settings.effort = effort;
                }
                let _ = answer.send(sent);
            }
            Command::Sandbox(enabled, answer) => {
                let sent = if self.running {
                    Err(messages::TURN_RUNNING.to_owned())
                } else {
                    self.operate(core::Op::Sandbox(enabled))
                };
                if sent.is_ok() {
                    self.settings.sandbox = enabled;
                }
                let _ = answer.send(sent);
            }
            Command::Model(blueprint, model, answer) => {
                let _ = answer.send(self.change_model(*blueprint, model).await);
            }
            Command::Approval(id, allow, answer) => {
                let _ = answer.send(self.approve(id, allow));
            }
            Command::Interaction(id, reply, answer) => {
                let _ = answer.send(self.reply(id, reply));
            }
            Command::Close(answer) => {
                let _ = answer.send(Ok(()));
            }
        }
    }

    fn handle(&self) -> Result<&SessionHandle, String> {
        self.handle
            .as_ref()
            .ok_or_else(|| messages::SESSION_CLOSED.to_owned())
    }

    fn operate(&self, op: core::Op) -> Result<(), String> {
        self.handle()?
            .ops
            .try_send(op)
            .map_err(|error| match error {
                mpsc::error::TrySendError::Full(_) => messages::SESSION_OVERLOADED.to_owned(),
                mpsc::error::TrySendError::Closed(_) => messages::SESSION_CLOSED.to_owned(),
            })
    }

    fn submit(&mut self, message: Message) -> Result<(), String> {
        if self.running {
            return Err(messages::TURN_RUNNING.to_owned());
        }
        let Message {
            text,
            paths,
            skills,
            images,
            ..
        } = &message;
        let said = (text.clone(), paths.clone(), skills.clone(), images.clone());
        let task = self.blueprint.task(&self.settings.model, message)?;
        self.operate(core::Op::Task(task))?;
        self.running = true;
        let (text, paths, skills, images) = said;
        self.journal.said(&text, &paths, &skills, &images);
        self.persist();
        Ok(())
    }

    async fn interrupt(&mut self) -> Result<(), String> {
        if self.running {
            return self.operate(core::Op::Interrupt);
        }
        if self.armed_monitors == 0 {
            return Ok(());
        }
        let config = self.blueprint.session_config(&self.settings)?;
        self.replace_engine(config).await;
        self.emit(PlifEvent::TurnEnded {
            outcome: Outcome::Interrupted,
            armed_monitors: 0,
        });
        Ok(())
    }

    async fn replace_engine(&mut self, config: SessionConfig) {
        let history = match self.handle.take() {
            Some(old) => tokio::time::timeout(SHUTDOWN_LIMIT, old.into_history())
                .await
                .ok()
                .and_then(Result::ok)
                .unwrap_or_default(),
            None => Conversation::default(),
        };
        self.journal.keep(&history);
        let handle = spawn_with_history(config, history);
        self.checkpoints = Some(handle.checkpoints());
        self.handle = Some(handle);
        self.armed_monitors = 0;
        self.approvals.clear();
        self.interactions.clear();
    }

    async fn change_model(
        &mut self,
        blueprint: Blueprint,
        model: String,
    ) -> Result<SessionInfo, String> {
        if self.running {
            return Err(messages::TURN_RUNNING.to_owned());
        }
        let settings = Settings {
            model: setup::model_id(&model)?,
            effort: self.settings.effort.clone(),
            permission: self.settings.permission,
            sandbox: self.settings.sandbox,
        };
        let config = blueprint.session_config(&settings)?;
        self.blueprint = blueprint;
        self.settings = settings;
        self.replace_engine(config).await;
        Ok(self.info())
    }

    fn approve(&mut self, id: u64, allow: bool) -> Result<(), String> {
        if !self.approvals.remove(&id) {
            return Err(messages::UNKNOWN_APPROVAL.to_owned());
        }
        self.handle()?
            .approvals
            .send((id, allow))
            .map_err(|_| messages::SESSION_CLOSED.to_owned())
    }

    fn reply(&mut self, id: u64, reply: Reply) -> Result<(), String> {
        if !self.interactions.remove(&id) {
            return Err(messages::UNKNOWN_INTERACTION.to_owned());
        }
        let reply = match reply {
            Reply::Cancel => core::Reply::Cancel,
            Reply::Answers { answers } => core::Reply::Answers(answers),
            Reply::Approve { markdown, clear } => core::Reply::Approve { markdown, clear },
            Reply::Revise { text } => core::Reply::Revise(text),
        };
        self.handle()?
            .replies
            .send((id, reply))
            .map_err(|_| messages::SESSION_CLOSED.to_owned())
    }
}
