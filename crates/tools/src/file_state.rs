use std::collections::HashMap;
use std::fs;
use std::path::{Path, PathBuf};
use std::sync::{Mutex, MutexGuard, PoisonError};
use std::time::SystemTime;

use plif_protocol::ErrorCode;
use serde_json::json;

use crate::coverage::Coverage;
use crate::failure::{Failure, call};

#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) enum Staleness {
    NeverRead,
    Changed,
    Unseen { seen: String, first: usize },
    TooLongToSee { line: usize },
}

impl Staleness {
    pub(crate) fn explain(self, display: &str) -> Failure {
        let read = call("read", &[("path", json!(display))]);
        match self {
            Self::NeverRead => Failure::new(
                ErrorCode::FileNotRead,
                format!(
                    "You have not read {display} since this conversation started or was last summarized, so this change would come from memory."
                ),
                format!("{read} first, then make the change from the text it returns."),
            ),
            Self::Changed => Failure::new(
                ErrorCode::FileChanged,
                format!(
                    "{display} changed on disk after you last read it. The user, a formatter or a command wrote to it."
                ),
                format!(
                    "{read} again, keep what you did not write, and redo the change against the current text."
                ),
            ),
            Self::Unseen { seen, first } => Failure::new(
                ErrorCode::FilePartlyRead,
                format!("write replaces all of {display}, and you have seen only {seen}."),
                format!(
                    "Continue with {}, or change just the part you know with update.",
                    call(
                        "read",
                        &[("path", json!(display)), ("offset", json!(first))]
                    )
                ),
            ),
            Self::TooLongToSee { line } => Failure::new(
                ErrorCode::FilePartlyRead,
                format!(
                    "write replaces all of {display}, and line {line} is too long for read to show in full."
                ),
                "Change the part you know with update or apply_patch, which leave the rest of the file as it is.",
            ),
        }
    }
}

type Stamp = (u64, SystemTime);

#[derive(Debug)]
struct Seen {
    hash: blake3::Hash,
    stamp: Option<Stamp>,
    lines: Coverage,
}

#[derive(Debug, Default)]
pub(crate) struct FileState {
    files: Mutex<HashMap<PathBuf, Seen>>,
}

impl FileState {
    pub(crate) fn record(&self, key: PathBuf, bytes: &[u8]) {
        self.store(key, bytes, Coverage::whole());
    }

    pub(crate) fn record_lines(&self, key: PathBuf, bytes: &[u8], lines: Coverage) {
        let hash = blake3::hash(bytes);
        let lines = match self.lock().remove(&key) {
            Some(seen) if seen.hash == hash => seen.lines.with(lines),
            _ => lines,
        };
        self.store(key, bytes, lines);
    }

    pub(crate) fn record_edit(&self, key: PathBuf, bytes: &[u8]) {
        let knew_all = self
            .lock()
            .get(&key)
            .is_none_or(|seen| seen.lines.unseen().is_none());
        let lines = if knew_all {
            Coverage::whole()
        } else {
            Coverage::nothing_of(bytes)
        };
        self.store(key, bytes, lines);
    }

    pub(crate) fn verify(&self, key: &Path, bytes: &[u8]) -> Result<(), Staleness> {
        match self.lock().get(key) {
            None => Err(Staleness::NeverRead),
            Some(seen) if seen.hash == blake3::hash(bytes) => Ok(()),
            Some(_) => Err(Staleness::Changed),
        }
    }

    pub(crate) fn verify_whole(&self, key: &Path, bytes: &[u8]) -> Result<(), Staleness> {
        self.verify(key, bytes)?;
        match self.lock().get(key).and_then(|seen| seen.lines.unseen()) {
            Some(unseen) => Err(unseen),
            None => Ok(()),
        }
    }

    pub(crate) fn renamed(&self, from: &Path, to: PathBuf, bytes: &[u8]) {
        let seen = self.lock().remove(from);
        if let Some(seen) = seen {
            self.lock().insert(to.clone(), seen);
        }
        self.record_edit(to, bytes);
    }

    pub(crate) fn forget(&self, key: &Path) {
        self.lock().remove(key);
    }

    pub(crate) fn forget_all(&self) {
        self.lock().clear();
    }

    pub(crate) fn changed_by_others(&self) -> Vec<PathBuf> {
        let mut changed: Vec<PathBuf> = self
            .lock()
            .iter_mut()
            .filter_map(|(path, seen)| {
                let now = stamp(path);
                if now == seen.stamp {
                    return None;
                }
                seen.stamp = now;
                fs::read(path)
                    .map_or(true, |bytes| blake3::hash(&bytes) != seen.hash)
                    .then(|| path.clone())
            })
            .collect();
        changed.sort();
        changed
    }

    fn store(&self, key: PathBuf, bytes: &[u8], lines: Coverage) {
        let seen = Seen {
            hash: blake3::hash(bytes),
            stamp: stamp(&key),
            lines,
        };
        self.lock().insert(key, seen);
    }

    fn lock(&self) -> MutexGuard<'_, HashMap<PathBuf, Seen>> {
        self.files.lock().unwrap_or_else(PoisonError::into_inner)
    }
}

fn stamp(path: &Path) -> Option<Stamp> {
    let metadata = fs::metadata(path).ok()?;
    Some((metadata.len(), metadata.modified().ok()?))
}

#[cfg(test)]
#[path = "file_state_tests.rs"]
mod tests;
