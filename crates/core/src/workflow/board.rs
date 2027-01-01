use std::collections::BTreeSet;
use std::path::PathBuf;
use std::sync::Arc;
use std::time::{Duration, Instant};

use plif_protocol::{
    AgentStatus, Event, PhaseStatus, Usage, WorkflowAgent, WorkflowPhase, WorkflowState,
    WorkflowStatus,
};
use plif_provider::Held;
use tokio::sync::{Mutex, OnceCell, Semaphore, mpsc};
use tokio::task::JoinHandle;
use tokio_util::sync::CancellationToken;

use super::patch::Seen;
use super::repo::{NoCopies, Repo};
use super::shelf::{Copy, Shelf};
use crate::state::one_line;

const TASK_CHARS: usize = 240;
const ACTIVITY_CHARS: usize = 120;
const SUMMARY_CHARS: usize = 1_200;
const WORDS_BYTES: usize = 1_200;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(super) enum Access {
    Read,
    Edit,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum Hold {
    Permission,
    Answer,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) struct Mail {
    pub(super) text: String,
    pub(super) update: bool,
}

impl Mail {
    pub(crate) fn text(&self) -> &str {
        &self.text
    }
}

pub(super) enum Site {
    Copies { repo: Repo, shelf: OnceCell<Shelf> },
    InPlace(NoCopies),
}

pub(super) struct Agent {
    pub(super) id: String,
    pub(super) label: String,
    pub(super) phase: usize,
    pub(super) task: String,
    pub(super) access: Access,
    pub(super) from: Option<String>,
    pub(super) servers: Vec<String>,
    pub(super) status: AgentStatus,
    pub(super) hold: Option<Hold>,
    pub(super) in_round: bool,
    pub(super) gone: bool,
    pub(super) activity: Option<String>,
    pub(super) words: String,
    pub(super) calls: u64,
    pub(super) calls_told: u64,
    pub(super) usage: Usage,
    pub(super) touched: BTreeSet<PathBuf>,
    pub(super) changed: Option<usize>,
    pub(super) worked: Duration,
    pub(super) since: Option<Instant>,
    pub(super) report: Option<String>,
    pub(super) copy: Option<Copy>,
    pub(super) grew_from: Option<(String, String, String)>,
    pub(super) merged: bool,
    pub(super) seen: Seen,
    pub(super) provider: Option<Held>,
    pub(super) mail: mpsc::UnboundedSender<Mail>,
    pub(super) round: CancellationToken,
}

pub(super) struct Hiring {
    pub(super) label: String,
    pub(super) phase: usize,
    pub(super) task: String,
    pub(super) access: Access,
    pub(super) from: Option<String>,
    pub(super) servers: Vec<String>,
}

impl Agent {
    pub(super) fn new(id: String, hiring: Hiring, mail: mpsc::UnboundedSender<Mail>) -> Self {
        Self {
            id,
            label: hiring.label,
            phase: hiring.phase,
            task: hiring.task,
            access: hiring.access,
            from: hiring.from,
            servers: hiring.servers,
            status: AgentStatus::Queued,
            hold: None,
            in_round: false,
            gone: false,
            activity: None,
            words: String::new(),
            calls: 0,
            calls_told: 0,
            usage: Usage::default(),
            touched: BTreeSet::new(),
            changed: None,
            worked: Duration::ZERO,
            since: None,
            report: None,
            copy: None,
            grew_from: None,
            merged: false,
            seen: Seen::default(),
            provider: None,
            mail,
            round: CancellationToken::new(),
        }
    }

    pub(super) fn name(&self) -> String {
        format!("{} ({})", self.id, self.label)
    }

    pub(super) fn elapsed(&self) -> Duration {
        self.worked + self.since.map_or(Duration::ZERO, |since| since.elapsed())
    }

    pub(super) fn held_by_the_provider(&self) -> bool {
        self.status == AgentStatus::Running
            && self.provider.as_ref().is_some_and(Held::by_the_limit)
    }

    pub(super) fn is_working(&self) -> bool {
        self.status.is_active() && self.hold != Some(Hold::Answer)
    }

    pub(super) fn begin(&mut self, stop: &CancellationToken) {
        self.status = AgentStatus::Queued;
        self.hold = None;
        self.in_round = true;
        self.report = None;
        self.activity = Some("Waiting for a free slot".to_owned());
        self.round = stop.child_token();
    }

    pub(super) fn run(&mut self) {
        if self.status == AgentStatus::Queued {
            self.status = AgentStatus::Running;
            self.activity = Some("Thinking".to_owned());
            self.since = Some(Instant::now());
        }
    }

    pub(super) fn halt(&mut self) {
        self.round.cancel();
        self.rest(AgentStatus::Stopped);
    }

    pub(super) fn rest(&mut self, status: AgentStatus) {
        self.worked = self.elapsed();
        self.since = None;
        self.status = status;
        self.hold = None;
        self.activity = None;
    }

    pub(super) fn saw(&mut self, event: &Event) {
        match event {
            Event::TurnStarted => self.words.clear(),
            Event::TextDelta(text) => {
                self.words.push_str(text);
                let extra = self.words.len().saturating_sub(WORDS_BYTES);
                self.words.drain(..self.words.ceil_char_boundary(extra));
            }
            Event::ToolStarted {
                name, arguments, ..
            } => {
                self.calls += 1;
                let verb = plif_tools::tool_verb(name, true);
                let what = plif_tools::call_preview(name, arguments);
                self.does(format!("{verb} {what}"));
                self.words.push('\n');
            }
            Event::ToolFinished { changes, .. } => {
                self.touched
                    .extend(changes.iter().map(|change| change.path.clone()));
                self.does("Thinking".to_owned());
            }
            Event::Retrying { reason, .. } => self.does(format!("Trying again after: {reason}")),
            Event::Usage(usage) | Event::Compacted { usage, .. } => self.usage += *usage,
            _ => {}
        }
    }

    fn does(&mut self, what: String) {
        if self.status == AgentStatus::Running {
            self.activity = Some(what);
        }
    }

    fn picture(&self) -> WorkflowAgent {
        let (status, activity) = if self.held_by_the_provider() {
            (
                AgentStatus::Waiting,
                Some("Waiting for the provider's request limit".to_owned()),
            )
        } else {
            match self.hold {
                Some(Hold::Permission) => (
                    AgentStatus::Waiting,
                    Some("Waiting for permission".to_owned()),
                ),
                Some(Hold::Answer) => (
                    AgentStatus::Waiting,
                    Some("Waiting for the main conversation".to_owned()),
                ),
                None => (self.status, self.activity.clone()),
            }
        };
        WorkflowAgent {
            id: self.id.clone(),
            label: self.label.clone(),
            phase: self.phase,
            task: shortened(&self.task, TASK_CHARS),
            status,
            branch: self.copy.as_ref().map(|copy| copy.branch.clone()),
            activity: activity.map(|text| shortened(&text, ACTIVITY_CHARS)),
            tool_calls: self.calls,
            input_tokens: self.usage.input_tokens,
            output_tokens: self.usage.output_tokens,
            changed_files: self.changed.unwrap_or(self.touched.len()) as u64,
            elapsed_ms: millis(self.elapsed()),
            summary: self
                .report
                .as_ref()
                .map(|report| cut(report, SUMMARY_CHARS)),
        }
    }
}

pub(super) struct Workflow {
    pub(super) id: String,
    pub(super) name: String,
    pub(super) goal: String,
    pub(super) note: Option<String>,
    pub(super) phases: Vec<String>,
    pub(super) current: usize,
    pub(super) status: WorkflowStatus,
    pub(super) started: Instant,
    pub(super) in_total: usize,
    pub(super) site: Arc<Site>,
    pub(super) slots: Arc<Semaphore>,
    pub(super) in_place: Arc<Mutex<()>>,
    pub(super) agents: Vec<Agent>,
    pub(super) stop: CancellationToken,
    pub(super) runners: Vec<JoinHandle<()>>,
}

impl Workflow {
    pub(super) fn agent(&mut self, id: &str) -> Option<&mut Agent> {
        self.agents.iter_mut().find(|agent| agent.id == id)
    }

    pub(super) fn working(&self) -> usize {
        self.agents
            .iter()
            .filter(|agent| agent.is_working())
            .count()
    }

    fn phase(&self, index: usize) -> PhaseStatus {
        let mut agents = self
            .agents
            .iter()
            .filter(|agent| agent.phase == index)
            .peekable();
        let started = agents.peek().is_some();
        let mut failed = false;
        for agent in agents {
            if agent.status.is_active() {
                return PhaseStatus::Running;
            }
            failed |= agent.status == AgentStatus::Failed;
        }
        let ended = self.status != WorkflowStatus::Running;
        if index < self.current || (ended && self.status == WorkflowStatus::Completed) {
            PhaseStatus::Completed
        } else if failed {
            PhaseStatus::Failed
        } else if index == self.current && !ended {
            PhaseStatus::Running
        } else if started {
            PhaseStatus::Completed
        } else {
            PhaseStatus::Pending
        }
    }

    pub(super) fn picture(&self) -> WorkflowState {
        WorkflowState {
            id: self.id.clone(),
            name: self.name.clone(),
            goal: self.goal.clone(),
            status: self.status,
            phases: self
                .phases
                .iter()
                .enumerate()
                .map(|(index, title)| WorkflowPhase {
                    title: title.clone(),
                    status: self.phase(index),
                })
                .collect(),
            agents: self.agents.iter().map(Agent::picture).collect(),
            note: self.note.clone(),
            elapsed_ms: millis(self.started.elapsed()),
        }
    }
}

pub(crate) struct News {
    pub(crate) headline: String,
    pub(crate) text: String,
    pub(super) wakes: bool,
}

#[derive(Default)]
pub(super) struct Board {
    pub(super) workflow: Option<Workflow>,
    pub(super) opened: usize,
    pub(super) news: Vec<News>,
    pub(super) told: Option<Instant>,
}

impl Board {
    pub(super) fn agent(&mut self, id: &str) -> Option<&mut Agent> {
        self.workflow.as_mut()?.agent(id)
    }

    pub(super) fn working(&self) -> usize {
        self.workflow.as_ref().map_or(0, Workflow::working)
    }

    pub(super) fn has_loud_news(&self) -> bool {
        self.news.iter().any(|news| news.wakes)
    }

    pub(super) fn digest_at(&self, every: Duration) -> Option<Instant> {
        let workflow = self.workflow.as_ref()?;
        (workflow.working() > 0).then(|| self.told.unwrap_or(workflow.started) + every)
    }
}

fn millis(duration: Duration) -> u64 {
    u64::try_from(duration.as_millis()).unwrap_or(u64::MAX)
}

pub(super) fn shortened(text: &str, longest: usize) -> String {
    cut(&one_line(text), longest)
}

pub(super) fn cut(text: &str, longest: usize) -> String {
    match text.char_indices().nth(longest) {
        Some((at, _)) => format!("{}…", text[..at].trim_end()),
        None => text.to_owned(),
    }
}

#[cfg(test)]
#[path = "board_tests.rs"]
pub(super) mod tests;
