use std::sync::Arc;

use plif_core::Conversation;
use serde_json::{Value, json};

use crate::chats::{Chats, Record};
use crate::contract::{ImageInput, PlifEvent};

pub(crate) struct Journal {
    chats: Arc<Chats>,
    project: String,
    chat: String,
    record: Record,
    dirty: bool,
}

impl Journal {
    pub(crate) fn new(chats: Arc<Chats>, project: String, chat: String, record: Record) -> Self {
        Self {
            chats,
            project,
            chat,
            record,
            dirty: false,
        }
    }

    pub(crate) fn chat(&self) -> &str {
        &self.chat
    }

    pub(crate) fn said(
        &mut self,
        text: &str,
        paths: &[String],
        skills: &[String],
        images: &[ImageInput],
    ) {
        self.record.journal.push(json!({
            "type": "user_message",
            "text": text,
            "paths": paths,
            "skills": skills,
            "images": images,
        }));
        self.dirty = true;
    }

    pub(crate) fn saw(&mut self, event: &PlifEvent) {
        match event {
            PlifEvent::TextDelta { text } => self.append(text),
            PlifEvent::Workflow { workflow } => {
                self.record.journal.retain(|entry| {
                    entry["type"] != "workflow" || entry["workflow"]["id"] != workflow.id.as_str()
                });
                self.push(event);
                self.dirty = true;
            }
            PlifEvent::TurnEnded { outcome, .. } => {
                self.push(&PlifEvent::TurnEnded {
                    outcome: outcome.clone(),
                    armed_monitors: 0,
                });
                self.dirty = true;
            }
            PlifEvent::ToolStarted { .. }
            | PlifEvent::ToolFinished { .. }
            | PlifEvent::Notice { .. }
            | PlifEvent::Warning { .. }
            | PlifEvent::Compacted { .. }
            | PlifEvent::Usage { .. }
            | PlifEvent::SideUsage { .. } => self.push(event),
            _ => {}
        }
    }

    pub(crate) fn keep(&mut self, conversation: &Conversation) {
        if let Ok(value) = serde_json::to_value(conversation) {
            self.record.conversation = value;
        }
    }

    pub(crate) fn save(&mut self, secret: &str) -> Result<(), String> {
        let spoken = || {
            self.record
                .journal
                .iter()
                .any(|entry| entry["type"] == "user_message")
        };
        if !self.dirty || !spoken() {
            return Ok(());
        }
        self.chats
            .write(&self.project, &self.chat, &self.record, secret)?;
        self.dirty = false;
        Ok(())
    }

    fn push(&mut self, event: &PlifEvent) {
        if let Ok(value) = serde_json::to_value(event) {
            self.record.journal.push(value);
        }
    }

    fn append(&mut self, delta: &str) {
        if let Some(last) = self.record.journal.last_mut()
            && last["type"] == "text_delta"
            && let Some(Value::String(text)) = last.get_mut("text")
        {
            text.push_str(delta);
            return;
        }
        self.push(&PlifEvent::TextDelta {
            text: delta.to_owned(),
        });
    }
}

#[cfg(test)]
#[path = "journal_tests.rs"]
mod tests;
