use std::path::Path;

use plif_core::Conversation;

use crate::chats::Record;
use crate::contract::{ChatOpened, ChatStorage, PluginList, ProjectInfo};
use crate::engine::Engine;
use crate::{messages, plugins, project};

impl Engine {
    pub(crate) fn list_projects(&self) -> Vec<ProjectInfo> {
        let chats = self.chats.list();
        self.recents
            .list()
            .into_iter()
            .map(|path| ProjectInfo {
                name: Path::new(&path)
                    .file_name()
                    .map_or_else(|| path.clone(), |name| name.to_string_lossy().into_owned()),
                chats: chats
                    .iter()
                    .filter(|(project, _)| *project == path)
                    .map(|(_, chat)| chat.clone())
                    .collect(),
                path,
            })
            .collect()
    }

    pub(crate) fn remove_project(&self, project: &str) {
        self.recents.forget(project);
    }

    pub(crate) async fn open_chat(&self, raw: &str, chat: &str) -> Result<ChatOpened, String> {
        let project = project::open(raw)?;
        let Record {
            conversation,
            journal,
        } = self.chats.read(&project.display().to_string(), chat)?;
        let restored: Conversation = if conversation.is_null() {
            Conversation::default()
        } else {
            serde_json::from_value(conversation.clone())
                .map_err(|_| messages::CHAT_UNREADABLE.to_owned())?
        };
        let history = journal.clone();
        let record = Record {
            conversation,
            journal,
        };
        let session = self
            .launch(project, Some((chat.to_owned(), record, restored)))
            .await?;
        Ok(ChatOpened { session, history })
    }

    pub(crate) fn rename_chat(&self, project: &str, chat: &str, title: &str) -> Result<(), String> {
        self.chats.rename(project, chat, title)
    }

    pub(crate) async fn delete_chat(&self, project: &str, chat: &str) -> Result<(), String> {
        self.close_where(|open| open.chat == chat && open.project == Path::new(project))
            .await;
        self.chats.delete(project, chat)
    }

    pub(crate) async fn delete_all_chats(&self) -> Result<(), String> {
        self.close_where(|_| true).await;
        self.chats.delete_all()
    }

    pub(crate) fn chat_storage(&self) -> ChatStorage {
        let dir = self.chats.dir();
        let location = std::env::home_dir()
            .and_then(|home| dir.strip_prefix(home).ok())
            .map_or_else(
                || dir.display().to_string(),
                |rest| Path::new("~").join(rest).display().to_string(),
            );
        ChatStorage {
            location,
            count: self.chats.list().len(),
        }
    }

    pub(crate) fn list_plugins(&self) -> Result<PluginList, String> {
        Ok(plugins::list(
            &self.home,
            &self.config()?.unwrap_or_default(),
        ))
    }
}
