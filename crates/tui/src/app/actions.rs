use std::io::Write;

use plif_protocol::{Op, Permission};
use plif_provider::{KeyCheck, check_key};

use super::{App, Message, Screen};
use crate::commands::{self, Action};
use crate::onboarding::Setup;
use crate::transcript::{NoteKind, Transcript};

impl<W: Write> App<W> {
    pub(super) fn run_command(&mut self, action: Action) {
        match action {
            Action::Help => {
                self.transcript.help();
                self.transcript.scroll_to_end();
                self.show_chat();
            }
            Action::Clear => self.new_conversation(),
            Action::Plan => self.set_mode(Permission::Plan),
            Action::Sandbox => {
                if self.turn.is_some() || self.permission != Permission::Auto {
                    return self.flash(
                        NoteKind::Warning,
                        "Choose Auto and end the current turn before changing the sandbox.",
                    );
                }
                let enabled = !self.config.permissions.sandbox;
                if self
                    .session
                    .as_ref()
                    .is_some_and(|s| s.ops.try_send(Op::Sandbox(enabled)).is_ok())
                {
                    self.config.permissions.sandbox = enabled;
                    self.flash(
                        NoteKind::Notice,
                        if enabled {
                            "Sandbox required · Auto shell commands need SRT"
                        } else {
                            "Sandbox off · Auto asks before serious commands"
                        },
                    );
                }
            }
            Action::Provider => self.open_setup(Some(self.config.clone()), true, None),
            Action::Model => {
                let mut config = self.config.clone();
                config.model = self.model.clone();
                if config.provider.models().is_empty()
                    && let (Some(url), Some(key)) =
                        (config.base_url().map(str::to_owned), self.key.clone())
                {
                    let messages = self.messages.clone();
                    tokio::spawn(async move {
                        if let Ok(KeyCheck::Accepted(list)) = check_key(&url, &key).await {
                            let _ = messages.send(Message::Models(list));
                        }
                    });
                }
                self.found_key = None;
                self.screen = Screen::Setup(Box::new(Setup::model(config, self.store.location())));
            }
            Action::Permissions | Action::Effort => {
                if self.turn.is_some() {
                    self.flash(
                        NoteKind::Warning,
                        "Interrupt or finish the current turn before changing settings.",
                    );
                } else {
                    self.menu = Some(commands::Menu::new(
                        action,
                        self.permission,
                        self.config.reasoning_effort.as_deref(),
                    ));
                }
            }
            Action::Goal => {
                self.composer.set_text("/goal ");
                self.sync_popup();
            }
            Action::Compact | Action::UltraReview => {
                self.composer.set_text(if action == Action::Compact {
                    "/compact"
                } else {
                    "/ultrareview"
                });
                let atoms = self.composer.take();
                if self.turn.is_some() {
                    self.queued.push_back(atoms);
                } else {
                    self.send(atoms);
                }
            }
            Action::Exit => self.quit = true,
        }
    }

    pub(crate) fn set_mode(&mut self, mode: Permission) {
        if self.turn.is_some() {
            return self.flash(
                NoteKind::Warning,
                "End the current turn before changing permissions.",
            );
        }
        if self
            .session
            .as_ref()
            .is_none_or(|s| s.ops.try_send(Op::Permission(mode)).is_ok())
        {
            self.permission = mode;
            self.flash(
                NoteKind::Notice,
                format!("Selected {}", commands::mode_name(mode)),
            );
        }
    }

    pub(super) fn choose_setting(&mut self) {
        let Some(menu) = self.menu.take() else { return };
        let Some(value) = menu.picker.choice() else {
            return;
        };
        let op = if menu.action == Action::Permissions {
            let Some(&(mode, ..)) = commands::PERMISSIONS.iter().find(|item| item.1 == value)
            else {
                return;
            };
            Op::Permission(mode)
        } else {
            Op::Effort((value != "default").then(|| value.clone()))
        };
        if !self
            .session
            .as_ref()
            .is_some_and(|s| s.ops.try_send(op.clone()).is_ok())
        {
            return self.flash(NoteKind::Error, "Cannot apply settings. Try /clear.");
        }
        match op {
            Op::Permission(mode) => self.permission = mode,
            Op::Effort(effort) => {
                self.config.reasoning_effort = effort;
                if let Err(error) = self.home.save_config(&self.config) {
                    return self.flash(
                        NoteKind::Warning,
                        format!("Applied for this session only. {error:#}"),
                    );
                }
            }
            _ => return,
        }
        self.flash(NoteKind::Notice, format!("Selected {value}"));
    }

    fn new_conversation(&mut self) {
        let Some(key) = self.key.clone() else {
            self.open_setup(Some(self.config.clone()), true, None);
            return;
        };
        if let Err(error) = self.start_session(self.config.clone(), key) {
            self.flash(NoteKind::Error, format!("{error:#}"));
            return;
        }
        self.transcript = Transcript::default();
        self.revealed_at = None;
        self.chatted = false;
        self.screen = Screen::Home;
    }
}
