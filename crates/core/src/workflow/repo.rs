use std::path::{Path, PathBuf};
use std::sync::Arc;
use std::sync::atomic::{AtomicU64, Ordering};

use super::git::{Git, Name, Trouble, version};
use super::shelf::{Copy, forget};
use crate::auto::holds_secrets;

pub(super) const FAMILIES: [&str; 2] = ["plif", "plif-agents"];
pub(super) const STARTED: &str = "Plif: the project folder when";
const OLDEST_GIT: (u32, u32) = (2, 38);
const LARGEST_UNTRACKED: u64 = 5 * 1024 * 1024;
const MOST_UNTRACKED: usize = 5_000;
const INSTALLED: [&str; 8] = [
    "node_modules",
    "__pycache__",
    ".venv",
    ".tox",
    ".next",
    ".turbo",
    ".gradle",
    ".mypy_cache",
];

#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) enum NoCopies {
    NoGit,
    OldGit(u32, u32),
    NoRepository,
    NoCommit,
    HoldsPlif,
}

impl NoCopies {
    pub(crate) fn explain(&self) -> String {
        match self {
            Self::NoGit => "Git is not installed".to_owned(),
            Self::OldGit(major, minor) => format!(
                "Git here is {major}.{minor}, and copies need {}.{} or newer",
                OLDEST_GIT.0, OLDEST_GIT.1
            ),
            Self::NoRepository => "this folder is not in a Git repository".to_owned(),
            Self::NoCommit => "this Git repository has no commit yet".to_owned(),
            Self::HoldsPlif => "Plif's own folder is inside this repository".to_owned(),
        }
    }
}

#[derive(Debug, Clone)]
pub(crate) struct Repo {
    pub(super) root: PathBuf,
    pub(super) inside: PathBuf,
    pub(super) common: PathBuf,
    scratch: PathBuf,
    indexes: Arc<AtomicU64>,
}

pub(super) struct Snapshot {
    pub(super) index: PathBuf,
    pub(super) tree: String,
    pub(super) head: String,
    pub(super) left_out: Vec<String>,
}

pub(super) struct Collected {
    pub(super) commit: String,
    pub(super) tree: String,
    pub(super) left_out: Vec<String>,
}

impl Repo {
    pub(crate) async fn open(
        cwd: &Path,
        plif_home: &Path,
        scratch: &Path,
    ) -> Result<Self, NoCopies> {
        let (major, minor) = version().await.ok_or(NoCopies::NoGit)?;
        if (major, minor) < OLDEST_GIT {
            return Err(NoCopies::OldGit(major, minor));
        }
        let places = Git::at(cwd)
            .args(&["rev-parse", "--show-toplevel", "--git-common-dir"])
            .text()
            .await
            .map_err(|_| NoCopies::NoRepository)?;
        let mut places = places
            .lines()
            .map(|line| plif_tools::real_path(cwd, line).unwrap_or_else(|| cwd.join(line)));
        let (Some(root), Some(common)) = (places.next(), places.next()) else {
            return Err(NoCopies::NoRepository);
        };
        Git::at(cwd)
            .args(&["rev-parse", "--verify", "--quiet", "HEAD^{commit}"])
            .done()
            .await
            .map_err(|_| NoCopies::NoCommit)?;
        let home = plif_tools::real_path(cwd, &plif_home.to_string_lossy());
        if home.is_none_or(|home| home.starts_with(&root)) {
            return Err(NoCopies::HoldsPlif);
        }
        let inside = plif_tools::real_path(cwd, ".")
            .and_then(|cwd| cwd.strip_prefix(&root).map(Path::to_owned).ok())
            .unwrap_or_default();
        Ok(Self {
            root,
            inside,
            common,
            scratch: scratch.to_owned(),
            indexes: Arc::default(),
        })
    }

    pub(super) fn fresh_index(&self) -> Result<PathBuf, Trouble> {
        plif_tools::create_private_dir(&self.scratch)
            .map_err(|error| Trouble(format!("cannot use {}: {error}", self.scratch.display())))?;
        let number = self.indexes.fetch_add(1, Ordering::Relaxed);
        Ok(self.scratch.join(format!("index-{number}")))
    }

    pub(super) async fn snapshot(&self, dir: &Path) -> Result<Snapshot, Trouble> {
        let index = self.fresh_index()?;
        let real = Git::at(dir)
            .args(&["rev-parse", "--git-path", "index"])
            .text()
            .await?;
        if copy_with_its_time(&dir.join(real), &index).is_err() {
            Git::at(dir)
                .index(&index)
                .args(&["read-tree", "HEAD"])
                .done()
                .await?;
        }
        let conflicts = Git::at(dir)
            .index(&index)
            .args(&["ls-files", "-u", "-z"])
            .bytes()
            .await?;
        if !conflicts.is_empty() {
            return Err(Trouble(
                "the repository is in the middle of a merge with unresolved conflicts".to_owned(),
            ));
        }
        Git::at(dir)
            .index(&index)
            .args(&["add", "--update"])
            .done()
            .await?;
        let left_out = self.add_new_files(dir, &index).await?;
        let tree = Git::at(dir)
            .index(&index)
            .args(&["write-tree"])
            .text()
            .await?;
        let head = Git::at(dir).args(&["rev-parse", "HEAD"]).text().await?;
        Ok(Snapshot {
            index,
            tree,
            head,
            left_out,
        })
    }

    async fn add_new_files(&self, dir: &Path, index: &Path) -> Result<Vec<String>, Trouble> {
        let listed = Git::at(dir)
            .index(index)
            .args(&["ls-files", "--others", "--exclude-standard", "-z"])
            .bytes()
            .await?;
        let mut left_out = Vec::new();
        let mut taken = Vec::new();
        for name in Name::list(&listed) {
            let shown = name.shown();
            if in_a_generated_folder(dir, &shown) {
                continue;
            }
            match reason_to_leave_out(&dir.join(name.path()), &shown) {
                Some(reason) => left_out.push(format!("{shown} ({reason})")),
                None => taken.push(name),
            }
        }
        if taken.len() > MOST_UNTRACKED {
            return Err(Trouble(format!(
                "there are {} files here that Git neither tracks nor ignores. List what is generated in .gitignore first",
                taken.len()
            )));
        }
        if !taken.is_empty() {
            Git::at(dir)
                .index(index)
                .args(&["update-index", "--add", "-z", "--stdin"])
                .input(Name::joined(&taken))
                .done()
                .await?;
        }
        Ok(left_out)
    }

    pub(super) async fn commit(
        &self,
        tree: &str,
        parent: &str,
        message: &str,
    ) -> Result<String, Trouble> {
        Git::at(&self.root)
            .args(&["commit-tree", tree, "-p", parent, "-m", message])
            .text()
            .await
    }

    pub(super) async fn tree_of(&self, commit: &str) -> Result<String, Trouble> {
        let tree = format!("{commit}^{{tree}}");
        Git::at(&self.root)
            .args(&["rev-parse", "--verify", tree.as_str()])
            .text()
            .await
    }

    async fn committed(&self, taken: &Snapshot, message: &str) -> Result<String, Trouble> {
        if self.tree_of(&taken.head).await? == taken.tree {
            Ok(taken.head.clone())
        } else {
            self.commit(&taken.tree, &taken.head, message).await
        }
    }

    pub(super) async fn start_of(&self, agent: &str) -> Result<Collected, Trouble> {
        let taken = self.snapshot(&self.root).await?;
        let message = format!("{STARTED} {agent} started, unsaved work included");
        let commit = self.committed(&taken, &message).await?;
        Ok(Collected {
            commit,
            tree: taken.tree,
            left_out: taken.left_out,
        })
    }

    async fn has_branch(&self, branch: &str) -> bool {
        let reference = format!("refs/heads/{branch}");
        Git::at(&self.root)
            .args(&["show-ref", "--verify", "--quiet", reference.as_str()])
            .done()
            .await
            .is_ok()
    }

    pub(super) async fn branch_for(&self, workflow: &str, agent: &str) -> String {
        let [usual, other] = FAMILIES;
        let family = if self.has_branch(usual).await {
            other
        } else {
            usual
        };
        let wanted = format!("{family}/{workflow}/{agent}");
        let mut branch = wanted.clone();
        let mut number = 1;
        while self.has_branch(&branch).await {
            number += 1;
            branch = format!("{wanted}-{number}");
        }
        branch
    }

    pub(super) async fn copy(&self, at: &Path, branch: &str, base: &str) -> Result<(), Trouble> {
        if let Some(parent) = at.parent() {
            plif_tools::create_private_dir(parent)
                .map_err(|error| Trouble(format!("cannot create {}: {error}", parent.display())))?;
        }
        if at.exists() {
            self.remove(at).await?;
        }
        Git::at(&self.root)
            .args(&["worktree", "add", "--quiet", "-b", branch])
            .arg(at)
            .args(&[base])
            .done()
            .await?;
        let cwd = at.join(&self.inside);
        std::fs::create_dir_all(&cwd)
            .map_err(|error| Trouble(format!("cannot create {}: {error}", cwd.display())))
    }

    pub(super) async fn peek(&self, copy: &Path) -> Result<Collected, Trouble> {
        let taken = self.snapshot(copy).await?;
        Ok(Collected {
            commit: taken.head,
            tree: taken.tree,
            left_out: taken.left_out,
        })
    }

    pub(super) async fn collect(
        &self,
        copy: &Path,
        branch: &str,
        agent: &str,
    ) -> Result<Collected, Trouble> {
        let taken = self.snapshot(copy).await?;
        let commit = self
            .committed(&taken, &format!("Plif: work of {agent}"))
            .await?;
        let reference = format!("refs/heads/{branch}");
        let on = Git::at(copy)
            .args(&["symbolic-ref", "--quiet", "HEAD"])
            .text()
            .await
            .unwrap_or_default();
        if on == reference {
            Git::at(copy)
                .args(&["reset", "--quiet", "--mixed", commit.as_str()])
                .done()
                .await?;
        } else {
            Git::at(&self.root)
                .args(&["update-ref", reference.as_str(), commit.as_str()])
                .done()
                .await?;
        }
        Ok(Collected {
            commit,
            tree: taken.tree,
            left_out: taken.left_out,
        })
    }

    pub(super) async fn bring_up_to(
        &self,
        copy: &Path,
        branch: &str,
        commit: &str,
    ) -> Result<(), Trouble> {
        Git::at(copy)
            .args(&["checkout", "--quiet", "--force", "-B", branch, commit])
            .done()
            .await
    }

    pub(super) async fn remove(&self, copy: &Path) -> Result<(), Trouble> {
        let removed = Git::at(&self.root)
            .args(&["worktree", "remove", "--force"])
            .arg(copy)
            .done()
            .await;
        let Err(trouble) = removed else {
            return Ok(());
        };
        let copy = copy.to_owned();
        let _ = tokio::task::spawn_blocking({
            let copy = copy.clone();
            move || std::fs::remove_dir_all(copy)
        })
        .await;
        let _ = Git::at(&self.root)
            .args(&["worktree", "prune"])
            .done()
            .await;
        if copy.exists() { Err(trouble) } else { Ok(()) }
    }

    pub(super) async fn discard(&self, copy: &Path, record: &Copy) -> Result<(), Trouble> {
        if copy.exists() {
            self.remove(copy).await?;
        }
        if let Some(folder) = copy.parent() {
            forget(folder, &record.agent);
        }
        self.drop_branch(&record.branch).await
    }

    pub(super) async fn drop_branch(&self, branch: &str) -> Result<(), Trouble> {
        let reference = format!("refs/heads/{branch}");
        Git::at(&self.root)
            .args(&["update-ref", "-d", reference.as_str()])
            .done()
            .await
    }
}

fn in_a_generated_folder(dir: &Path, shown: &str) -> bool {
    let mut start = 0;
    shown.split('/').any(|part| {
        let above = dir.join(&shown[..start]);
        start += part.len() + 1;
        let built = part == "target"
            && ["Cargo.toml", "pom.xml"]
                .iter()
                .any(|manifest| above.join(manifest).is_file());
        start < shown.len() && (built || INSTALLED.contains(&part))
    })
}

fn reason_to_leave_out(path: &Path, shown: &str) -> Option<&'static str> {
    if shown.ends_with('/') {
        return Some("another repository");
    }
    if holds_secrets(shown) {
        return Some("may hold secrets");
    }
    let Ok(metadata) = path.symlink_metadata() else {
        return Some("cannot be read");
    };
    if metadata.is_symlink() {
        return None;
    }
    if !metadata.is_file() {
        return Some("not a regular file");
    }
    if metadata.len() > LARGEST_UNTRACKED {
        return Some("over 5 MB");
    }
    std::fs::File::open(path)
        .is_err()
        .then_some("cannot be read")
}

fn copy_with_its_time(from: &Path, to: &Path) -> std::io::Result<()> {
    let written = std::fs::metadata(from)?.modified()?;
    std::fs::copy(from, to)?;
    std::fs::File::options()
        .write(true)
        .open(to)?
        .set_modified(written)
}

#[cfg(test)]
#[path = "repo_tests.rs"]
mod tests;
