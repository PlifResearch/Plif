use std::future::Future;
use std::pin::Pin;
use std::sync::Arc;
use std::time::Duration;

use plif_protocol::{Part, Permission, Task, TurnOutcome};
use plif_tools::Territory;
use tokio::sync::{Mutex, Semaphore, mpsc, watch};
use tokio_util::sync::CancellationToken;

use super::board::{Access, Hold, Mail, Site};
use super::crew::{Crew, End, Policy};
use super::git::Trouble;
use crate::auto::{Enclosure, moved};
use crate::session::{Inbox, Session};
use crate::task::restricted;

const LETS_GO_AFTER: Duration = Duration::from_secs(15);
const NO_REPORT: &str =
    "(It ended without a report. Its work says what it did, and agent_message can ask it.)";

pub(crate) struct Seat {
    pub(crate) id: String,
    name: String,
    reads_only: bool,
    brief: String,
    crew: Crew,
    policy: watch::Receiver<Policy>,
    pub(crate) enclosure: Option<Enclosure>,
    pub(crate) territory: Option<Territory>,
}

impl Seat {
    pub(crate) fn permission(&self) -> Permission {
        let main = self.policy.borrow().permission;
        if self.reads_only || restricted(main) {
            Permission::ReadOnly
        } else {
            main
        }
    }

    pub(crate) fn sandbox(&self) -> bool {
        self.policy.borrow().sandbox
    }

    pub(crate) fn brief(&self) -> &str {
        &self.brief
    }

    pub(crate) fn signed(&self, reason: Option<String>) -> String {
        match reason {
            Some(reason) => format!("Agent {}: {reason}", self.name),
            None => format!("Agent {} asks", self.name),
        }
    }

    pub(crate) fn waits_for_permission(&self, waits: bool) {
        self.crew.hold(&self.id, waits.then_some(Hold::Permission));
    }
}

struct Queue {
    slots: Arc<Semaphore>,
    alone: Option<Arc<Mutex<()>>>,
}

pub(super) struct Runner {
    crew: Crew,
    id: String,
    inbox: Inbox,
    stop: CancellationToken,
    session: Option<Session>,
    stopped: bool,
}

impl Runner {
    pub(super) fn new(
        crew: Crew,
        id: String,
        mail: mpsc::UnboundedReceiver<Mail>,
        stop: CancellationToken,
    ) -> Self {
        Self {
            crew,
            id,
            inbox: Inbox::of_an_agent(mail),
            stop,
            session: None,
            stopped: false,
        }
    }

    pub(super) fn run(mut self) -> Pin<Box<dyn Future<Output = ()> + Send>> {
        Box::pin(async move {
            loop {
                let mail = tokio::select! {
                    biased;
                    () = self.stop.cancelled() => break,
                    mail = self.inbox.mail() => mail,
                };
                let Some(mail) = mail else { break };
                let Some(round) = self.enter() else { break };
                let end = tokio::select! {
                    biased;
                    end = self.round(mail, &round) => end,
                    () = gave_up(&round) => End::Stopped,
                };
                if matches!(end, End::Stopped) {
                    self.inbox.discard_mail();
                    self.stopped = true;
                }
                if self.stop.is_cancelled() {
                    break;
                }
                self.crew.ended(&self.id, end).await;
            }
            if let Some(session) = self.session.take() {
                session.close().await;
            }
        })
    }

    fn enter(&self) -> Option<CancellationToken> {
        let mut board = self.crew.board();
        let workflow = board.workflow.as_mut()?;
        let stop = workflow.stop.clone();
        let agent = workflow.agent(&self.id)?;
        if !agent.in_round {
            agent.begin(&stop);
        }
        Some(agent.round.clone())
    }

    async fn round(&mut self, mail: Mail, cancel: &CancellationToken) -> End {
        let Some(queue) = self.queue() else {
            return End::Stopped;
        };
        let _alone = match &queue.alone {
            Some(alone) => Some(tokio::select! {
                () = cancel.cancelled() => return End::Stopped,
                alone = alone.lock() => alone,
            }),
            None => None,
        };
        let _slot = tokio::select! {
            () = cancel.cancelled() => return End::Stopped,
            slot = queue.slots.acquire() => slot,
        };
        let text = match self.settle_in(&mail).await {
            Ok(text) => text,
            Err(trouble) => {
                return End::Failed(format!(
                    "its copy of the project could not be made: {trouble}"
                ));
            }
        };
        if let Some(agent) = self.crew.board().agent(&self.id) {
            agent.run();
        }
        self.crew.touch();
        self.work(text, cancel).await
    }

    fn queue(&self) -> Option<Queue> {
        let mut board = self.crew.board();
        let workflow = board.workflow.as_mut()?;
        let access = workflow.agent(&self.id)?.access;
        let shares_the_folder =
            access == Access::Edit && matches!(*workflow.site, Site::InPlace(_));
        Some(Queue {
            slots: workflow.slots.clone(),
            alone: shares_the_folder.then(|| workflow.in_place.clone()),
        })
    }

    async fn work(&mut self, text: String, cancel: &CancellationToken) -> End {
        let Some(session) = self.session.as_mut() else {
            return End::Stopped;
        };
        let mut task = Task {
            parts: vec![Part::text(text)],
            ..Task::default()
        };
        loop {
            match session.turn(task, cancel, &mut self.inbox).await {
                TurnOutcome::Completed => {}
                TurnOutcome::Interrupted => {
                    session.end_round().await;
                    return End::Stopped;
                }
                TurnOutcome::Failed(reason) => {
                    session.end_round().await;
                    return End::Failed(reason);
                }
            }
            if session.watched_tasks() == 0 && self.inbox.is_empty() {
                break;
            }
            tokio::select! {
                () = cancel.cancelled() => {
                    session.end_round().await;
                    return End::Stopped;
                }
                () = self.inbox.arrived() => {}
            }
            task = Task::default();
        }
        session.end_round().await;
        let report = session.last_words();
        End::Completed(if report.is_empty() {
            NO_REPORT.to_owned()
        } else {
            report
        })
    }

    async fn settle_in(&mut self, mail: &Mail) -> Result<String, Trouble> {
        if let Some(session) = self.session.as_mut() {
            session.mend(std::mem::take(&mut self.stopped));
            let news = self.crew.refresh(&self.id, mail.update).await?;
            let Some(session) = self.session.as_mut() else {
                return Ok(mail.text.clone());
            };
            let text = session.in_the_copy(&mail.text);
            return Ok(match news {
                Some(news) => {
                    session.forget_reads();
                    format!("{text}\n\n[{news}]")
                }
                None => text,
            });
        }
        if let Some(agent) = self.crew.board().agent(&self.id) {
            agent.activity = Some("Getting its folder ready".to_owned());
        }
        self.crew.touch();
        let placed = self.crew.place(&self.id).await?;
        let (name, servers, reads_only) = {
            let mut board = self.crew.board();
            let agent = board
                .agent(&self.id)
                .ok_or_else(|| Trouble("the workflow was closed".to_owned()))?;
            (
                agent.name(),
                agent.servers.clone(),
                agent.access == Access::Read,
            )
        };
        let seat = Seat {
            id: self.id.clone(),
            name,
            reads_only,
            brief: placed.brief,
            crew: self.crew.clone(),
            policy: self.crew.policy(),
            enclosure: placed.enclosure,
            territory: placed.territory,
        };
        let client = self.crew.client();
        if let Some(agent) = self.crew.board().agent(&self.id) {
            agent.provider = Some(client.held());
        }
        let (session, mut events, tasks) =
            Session::of_an_agent(self.crew.kit(), client, seat, placed.cwd, &servers);
        self.inbox.listen_to(tasks);
        let (crew, id) = (self.crew.clone(), self.id.clone());
        tokio::spawn(async move {
            while let Some(event) = events.recv().await {
                crew.saw(&id, event).await;
            }
        });
        let mut text = session.in_the_copy(&mail.text);
        if let Some(diff) = placed.diff {
            let path = session
                .keep("changes.diff", &diff)
                .map_err(|error| Trouble(format!("cannot write the diff to review: {error}")))?;
            text.push_str(&format!(
                "\n\n[The change to look at is in {}. Read it first.]",
                path.display()
            ));
        }
        self.session = Some(session);
        Ok(text)
    }
}

async fn gave_up(round: &CancellationToken) {
    round.cancelled().await;
    tokio::time::sleep(LETS_GO_AFTER).await;
}

pub(crate) fn rewritten(text: &str, enclosure: &Enclosure) -> String {
    let copy = enclosure.copy.to_string_lossy();
    enclosure
        .project
        .iter()
        .fold(text.to_owned(), |text, project| {
            moved(&text, &project.to_string_lossy(), &copy)
        })
}
