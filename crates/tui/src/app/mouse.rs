use std::io::Write;
use std::sync::Arc;
use std::time::{Duration, Instant};

use crossterm::event::{KeyCode, KeyEvent, KeyModifiers, MouseButton, MouseEvent, MouseEventKind};

use super::{App, Message, Screen};
use crate::transcript::NoteKind;

const DOUBLE_CLICK: Duration = Duration::from_millis(450);
const EDGE_SCROLL_INTERVAL: Duration = Duration::from_millis(40);

#[derive(Default)]
pub(super) struct Areas {
    pub(super) conversation: usize,
    pub(super) composer: Option<ComposerArea>,
}

pub(super) struct ComposerArea {
    pub(super) row: usize,
    pub(super) column: usize,
    pub(super) rows: usize,
}

#[derive(Default)]
pub(super) struct Pointer {
    pressed: Option<(Instant, usize, usize)>,
    drag: Option<Drag>,
}

struct Drag {
    from: usize,
    row: usize,
    column: usize,
    scroll_at: Option<Instant>,
}

impl Pointer {
    pub(super) fn wakes_at(&self) -> Option<Instant> {
        self.drag.as_ref().and_then(|drag| drag.scroll_at)
    }
}

impl<W: Write> App<W> {
    pub(super) fn on_scroll(&mut self, lines: isize) {
        if let Screen::Setup(setup) = &mut self.screen {
            let code = if lines < 0 {
                KeyCode::Up
            } else {
                KeyCode::Down
            };
            setup.key(&KeyEvent::new(code, KeyModifiers::NONE));
            return;
        }
        self.transcript.scroll(lines);
        self.follow_drag();
    }

    pub(super) fn on_mouse(&mut self, mouse: MouseEvent) {
        let (row, column) = (usize::from(mouse.row), usize::from(mouse.column));
        match mouse.kind {
            MouseEventKind::Down(MouseButton::Right) => self.on_right_click(),
            MouseEventKind::Down(_) => self.on_press(row, column),
            MouseEventKind::Drag(_) => self.on_drag(row, column),
            MouseEventKind::Up(_) => self.on_release(),
            _ => {}
        }
    }

    fn on_press(&mut self, row: usize, column: usize) {
        self.pointer.drag = None;
        self.transcript.clear_selection();
        if let Some(area) = &self.areas.composer
            && (area.row..area.row + area.rows).contains(&row)
        {
            self.composer
                .place(row - area.row, column.saturating_sub(area.column));
            self.sync_popup();
            return;
        }
        if !matches!(self.screen, Screen::Chat) || row >= self.areas.conversation {
            return;
        }
        let now = Instant::now();
        let again = self.pointer.pressed.take().is_some_and(|(at, r, c)| {
            (r, c) == (row, column) && now.duration_since(at) <= DOUBLE_CLICK
        });
        if again {
            self.transcript.press_word(row, column);
        } else {
            self.transcript.press(row, column);
            self.pointer.pressed = Some((now, row, column));
        }
        self.pointer.drag = Some(Drag {
            from: row,
            row,
            column,
            scroll_at: None,
        });
    }

    fn on_drag(&mut self, row: usize, column: usize) {
        let below = row >= self.areas.conversation;
        let Some(drag) = &mut self.pointer.drag else {
            return;
        };
        let at_edge = below || (row == 0 && drag.from != 0);
        (drag.row, drag.column) = (row, column);
        drag.scroll_at = at_edge.then(|| {
            drag.scroll_at
                .unwrap_or_else(|| Instant::now() + EDGE_SCROLL_INTERVAL)
        });
        self.follow_drag();
    }

    fn follow_drag(&mut self) {
        if let Some(drag) = &self.pointer.drag {
            let last = self.areas.conversation.saturating_sub(1);
            self.transcript.drag(drag.row.min(last), drag.column);
        }
    }

    pub(super) fn scroll_at_the_edge(&mut self, now: Instant) {
        let Some(drag) = &mut self.pointer.drag else {
            return;
        };
        if drag.scroll_at.is_some_and(|at| at <= now) {
            drag.scroll_at = Some(now + EDGE_SCROLL_INTERVAL);
            let step = if drag.row == 0 { -1 } else { 1 };
            self.transcript.scroll(step);
            self.follow_drag();
        }
    }

    fn on_release(&mut self) {
        if self.pointer.drag.take().is_some() {
            self.copy_selection();
        }
    }

    fn on_right_click(&mut self) {
        if self.copy_selection() {
            self.transcript.clear_selection();
        } else {
            self.read_clipboard(false);
        }
    }

    pub(super) fn copy_selection(&mut self) -> bool {
        let Some(text) = self.transcript.selected_text() else {
            return false;
        };
        let clipboard = Arc::clone(&self.clipboard);
        let messages = self.messages.clone();
        tokio::task::spawn_blocking(move || {
            let refused = clipboard.write(&text).is_err().then_some(text);
            let _ = messages.send(Message::Copied { refused });
        });
        true
    }

    pub(super) fn on_copied(&mut self, refused: Option<String>) {
        if let Some(text) = refused
            && let Err(error) = self.renderer.copy(&text)
        {
            self.flash(NoteKind::Error, format!("Could not copy: {error}"));
            return;
        }
        self.flash(NoteKind::Notice, "Copied.");
    }
}
