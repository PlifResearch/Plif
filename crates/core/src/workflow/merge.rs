use std::collections::{BTreeMap, BTreeSet};
use std::path::{Path, PathBuf};

use super::git::{Git, Name, Trouble};
use super::repo::{Repo, Snapshot};

const EXCERPT_BYTES: usize = 4_000;
const EXCERPTS_BYTES: usize = 14_000;
const AROUND: usize = 3;
const LISTED: usize = 10;

pub(super) struct Combined {
    pub(super) tree: String,
    pub(super) conflicts: Vec<Name>,
    pub(super) notes: Vec<String>,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub(super) struct Written {
    pub(super) status: char,
    pub(super) name: Name,
}

#[derive(Debug, PartialEq, Eq)]
pub(super) enum Blocked {
    Moved(Vec<String>),
    InTheWay(Vec<String>),
    Trouble(Trouble),
}

impl From<Trouble> for Blocked {
    fn from(trouble: Trouble) -> Self {
        Self::Trouble(trouble)
    }
}

impl Repo {
    pub(super) async fn combine(
        &self,
        base: &str,
        (ours, our_name): (&str, &str),
        (theirs, their_name): (&str, &str),
    ) -> Result<Combined, Trouble> {
        let ours = self.commit(ours, base, "Plif: one side of a merge").await?;
        let theirs = self
            .commit(theirs, base, "Plif: other side of a merge")
            .await?;
        let finished = Git::at(&self.root)
            .args(&[
                "merge-tree",
                "--write-tree",
                "-z",
                "--name-only",
                "--messages",
            ])
            .args(&[ours.as_str(), theirs.as_str()])
            .finish()
            .await?;
        if !matches!(finished.code, 0 | 1) {
            return Err(finished.trouble("merge-tree"));
        }
        let mut combined = read_merge(&finished.stdout)?;
        for note in &mut combined.notes {
            *note = note.replace(&ours, our_name).replace(&theirs, their_name);
        }
        Ok(combined)
    }

    async fn changes(&self, from: &str, to: &str) -> Result<Vec<Written>, Trouble> {
        let listed = Git::at(&self.root)
            .args(&["diff-tree", "-r", "-z", "--name-status", "--no-renames"])
            .args(&["--ignore-submodules=all", from, to])
            .bytes()
            .await?;
        Ok(Name::list(&listed)
            .as_chunks::<2>()
            .0
            .iter()
            .map(|[status, name]| Written {
                status: status.shown().chars().next().unwrap_or('M'),
                name: name.clone(),
            })
            .collect())
    }

    pub(super) async fn write_over(
        &self,
        taken: &Snapshot,
        tree: &str,
    ) -> Result<Vec<Written>, Blocked> {
        let changes = self.changes(&taken.tree, tree).await?;
        if changes.is_empty() {
            return Ok(changes);
        }
        let blocked = in_the_way(&self.root, &changes);
        if !blocked.is_empty() {
            return Err(Blocked::InTheWay(blocked));
        }
        let result = self.fresh_index()?;
        Git::at(&self.root)
            .index(&result)
            .args(&["read-tree", tree])
            .done()
            .await?;
        let moved = self.moved_since(taken, &changes).await?;
        if !moved.is_empty() {
            return Err(Blocked::Moved(moved));
        }
        let (gone, kept): (Vec<_>, Vec<_>) =
            changes.iter().partition(|change| change.status == 'D');
        for change in &gone {
            self.delete(&change.name);
        }
        let kept: Vec<Name> = kept.into_iter().map(|change| change.name.clone()).collect();
        if let Err(trouble) = self.check_out(&result, &kept).await {
            self.put_back(taken, &changes).await;
            return Err(trouble.into());
        }
        Ok(changes)
    }

    async fn moved_since(
        &self,
        taken: &Snapshot,
        changes: &[Written],
    ) -> Result<Vec<String>, Trouble> {
        let listed = Git::at(&self.root)
            .index(&taken.index)
            .args(&["diff-files", "--name-only", "-z", "--ignore-submodules"])
            .bytes()
            .await?;
        let moved: BTreeSet<Name> = Name::list(&listed).into_iter().collect();
        Ok(changes
            .iter()
            .filter(|change| moved.contains(&change.name))
            .map(|change| change.name.shown())
            .collect())
    }

    async fn check_out(&self, index: &Path, names: &[Name]) -> Result<(), Trouble> {
        if names.is_empty() {
            return Ok(());
        }
        Git::at(&self.root)
            .index(index)
            .args(&["checkout-index", "--force", "-z", "--stdin"])
            .input(Name::joined(names))
            .done()
            .await
    }

    async fn put_back(&self, taken: &Snapshot, changes: &[Written]) {
        let (added, others): (Vec<_>, Vec<_>) =
            changes.iter().partition(|change| change.status == 'A');
        for change in added {
            self.delete(&change.name);
        }
        let others: Vec<Name> = others
            .into_iter()
            .map(|change| change.name.clone())
            .collect();
        let _ = self.check_out(&taken.index, &others).await;
    }

    fn delete(&self, name: &Name) {
        let path = self.root.join(name.path());
        let _ = std::fs::remove_file(&path);
        let cwd = self.root.join(&self.inside);
        for parent in path.ancestors().skip(1) {
            if cwd.starts_with(parent) || std::fs::remove_dir(parent).is_err() {
                break;
            }
        }
    }

    pub(super) async fn excerpts(&self, tree: &str, names: &[Name]) -> String {
        let mut text = String::new();
        for name in names {
            if text.len() >= EXCERPTS_BYTES {
                text.push_str("\nMore files have conflicts than fit here.\n");
                break;
            }
            let object = format!("{tree}:{}", name.shown());
            let content = Git::at(&self.root)
                .args(&["cat-file", "blob", object.as_str()])
                .bytes()
                .await
                .unwrap_or_default();
            if let Some(excerpt) = excerpt(&String::from_utf8_lossy(&content)) {
                text.push_str(&format!("\n--- {} ---\n{excerpt}", name.shown()));
            }
        }
        text
    }
}

fn read_merge(bytes: &[u8]) -> Result<Combined, Trouble> {
    let mut parts = bytes
        .split(|byte| *byte == 0)
        .map(|part| String::from_utf8_lossy(part).into_owned());
    let tree = parts
        .next()
        .filter(|tree| tree.len() >= 40 && tree.chars().all(|c| c.is_ascii_hexdigit()))
        .ok_or_else(|| Trouble("git merge-tree gave an answer Plif cannot read".to_owned()))?;
    let raw: Vec<&[u8]> = bytes.split(|byte| *byte == 0).skip(1).collect();
    let end = raw
        .iter()
        .position(|part| part.is_empty())
        .unwrap_or(raw.len());
    let conflicts = raw[..end]
        .iter()
        .flat_map(|name| Name::list(name))
        .collect();
    let mut notes = Vec::new();
    let mut parts = parts.skip(end + 1);
    while let Some(count) = parts.next().and_then(|count| count.parse::<usize>().ok()) {
        let mut message = parts.by_ref().skip(count);
        let kind = message.next().unwrap_or_default();
        let text = message.next().unwrap_or_default();
        if kind.starts_with("CONFLICT") {
            notes.push(text.trim().to_owned());
        }
    }
    Ok(Combined {
        tree,
        conflicts,
        notes,
    })
}

fn excerpt(content: &str) -> Option<String> {
    let lines: Vec<&str> = content.lines().collect();
    let mut wanted = BTreeSet::new();
    let mut open = None;
    for (at, line) in lines.iter().enumerate() {
        if line.starts_with("<<<<<<< ") {
            open = Some(at);
        } else if line.starts_with(">>>>>>> ")
            && let Some(start) = open.take()
        {
            wanted.extend(start.saturating_sub(AROUND)..=(at + AROUND).min(lines.len() - 1));
        }
    }
    let mut text = String::new();
    let mut last = None;
    for at in &wanted {
        if text.len() >= EXCERPT_BYTES {
            text.push_str("[more conflicts below]\n");
            break;
        }
        if last.is_some_and(|last| last + 1 != *at) {
            text.push_str("...\n");
        }
        text.push_str(&format!("{}: {}\n", at + 1, lines[*at]));
        last = Some(*at);
    }
    (!text.is_empty()).then_some(text)
}

fn in_the_way(root: &Path, changes: &[Written]) -> Vec<String> {
    let known: BTreeMap<PathBuf, char> = changes
        .iter()
        .map(|change| (root.join(change.name.path()), change.status))
        .collect();
    let goes = |path: &Path| known.get(path) == Some(&'D');
    let mut blocked = BTreeSet::new();
    for (path, _) in known.iter().filter(|(_, status)| **status != 'D') {
        // (HotFix) | fixing the path separator on Windows.
        let shown = |path: &Path| {
            path.strip_prefix(root)
                .unwrap_or(path)
                .to_string_lossy()
                .replace(std::path::MAIN_SEPARATOR, "/")
        };
        for parent in path
            .ancestors()
            .skip(1)
            .take_while(|parent| *parent != root)
        {
            let is_file = parent
                .symlink_metadata()
                .is_ok_and(|parent| !parent.is_dir());
            if is_file && !goes(parent) {
                blocked.insert(shown(parent));
            }
        }
        let Ok(there) = path.symlink_metadata() else {
            continue;
        };
        if there.is_dir() {
            let mut inside = Vec::new();
            files_under(path, &mut inside);
            blocked.extend(
                inside
                    .iter()
                    .filter(|file| !goes(file))
                    .map(|file| shown(file)),
            );
        } else if known.get(path) == Some(&'A') {
            blocked.insert(shown(path));
        }
        if blocked.len() >= LISTED {
            break;
        }
    }
    blocked.into_iter().collect()
}

fn files_under(folder: &Path, found: &mut Vec<PathBuf>) {
    for entry in std::fs::read_dir(folder).into_iter().flatten().flatten() {
        if found.len() > LISTED * 100 {
            return;
        }
        if entry.file_type().is_ok_and(|kind| kind.is_dir()) {
            files_under(&entry.path(), found);
        } else {
            found.push(entry.path());
        }
    }
}

#[cfg(test)]
#[path = "merge_tests.rs"]
mod tests;
