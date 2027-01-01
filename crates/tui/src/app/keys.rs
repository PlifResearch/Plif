use std::io::Write;
use std::time::{Duration, Instant};

use crossterm::event::{KeyCode, KeyEvent, KeyModifiers};
use plif_protocol::{Op, Permission};

use super::{ANSWER_GUARD, App, Message, Screen};
use crate::commands::{self, Action};
use crate::mentions;
use crate::transcript::NoteKind;

const EXIT_WINDOW: Duration = Duration::from_secs(2);

impl<W: Write> App<W> {
    pub(super) fn on_key(&mut self, key: &KeyEvent) {
        let control = key.modifiers.contains(KeyModifiers::CONTROL);
        let alt = key.modifiers.contains(KeyModifiers::ALT);
        if self.was_meant_for_the_composer(key) {
            return;
        }
        if let Some(dialog) = &mut self.dialog {
            if control && key.code == KeyCode::Char('c') {
                self.dialog = None;
                self.interrupt();
            } else if let Some(reply) = dialog.key(key) {
                if let Some(session) = &self.session {
                    session.replies.send_replace((dialog.id, reply));
                }
                self.dialog = None;
            }
            return;
        }
        if let Some(request) = &mut self.approval {
            match key.code {
                KeyCode::PageDown | KeyCode::Down => {
                    request.scroll = request.scroll.saturating_add(1)
                }
                KeyCode::PageUp | KeyCode::Up => request.scroll = request.scroll.saturating_sub(1),
                KeyCode::Char('y' | 'Y' | 'n' | 'N') | KeyCode::Enter | KeyCode::Esc
                    if !control && !alt =>
                {
                    if let Some(session) = &self.session {
                        let allow = matches!(key.code, KeyCode::Char('y' | 'Y'));
                        session.approvals.send_replace((request.id, allow));
                    }
                    self.approval = None;
                }
                KeyCode::Char('c') if control => {
                    self.approval = None;
                    self.interrupt();
                }
                _ => {}
            }
            return;
        }
        if let Some(menu) = &mut self.menu {
            match key.code {
                KeyCode::Esc => self.menu = None,
                KeyCode::Char('c') if control => self.menu = None,
                KeyCode::Enter => self.choose_setting(),
                _ => {
                    menu.picker.key(key);
                }
            }
            return;
        }
        if control && !alt && key.code == KeyCode::Char('c') {
            self.on_ctrl_c();
            return;
        }
        self.exit_armed = None;
        if control && !alt && key.code == KeyCode::Char('l') {
            self.renderer.invalidate();
            return;
        }
        if control != alt && key.code == KeyCode::Char('v') {
            self.read_clipboard(alt);
            return;
        }
        if let Screen::Setup(setup) = &mut self.screen {
            let outcome = setup.key(key);
            self.on_outcome(outcome);
            return;
        }
        match key.code {
            KeyCode::BackTab => {
                let mode = match self.permission {
                    Permission::Auto => Permission::Plan,
                    Permission::Plan => Permission::ReadOnly,
                    Permission::ReadOnly => Permission::Auto,
                    Permission::Bypass => Permission::Auto,
                };
                return self.set_mode(mode);
            }
            KeyCode::PageUp => return self.transcript.scroll_page(-1),
            KeyCode::PageDown => return self.transcript.scroll_page(1),
            KeyCode::Home if control => return self.transcript.scroll_to_start(),
            KeyCode::End if control => return self.transcript.scroll_to_end(),
            _ => self.transcript.clear_selection(),
        }
        let newline = key.code == KeyCode::Enter
            && key
                .modifiers
                .intersects(KeyModifiers::SHIFT | KeyModifiers::ALT | KeyModifiers::CONTROL);
        if self.popup.is_open() && !newline {
            match key.code {
                KeyCode::Up => return self.popup.previous(),
                KeyCode::Down => return self.popup.next(),
                KeyCode::Esc => return self.popup.dismiss(),
                KeyCode::Tab => {
                    if let Some(command) = self.popup.selected() {
                        self.composer.set_text(if command.action == Action::Goal {
                            "/goal "
                        } else {
                            command.name
                        });
                    }
                    return self.sync_popup();
                }
                KeyCode::Enter => {
                    if let Some(command) = self.popup.selected() {
                        self.composer.take();
                        self.sync_popup();
                        self.run_command(command.action);
                    }
                    return;
                }
                _ => {}
            }
        }
        if self.mentions.open() && !newline {
            match key.code {
                KeyCode::Up => return self.mentions.step(true),
                KeyCode::Down => return self.mentions.step(false),
                KeyCode::Esc => return self.mentions.dismiss(),
                KeyCode::Tab | KeyCode::Enter => {
                    if let Some(mention) = self.mentions.choice() {
                        self.composer.complete_mention(mention);
                        return self.sync_popup();
                    }
                    if key.code == KeyCode::Tab {
                        return;
                    }
                }
                _ => {}
            }
        }
        match key.code {
            KeyCode::Enter if newline => self.composer.insert_str("\n"),
            KeyCode::Char('j') if control && !alt => self.composer.insert_str("\n"),
            KeyCode::Enter => self.submit(),
            KeyCode::Esc => {
                self.interrupt();
            }
            KeyCode::Up => self.composer.up(),
            KeyCode::Down => self.composer.down(),
            KeyCode::Char('d') if control && !alt && self.composer.is_empty() => self.quit = true,
            _ => {
                self.composer.edit_key(key);
            }
        }
        self.sync_popup();
    }

    fn was_meant_for_the_composer(&mut self, key: &KeyEvent) -> bool {
        let leaves = key.code == KeyCode::Esc || key.modifiers.contains(KeyModifiers::CONTROL);
        if (self.dialog.is_none() && self.approval.is_none()) || leaves {
            return false;
        }
        let now = Instant::now();
        let early = now < self.answers_from;
        if early {
            self.answers_from = now + ANSWER_GUARD;
        }
        early
    }

    pub(super) fn sync_popup(&mut self) {
        self.popup.sync(self.composer.slash_query());
        if self.mentions.sync(self.composer.mention_query()) {
            let cwd = self.cwd.clone();
            let home = self.home.clone();
            let messages = self.messages.clone();
            tokio::task::spawn_blocking(move || {
                let _ = messages.send(Message::Index(mentions::index(&cwd, &home)));
            });
        }
    }

    fn on_ctrl_c(&mut self) {
        if let Screen::Setup(setup) = &self.screen {
            if setup.is_cancellable() {
                self.leave_setup();
            } else {
                self.quit = true;
            }
            return;
        }
        if self.copy_selection() {
            self.transcript.clear_selection();
            return;
        }
        if !self.composer.is_empty() {
            self.composer.clear();
            self.sync_popup();
            return;
        }
        if self.interrupt() {
            return;
        }
        if self.exit_armed.is_some() {
            self.quit = true;
        } else {
            self.exit_armed = Some(Instant::now() + EXIT_WINDOW);
        }
    }

    fn interrupt(&mut self) -> bool {
        let at_work = match &self.turn {
            Some(turn) => !turn.interrupting,
            None => self.agents_awaited() > 0,
        };
        let sent = at_work
            && self
                .session
                .as_ref()
                .is_some_and(|session| session.ops.try_send(Op::Interrupt).is_ok());
        if sent {
            match &mut self.turn {
                Some(turn) => turn.interrupting = true,
                None => self.monitors = 0,
            }
        }
        sent
    }

    fn submit(&mut self) {
        if self.composer.is_blank() {
            return;
        }
        let text = self.composer.text().trim().to_owned();
        if let Some(topic) = text.strip_prefix("/help ") {
            self.composer.take();
            if let Some(guide) = plif_core::help::topic(topic.trim()) {
                self.transcript.guide(guide);
                self.show_chat();
            } else {
                self.flash(
                    NoteKind::Warning,
                    format!(
                        "There is no guide or error code called {}. /help lists the guides.",
                        topic.trim()
                    ),
                );
            }
            return;
        }
        if commands::is_command(&text) {
            self.composer.take();
            match commands::find(&text) {
                Some(command) => self.run_command(command.action),
                None => self.flash(
                    NoteKind::Error,
                    format!("Unknown command {text}. Type / to see the list."),
                ),
            }
            return;
        }
        let atoms = self.composer.take();
        if self.turn.is_some() {
            self.queued.push_back(atoms);
        } else {
            self.send(atoms);
        }
    }
}
