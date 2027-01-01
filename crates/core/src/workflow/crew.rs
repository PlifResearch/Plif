use std::collections::BTreeMap;
use std::path::PathBuf;
use std::sync::{Arc, Mutex as Lock, MutexGuard, PoisonError};
use std::time::{Duration, Instant};

use plif_config::{McpServer, Permissions, PlifHome};
use plif_protocol::{AgentStatus, Event, Permission, WorkflowState, WorkflowStatus};
use plif_provider::Client;
use tokio::sync::{Mutex, Notify, watch};
use tokio_util::sync::CancellationToken;

use super::board::{Agent, Board, Hold, News, Site};
use super::git::Trouble;
use super::news;
use super::patch::FilePatch;
use super::repo::Repo;
use super::shelf::{self, Copy};
use crate::session::Desk;
use crate::task::restricted;

pub(crate) const DIGEST_EVERY: Duration = Duration::from_secs(180);
const PUBLISH_EVERY: Duration = Duration::from_millis(250);
const WATCH_EVERY: Duration = Duration::from_millis(500);
const RUNNERS_END_WITHIN: Duration = Duration::from_secs(3);
const AGENT_STOPS_WITHIN: Duration = Duration::from_secs(20);

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) struct Policy {
    pub(crate) permission: Permission,
    pub(crate) sandbox: bool,
}

pub(crate) struct Kit {
    pub(crate) cwd: PathBuf,
    pub(crate) instructions: Option<String>,
    pub(crate) vision: bool,
    pub(crate) hidden_env: Vec<String>,
    pub(crate) home: PlifHome,
    pub(crate) servers: BTreeMap<String, McpServer>,
    pub(crate) auto_compact_tokens: Option<u64>,
    pub(crate) permissions: Permissions,
    pub(crate) interactive: bool,
    pub(crate) desk: Desk,
    pub(crate) session_dir: PathBuf,
    pub(crate) digest_every: Duration,
}

#[derive(Clone)]
pub(crate) struct Crew(pub(super) Arc<Shared>);

pub(crate) struct Leash(Crew);

impl Leash {
    pub(crate) fn of(crew: &Crew) -> Self {
        Self(crew.clone())
    }
}

impl Drop for Leash {
    fn drop(&mut self) {
        if let Some(workflow) = self.0.board().workflow.as_ref() {
            workflow.stop.cancel();
        }
    }
}

pub(super) struct Shared {
    pub(super) kit: Kit,
    client: Lock<Client>,
    policy: watch::Sender<Policy>,
    board: Lock<Board>,
    pub(super) git: Mutex<()>,
    sent: Mutex<Option<WorkflowState>>,
    changed: Notify,
    arrived: Notify,
}

pub(super) enum End {
    Completed(String),
    Failed(String),
    Stopped,
}

pub(super) struct Work {
    pub(super) files: Vec<FilePatch>,
    pub(super) left_out: Vec<String>,
}

impl Crew {
    pub(crate) fn new(kit: Kit, client: Client, policy: Policy) -> Self {
        Self(Arc::new(Shared {
            kit,
            client: Lock::new(client),
            policy: watch::Sender::new(policy),
            board: Lock::default(),
            git: Mutex::default(),
            sent: Mutex::default(),
            changed: Notify::new(),
            arrived: Notify::new(),
        }))
    }

    pub(super) fn board(&self) -> MutexGuard<'_, Board> {
        self.0.board.lock().unwrap_or_else(PoisonError::into_inner)
    }

    pub(super) fn kit(&self) -> &Kit {
        &self.0.kit
    }

    pub(super) fn client(&self) -> Client {
        self.0
            .client
            .lock()
            .unwrap_or_else(PoisonError::into_inner)
            .for_agent()
    }

    pub(super) fn policy(&self) -> watch::Receiver<Policy> {
        self.0.policy.subscribe()
    }

    pub(crate) fn set_client(&self, client: Client) {
        *self.0.client.lock().unwrap_or_else(PoisonError::into_inner) = client;
    }

    pub(crate) fn follow(&self, policy: Policy) {
        let before = self.0.policy.send_replace(policy);
        if !restricted(policy.permission) || restricted(before.permission) {
            return;
        }
        let mode = crate::refusal::mode_name(policy.permission);
        self.halt(
            |agent| agent.access == super::board::Access::Edit,
            &format!("The user switched to {mode}, and that stopped the agents that edit"),
            false,
        );
    }

    pub(crate) fn is_open(&self) -> bool {
        self.board().workflow.is_some()
    }

    pub(crate) fn is_working(&self) -> bool {
        let board = self.board();
        board.working() > 0 || board.has_loud_news()
    }

    pub(crate) fn pending(&self) -> usize {
        let board = self.board();
        board.working() + usize::from(board.has_loud_news())
    }

    pub(crate) async fn news(&self) {
        loop {
            let arrived = self.0.arrived.notified();
            tokio::pin!(arrived);
            arrived.as_mut().enable();
            let digest = {
                let board = self.board();
                if board.has_loud_news() {
                    return;
                }
                board.digest_at(self.kit().digest_every)
            };
            tokio::select! {
                () = arrived => {}
                () = until(digest) => return,
            }
        }
    }

    pub(crate) fn take_news(&self) -> Option<News> {
        let mut board = self.board();
        let every = self.kit().digest_every;
        let due = board
            .digest_at(every)
            .is_some_and(|at| at <= Instant::now());
        let news = std::mem::take(&mut board.news);
        if news.is_empty() && !due {
            return None;
        }
        board.told = Some(Instant::now());
        Some(news::deliver(news, board.workflow.as_mut()))
    }

    pub(crate) fn picture(&self) -> Option<String> {
        self.board().workflow.as_mut().map(news::whole)
    }

    pub(super) fn announce(&self, news: News) {
        self.board().news.push(news);
        self.0.arrived.notify_waiters();
        self.touch();
    }

    pub(super) fn touch(&self) {
        self.0.changed.notify_waiters();
    }

    pub(super) fn wake(&self) {
        self.0.arrived.notify_waiters();
    }

    fn halt(&self, which: impl Fn(&Agent) -> bool, why: &str, wakes: bool) -> bool {
        let mut names = Vec::new();
        if let Some(workflow) = self.board().workflow.as_mut() {
            for agent in &mut workflow.agents {
                if agent.status.is_active() && which(agent) {
                    agent.halt();
                    names.push(agent.name());
                }
            }
        }
        if names.is_empty() {
            return false;
        }
        self.announce(News {
            headline: String::new(),
            text: format!(
                "{why}: {}. What they had done stays in their copies. Do not start them again unless the user asks: then agent_message makes one go on.",
                names.join(", ")
            ),
            wakes,
        });
        true
    }

    pub(crate) fn interrupt(&self) {
        let stopped = self.halt(
            |_| true,
            "The user interrupted, and that stopped every agent at work",
            false,
        );
        if stopped {
            self.set_status(WorkflowStatus::Stopped);
        }
    }

    pub(crate) fn stop_for_the_user(&self, workflow: &str, agent: Option<&str>) {
        if self
            .board()
            .workflow
            .as_ref()
            .is_none_or(|open| open.id != workflow)
        {
            return;
        }
        match agent {
            Some(id) => {
                self.halt(|agent| agent.id == id, "The user stopped an agent", true);
            }
            None => {
                self.halt(
                    |_| true,
                    "The user stopped the workflow, and with it every agent at work",
                    false,
                );
                self.set_status(WorkflowStatus::Stopped);
            }
        }
    }

    pub(super) fn set_status(&self, status: WorkflowStatus) {
        if let Some(workflow) = self.board().workflow.as_mut() {
            workflow.status = status;
        }
        self.touch();
    }

    pub(crate) fn hold(&self, id: &str, hold: Option<Hold>) {
        if let Some(agent) = self
            .board()
            .agent(id)
            .filter(|agent| agent.status == AgentStatus::Running)
        {
            agent.hold = hold;
        }
        self.touch();
    }

    pub(super) async fn saw(&self, id: &str, event: Event) {
        let mut label = String::new();
        if let Some(agent) = self.board().agent(id) {
            agent.saw(&event);
            label = agent.name();
        }
        self.touch();
        let desk = &self.kit().desk;
        match event {
            Event::Usage(usage) | Event::Compacted { usage, .. } => {
                desk.tell(Event::SideUsage(usage)).await;
            }
            Event::Warning(text) => desk.tell(Event::Warning(format!("{label}: {text}"))).await,
            _ => {}
        }
    }

    pub(super) fn site(&self) -> Option<Arc<Site>> {
        self.board()
            .workflow
            .as_ref()
            .map(|workflow| Arc::clone(&workflow.site))
    }

    pub(super) fn copy_of(&self, id: &str) -> Option<(Repo, PathBuf, Copy)> {
        let copy = self.board().agent(id)?.copy.clone()?;
        let site = self.site()?;
        let Site::Copies { repo, shelf } = site.as_ref() else {
            return None;
        };
        let at = shelf.get()?.place(id);
        Some((repo.clone(), at, copy))
    }

    async fn save(&self, id: &str) -> Option<Result<Work, Trouble>> {
        let (repo, at, copy) = self.copy_of(id)?;
        let _git = self.0.git.lock().await;
        let saved = async {
            let work = repo.collect(&at, &copy.branch, id).await?;
            let files = repo.patch(&copy.base, &work.commit).await?;
            Ok(Work {
                files,
                left_out: work.left_out,
            })
        };
        Some(saved.await)
    }

    pub(super) async fn ended(&self, id: &str, end: End) {
        let work = self.save(id).await;
        {
            let mut board = self.board();
            let mut told = None;
            if let Some(agent) = board.agent(id) {
                if let Some(Ok(work)) = &work {
                    agent.changed = Some(work.files.len());
                }
                if agent.status.is_active() {
                    told = Some(news::ended(agent, end, work, &self.kit().session_dir));
                }
                agent.in_round = false;
            }
            board.news.extend(told);
        }
        self.wake();
        self.touch();
    }

    pub(super) async fn settle(&self, id: &str, cancel: &CancellationToken) -> bool {
        let quiet = async {
            loop {
                let changed = self.0.changed.notified();
                tokio::pin!(changed);
                changed.as_mut().enable();
                if !self.board().agent(id).is_some_and(|agent| agent.in_round) {
                    return;
                }
                changed.await;
            }
        };
        tokio::select! {
            () = quiet => true,
            () = cancel.cancelled() => false,
            () = tokio::time::sleep(AGENT_STOPS_WITHIN) => false,
        }
    }

    pub(crate) async fn publish(&self) {
        let mut sent = self.0.sent.lock().await;
        let picture = self
            .board()
            .workflow
            .as_ref()
            .map(super::board::Workflow::picture);
        let Some(picture) = picture else { return };
        if sent
            .as_ref()
            .is_some_and(|sent| still(sent) == still(&picture))
        {
            return;
        }
        self.kit().desk.tell(Event::Workflow(picture.clone())).await;
        *sent = Some(picture);
    }

    pub(super) async fn keep_publishing(self, stop: CancellationToken) {
        loop {
            let changed = self.0.changed.notified();
            tokio::pin!(changed);
            changed.as_mut().enable();
            self.publish().await;
            let active = self.is_working();
            tokio::select! {
                () = stop.cancelled() => return,
                () = async {
                    tokio::time::sleep(PUBLISH_EVERY).await;
                    tokio::select! {
                        () = changed => {}
                        () = tokio::time::sleep(WATCH_EVERY), if active => {}
                    }
                } => {}
            }
        }
    }

    pub(crate) async fn close(&self, status: WorkflowStatus) -> Vec<String> {
        let (site, runners) = {
            let mut board = self.board();
            let Some(workflow) = board.workflow.as_mut() else {
                return Vec::new();
            };
            workflow.stop.cancel();
            for agent in &mut workflow.agents {
                if agent.status.is_active() {
                    agent.halt();
                }
            }
            workflow.status = status;
            (
                Arc::clone(&workflow.site),
                std::mem::take(&mut workflow.runners),
            )
        };
        let deadline = tokio::time::Instant::now() + RUNNERS_END_WITHIN;
        for mut runner in runners {
            if tokio::time::timeout_at(deadline, &mut runner)
                .await
                .is_err()
            {
                runner.abort();
                let _ = runner.await;
            }
        }
        let kept = self.put_away(&site).await;
        self.publish().await;
        self.board().workflow = None;
        *self.0.sent.lock().await = None;
        kept
    }

    async fn put_away(&self, site: &Site) -> Vec<String> {
        let Site::Copies { repo, shelf } = site else {
            return Vec::new();
        };
        let Some(shelf) = shelf.get() else {
            return Vec::new();
        };
        let copies: Vec<Copy> = self
            .board()
            .workflow
            .iter()
            .flat_map(|workflow| &workflow.agents)
            .filter_map(|agent| agent.copy.clone())
            .collect();
        let _git = self.0.git.lock().await;
        let mut kept = Vec::new();
        let mut known = shelf::settled(&copies);
        for copy in copies {
            match repo.put_away(shelf.folder(), &copy, &mut known).await {
                Ok(line) => kept.extend(line),
                Err(trouble) => kept.push(shelf::stuck(shelf.folder(), &copy, &trouble)),
            }
        }
        shelf.close();
        kept
    }

    pub(crate) async fn recover(&self) -> Vec<String> {
        let kit = self.kit();
        let home = kit.home.root();
        if !shelf::may_have_leftovers(home) {
            return Vec::new();
        }
        match Repo::open(&kit.cwd, home, &kit.session_dir.join("git")).await {
            Ok(repo) => shelf::recover(home, &repo).await,
            Err(_) => Vec::new(),
        }
    }

    pub(crate) async fn leave(&self) -> Vec<String> {
        let site = self.site();
        let kept = self.close(WorkflowStatus::Stopped).await;
        if let Some(Site::Copies { repo, .. }) = site.as_deref() {
            shelf::remember_kept(self.kit().home.root(), repo, &kept);
        }
        kept
    }
}

async fn until(at: Option<Instant>) {
    match at {
        Some(at) => tokio::time::sleep_until(at.into()).await,
        None => std::future::pending().await,
    }
}

fn still(picture: &WorkflowState) -> WorkflowState {
    let mut picture = picture.clone();
    picture.elapsed_ms = 0;
    for agent in &mut picture.agents {
        agent.elapsed_ms = 0;
    }
    picture
}
