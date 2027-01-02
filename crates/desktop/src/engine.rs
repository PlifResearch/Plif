use std::collections::HashMap;
use std::path::PathBuf;
use std::sync::atomic::{AtomicBool, AtomicU64, Ordering};
use std::sync::{Arc, Mutex, MutexGuard, PoisonError};
use std::time::{SystemTime, UNIX_EPOCH};

use plif_config::{Config, PlifHome, SecretStore, resolve_api_key};
use plif_core::Conversation;
use tokio::sync::{mpsc, oneshot};
use tokio::task::JoinSet;

use crate::chats::{Chats, Record};
use crate::contract::{AppState, Envelope, SessionInfo};
use crate::journal::Journal;
use crate::recents::Recents;
use crate::session::{Blueprint, Command, Session, Settings};
use crate::setup::{self, Request, Verdict};
use crate::vault::Vault;
use crate::{messages, preferences, project, search};

pub type Sink = Arc<dyn Fn(Envelope) + Send + Sync>;

#[derive(Clone)]
pub(crate) struct Open {
    commands: mpsc::Sender<Command>,
    pub(crate) project: PathBuf,
    pub(crate) chat: String,
}

type Stored = (String, Record, Conversation);

pub struct Engine {
    pub(crate) home: PlifHome,
    vault: Arc<Vault>,
    pub(crate) recents: Recents,
    pub(crate) chats: Arc<Chats>,
    sink: Sink,
    sessions: Mutex<HashMap<String, Open>>,
    listed: Mutex<HashMap<String, Vec<String>>>,
    unchecked: Mutex<Option<(String, String)>>,
    next: AtomicU64,
    closing: AtomicBool,
    key_unsaved: AtomicBool,
}

fn lock<T>(mutex: &Mutex<T>) -> MutexGuard<'_, T> {
    mutex.lock().unwrap_or_else(PoisonError::into_inner)
}

impl Engine {
    pub fn new(home: PlifHome, store: Box<dyn SecretStore>, recents: PathBuf, sink: Sink) -> Self {
        let chats = home.config_path().with_file_name("desktop-chats");
        Self {
            chats: Arc::new(Chats::new(chats)),
            home,
            vault: Arc::new(Vault::new(store)),
            recents: Recents::new(recents),
            sink,
            sessions: Mutex::default(),
            listed: Mutex::default(),
            unchecked: Mutex::default(),
            next: AtomicU64::new(1),
            closing: AtomicBool::new(false),
            key_unsaved: AtomicBool::new(false),
        }
    }

    pub fn is_drained(&self) -> bool {
        self.closing.load(Ordering::SeqCst) && lock(&self.sessions).is_empty()
    }

    pub async fn shutdown(&self) {
        self.closing.store(true, Ordering::SeqCst);
        let open: Vec<Open> = lock(&self.sessions).values().cloned().collect();
        let mut closing = JoinSet::new();
        for session in open {
            closing.spawn(async move { ask(&session.commands, Command::Close).await });
        }
        closing.join_all().await;
        lock(&self.sessions).clear();
    }

    pub(crate) fn config(&self) -> Result<Option<Config>, String> {
        self.home
            .load_config()
            .map_err(|error| format!("{}: {error:#}", messages::CONFIG_UNREADABLE))
    }

    fn save(&self, config: &Config) -> Result<(), String> {
        self.home
            .save_config(config)
            .map_err(|error| format!("{}: {error:#}", messages::CONFIG_UNSAVED))
    }

    async fn saved_key(&self, config: &Config) -> Result<Option<String>, String> {
        let config = config.clone();
        let vault = Arc::clone(&self.vault);
        blocking(move || {
            resolve_api_key(&config, vault.as_ref())
                .map(|key| key.map(|key| key.value))
                .map_err(|error| format!("{}: {error:#}", messages::KEYCHAIN_UNREADABLE))
        })
        .await?
    }

    pub(crate) async fn app_state(&self) -> Result<AppState, String> {
        let stored = self.config()?;
        let needs_setup = match &stored {
            Some(config) => !matches!(self.saved_key(config).await, Ok(Some(_))),
            None => true,
        };
        let mut state = setup::state(
            &stored.unwrap_or_default(),
            needs_setup,
            &lock(&self.listed),
            self.recents.list(),
        );
        state.key_saved = !self.key_unsaved.load(Ordering::SeqCst);
        state.key_location = self.vault.location().to_owned();
        Ok(state)
    }

    pub(crate) fn preferences_path(&self) -> std::path::PathBuf {
        self.home.preferences_path()
    }

    pub(crate) async fn set_sandbox(&self, session: &str, enabled: bool) -> Result<(), String> {
        self.tell(session, |answer| Command::Sandbox(enabled, answer))
            .await?;
        if let Some(mut config) = self.config()? {
            config.permissions.sandbox = enabled;
            self.save(&config)?;
        }
        Ok(())
    }

    pub(crate) async fn setup(&self, request: Request) -> Result<AppState, String> {
        let existing = self.config()?;
        let config = setup::configure(existing.as_ref(), &request)?;
        let typed = !request.api_key.trim().is_empty();
        let key = {
            let config = config.clone();
            let vault = Arc::clone(&self.vault);
            blocking(move || {
                setup::key_for(existing.as_ref(), &config, &request.api_key, vault.as_ref())
            })
            .await??
        };
        let attempt = (
            config.base_url().unwrap_or_default().to_owned(),
            key.clone(),
        );
        if lock(&self.unchecked).as_ref() != Some(&attempt) {
            match setup::verify(&config, &key).await? {
                Verdict::Proceed(models) => {
                    lock(&self.listed).insert(config.key_account(), models);
                }
                Verdict::Unchecked(problem) => {
                    *lock(&self.unchecked) = Some(attempt);
                    return Err(problem);
                }
            }
        }
        *lock(&self.unchecked) = None;
        if typed {
            let account = config.key_account();
            let vault = Arc::clone(&self.vault);
            let stored = blocking(move || vault.set(&account, &key)).await?;
            self.key_unsaved.store(stored.is_err(), Ordering::SeqCst);
        }
        self.save(&config)?;
        self.app_state().await
    }

    async fn blueprint(&self, project: PathBuf) -> Result<Blueprint, String> {
        let config = self
            .config()?
            .ok_or_else(|| messages::NOT_CONFIGURED.to_owned())?;
        let key = self
            .saved_key(&config)
            .await?
            .ok_or_else(|| messages::NOT_CONFIGURED.to_owned())?;
        Ok(Blueprint {
            home: self.home.clone(),
            config,
            key,
            project,
        })
    }

    pub(crate) async fn open_session(&self, raw: &str) -> Result<SessionInfo, String> {
        self.launch(project::open(raw)?, None).await
    }

    pub(crate) async fn launch(
        &self,
        project: PathBuf,
        stored: Option<Stored>,
    ) -> Result<SessionInfo, String> {
        let blueprint = self.blueprint(project.clone()).await?;
        let settings = Settings {
            model: blueprint.config.model.clone(),
            effort: blueprint.config.reasoning_effort.clone(),
            permission: preferences::read(&self.preferences_path()).permission,
            sandbox: blueprint.config.permissions.sandbox,
        };
        let millis = SystemTime::now()
            .duration_since(UNIX_EPOCH)
            .map(|elapsed| elapsed.as_millis())
            .unwrap_or_default();
        let id = format!("{millis:x}-{}", self.next.fetch_add(1, Ordering::Relaxed));
        let (chat, record, conversation) =
            stored.unwrap_or_else(|| (id.clone(), Record::default(), Conversation::default()));
        let journal = Journal::new(
            Arc::clone(&self.chats),
            project.display().to_string(),
            chat.clone(),
            record,
        );
        let info = {
            let mut sessions = lock(&self.sessions);
            if self.closing.load(Ordering::SeqCst) {
                return Err(messages::SHUTTING_DOWN.to_owned());
            }
            if sessions.values().any(|open| open.chat == chat) {
                return Err(messages::CHAT_OPEN.to_owned());
            }
            let (commands, info) = Session::start(
                id.clone(),
                blueprint,
                settings,
                journal,
                conversation,
                Arc::clone(&self.sink),
            )?;
            sessions.insert(
                id,
                Open {
                    commands,
                    project,
                    chat,
                },
            );
            info
        };
        self.recents.remember(&info.project);
        Ok(info)
    }

    pub(crate) async fn close_where(&self, matches: impl Fn(&Open) -> bool) {
        let closed: Vec<Open> = {
            let mut sessions = lock(&self.sessions);
            let ids: Vec<String> = sessions
                .iter()
                .filter(|(_, open)| matches(open))
                .map(|(id, _)| id.clone())
                .collect();
            ids.iter().filter_map(|id| sessions.remove(id)).collect()
        };
        for open in closed {
            let _ = ask(&open.commands, Command::Close).await;
        }
    }

    pub(crate) async fn set_defaults(
        &self,
        model: Option<String>,
        effort: Option<String>,
    ) -> Result<(), String> {
        let Some(mut config) = self.config()? else {
            return Err(messages::NOT_CONFIGURED.to_owned());
        };
        if let Some(model) = model {
            config.model = setup::model_id(&model)?;
        }
        if let Some(effort) = effort {
            if !setup::efforts(&config).contains(&effort) {
                return Err(messages::INVALID_EFFORT.to_owned());
            }
            config.reasoning_effort = Some(effort);
        }
        self.save(&config)
    }

    pub(crate) fn find(&self, session: &str) -> Result<Open, String> {
        lock(&self.sessions)
            .get(session)
            .cloned()
            .ok_or_else(|| messages::UNKNOWN_SESSION.to_owned())
    }

    pub(crate) async fn tell<T>(
        &self,
        session: &str,
        command: impl FnOnce(oneshot::Sender<Result<T, String>>) -> Command,
    ) -> Result<T, String> {
        ask(&self.find(session)?.commands, command).await
    }

    pub(crate) async fn close_session(&self, session: &str) -> Result<(), String> {
        let open = lock(&self.sessions)
            .remove(session)
            .ok_or_else(|| messages::UNKNOWN_SESSION.to_owned())?;
        ask(&open.commands, Command::Close).await
    }

    pub(crate) async fn set_effort(
        &self,
        session: &str,
        effort: Option<String>,
    ) -> Result<(), String> {
        let stored = self.config()?;
        let allowed = setup::efforts(stored.as_ref().unwrap_or(&Config::default()));
        if effort
            .as_ref()
            .is_some_and(|level| !allowed.contains(level))
        {
            return Err(messages::INVALID_EFFORT.to_owned());
        }
        self.tell(session, |answer| Command::Effort(effort.clone(), answer))
            .await?;
        if let Some(mut config) = stored {
            config.reasoning_effort = effort;
            self.save(&config)?;
        }
        Ok(())
    }

    pub(crate) async fn set_model(
        &self,
        session: &str,
        model: String,
    ) -> Result<SessionInfo, String> {
        let model = setup::model_id(&model)?;
        let blueprint = self.blueprint(self.find(session)?.project).await?;
        let mut config = blueprint.config.clone();
        let info = self
            .tell(session, |answer| {
                Command::Model(Box::new(blueprint), model.clone(), answer)
            })
            .await?;
        config.model = model;
        self.save(&config)?;
        Ok(info)
    }

    pub(crate) async fn search_files(
        &self,
        session: &str,
        query: String,
    ) -> Result<Vec<String>, String> {
        let project = self.find(session)?.project;
        blocking(move || search::files(&project, &query)).await
    }
}

async fn ask<T>(
    commands: &mpsc::Sender<Command>,
    command: impl FnOnce(oneshot::Sender<Result<T, String>>) -> Command,
) -> Result<T, String> {
    let closed = || messages::SESSION_CLOSED.to_owned();
    let (answer, response) = oneshot::channel();
    commands.send(command(answer)).await.map_err(|_| closed())?;
    response.await.map_err(|_| closed())?
}

async fn blocking<T: Send + 'static>(
    work: impl FnOnce() -> T + Send + 'static,
) -> Result<T, String> {
    tokio::task::spawn_blocking(work)
        .await
        .map_err(|_| messages::BACKGROUND_FAILED.to_owned())
}
