use super::*;

#[derive(Deserialize)]
struct Start {
    label: String,
    phase: usize,
    task: String,
    access: Wanted,
    from: Option<String>,
    #[serde(default)]
    servers: Vec<String>,
}

#[derive(Deserialize, PartialEq, Eq)]
#[serde(rename_all = "lowercase")]
enum Wanted {
    Read,
    Edit,
}

#[derive(Deserialize)]
struct Message {
    agent: String,
    text: String,
    #[serde(default)]
    update: bool,
}

#[derive(Deserialize)]
struct Status {
    agent: Option<String>,
}

#[derive(Deserialize)]
struct Stop {
    agent: String,
    #[serde(default)]
    discard: bool,
}

impl Crew {
    pub(super) async fn start(&self, name: &str, arguments: &str, place: Place) -> Answer {
        let input: Start = parse(name, arguments)?;
        let access = if input.access == Wanted::Edit {
            Access::Edit
        } else {
            Access::Read
        };
        if access == Access::Edit {
            may_edit(place)?;
        }
        if input.task.trim().is_empty() {
            return Err(bad(
                "The task is empty.",
                "Write what the agent has to do, what it needs to know and how it is checked.",
            ));
        }
        let unknown: Vec<&str> = input
            .servers
            .iter()
            .filter(|server| !self.kit().servers.contains_key(*server))
            .map(String::as_str)
            .collect();
        if !unknown.is_empty() || (!input.servers.is_empty() && access == Access::Read) {
            return Err(bad(
                if unknown.is_empty() {
                    "An agent that only reads cannot use MCP servers.".to_owned()
                } else {
                    format!("No MCP server is called {}.", unknown.join(", "))
                },
                "Leave servers out, or give access edit and the names that session_state lists.",
            ));
        }
        let label = shortened(&input.label, NAME_CHARS);
        let (mail, inbox) = mpsc::unbounded_channel();
        let (id, alone) = {
            let mut board = self.board();
            let workflow = board.workflow.as_mut().ok_or_else(no_workflow)?;
            if !(1..=workflow.phases.len()).contains(&input.phase) {
                return Err(bad(
                    format!("There is no phase {}.", input.phase),
                    format!("Send a number from 1 to {}.", workflow.phases.len()),
                ));
            }
            if workflow.agents.len() >= workflow.in_total {
                return Err(ToolOutput::failure(
                    ErrorCode::AgentLimit,
                    format!(
                        "This workflow already had {} agents, which is its limit.",
                        workflow.in_total
                    ),
                    "Give the next step to an agent that already knows the code, with agent_message, or do it yourself. The user can raise max_agents under [workflows] in ~/.plif/config.toml.",
                ));
            }
            if let Some(from) = &input.from {
                starts_from(workflow, from, access)?;
            }
            let id = format!("a{}", workflow.agents.len() + 1);
            let hiring = Hiring {
                label,
                phase: input.phase - 1,
                task: input.task.trim().to_owned(),
                access,
                from: input.from,
                servers: input.servers,
            };
            let mut agent = Agent::new(id.clone(), hiring, mail);
            agent.begin(&workflow.stop);
            let _ = agent.mail.send(Mail {
                text: agent.task.clone(),
                update: false,
            });
            workflow.current = workflow.current.max(agent.phase);
            workflow.status = WorkflowStatus::Running;
            workflow.agents.push(agent);
            let runner = Runner::new(self.clone(), id.clone(), inbox, workflow.stop.clone());
            workflow.runners.push(tokio::spawn(runner.run()));
            let alone = access == Access::Edit && matches!(*workflow.site, Site::InPlace(_));
            (id, alone)
        };
        self.wake();
        if alone {
            self.warn_about_no_copies().await;
        }
        Ok(ToolOutput::ok(
            format!(
                "{id} is on its way. A notice arrives when it ends, fails or needs an answer, and every few minutes while it works. Go on with your own part, or end the reply and wait."
            ),
            format!("{id} started"),
        ))
    }

    pub(super) async fn warn_about_no_copies(&self) {
        let reason = match self.site().as_deref() {
            Some(Site::InPlace(reason)) => reason.explain(),
            _ => return,
        };
        self.kit()
            .desk
            .tell(Event::Warning(format!(
                "The agents of this workflow edit your project folder directly, one at a time, because {reason}. Nothing keeps their changes apart from yours."
            )))
            .await;
    }

    pub(super) async fn message(
        &self,
        name: &str,
        arguments: &str,
        place: Place,
        cancel: &CancellationToken,
    ) -> Answer {
        let input: Message = parse(name, arguments)?;
        let text = input.text.trim();
        if text.is_empty() {
            return Err(bad(
                "The message is empty.",
                "Write what the agent has to know.",
            ));
        }
        let (access, winding_down) = self.look(&input.agent, |agent| {
            (
                agent.access,
                agent.in_round && agent.status == AgentStatus::Stopped,
            )
        })?;
        if access == Access::Edit {
            may_edit(place)?;
        }
        if winding_down && !self.settle(&input.agent, cancel).await {
            return Err(busy(
                format!("{} is still stopping.", input.agent),
                "Send the message again in a moment.",
            ));
        }
        let mail = Mail {
            text: text.to_owned(),
            update: input.update,
        };
        let at_work = {
            let mut board = self.board();
            let workflow = board.workflow.as_mut().ok_or_else(no_workflow)?;
            workflow.status = WorkflowStatus::Running;
            let stop = workflow.stop.clone();
            let agent = workflow
                .agent(&input.agent)
                .ok_or_else(|| self.unknown_agent(&input.agent, &[]))?;
            if agent.in_round && input.update {
                return Err(busy(
                    format!(
                        "{} is at work, and its copy cannot change under it.",
                        input.agent
                    ),
                    "Send the message without update, or stop the agent first.",
                ));
            }
            let at_work = agent.in_round;
            if !at_work {
                agent.begin(&stop);
            }
            let _ = agent.mail.send(mail);
            at_work
        };
        self.wake();
        let id = &input.agent;
        Ok(if at_work {
            ToolOutput::ok(
                format!("{id} reads it before its next step."),
                format!("message to {id}"),
            )
        } else {
            ToolOutput::ok(
                format!(
                    "{id} goes on from where it was. A notice arrives when it ends or needs you."
                ),
                format!("{id} goes on"),
            )
        })
    }

    pub(super) fn status(&self, name: &str, arguments: &str) -> Answer {
        let input: Status = parse(name, arguments)?;
        let Some(id) = input.agent else {
            let text = self.picture().ok_or_else(no_workflow)?;
            return Ok(ToolOutput::ok(text, "workflow"));
        };
        let text = self.look(&id, |agent| {
            let mut text = format!("{}\nTask: {}", agent.name(), agent.task);
            match &agent.report {
                Some(report) => text.push_str(&format!("\nLast report:\n{report}")),
                None => text.push_str(&format!(
                    "\nNo report yet. Its latest words: {}",
                    one_line(&agent.words)
                )),
            }
            text
        })?;
        Ok(ToolOutput::ok(text, id))
    }

    pub(super) async fn stop(
        &self,
        name: &str,
        arguments: &str,
        cancel: &CancellationToken,
    ) -> Answer {
        let input: Stop = parse(name, arguments)?;
        let id = input.agent.as_str();
        self.look(id, |agent| {
            if agent.status.is_active() {
                agent.halt();
            }
        })?;
        self.touch();
        if !self.settle(id, cancel).await {
            return Err(busy(
                format!("{id} was told to stop and has not ended yet."),
                "Go on with something else and check it with agent_status.",
            ));
        }
        if !input.discard {
            return Ok(ToolOutput::ok(
                format!("{id} stopped. What it did stays in its copy."),
                format!("{id} stopped"),
            ));
        }
        if let Some((repo, at, copy)) = self.copy_of(id) {
            let _git = self.0.git.lock().await;
            repo.discard(&at, &copy).await.map_err(|trouble| {
                copy_failed(&format!("Could not delete the copy of {id}"), &trouble)
            })?;
        }
        self.look(id, |agent| {
            agent.gone = true;
            agent.copy = None;
            agent.changed = Some(0);
        })?;
        Ok(ToolOutput::ok(
            format!("{id} stopped, and its copy and branch are gone."),
            format!("{id} discarded"),
        ))
    }
}

fn may_edit(place: Place) -> Result<(), ToolOutput> {
    if !restricted(place.permission) && place.kind != TaskKind::UltraReview {
        return Ok(());
    }
    let mode = if place.kind == TaskKind::UltraReview {
        "/ultrareview".to_owned()
    } else {
        format!("{} mode", refusal::mode_name(place.permission))
    };
    Err(ToolOutput::failure(
        ErrorCode::ToolNotInMode,
        format!("Agents that edit do not run in {mode}."),
        "Use agents with access read. An agent never has more access than this conversation.",
    ))
}

fn starts_from(workflow: &mut Workflow, from: &str, access: Access) -> Result<(), ToolOutput> {
    let Some(source) = workflow.agent(from).filter(|agent| !agent.gone) else {
        return Err(ToolOutput::failure(
            ErrorCode::AgentUnknown,
            format!("This workflow has no agent {from:?} to start from."),
            "Use the id of an agent that edited in its own copy, or leave from out.",
        ));
    };
    if source.copy.is_none() || source.access == Access::Read {
        return Err(bad(
            format!("{from} has no copy to start from."),
            "Leave from out: the new agent then starts from the project folder.",
        ));
    }
    if source.in_round && access == Access::Edit {
        return Err(busy(
            format!("{from} is still at work, so there is no finished work to start from."),
            "Wait for the notice that it ended.",
        ));
    }
    Ok(())
}
