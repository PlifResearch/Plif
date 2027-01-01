mod actions;
mod attachments;
mod events;
mod keys;
mod mouse;
mod setup;
mod view;

use std::collections::VecDeque;
use std::io::Write;
use std::path::{Path, PathBuf};
use std::sync::Arc;
use std::time::{Duration, Instant};

use anyhow::{Context, Result};
use plif_config::{ApiKey, Config, PlifHome, SecretStore};
use plif_core::{Conversation, Interface, SessionConfig, SessionHandle};
use plif_protocol::{AgentRequest, Event, Op, Permission, Task, TaskKind, Usage};
use plif_provider::{Client, KeyCheck, ProviderError};
use tokio::sync::mpsc::{UnboundedReceiver, UnboundedSender, unbounded_channel};

use self::mouse::{Areas, Pointer};
use crate::clipboard::{Clip, Clipboard};
use crate::commands::{self, Popup};
use crate::composer::{Atom, Composer, plain_text};
use crate::dialog::Dialog;
use crate::display::Display;
use crate::frames::{Cadence, FrameClock};
use crate::input::Input;
use crate::mentions::{self, Mentions};
use crate::onboarding::Setup;
use crate::pacer::Pacer;
use crate::paste::Pastes;
use crate::terminal::Renderer;
use crate::transcript::{NoteKind, Transcript};
use crate::workflow::Workflow;

const PULSE_INTERVAL: Duration = Duration::from_millis(80);
const CLOCK_INTERVAL: Duration = Duration::from_secs(1);
const FLASH_TIME: Duration = Duration::from_secs(4);
const SHUTDOWN_LIMIT: Duration = Duration::from_secs(5);
const AGENTS_SAVED_WITHIN: Duration = Duration::from_secs(30);
const NOT_SAVED_YET: &str = "Plif stopped before it had saved all the work of the agents. It finishes when you open it again in this project.";
const ANSWER_GUARD: Duration = Duration::from_millis(500);

pub(crate) enum Startup {
    Ready {
        config: Config,
        key: ApiKey,
    },
    Setup {
        existing: Option<Config>,
        note: Option<(NoteKind, String)>,
    },
}

pub(crate) struct Parts<W: Write> {
    pub(crate) renderer: Renderer<W>,
    pub(crate) inputs: UnboundedReceiver<Vec<Input>>,
    pub(crate) home: PlifHome,
    pub(crate) store: Arc<dyn SecretStore>,
    pub(crate) clipboard: Arc<dyn Clipboard>,
    pub(crate) pastes: Pastes,
    pub(crate) cwd: PathBuf,
    pub(crate) model: Option<String>,
    pub(crate) startup: Startup,
}

enum Screen {
    Setup(Box<Setup>),
    Home,
    Chat,
}

struct Retry {
    until: Instant,
    attempt: u32,
    max_attempts: u32,
    reason: String,
}

impl Retry {
    fn seconds_left(&self) -> u64 {
        let left = self.until.saturating_duration_since(Instant::now());
        left.as_millis().div_ceil(1_000).try_into().unwrap_or(0)
    }
}

struct Turn {
    started: Instant,
    interrupting: bool,
    retry: Option<Retry>,
}

impl Turn {
    fn start() -> Self {
        Self {
            started: Instant::now(),
            interrupting: false,
            retry: None,
        }
    }
}

struct Flash {
    kind: NoteKind,
    text: String,
    until: Instant,
}

enum Message {
    Index(Vec<mentions::Mention>),
    Models(Vec<String>),
    Clipboard(Result<Clip, String>),
    Copied {
        refused: Option<String>,
    },
    KeyFound(Result<Option<ApiKey>, String>),
    KeyChecked {
        id: u64,
        result: Result<KeyCheck, ProviderError>,
    },
    Saved {
        config: Box<Config>,
        new_key: Option<String>,
        notes: Vec<(NoteKind, String)>,
    },
    Kept(String),
}

struct Approval {
    id: u64,
    agent: Option<AgentRequest>,
    name: String,
    arguments: String,
    reason: Option<String>,
    scroll: usize,
}

pub(crate) struct App<W: Write> {
    renderer: Renderer<W>,
    inputs: UnboundedReceiver<Vec<Input>>,
    messages: UnboundedSender<Message>,
    inbox: UnboundedReceiver<Message>,
    home: PlifHome,
    store: Arc<dyn SecretStore>,
    clipboard: Arc<dyn Clipboard>,
    cwd: PathBuf,
    cwd_label: String,
    config: Config,
    key: Option<String>,
    found_key: Option<ApiKey>,
    model_override: Option<String>,
    model: String,
    vision: bool,
    session: Option<SessionHandle>,
    turn: Option<Turn>,
    monitors: usize,
    workflow: Option<Workflow>,
    queued: VecDeque<Vec<Atom>>,
    usage: Usage,
    context_tokens: u64,
    screen: Screen,
    chatted: bool,
    composer: Composer,
    popup: Popup,
    mentions: Mentions,
    menu: Option<commands::Menu>,
    permission: Permission,
    approval: Option<Approval>,
    dialog: Option<Dialog>,
    answers_from: Instant,
    pastes: Pastes,
    transcript: Transcript,
    areas: Areas,
    pointer: Pointer,
    flash: Option<Flash>,
    exit_armed: Option<Instant>,
    display: Display,
    clock: FrameClock,
    cadence: Cadence,
    pacer: Pacer,
    revealed_at: Option<Instant>,
    started: Instant,
    dirty: bool,
    quit: bool,
}

impl<W: Write> App<W> {
    pub(crate) fn new(parts: Parts<W>) -> Result<Self> {
        let (messages, inbox) = unbounded_channel();
        let mut app = Self {
            renderer: parts.renderer,
            inputs: parts.inputs,
            messages,
            inbox,
            home: parts.home,
            store: parts.store,
            clipboard: parts.clipboard,
            cwd_label: short_path(&parts.cwd, std::env::home_dir().as_deref()),
            cwd: parts.cwd,
            config: Config::default(),
            key: None,
            found_key: None,
            model_override: parts.model,
            model: String::new(),
            vision: false,
            session: None,
            turn: None,
            monitors: 0,
            workflow: None,
            queued: VecDeque::new(),
            usage: Usage::default(),
            context_tokens: 0,
            screen: Screen::Home,
            chatted: false,
            composer: Composer::default(),
            popup: Popup::default(),
            mentions: Mentions::default(),
            menu: None,
            permission: Permission::Auto,
            approval: None,
            dialog: None,
            answers_from: Instant::now(),
            pastes: parts.pastes,
            transcript: Transcript::default(),
            areas: Areas::default(),
            pointer: Pointer::default(),
            flash: None,
            exit_armed: None,
            display: Display::detect(),
            clock: FrameClock::start().context("cannot start the frame clock")?,
            cadence: Cadence::default(),
            pacer: Pacer::default(),
            revealed_at: None,
            started: Instant::now(),
            dirty: true,
            quit: false,
        };
        match parts.startup {
            Startup::Ready { config, key } => {
                if let Err(error) = app.start_session(config.clone(), key.value) {
                    app.open_setup(
                        Some(config),
                        false,
                        Some((NoteKind::Error, format!("{error:#}"))),
                    );
                }
            }
            Startup::Setup { existing, note } => app.open_setup(existing, false, note),
        }
        Ok(app)
    }

    pub(crate) async fn run(&mut self) -> Result<()> {
        self.render()?;
        let closing = async {
            tokio::select! {
                () = plif_core::terminated() => {}
                () = plif_core::terminal_closed() => {}
            }
        };
        tokio::pin!(closing);
        while !self.quit {
            let wake = self.next_wake();
            tokio::select! {
                batch = self.inputs.recv() => match batch {
                    Some(batch) => {
                        for input in batch {
                            self.on_input(input);
                        }
                    }
                    None => break,
                },
                event = next_event(&mut self.session) => self.on_event(event),
                Some(message) = self.inbox.recv() => self.on_message(message),
                () = &mut closing => break,
                () = self.clock.tick(), if self.clock.is_waiting() => {}
                () = tokio::time::sleep_until(wake.unwrap_or_else(Instant::now).into()), if wake.is_some() => {
                    self.dirty = true;
                }
            }
            self.schedule()?;
        }
        Ok(())
    }

    pub(crate) fn farewell(&self) -> Option<String> {
        let usage = &self.usage;
        (usage.input_tokens > 0).then(|| {
            format!(
                "tokens: {} in ({} cached) · {} out",
                compact_count(usage.input_tokens),
                compact_count(usage.cached_input_tokens),
                compact_count(usage.output_tokens)
            )
        })
    }

    pub(crate) async fn shutdown(&mut self) -> Option<String> {
        self.pastes.remove();
        let session = self.session.take()?;
        let limit = if self.workflow.is_some() {
            AGENTS_SAVED_WITHIN
        } else {
            SHUTDOWN_LIMIT
        };
        match tokio::time::timeout(limit, session.into_history()).await {
            Ok(conversation) => conversation.ok()?.kept_note(),
            Err(_) => self.workflow.is_some().then(|| NOT_SAVED_YET.to_owned()),
        }
    }

    fn start_session(&mut self, config: Config, key: String) -> Result<()> {
        let model = self
            .model_override
            .clone()
            .unwrap_or_else(|| config.model.clone());
        let client = Client::new(config.provider_config(key.clone(), &model)?)?;
        let user_instructions = self.home.instructions()?;
        let vision = config.vision_for(&model);
        self.retire_session();
        let session = SessionConfig {
            cwd: self.cwd.clone(),
            client,
            user_instructions,
            vision,
            hidden_env: config.hidden_env(),
            home: self.home.clone(),
            permission: self.permission,
            interactive: true,
            permissions: config.permissions.clone(),
            mcp_servers: config.mcp_servers.clone(),
            auto_compact_tokens: config.auto_compact_tokens,
        };
        self.session = Some(plif_core::spawn_in(
            Interface::Terminal,
            session,
            Conversation::default(),
        ));
        self.approval = None;
        self.dialog = None;
        self.config = config;
        self.key = Some(key);
        self.model = model;
        self.vision = vision;
        self.turn = None;
        self.monitors = 0;
        self.workflow = None;
        self.queued.clear();
        self.usage = Usage::default();
        self.context_tokens = 0;
        Ok(())
    }

    fn retire_session(&mut self) {
        if let Some(session) = self.session.take() {
            let messages = self.messages.clone();
            tokio::spawn(async move {
                if let Ok(conversation) = session.into_history().await
                    && let Some(note) = conversation.kept_note()
                {
                    let _ = messages.send(Message::Kept(note));
                }
            });
        }
    }

    fn schedule(&mut self) -> Result<()> {
        if self.needs_frame()
            && self
                .cadence
                .next_slot(self.display.period())
                .is_none_or(|slot| slot <= Instant::now())
        {
            self.render()?;
        }
        if self.needs_frame()
            && let Some(slot) = self.cadence.next_slot(self.display.period())
        {
            self.clock.wake_at(slot);
        }
        Ok(())
    }

    fn needs_frame(&self) -> bool {
        self.dirty || self.transcript.backlog() > 0
    }

    fn render(&mut self) -> Result<()> {
        let started = Instant::now();
        let period = self.display.period();
        self.expire(started);
        let backlog = self.transcript.backlog();
        let elapsed = self
            .revealed_at
            .map_or(period, |at| started.duration_since(at));
        self.transcript.reveal(self.pacer.step(backlog, elapsed));
        self.revealed_at = (self.transcript.backlog() > 0).then_some(started);
        let mut frame = self.frame();
        let width = self.renderer.width();
        for line in &mut frame.lines {
            line.pad_to(width);
            *line = std::mem::take(line).painted(crate::theme::canvas());
        }
        self.renderer
            .draw(frame)
            .context("cannot draw to the terminal")?;
        self.cadence.record(started, started.elapsed(), period);
        self.dirty = false;
        Ok(())
    }

    fn expire(&mut self, now: Instant) {
        if self.flash.as_ref().is_some_and(|flash| flash.until <= now) {
            self.flash = None;
        }
        if self.exit_armed.is_some_and(|until| until <= now) {
            self.exit_armed = None;
        }
        self.scroll_at_the_edge(now);
    }

    fn next_wake(&self) -> Option<Instant> {
        let busy = match &self.screen {
            Screen::Setup(setup) => setup.is_busy(),
            _ => self.turn.is_some() || self.transcript.has_running_tools(),
        };
        let beat = |interval: Duration, elapsed: Duration| {
            let phase = u64::try_from(elapsed.as_nanos() % interval.as_nanos()).unwrap_or(0);
            Instant::now() + interval.saturating_sub(Duration::from_nanos(phase))
        };
        let pulse = busy.then(|| beat(PULSE_INTERVAL, self.started.elapsed()));
        let clock = self
            .workflow
            .as_ref()
            .map(|workflow| beat(CLOCK_INTERVAL, workflow.elapsed()));
        let flash = self.flash.as_ref().map(|flash| flash.until);
        [pulse, clock, flash, self.exit_armed, self.pointer.wakes_at()]
            .into_iter()
            .flatten()
            .min()
    }

    fn on_input(&mut self, input: Input) {
        self.dirty = true;
        match input {
            Input::Resize(columns, rows) => {
                self.renderer.resize(columns, rows);
                self.display.refresh();
            }
            Input::Focused => {
                self.renderer.invalidate();
                self.display.refresh();
            }
            Input::Paste(text) => self.on_paste(&text),
            Input::Scroll(lines) => self.on_scroll(lines),
            Input::Mouse(mouse) => self.on_mouse(mouse),
            Input::Key(key) => self.on_key(&key),
        }
    }

    fn send(&mut self, atoms: Vec<Atom>) {
        let text = plain_text(&atoms);
        let command = text.split_whitespace().next();
        if command == Some("/plan") && self.permission != Permission::Plan {
            self.set_mode(Permission::Plan);
        }
        let kind = match command {
            Some("/goal") => TaskKind::Goal,
            Some("/compact") => TaskKind::Compact,
            Some("/ultrareview") => TaskKind::UltraReview,
            _ => TaskKind::Chat,
        };
        let mut task = Task {
            intent: Some(text.clone()),
            kind,
            parts: self.pastes.expand(&atoms),
            ..Task::default()
        };
        mentions::attach(&atoms, &mut task);
        let sent = self
            .session
            .as_ref()
            .is_some_and(|session| session.ops.try_send(Op::Task(task)).is_ok());
        if !sent {
            self.composer.restore([atoms]);
            self.flash(
                NoteKind::Error,
                "The session is closed. Use /clear to start a new one.",
            );
            return;
        }
        self.transcript.user(text);
        self.transcript.scroll_to_end();
        self.show_chat();
        self.turn = Some(Turn::start());
        self.display.refresh();
    }

    fn show_chat(&mut self) {
        self.chatted = true;
        self.screen = Screen::Chat;
    }

    fn on_message(&mut self, message: Message) {
        self.dirty = true;
        match message {
            Message::Index(entries) => self.mentions.loaded(entries),
            Message::Models(list) => {
                if let Screen::Setup(setup) = &mut self.screen {
                    setup.model_list(list);
                }
            }
            Message::Clipboard(Ok(Clip::Text(text))) => self.on_paste(&text),
            Message::Clipboard(Ok(Clip::Image(png))) => self.attach_image(&png),
            Message::Clipboard(Ok(Clip::Empty)) => {
                self.flash(NoteKind::Notice, "The clipboard is empty.")
            }
            Message::Clipboard(Err(problem)) => self.flash(NoteKind::Error, problem),
            Message::Copied { refused } => self.on_copied(refused),
            Message::KeyFound(found) => {
                self.found_key = found.as_ref().ok().cloned().flatten();
                if let Screen::Setup(setup) = &mut self.screen {
                    setup.key_found(found);
                }
            }
            Message::KeyChecked { id, result } => {
                if let Screen::Setup(setup) = &mut self.screen {
                    let outcome = setup.checked(id, result);
                    self.on_outcome(outcome);
                }
            }
            Message::Saved {
                config,
                new_key,
                notes,
            } => self.on_saved(*config, new_key, notes),
            Message::Kept(note) => self.transcript.note(NoteKind::Notice, note),
        }
    }

    fn flash(&mut self, kind: NoteKind, text: impl Into<String>) {
        self.flash = Some(Flash {
            kind,
            text: text.into(),
            until: Instant::now() + FLASH_TIME,
        });
        self.dirty = true;
    }
}

async fn next_event(session: &mut Option<SessionHandle>) -> Option<Event> {
    match session {
        Some(session) => session.events.recv().await,
        None => std::future::pending().await,
    }
}

fn short_path(path: &Path, home: Option<&Path>) -> String {
    match home.and_then(|home| path.strip_prefix(home).ok()) {
        Some(rest) if rest.as_os_str().is_empty() => "~".to_owned(),
        Some(rest) => format!("~{}{}", std::path::MAIN_SEPARATOR, rest.display()),
        None => path.display().to_string(),
    }
}

fn compact_count(count: u64) -> String {
    match count {
        0..1_000 => count.to_string(),
        1_000..1_000_000 => format!("{:.1}k", count as f64 / 1_000.0),
        _ => format!("{:.1}M", count as f64 / 1_000_000.0),
    }
}

#[cfg(test)]
#[path = "app_tests.rs"]
mod tests;
