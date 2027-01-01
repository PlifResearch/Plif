use std::io::Write;
use std::sync::Arc;

use plif_config::{Config, resolve_api_key};
use plif_provider::check_key;

use super::{App, Message, Screen};
use crate::onboarding::{Outcome, Setup};
use crate::transcript::NoteKind;

impl<W: Write> App<W> {
    pub(super) fn open_setup(
        &mut self,
        existing: Option<Config>,
        cancellable: bool,
        note: Option<(NoteKind, String)>,
    ) {
        let mut setup = Setup::new(existing, self.store.location(), cancellable);
        if let Some((kind, text)) = note {
            setup = setup.with_message(kind, text);
        }
        self.found_key = None;
        self.transcript.clear_selection();
        self.screen = Screen::Setup(Box::new(setup));
    }

    pub(super) fn leave_setup(&mut self) {
        self.screen = if self.chatted {
            Screen::Chat
        } else {
            Screen::Home
        };
    }

    pub(super) fn on_outcome(&mut self, outcome: Outcome) {
        match outcome {
            Outcome::Stay => {}
            Outcome::Cancel => self.leave_setup(),
            Outcome::Lookup(config) => {
                let messages = self.messages.clone();
                let store = Arc::clone(&self.store);
                tokio::task::spawn_blocking(move || {
                    let found = resolve_api_key(&config, store.as_ref())
                        .map_err(|error| format!("{error:#}"));
                    let _ = messages.send(Message::KeyFound(found));
                });
            }
            Outcome::Check { id, base_url, key } => {
                let messages = self.messages.clone();
                tokio::spawn(async move {
                    let result = check_key(&base_url, &key).await;
                    let _ = messages.send(Message::KeyChecked { id, result });
                });
            }
            Outcome::Finish {
                config,
                new_key,
                note,
            } => {
                let messages = self.messages.clone();
                let store = Arc::clone(&self.store);
                let home = self.home.clone();
                tokio::task::spawn_blocking(move || {
                    let mut notes: Vec<(NoteKind, String)> = note.into_iter().collect();
                    if let Some(key) = &new_key
                        && let Err(error) = store.set(&config.key_account(), key)
                    {
                        notes.push((
                            NoteKind::Warning,
                            format!("The API key was not saved and works only in this session: {error:#}"),
                        ));
                    }
                    if let Err(error) = home.save_config(&config) {
                        notes.push((
                            NoteKind::Warning,
                            format!("The settings were not saved: {error:#}"),
                        ));
                    }
                    let _ = messages.send(Message::Saved {
                        config: Box::new(config),
                        new_key,
                        notes,
                    });
                });
            }
        }
    }

    pub(super) fn on_saved(
        &mut self,
        config: Config,
        new_key: Option<String>,
        notes: Vec<(NoteKind, String)>,
    ) {
        let key = new_key
            .or_else(|| self.found_key.take().map(|found| found.value))
            .or_else(|| {
                if config.provider == self.config.provider
                    && config.base_url() == self.config.base_url()
                {
                    self.key.clone()
                } else {
                    None
                }
            });
        let model = config.model.clone();
        let started = match key {
            Some(key) => {
                self.model_override = None;
                self.start_session(config, key)
            }
            None => Err(anyhow::anyhow!("no API key is saved for this provider")),
        };
        if let Err(error) = started {
            if let Screen::Setup(setup) = &mut self.screen {
                setup.save_failed(format!("{error:#}"));
            }
            return;
        }
        if self.chatted {
            self.transcript.note(
                NoteKind::Notice,
                format!("Now using {model} in a new conversation."),
            );
        }
        for (kind, text) in notes {
            self.transcript.note(kind, text);
        }
        self.leave_setup();
    }
}
