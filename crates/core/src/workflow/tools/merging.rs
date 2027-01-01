use super::*;

#[derive(Deserialize)]
struct Diff {
    agent: String,
    path: Option<String>,
}

#[derive(Deserialize)]
struct Merge {
    agent: String,
    #[serde(default)]
    conflicts: Conflicts,
}

#[derive(Deserialize, Default, PartialEq, Eq)]
#[serde(rename_all = "lowercase")]
enum Conflicts {
    #[default]
    Stop,
    Mark,
}

impl Crew {
    pub(super) async fn diff(&self, name: &str, arguments: &str) -> Answer {
        let input: Diff = parse(name, arguments)?;
        let id = input.agent.as_str();
        let (repo, at, copy) = self.its_copy(id)?;
        let taken = {
            let _git = self.0.git.lock().await;
            async {
                let work = repo.peek(&at).await?;
                repo.patch(&copy.base, &work.tree).await
            }
            .await
        };
        let files = taken.map_err(|trouble| {
            copy_failed(&format!("Could not read the copy of {id}"), &trouble)
        })?;
        if files.is_empty() {
            return Ok(ToolOutput::ok(
                format!("{id} has no change that is not in the project folder already."),
                "no change",
            ));
        }
        let (page, at_work, left) = {
            let mut board = self.board();
            let agent = board.agent(id).ok_or_else(|| self.unknown_agent(id, &[]))?;
            let page = agent.seen.show(&files, input.path.as_deref());
            (page, agent.in_round, agent.seen.missing(&files))
        };
        let summary = format!(
            "{id} · {} of {} files seen",
            files.len() - left.len(),
            files.len()
        );
        let list = patch::list(&files);
        let Some(page) = page else {
            return Ok(ToolOutput::ok(
                match input.path {
                    Some(path) => format!("{id} changed nothing under {path}. It changed:\n{list}"),
                    None => format!(
                        "You have seen every file of this change:\n{list}\nSend a path to read one again."
                    ),
                },
                summary,
            ));
        };
        let mut text = format!("{list}\n\n{page}");
        if at_work {
            text.push_str(&format!("\n{id} is still at work, so this can change.\n"));
        } else if left.is_empty() {
            text.push_str(&format!(
                "\nYou have now seen every changed file. agent_merge {{\"agent\":\"{id}\"}} brings it into the project.\n"
            ));
        }
        Ok(ToolOutput::ok(text, summary))
    }

    pub(crate) fn shown_paths(&self, arguments: &str) -> Vec<PathBuf> {
        let Ok(input) = serde_json::from_str::<Merge>(arguments) else {
            return Vec::new();
        };
        let Some((repo, ..)) = self.copy_of(&input.agent) else {
            return Vec::new();
        };
        self.board()
            .agent(&input.agent)
            .map(|agent| {
                agent
                    .seen
                    .paths()
                    .map(|name| repo.root.join(name))
                    .collect()
            })
            .unwrap_or_default()
    }

    pub(super) async fn merge(&self, name: &str, arguments: &str) -> Answer {
        let input: Merge = parse(name, arguments)?;
        let id = input.agent.as_str();
        let (repo, at, copy) = self.its_copy(id)?;
        if self.look(id, |agent| agent.in_round)? {
            return Err(busy(
                format!("{id} is still at work."),
                "Wait for the notice that it ended, or stop it first. Then read the diff again.",
            ));
        }
        let _git = self.0.git.lock().await;
        let failed = |trouble: Trouble| copy_failed(&format!("Could not merge {id}"), &trouble);
        let work = repo.collect(&at, &copy.branch, id).await.map_err(failed)?;
        let files = repo.patch(&copy.base, &work.commit).await.map_err(failed)?;
        if files.is_empty() {
            return Ok(ToolOutput::ok(
                format!("{id} has nothing new to merge."),
                "nothing to merge",
            ));
        }
        let unseen = self.look(id, |agent| agent.seen.missing(&files))?;
        if !unseen.is_empty() {
            return Err(ToolOutput::failure(
                ErrorCode::DiffNotSeen,
                format!("You have not read this change yet: {}.", unseen.join(", ")),
                format!("Read it with agent_diff {{\"agent\":\"{id}\"}}, judge it, then merge."),
            ));
        }
        let ours = repo.snapshot(&repo.root).await.map_err(failed)?;
        let combined = repo
            .combine(
                &copy.base,
                (&ours.tree, "the project folder"),
                (&work.tree, id),
            )
            .await
            .map_err(failed)?;
        let marked = !combined.conflicts.is_empty();
        let conflicts = combined
            .conflicts
            .iter()
            .map(Name::shown)
            .collect::<Vec<_>>()
            .join(", ");
        if marked && input.conflicts == Conflicts::Stop {
            let excerpts = repo.excerpts(&combined.tree, &combined.conflicts).await;
            let mut refused = ToolOutput::failure(
                ErrorCode::MergeConflict,
                format!(
                    "The project folder and {id} changed the same places: {conflicts}. Nothing was written."
                ),
                format!(
                    "Decide which side is right. Then merge with conflicts set to mark and solve the markers yourself, or let the agent do it: agent_message {{\"agent\":\"{id}\",\"update\":true,\"text\":\"…\"}} with what the result has to keep."
                ),
            );
            refused.content.push(plif_protocol::Part::text(format!(
                "{}\n{excerpts}",
                combined.notes.join("\n")
            )));
            return Err(refused);
        }
        let before = repo
            .commit(
                &ours.tree,
                &ours.head,
                &format!("Plif: the project folder before merging {id}"),
            )
            .await
            .map_err(failed)?;
        let written = match repo.write_over(&ours, &combined.tree).await {
            Ok(written) => written,
            Err(Blocked::Trouble(trouble)) => return Err(failed(trouble)),
            Err(Blocked::Moved(names)) => {
                return Err(ToolOutput::failure(
                    ErrorCode::MergeConflict,
                    format!(
                        "These files changed while the merge was being made: {}. Nothing was written.",
                        names.join(", ")
                    ),
                    "Someone is editing them right now. Look at what changed, then merge again.",
                ));
            }
            Err(Blocked::InTheWay(names)) => {
                return Err(ToolOutput::failure(
                    ErrorCode::MergeConflict,
                    format!(
                        "The project folder has files that Git ignores where this change puts its own: {}. Nothing was written.",
                        names.join(", ")
                    ),
                    "They may be the user's. Look at them, and ask before you move them. The agent can also use another name.",
                ));
            }
        };
        self.now_merged(id, work.commit, work.tree);
        self.sources_merged(id, &repo).await;
        let mut text = format!(
            "Merged {id} into the project folder, without staging or committing: {} files written.\nThe folder as it was before is in the loose commit {}. git restore --source={} -- PATH brings a file back.",
            written.len(),
            &before[..before.len().min(12)],
            &before[..before.len().min(12)]
        );
        if marked {
            text.push_str(&format!(
                "\nThese files hold conflict markers now, so nothing builds until you solve them: {conflicts}. In the markers, the first side is the project folder and the second is {id}.\n{}",
                combined.notes.join("\n")
            ));
        }
        if !work.left_out.is_empty() {
            text.push_str(&format!(
                "\nLeft in the copy, because Plif does not commit them: {}.",
                work.left_out.join(", ")
            ));
        }
        text.push_str("\nRun the check of the project now, before the next merge.");
        Ok(ToolOutput::ok(
            text,
            format!("{id} · {} files", written.len()),
        ))
    }

    pub(super) fn now_merged(&self, id: &str, commit: String, tree: String) {
        if let Some(agent) = self.board().agent(id) {
            agent.merged = true;
            agent.changed = Some(0);
            agent.touched.clear();
            agent.seen = Seen::default();
        }
        self.rebase(id, commit, tree);
    }

    pub(super) async fn sources_merged(&self, id: &str, repo: &Repo) {
        let mut next = self.grew_from(id);
        while let Some((source, commit, tree)) = next {
            let branch = self.copy_of(&source).map(|(_, _, copy)| copy.branch);
            let Some(branch) = branch else { return };
            if repo.tree_of(&branch).await.ok().as_ref() != Some(&tree) {
                return;
            }
            self.now_merged(&source, commit, tree);
            next = self.grew_from(&source);
        }
    }

    pub(super) fn grew_from(&self, id: &str) -> Option<(String, String, String)> {
        self.board().agent(id)?.grew_from.clone()
    }
}
