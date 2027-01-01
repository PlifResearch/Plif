use std::path::{Path, PathBuf};

use plif_tools::Territory;

use super::board::{Access, Site};
use super::crew::Crew;
use super::git::{Git, Name, Trouble};
use super::repo::{NoCopies, Repo};
use super::shelf::{Copy, Shelf, slug};
use crate::auto::Enclosure;

const BRIEF: &str = include_str!("agent.md");
const IN_A_COPY: &str = include_str!("agent_copy.md");
const IN_PLACE: &str = include_str!("agent_in_place.md");
const READING: &str = include_str!("agent_reading.md");

pub(super) struct Placed {
    pub(super) cwd: PathBuf,
    pub(super) brief: String,
    pub(super) diff: Option<String>,
    pub(super) enclosure: Option<Enclosure>,
    pub(super) territory: Option<Territory>,
}

impl Crew {
    pub(super) async fn place(&self, id: &str) -> Result<Placed, Trouble> {
        let lost = || Trouble("the workflow was closed".to_owned());
        let (access, from, name, brief) = {
            let mut board = self.board();
            let workflow = board.workflow.as_mut().ok_or_else(lost)?;
            let (title, goal) = (workflow.name.clone(), workflow.goal.clone());
            let agent = workflow.agent(id).ok_or_else(lost)?;
            let brief = BRIEF
                .replace("{name}", &agent.name())
                .replace("{workflow}", &title)
                .replace("{goal}", &goal);
            (agent.access, agent.from.clone(), title, brief)
        };
        let site = self.site().ok_or_else(lost)?;
        match (access, site.as_ref()) {
            (Access::Read, _) => self.reading_place(from.as_deref(), &brief).await,
            (Access::Edit, Site::InPlace(reason)) => Ok(self.shared_place(reason, &brief)),
            (Access::Edit, Site::Copies { repo, shelf }) => {
                let _git = self.0.git.lock().await;
                let shelf = shelf
                    .get_or_try_init(|| async {
                        Shelf::open(self.kit().home.root(), repo, &slug(&name, 32))
                    })
                    .await?;
                self.own_copy(id, from.as_deref(), repo, shelf, &brief)
                    .await
            }
        }
    }

    async fn reading_place(&self, from: Option<&str>, brief: &str) -> Result<Placed, Trouble> {
        let mut cwd = self.kit().cwd.clone();
        let mut diff = None;
        let mut whose = "the user's project folder, as it is on disk now".to_owned();
        if let Some(from) = from {
            let (repo, at, copy) = self
                .copy_of(from)
                .ok_or_else(|| Trouble(format!("{from} has no copy any more")))?;
            let _git = self.0.git.lock().await;
            let work = repo.peek(&at).await?;
            diff = Some(repo.diff_text(&copy.base, &work.tree).await?);
            cwd = at.join(&repo.inside);
            whose = format!("the copy of the project in which agent {from} worked");
        }
        Ok(Placed {
            cwd,
            brief: brief.replace("{place}", READING.replace("{whose}", &whose).trim_end()),
            diff,
            enclosure: None,
            territory: None,
        })
    }

    fn shared_place(&self, reason: &NoCopies, brief: &str) -> Placed {
        Placed {
            cwd: self.kit().cwd.clone(),
            brief: brief.replace(
                "{place}",
                IN_PLACE.replace("{reason}", &reason.explain()).trim_end(),
            ),
            diff: None,
            enclosure: None,
            territory: None,
        }
    }

    async fn own_copy(
        &self,
        id: &str,
        from: Option<&str>,
        repo: &Repo,
        shelf: &Shelf,
        brief: &str,
    ) -> Result<Placed, Trouble> {
        let label = self
            .board()
            .agent(id)
            .map(|agent| agent.label.clone())
            .unwrap_or_default();
        let source = from.and_then(|from| self.copy_of(from));
        let mut before = String::new();
        let (start, base, settled) = match source {
            Some((_, at, copy)) => {
                let work = repo.collect(&at, &copy.branch, &copy.agent).await?;
                before = format!(
                    " It holds the work of agent {} on top of the project: git diff {} shows it.",
                    copy.agent,
                    copy.base.get(..12).unwrap_or(&copy.base)
                );
                if let Some(agent) = self.board().agent(id) {
                    agent.grew_from = Some((copy.agent, work.commit.clone(), work.tree));
                }
                (work.commit, copy.base, copy.settled)
            }
            None => {
                let start = repo.start_of(id).await?;
                if !start.left_out.is_empty() {
                    before = format!(
                        " These files of the project stayed out of it: {}.",
                        start.left_out.join(", ")
                    );
                }
                (start.commit.clone(), start.commit, start.tree)
            }
        };
        let branch = repo
            .branch_for(&shelf.name(), &format!("{id}-{}", slug(&label, 24)))
            .await;
        let at = shelf.place(id);
        repo.copy(&at, &branch, &start).await?;
        let copy = Copy {
            agent: id.to_owned(),
            label,
            branch: branch.clone(),
            base,
            settled,
        };
        shelf.record(&copy)?;
        if let Some(agent) = self.board().agent(id) {
            agent.copy = Some(copy);
        }
        let named = self
            .kit()
            .cwd
            .ancestors()
            .nth(repo.inside.components().count());
        let mut project = vec![repo.root.clone()];
        project.extend(
            named
                .filter(|named| *named != repo.root)
                .map(Path::to_owned),
        );
        Ok(Placed {
            cwd: at.join(&repo.inside),
            brief: brief.replace(
                "{place}",
                IN_A_COPY
                    .replace("{branch}", &branch)
                    .replace("{before}", &before)
                    .trim_end(),
            ),
            diff: None,
            territory: Some(Territory {
                copy: at.clone(),
                project: repo.root.clone(),
                git: repo.git_for(&at, &branch).await?,
                plif_home: self.kit().home.root().to_owned(),
            }),
            enclosure: Some(Enclosure {
                copy: at,
                project,
                project_cwd: repo.root.join(&repo.inside),
            }),
        })
    }

    pub(super) async fn refresh(&self, id: &str, update: bool) -> Result<Option<String>, Trouble> {
        let Some((repo, at, copy)) = self.copy_of(id) else {
            return Ok(None);
        };
        let _git = self.0.git.lock().await;
        let work = repo.collect(&at, &copy.branch, id).await?;
        let merged = work.tree == copy.settled;
        if !merged && !update {
            return Ok(None);
        }
        let now = repo.start_of(id).await?;
        if now.tree == work.tree {
            self.rebase(id, now.commit, now.tree);
            return Ok(None);
        }
        let mut news = "Your copy now holds the project as it is at this moment. Files may differ from what you read, so read them again.".to_owned();
        let mut commit = now.commit.clone();
        if !merged {
            let combined = repo
                .combine(
                    &copy.base,
                    (&work.tree, "your copy"),
                    (&now.tree, "the project folder"),
                )
                .await?;
            commit = repo
                .commit(
                    &combined.tree,
                    &now.commit,
                    &format!("Plif: work of {id} on top of the project"),
                )
                .await?;
            if !combined.conflicts.is_empty() {
                let names: Vec<String> = combined.conflicts.iter().map(Name::shown).collect();
                news.push_str(&format!(
                    " Your work was merged with it, and both sides had changed the same places. These files hold conflict markers that you solve first, with your side above and the project below: {}. {}",
                    names.join(", "),
                    combined.notes.join(" ")
                ));
            }
        }
        repo.bring_up_to(&at, &copy.branch, &commit).await?;
        self.rebase(id, now.commit, now.tree);
        Ok(Some(news))
    }

    pub(super) fn rebase(&self, id: &str, base: String, settled: String) {
        let mut record = None;
        if let Some(copy) = self.board().agent(id).and_then(|agent| agent.copy.as_mut()) {
            copy.base = base;
            copy.settled = settled;
            record = Some(copy.clone());
        }
        if let (Some(Site::Copies { shelf, .. }), Some(copy)) = (self.site().as_deref(), record)
            && let Some(shelf) = shelf.get()
        {
            let _ = shelf.record(&copy);
        }
    }
}

impl Repo {
    async fn git_for(&self, copy: &Path, branch: &str) -> Result<Vec<PathBuf>, Trouble> {
        let own = Git::at(copy)
            .args(&["rev-parse", "--absolute-git-dir"])
            .text()
            .await?;
        let family = branch.split('/').next().unwrap_or(branch);
        Ok([
            PathBuf::from(own),
            self.common.join("objects"),
            self.common.join("refs/heads").join(family),
            self.common.join("logs/refs/heads").join(family),
            self.common.join("reftable"),
        ]
        .into_iter()
        .filter(|path| path.exists())
        .collect())
    }
}
