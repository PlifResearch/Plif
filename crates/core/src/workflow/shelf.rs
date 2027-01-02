use std::collections::BTreeSet;
use std::fs::{File, TryLockError};
use std::hash::{DefaultHasher, Hash, Hasher};
use std::path::{Path, PathBuf};

use serde::{Deserialize, Serialize};

use super::git::Trouble;
use super::repo::Repo;

const LOCK: &str = "lock";
const KEPT: &str = "kept.txt";
const FOLDER: &str = "worktrees";

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub(super) struct Copy {
    pub(super) agent: String,
    pub(super) label: String,
    pub(super) branch: String,
    pub(super) base: String,
    pub(super) settled: String,
}

pub(super) struct Shelf {
    folder: PathBuf,
    lock: Lock,
}

struct Lock(File);

impl Drop for Lock {
    fn drop(&mut self) {
        let _ = self.0.unlock();
    }
}

fn project_folder(plif_home: &Path, repo: &Repo) -> PathBuf {
    let mut hasher = DefaultHasher::new();
    repo.common.hash(&mut hasher);
    let name = repo.root.file_name().map_or_else(
        || "project".to_owned(),
        |name| slug(&name.to_string_lossy(), 24),
    );
    plif_home
        .join(FOLDER)
        .join(format!("{name}-{:08x}", hasher.finish() as u32))
}

pub(super) fn slug(text: &str, longest: usize) -> String {
    let mut slug = String::new();
    for letter in text.chars() {
        if slug.len() >= longest {
            break;
        }
        if letter.is_ascii_alphanumeric() {
            slug.push(letter.to_ascii_lowercase());
        } else if !slug.is_empty() && !slug.ends_with('-') {
            slug.push('-');
        }
    }
    let slug = slug.trim_end_matches('-');
    if slug.is_empty() { "work" } else { slug }.to_owned()
}

fn lock(folder: &Path) -> Option<Lock> {
    let file = File::options()
        .create(true)
        .truncate(false)
        .write(true)
        .open(folder.join(LOCK))
        .ok()?;
    match file.try_lock() {
        Ok(()) | Err(TryLockError::Error(_)) => Some(Lock(file)),
        Err(TryLockError::WouldBlock) => None,
    }
}

impl Shelf {
    pub(super) fn open(plif_home: &Path, repo: &Repo, workflow: &str) -> Result<Self, Trouble> {
        let project = project_folder(plif_home, repo);
        for number in 1..1_000 {
            let folder = if number == 1 {
                project.join(workflow)
            } else {
                project.join(format!("{workflow}-{number}"))
            };
            if folder.exists() {
                continue;
            }
            let failed = |error: std::io::Error| {
                Trouble(format!("cannot use {}: {error}", folder.display()))
            };
            plif_tools::create_private_dir(&folder).map_err(failed)?;
            let Some(lock) = lock(&folder) else { continue };
            return Ok(Self { folder, lock });
        }
        Err(Trouble(format!(
            "too many workflows were left in {}",
            project.display()
        )))
    }

    pub(super) fn name(&self) -> String {
        self.folder
            .file_name()
            .map_or_else(String::new, |name| name.to_string_lossy().into_owned())
    }

    pub(super) fn place(&self, agent: &str) -> PathBuf {
        self.folder.join(agent)
    }

    pub(super) fn record(&self, copy: &Copy) -> Result<(), Trouble> {
        record(&self.folder, copy)
    }

    pub(super) fn folder(&self) -> &Path {
        &self.folder
    }

    pub(super) fn close(&self) {
        let _ = self.lock.0.unlock();
        clear(&self.folder);
    }
}

fn record(folder: &Path, copy: &Copy) -> Result<(), Trouble> {
    let path = folder.join(format!("{}.json", copy.agent));
    serde_json::to_vec(copy)
        .map_err(std::io::Error::other)
        .and_then(|text| std::fs::write(&path, text))
        .map_err(|error| Trouble(format!("cannot write {}: {error}", path.display())))
}

fn clear(folder: &Path) {
    let _ = std::fs::remove_file(folder.join(LOCK));
    let _ = std::fs::remove_dir(folder);
}

impl Repo {
    pub(super) async fn put_away(
        &self,
        folder: &Path,
        copy: &Copy,
        known: &mut BTreeSet<String>,
    ) -> Result<Option<String>, Trouble> {
        let at = folder.join(&copy.agent);
        let who = format!("{} ({})", copy.agent, copy.label);
        let mut only_here = Vec::new();
        if at.exists() {
            only_here = self.collect(&at, &copy.branch, &copy.agent).await?.left_out;
        }
        let tree = self.tree_of(&copy.branch).await;
        let settled = tree.is_ok_and(|tree| !known.insert(tree));
        if only_here.is_empty() && at.exists() {
            self.remove(&at).await?;
        }
        if settled && only_here.is_empty() {
            let _ = self.drop_branch(&copy.branch).await;
        }
        forget(folder, &copy.agent);
        Ok(if !only_here.is_empty() {
            Some(format!(
                "{who}: branch {}, and in the folder {} these files that Plif does not commit: {}",
                copy.branch,
                at.display(),
                only_here.join(", ")
            ))
        } else if settled {
            None
        } else {
            Some(format!("{who}: branch {}", copy.branch))
        })
    }
}

pub(super) fn forget(folder: &Path, agent: &str) {
    let _ = std::fs::remove_file(folder.join(format!("{agent}.json")));
}

pub(super) fn settled(copies: &[Copy]) -> BTreeSet<String> {
    copies.iter().map(|copy| copy.settled.clone()).collect()
}

pub(super) fn stuck(folder: &Path, copy: &Copy, trouble: &Trouble) -> String {
    format!(
        "{} ({}): still in the folder {} ({trouble})",
        copy.agent,
        copy.label,
        folder.join(&copy.agent).display()
    )
}

pub(super) fn may_have_leftovers(plif_home: &Path) -> bool {
    std::fs::read_dir(plif_home.join(FOLDER)).is_ok_and(|mut found| found.next().is_some())
}

pub(super) async fn recover(plif_home: &Path, repo: &Repo) -> Vec<String> {
    let project = project_folder(plif_home, repo);
    let mut kept: Vec<String> = std::fs::read_to_string(project.join(KEPT))
        .unwrap_or_default()
        .lines()
        .map(str::to_owned)
        .collect();
    let _ = std::fs::remove_file(project.join(KEPT));
    for entry in std::fs::read_dir(&project).into_iter().flatten().flatten() {
        let folder = entry.path();
        if !folder.is_dir() {
            continue;
        }
        let Some(lock) = lock(&folder) else { continue };
        let copies = records(&folder);
        let mut known = settled(&copies);
        for copy in copies {
            match repo.put_away(&folder, &copy, &mut known).await {
                Ok(line) => kept.extend(line),
                Err(trouble) => kept.push(stuck(&folder, &copy, &trouble)),
            }
        }
        drop(lock);
        clear(&folder);
    }
    let _ = std::fs::remove_dir(&project);
    kept
}

pub(super) fn remember_kept(plif_home: &Path, repo: &Repo, kept: &[String]) {
    if kept.is_empty() {
        return;
    }
    let project = project_folder(plif_home, repo);
    let path = project.join(KEPT);
    let mut lines = std::fs::read_to_string(&path).unwrap_or_default();
    for line in kept {
        lines.push_str(&line.replace('\n', " "));
        lines.push('\n');
    }
    let _ = plif_tools::create_private_dir(&project).and_then(|()| std::fs::write(&path, lines));
}

pub(super) fn copies(plif_home: &Path, repo: &Repo) -> Vec<(PathBuf, Copy)> {
    std::fs::read_dir(project_folder(plif_home, repo))
        .into_iter()
        .flatten()
        .flatten()
        .map(|entry| entry.path())
        .flat_map(|folder| {
            records(&folder)
                .into_iter()
                .map(move |copy| (folder.join(&copy.agent), copy))
        })
        .collect()
}

fn records(folder: &Path) -> Vec<Copy> {
    let mut copies: Vec<Copy> = std::fs::read_dir(folder)
        .into_iter()
        .flatten()
        .flatten()
        .map(|entry| entry.path())
        .filter(|path| path.extension().is_some_and(|kind| kind == "json"))
        .filter_map(|path| serde_json::from_slice(&std::fs::read(path).ok()?).ok())
        .collect();
    copies.sort_by(|left, right| left.agent.cmp(&right.agent));
    copies
}

#[cfg(test)]
#[path = "shelf_tests.rs"]
mod tests;
