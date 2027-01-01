use std::path::PathBuf;
use std::sync::Arc;
use std::time::Instant;

use plif_config::Workflows;
use plif_protocol::{AgentStatus, ErrorCode, Event, TaskKind, ToolOutput, WorkflowStatus};
use serde::Deserialize;
use serde::de::DeserializeOwned;
use tokio::sync::{OnceCell, Semaphore, mpsc};
use tokio_util::sync::CancellationToken;

use super::agent::Runner;
use super::board::{Access, Agent, Hiring, Mail, Site, Workflow, shortened};
use super::crew::Crew;
use super::git::{Name, Trouble};
use super::merge::Blocked;
use super::patch::{self, Seen};
use super::repo::Repo;
use super::specs;
use crate::refusal::{self, Place};
use crate::state::one_line;
use crate::task::restricted;

mod agents;
mod merging;
mod plan;

const NAME_CHARS: usize = 60;
const LINE_CHARS: usize = 300;

type Answer = Result<ToolOutput, ToolOutput>;

fn parse<T: DeserializeOwned>(name: &str, arguments: &str) -> Result<T, ToolOutput> {
    let arguments = if arguments.trim().is_empty() {
        "{}"
    } else {
        arguments
    };
    serde_json::from_str(arguments).map_err(|error| {
        let shape = specs::all()
            .iter()
            .find(|spec| spec.name == name)
            .map_or_else(String::new, plif_tools::describe_arguments);
        refusal::bad_arguments(
            &format!("Invalid arguments for {name}: {error}."),
            &format!("Send one JSON object. {name} takes {shape}."),
        )
    })
}

fn bad(what: impl AsRef<str>, next: impl AsRef<str>) -> ToolOutput {
    refusal::bad_arguments(what.as_ref(), next.as_ref())
}

fn no_workflow() -> ToolOutput {
    ToolOutput::failure(
        ErrorCode::WorkflowMissing,
        "No workflow is open.",
        "Open one with workflow_plan, with a name, a goal and its phases. When the task is small, do it yourself without one.",
    )
}

fn copy_failed(what: &str, trouble: &Trouble) -> ToolOutput {
    ToolOutput::failure(
        ErrorCode::CopyFailed,
        format!("{what}: {trouble}."),
        "Nothing in the project folder changed. Settle what Git reports, or do this part yourself in the project folder.",
    )
}

fn busy(what: String, next: &str) -> ToolOutput {
    ToolOutput::failure(ErrorCode::AgentBusy, what, next)
}

impl Crew {
    pub(crate) async fn call(
        &self,
        name: &str,
        arguments: &str,
        place: Place,
        cancel: &CancellationToken,
    ) -> ToolOutput {
        let answer = match name {
            "workflow_plan" => self.plan(name, arguments).await,
            "agent_start" => self.start(name, arguments, place).await,
            "agent_message" => self.message(name, arguments, place, cancel).await,
            "agent_status" => self.status(name, arguments),
            "agent_diff" => self.diff(name, arguments).await,
            "agent_merge" => self.merge(name, arguments).await,
            "agent_stop" => self.stop(name, arguments, cancel).await,
            _ => self.finish(name, arguments).await,
        };
        self.touch();
        answer.unwrap_or_else(|refused| refused)
    }

    fn look<T>(&self, id: &str, see: impl FnOnce(&mut Agent) -> T) -> Result<T, ToolOutput> {
        let mut board = self.board();
        let workflow = board.workflow.as_mut().ok_or_else(no_workflow)?;
        let names: Vec<String> = workflow
            .agents
            .iter()
            .filter(|agent| !agent.gone)
            .map(Agent::name)
            .collect();
        match workflow.agent(id).filter(|agent| !agent.gone) {
            Some(agent) => Ok(see(agent)),
            None => Err(self.unknown_agent(id, &names)),
        }
    }

    fn unknown_agent(&self, id: &str, names: &[String]) -> ToolOutput {
        ToolOutput::failure(
            ErrorCode::AgentUnknown,
            format!("This workflow has no agent {id:?}."),
            if names.is_empty() {
                "Start one with agent_start, and use the id it returns.".to_owned()
            } else {
                format!("Use the id of one of these: {}.", names.join(", "))
            },
        )
    }

    fn its_copy(&self, id: &str) -> Result<(Repo, PathBuf, super::shelf::Copy), ToolOutput> {
        let access = self.look(id, |agent| agent.access)?;
        self.copy_of(id).ok_or_else(|| {
            let what = match access {
                Access::Read => format!("{id} only reads, so it has no change of its own."),
                Access::Edit => format!("{id} has no copy with a change to read."),
            };
            bad(
                what,
                "Its report is in agent_status. When it edits the project folder directly, read the files it named.",
            )
        })
    }
}
