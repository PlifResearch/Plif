use std::io::ErrorKind;
use std::path::{Path, PathBuf};

use agent_client_protocol::Result;
use agent_client_protocol::v1::schema as acp;
use plif_core::Conversation;
use serde::{Deserialize, Serialize};
use tempfile::NamedTempFile;
use uuid::Uuid;

use crate::internal;
use crate::settings::Defaults;

pub(crate) struct Store {
    dir: PathBuf,
}

#[derive(Deserialize)]
pub(crate) struct History {
    pub conversation: Conversation,
    pub journal: Vec<acp::SessionUpdate>,
}

#[derive(Serialize)]
struct Snapshot<'a> {
    conversation: &'a Conversation,
    journal: &'a [acp::SessionUpdate],
}

impl Store {
    pub fn new(defaults: &Defaults) -> Option<Self> {
        defaults.persist_sessions.then(|| Self {
            dir: defaults.home.config_path().with_file_name("acp"),
        })
    }

    pub fn list(&self) -> Result<Vec<acp::SessionInfo>> {
        let paths = match std::fs::read_dir(&self.dir) {
            Err(e) if e.kind() == ErrorKind::NotFound => return Ok(Vec::new()),
            entries => entries.map_err(internal)?,
        };
        let mut result = Vec::new();
        for entry in paths {
            let entry = entry.map_err(internal)?;
            let path = entry.path();
            if path.extension().is_none_or(|ext| ext != "info")
                || !entry.file_type().map_err(internal)?.is_file()
            {
                continue;
            }
            let Some(id) = path.file_stem().and_then(|s| s.to_str()) else {
                continue;
            };
            if Uuid::parse_str(id).is_err() {
                continue;
            }
            let Ok(info) = serde_json::from_slice::<acp::SessionInfo>(
                &std::fs::read(&path).map_err(internal)?,
            ) else {
                continue;
            };
            if info.session_id.0.as_ref() == id && info.cwd.is_absolute() {
                result.push(info);
            }
        }
        Ok(result)
    }

    pub fn info(&self, info: &acp::SessionInfo) -> Result<()> {
        self.save(&self.dir.join(format!("{}.info", info.session_id)), info)
    }

    pub fn read(&self, id: &acp::SessionId) -> Result<Option<History>> {
        let path = self.dir.join(format!("{id}.json"));
        let file = match std::fs::File::open(path) {
            Err(e) if e.kind() == ErrorKind::NotFound => return Ok(None),
            file => file.map_err(internal)?,
        };
        serde_json::from_reader(std::io::BufReader::new(file))
            .map(Some)
            .map_err(internal)
    }

    pub fn write(
        &self,
        id: &acp::SessionId,
        conversation: &Conversation,
        journal: &[acp::SessionUpdate],
    ) -> Result<()> {
        self.save(
            &self.dir.join(format!("{id}.json")),
            &Snapshot {
                conversation,
                journal,
            },
        )
    }

    fn save(&self, path: &Path, value: &impl Serialize) -> Result<()> {
        std::fs::create_dir_all(&self.dir).map_err(internal)?;
        let mut file = NamedTempFile::new_in(&self.dir).map_err(internal)?;
        {
            use std::io::Write;
            let mut writer = std::io::BufWriter::new(&mut file);
            serde_json::to_writer(&mut writer, value).map_err(internal)?;
            writer.flush().map_err(internal)?;
        }
        file.as_file().sync_all().map_err(internal)?;
        file.persist(path).map_err(internal)?;
        Ok(())
    }

    pub fn delete(&self, id: &acp::SessionId) -> Result<()> {
        for ext in ["json", "info"] {
            let path = self.dir.join(format!("{id}.{ext}"));
            if let Err(e) = std::fs::remove_file(path)
                && e.kind() != ErrorKind::NotFound
            {
                return Err(internal(e));
            }
        }
        Ok(())
    }
}
