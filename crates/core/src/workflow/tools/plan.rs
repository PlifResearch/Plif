use super::*;

const MOST_PHASES: usize = 10;

#[derive(Deserialize)]
struct Plan {
    name: Option<String>,
    goal: Option<String>,
    phases: Option<Vec<String>>,
    current: Option<usize>,
    note: Option<String>,
}

#[derive(Deserialize)]
struct Finish {
    outcome: Outcome,
    summary: String,
}

#[derive(Deserialize, Clone, Copy)]
#[serde(rename_all = "lowercase")]
enum Outcome {
    Completed,
    Failed,
}

impl Crew {
    pub(super) async fn plan(&self, name: &str, arguments: &str) -> Answer {
        let input: Plan = parse(name, arguments)?;
        let phases = input.phases.map(|phases| {
            phases
                .iter()
                .map(|title| shortened(title, NAME_CHARS))
                .filter(|title| !title.is_empty())
                .take(MOST_PHASES)
                .collect::<Vec<_>>()
        });
        let line = |text: Option<String>, longest| {
            text.map(|text| shortened(&text, longest))
                .filter(|text| !text.is_empty())
        };
        let (title, goal) = (line(input.name, NAME_CHARS), line(input.goal, LINE_CHARS));
        let note = line(input.note, LINE_CHARS);
        if !self.is_open() {
            let (Some(title), Some(goal), Some(phases)) =
                (title, goal, phases.filter(|phases| !phases.is_empty()))
            else {
                return Err(bad(
                    "The first workflow_plan needs name, goal and phases.",
                    "Send all three. The goal says what is true at the end and how it is checked.",
                ));
            };
            return Ok(self.open(title, goal, phases, note).await);
        }
        let mut board = self.board();
        let Some(workflow) = board.workflow.as_mut() else {
            return Err(no_workflow());
        };
        if let Some(phases) = phases {
            let used = workflow
                .agents
                .iter()
                .map(|agent| agent.phase + 1)
                .max()
                .unwrap_or(1);
            if phases.len() < used {
                return Err(bad(
                    format!(
                        "There are agents in phase {used}, so the list needs at least {used} phases."
                    ),
                    "Send the whole list again. Phases with agents keep their number.",
                ));
            }
            workflow.phases = phases;
        }
        if let Some(current) = input.current {
            if !(1..=workflow.phases.len()).contains(&current) {
                return Err(bad(
                    format!("There is no phase {current}."),
                    format!("Send a number from 1 to {}.", workflow.phases.len()),
                ));
            }
            workflow.current = current - 1;
        }
        workflow.name = title.unwrap_or_else(|| workflow.name.clone());
        workflow.goal = goal.unwrap_or_else(|| workflow.goal.clone());
        workflow.note = note.or_else(|| workflow.note.clone());
        workflow.status = WorkflowStatus::Running;
        let shown = format!(
            "{} · phase {} of {}",
            workflow.name,
            workflow.current + 1,
            workflow.phases.len()
        );
        Ok(ToolOutput::ok(format!("Updated. {shown}."), shown))
    }

    pub(super) async fn open(
        &self,
        name: String,
        goal: String,
        phases: Vec<String>,
        note: Option<String>,
    ) -> ToolOutput {
        let kit = self.kit();
        let limits = match kit.home.load_config() {
            Ok(config) => config.unwrap_or_default().workflows,
            Err(error) => {
                kit.desk
                    .tell(Event::Warning(format!(
                        "The usual workflow limits apply, because the settings could not be read. {error:#}"
                    )))
                    .await;
                Workflows::default()
            }
        };
        let scratch = kit.session_dir.join("git");
        let site = match Repo::open(&kit.cwd, kit.home.root(), &scratch).await {
            Ok(repo) => Site::Copies {
                repo,
                shelf: OnceCell::new(),
            },
            Err(reason) => Site::InPlace(reason),
        };
        let editing = match &site {
            Site::Copies { .. } => {
                "An agent that edits gets its own copy of the project on its own branch, with the unsaved changes that are in the folder when it starts.".to_owned()
            }
            Site::InPlace(reason) => format!(
                "Agents cannot get copies here, because {}. One that edits works in the project folder itself, so only one of them runs at a time and there is no diff to review or merge. Prefer agents that read, and do the edits yourself.",
                reason.explain()
            ),
        };
        let stop = CancellationToken::new();
        let id = {
            let mut board = self.board();
            board.opened += 1;
            board.told = None;
            let id = format!("w{}", board.opened);
            board.workflow = Some(Workflow {
                id: id.clone(),
                name,
                goal,
                note,
                phases,
                current: 0,
                status: WorkflowStatus::Running,
                started: Instant::now(),
                in_total: limits.in_total(),
                site: Arc::new(site),
                slots: Arc::new(Semaphore::new(limits.at_once())),
                in_place: Arc::default(),
                agents: Vec::new(),
                stop: stop.clone(),
                runners: Vec::new(),
            });
            id
        };
        tokio::spawn(self.clone().keep_publishing(stop));
        ToolOutput::ok(
            format!(
                "Workflow {id} is open. Up to {} agents work at the same time and {} in all. The others wait in line. {editing}",
                limits.at_once(),
                limits.in_total()
            ),
            format!("workflow {id} open"),
        )
    }

    pub(super) async fn finish(&self, name: &str, arguments: &str) -> Answer {
        let input: Finish = parse(name, arguments)?;
        {
            let mut board = self.board();
            let workflow = board.workflow.as_mut().ok_or_else(no_workflow)?;
            let at_work: Vec<String> = workflow
                .agents
                .iter()
                .filter(|agent| agent.in_round)
                .map(Agent::name)
                .collect();
            if !at_work.is_empty() {
                return Err(busy(
                    format!("These agents are still at work: {}.", at_work.join(", ")),
                    "Wait for their notices, or stop the ones you no longer need. Then finish.",
                ));
            }
            workflow.note = Some(shortened(&input.summary, LINE_CHARS));
        }
        let (status, word) = match input.outcome {
            Outcome::Completed => (WorkflowStatus::Completed, "completed"),
            Outcome::Failed => (WorkflowStatus::Failed, "failed"),
        };
        let kept = self.close(status).await;
        let kept = if kept.is_empty() {
            "Nothing was left out of the project folder.".to_owned()
        } else {
            format!(
                "Not merged, and kept. Name these to the user:\n- {}",
                kept.join("\n- ")
            )
        };
        Ok(ToolOutput::ok(
            format!("The workflow is closed as {word}, and its copies are gone. {kept}"),
            format!("workflow {word}"),
        ))
    }
}
