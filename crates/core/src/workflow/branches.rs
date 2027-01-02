use std::collections::HashMap;
use std::path::Path;

use plif_config::PlifHome;
use plif_protocol::FileChange;

use super::git::{Git, Name, Trouble};
use super::repo::{FAMILIES, Repo, STARTED};
use super::shelf;

const LARGEST_TEXT: usize = 512 * 1024;
const MOST_TEXT: usize = 8 * 1024 * 1024;

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct AgentBranch {
    pub name: String,
    pub label: Option<String>,
    pub worktree: bool,
}

pub async fn agent_branches(cwd: &Path, home: &PlifHome) -> Vec<AgentBranch> {
    let scratch = plif_tools::scratch_dir("diff");
    match Repo::open(cwd, home.root(), &scratch).await {
        Ok(repo) => repo.agent_branches(home.root()).await.unwrap_or_default(),
        Err(_) => Vec::new(),
    }
}

pub async fn branch_changes(
    cwd: &Path,
    home: &PlifHome,
    branch: &str,
) -> Result<Vec<FileChange>, String> {
    let scratch = plif_tools::scratch_dir("diff");
    let repo = Repo::open(cwd, home.root(), &scratch)
        .await
        .map_err(|reason| reason.explain())?;
    let changes = repo.changes_of(home.root(), branch).await;
    let _ = std::fs::remove_dir_all(&scratch);
    changes.map_err(|trouble| trouble.to_string())
}

struct Changed {
    name: Name,
    old: Option<String>,
    new: Option<String>,
}

impl Repo {
    async fn agent_branches(&self, plif_home: &Path) -> Result<Vec<AgentBranch>, Trouble> {
        let families = FAMILIES.map(|family| format!("refs/heads/{family}/"));
        let names = Git::at(&self.root)
            .args(&["for-each-ref", "--sort=-committerdate"])
            .args(&["--format=%(refname:lstrip=2)"])
            .args(&families.each_ref().map(String::as_str))
            .text()
            .await?;
        let copies = shelf::copies(plif_home, self);
        Ok(names
            .lines()
            .map(|name| {
                let copy = copies.iter().find(|(_, copy)| copy.branch == name);
                AgentBranch {
                    name: name.to_owned(),
                    label: copy.map(|(_, copy)| copy.label.clone()),
                    worktree: copy.is_some_and(|(at, _)| at.is_dir()),
                }
            })
            .collect())
    }

    async fn changes_of(&self, plif_home: &Path, branch: &str) -> Result<Vec<FileChange>, Trouble> {
        let known = self.agent_branches(plif_home).await?;
        if !known.iter().any(|agent| agent.name == branch) {
            return Err(Trouble(format!("{branch} is not a branch of an agent")));
        }
        let copy = shelf::copies(plif_home, self)
            .into_iter()
            .find(|(at, copy)| copy.branch == branch && at.is_dir());
        let (from, to) = match copy {
            Some((at, copy)) => (copy.base, self.peek(&at).await?.tree),
            None => {
                let tip = format!("refs/heads/{branch}");
                (self.start_behind(&tip).await?, tip)
            }
        };
        self.texts_between(&from, &to).await
    }

    async fn start_behind(&self, tip: &str) -> Result<String, Trouble> {
        let started = format!("--grep={STARTED}");
        let start = Git::at(&self.root)
            .args(&["rev-list", "--max-count=1", "--first-parent"])
            .args(&["--fixed-strings", &started, tip, "--not", "HEAD"])
            .text()
            .await?;
        if !start.is_empty() {
            return Ok(start);
        }
        Git::at(&self.root)
            .args(&["merge-base", "HEAD", tip])
            .text()
            .await
    }

    async fn texts_between(&self, from: &str, to: &str) -> Result<Vec<FileChange>, Trouble> {
        let raw = Git::at(&self.root)
            .args(&["diff-tree", "-r", "-z", "--no-abbrev", "--no-renames"])
            .args(&[from, to])
            .bytes()
            .await?;
        let files = changed(&raw);
        let texts = self.texts(&files).await?;
        let side = |blob: Option<&String>| match blob {
            None => Some(None),
            Some(blob) => texts.get(blob).map(|text| Some(text.clone())),
        };
        Ok(files
            .iter()
            .map(|file| {
                let (old, new) = side(file.old.as_ref())
                    .zip(side(file.new.as_ref()))
                    .unwrap_or_default();
                FileChange {
                    path: self.root.join(file.name.path()),
                    old,
                    new: new.unwrap_or_default(),
                }
            })
            .collect())
    }

    async fn texts(&self, files: &[Changed]) -> Result<HashMap<String, String>, Trouble> {
        let blobs: String = files
            .iter()
            .flat_map(|file| [&file.old, &file.new])
            .flatten()
            .flat_map(|blob| [blob.as_str(), "\n"])
            .collect();
        let sizes = self.cat_file("--batch-check", blobs).await?;
        let mut room = MOST_TEXT;
        let mut small = String::new();
        for line in String::from_utf8_lossy(&sizes).lines() {
            if let Some((blob, size)) = header(line)
                && size <= LARGEST_TEXT.min(room)
            {
                room -= size;
                small.push_str(blob);
                small.push('\n');
            }
        }
        Ok(contents(&self.cat_file("--batch", small).await?))
    }

    async fn cat_file(&self, form: &str, blobs: String) -> Result<Vec<u8>, Trouble> {
        Git::at(&self.root)
            .args(&["cat-file", form])
            .input(blobs.into_bytes())
            .bytes()
            .await
    }
}

fn changed(raw: &[u8]) -> Vec<Changed> {
    let blob = |id: Option<&str>| {
        id.filter(|id| id.bytes().any(|digit| digit != b'0'))
            .map(str::to_owned)
    };
    let mut parts = Name::list(raw).into_iter();
    let mut files = Vec::new();
    while let (Some(modes), Some(name)) = (parts.next(), parts.next()) {
        let modes = modes.shown();
        let mut ids = modes.split(' ').skip(2);
        files.push(Changed {
            old: blob(ids.next()),
            new: blob(ids.next()),
            name,
        });
    }
    files
}

fn header(line: &str) -> Option<(&str, usize)> {
    let (blob, rest) = line.split_once(" blob ")?;
    Some((blob, rest.parse().ok()?))
}

fn contents(mut batch: &[u8]) -> HashMap<String, String> {
    let mut texts = HashMap::new();
    while let Some(end) = batch.iter().position(|byte| *byte == b'\n') {
        let line = String::from_utf8_lossy(&batch[..end]);
        let Some((blob, size)) = header(&line) else {
            break;
        };
        let rest = &batch[end + 1..];
        let Some(content) = rest.get(..size) else {
            break;
        };
        if let Ok(text) = std::str::from_utf8(content)
            && !text.contains('\0')
        {
            texts.insert(blob.to_owned(), text.to_owned());
        }
        batch = rest.get(size + 1..).unwrap_or_default();
    }
    texts
}

#[cfg(test)]
#[path = "branches_tests.rs"]
mod tests;
