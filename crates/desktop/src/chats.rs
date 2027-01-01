use std::io::Write;
use std::path::{Path, PathBuf};
use std::sync::{Mutex, MutexGuard, PoisonError};
use std::time::{SystemTime, UNIX_EPOCH};

use serde::{Deserialize, Serialize};
use serde_json::Value;

use crate::contract::ChatInfo;
use crate::messages;

const TITLE_CHARS: usize = 48;
const REDACTABLE_SECRET: usize = 8;

#[derive(Serialize, Deserialize)]
struct Info {
    id: String,
    project: String,
    title: String,
    updated_ms: u64,
}

#[derive(Default, Serialize, Deserialize)]
pub(crate) struct Record {
    pub conversation: Value,
    pub journal: Vec<Value>,
}

pub(crate) struct Chats {
    dir: PathBuf,
    writing: Mutex<()>,
}

impl Chats {
    pub(crate) fn new(dir: PathBuf) -> Self {
        Self {
            dir,
            writing: Mutex::default(),
        }
    }

    pub(crate) fn dir(&self) -> &Path {
        &self.dir
    }

    pub(crate) fn list(&self) -> Vec<(String, ChatInfo)> {
        let mut chats: Vec<_> = self
            .infos()
            .into_iter()
            .map(|info| {
                let chat = ChatInfo {
                    id: info.id,
                    title: info.title,
                    updated_ms: info.updated_ms,
                };
                (info.project, chat)
            })
            .collect();
        chats.sort_by_key(|(_, chat)| std::cmp::Reverse(chat.updated_ms));
        chats
    }

    pub(crate) fn read(&self, project: &str, id: &str) -> Result<Record, String> {
        self.info(project, id)?;
        std::fs::read(self.file(id, "json"))
            .ok()
            .and_then(|bytes| serde_json::from_slice(&bytes).ok())
            .ok_or_else(|| messages::CHAT_UNREADABLE.to_owned())
    }

    pub(crate) fn write(
        &self,
        project: &str,
        id: &str,
        record: &Record,
        secret: &str,
    ) -> Result<(), String> {
        let _guard = self.lock();
        let title = self
            .info(project, id)
            .map_or_else(|_| title_of(&record.journal), |info| info.title);
        let updated_ms = SystemTime::now()
            .duration_since(UNIX_EPOCH)
            .map(|elapsed| u64::try_from(elapsed.as_millis()).unwrap_or(u64::MAX))
            .unwrap_or_default();
        let info = Info {
            id: id.to_owned(),
            project: project.to_owned(),
            title,
            updated_ms,
        };
        self.prepare().map_err(unsaved)?;
        self.save(&self.file(id, "json"), record, secret)
            .and_then(|()| self.save(&self.file(id, "info"), &info, secret))
            .map_err(unsaved)
    }

    pub(crate) fn rename(&self, project: &str, id: &str, title: &str) -> Result<(), String> {
        let title = title.trim();
        if title.is_empty() {
            return Err(messages::EMPTY_TITLE.to_owned());
        }
        let _guard = self.lock();
        let mut info = self.info(project, id)?;
        info.title = title
            .chars()
            .filter(|c| !c.is_control())
            .take(200)
            .collect();
        self.save(&self.file(id, "info"), &info, "")
            .map_err(unsaved)
    }

    pub(crate) fn delete(&self, project: &str, id: &str) -> Result<(), String> {
        let _guard = self.lock();
        self.info(project, id)?;
        for extension in ["json", "info"] {
            remove(&self.file(id, extension))?;
        }
        Ok(())
    }

    pub(crate) fn delete_all(&self) -> Result<(), String> {
        let _guard = self.lock();
        let Ok(entries) = std::fs::read_dir(&self.dir) else {
            return Ok(());
        };
        for entry in entries.flatten() {
            if entry.file_type().is_ok_and(|kind| !kind.is_dir()) {
                remove(&entry.path())?;
            }
        }
        Ok(())
    }

    fn lock(&self) -> MutexGuard<'_, ()> {
        self.writing.lock().unwrap_or_else(PoisonError::into_inner)
    }

    fn file(&self, id: &str, extension: &str) -> PathBuf {
        self.dir.join(format!("{id}.{extension}"))
    }

    fn info(&self, project: &str, id: &str) -> Result<Info, String> {
        let unknown = || messages::UNKNOWN_CHAT.to_owned();
        if !valid(id) {
            return Err(unknown());
        }
        parse(&self.file(id, "info"))
            .filter(|info| info.id == id && info.project == project)
            .ok_or_else(unknown)
    }

    fn infos(&self) -> Vec<Info> {
        let Ok(entries) = std::fs::read_dir(&self.dir) else {
            return Vec::new();
        };
        entries
            .flatten()
            .map(|entry| entry.path())
            .filter(|path| {
                path.extension()
                    .is_some_and(|extension| extension == "info")
            })
            .filter_map(|path| {
                parse(&path).filter(|info| {
                    valid(&info.id)
                        && path
                            .file_stem()
                            .is_some_and(|stem| stem == info.id.as_str())
                })
            })
            .collect()
    }

    fn prepare(&self) -> std::io::Result<()> {
        std::fs::create_dir_all(&self.dir)?;
        #[cfg(unix)]
        {
            use std::os::unix::fs::PermissionsExt;
            std::fs::set_permissions(&self.dir, std::fs::Permissions::from_mode(0o700))?;
        }
        Ok(())
    }

    fn save(&self, path: &Path, value: &impl Serialize, secret: &str) -> std::io::Result<()> {
        let mut text = serde_json::to_string(value)?;
        if secret.len() >= REDACTABLE_SECRET {
            let quoted = serde_json::to_string(secret)?;
            text = text.replace(quoted.trim_matches('"'), "***");
        }
        let mut file = tempfile::NamedTempFile::new_in(&self.dir)?;
        file.write_all(text.as_bytes())?;
        file.as_file().sync_all()?;
        file.persist(path)?;
        Ok(())
    }
}

fn unsaved(error: std::io::Error) -> String {
    format!("{}: {error}", messages::CHAT_UNSAVED)
}

fn parse(path: &Path) -> Option<Info> {
    serde_json::from_slice(&std::fs::read(path).ok()?).ok()
}

fn remove(path: &Path) -> Result<(), String> {
    match std::fs::remove_file(path) {
        Err(error) if error.kind() != std::io::ErrorKind::NotFound => {
            Err(format!("{}: {error}", messages::CHAT_UNDELETED))
        }
        _ => Ok(()),
    }
}

fn valid(id: &str) -> bool {
    !id.is_empty() && id.len() <= 64 && id.bytes().all(|b| b.is_ascii_hexdigit() || b == b'-')
}

fn title_of(journal: &[Value]) -> String {
    let line = journal
        .iter()
        .filter(|entry| entry["type"] == "user_message")
        .find_map(|entry| entry["text"].as_str()?.trim().lines().next())
        .unwrap_or(messages::UNTITLED_CHAT);
    match line.char_indices().nth(TITLE_CHARS) {
        Some((end, _)) => format!("{}…", line[..end].trim_end()),
        None => line.to_owned(),
    }
}

#[cfg(test)]
#[path = "chats_tests.rs"]
mod tests;
