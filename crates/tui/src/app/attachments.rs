use std::io::Write;
use std::sync::Arc;

use super::{App, Message, Screen};
use crate::paste;
use crate::transcript::NoteKind;

impl<W: Write> App<W> {
    pub(super) fn on_paste(&mut self, text: &str) {
        if let Some(dialog) = &mut self.dialog {
            dialog.paste(text);
            return;
        }
        if self.approval.is_some() || self.menu.is_some() {
            return;
        }
        let text = paste::normalize(text);
        if let Screen::Setup(setup) = &mut self.screen {
            setup.paste(&text);
            return;
        }
        if paste::needs_placeholder(&text) {
            match self.pastes.add_text(text) {
                Ok(attachment) => self.composer.insert_attachment(attachment),
                Err(error) => self.flash(NoteKind::Error, format!("{error:#}")),
            }
        } else {
            self.composer.insert_str(&text);
        }
        self.sync_popup();
    }

    pub(super) fn attach_image(&mut self, png: &[u8]) {
        if matches!(self.screen, Screen::Setup(_)) {
            return;
        }
        if !self.vision {
            self.flash(
                NoteKind::Warning,
                format!(
                    "{} cannot see images. Pick another model with /model.",
                    self.model
                ),
            );
            return;
        }
        match self.pastes.add_image(png) {
            Ok(attachment) => self.composer.insert_attachment(attachment),
            Err(error) => self.flash(NoteKind::Error, format!("{error:#}")),
        }
        self.sync_popup();
    }

    pub(super) fn read_clipboard(&self, images_only: bool) {
        let messages = self.messages.clone();
        let clipboard = Arc::clone(&self.clipboard);
        tokio::task::spawn_blocking(move || {
            let clip = clipboard
                .read(images_only)
                .map_err(|error| format!("{error:#}"));
            let _ = messages.send(Message::Clipboard(clip));
        });
    }
}
