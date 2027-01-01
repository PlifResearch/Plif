use crossterm::event::{KeyCode, KeyEvent};

use crate::composer::{Atom, Composer};
use crate::input::typed;
use crate::prompt;
use crate::text::{Line, Style, width_of, wrap};
use crate::theme;

const VISIBLE_ITEMS: usize = 8;
const MASK: &str = "•";
const UNMASKED_TAIL: usize = 4;

#[derive(Default)]
pub(crate) struct Field {
    composer: Composer,
    masked: bool,
}

impl Field {
    pub(crate) fn plain(text: &str) -> Self {
        let mut field = Self::default();
        field.insert(text);
        field
    }

    pub(crate) fn masked() -> Self {
        Self {
            masked: true,
            ..Self::default()
        }
    }

    pub(crate) fn value(&self) -> String {
        self.composer.text().trim().to_owned()
    }

    pub(crate) fn insert(&mut self, text: &str) {
        let line: String = text
            .chars()
            .filter(|character| !matches!(character, '\n' | '\r'))
            .collect();
        self.composer.insert_str(&line);
    }

    pub(crate) fn key(&mut self, key: &KeyEvent) -> bool {
        self.composer.edit_key(key)
    }

    pub(crate) fn view(&self, width: usize) -> (Line, usize) {
        let cells: Vec<&str> = self
            .composer
            .atoms()
            .iter()
            .map(|atom| match atom {
                Atom::Text(text) => text.as_str(),
                Atom::Attachment(_) | Atom::Mention(_) => "",
            })
            .collect();
        let shown_tail = if cells.len() >= 2 * UNMASKED_TAIL {
            UNMASKED_TAIL
        } else {
            0
        };
        let count = cells.len();
        let display: Vec<&str> = cells
            .iter()
            .enumerate()
            .map(|(index, cell)| {
                if self.masked && index + shown_tail < count {
                    MASK
                } else {
                    *cell
                }
            })
            .collect();
        let cursor = self.composer.cursor();
        let room = width.max(1);
        let start = (cursor + 1).saturating_sub(room);
        let mut line = Line::default();
        let mut used = 0;
        let mut column = 0;
        for (index, cell) in display.iter().enumerate().skip(start) {
            if index == cursor {
                column = used;
            }
            let cells_wide = width_of(cell);
            if used + cells_wide > room {
                break;
            }
            line.push(cell, Style::default());
            used += cells_wide;
        }
        if cursor >= display.len() {
            column = used;
        }
        (line, column)
    }
}

pub(crate) struct Picker {
    items: Vec<(String, String)>,
    filter: Option<Field>,
    selected: usize,
}

impl Picker {
    pub(crate) fn new(items: Vec<(String, String)>, preselect: Option<&str>) -> Self {
        let filter = (items.len() > VISIBLE_ITEMS || items.is_empty()).then(Field::default);
        let selected = preselect
            .and_then(|id| items.iter().position(|(item, _)| item == id))
            .unwrap_or(0);
        Self {
            items,
            filter,
            selected,
        }
    }

    fn query(&self) -> String {
        self.filter
            .as_ref()
            .map(Field::value)
            .unwrap_or_default()
            .to_lowercase()
    }

    fn matches(&self) -> Vec<&(String, String)> {
        let query = self.query();
        self.items
            .iter()
            .filter(|(id, _)| id.to_lowercase().contains(&query))
            .collect()
    }

    pub(crate) fn filter(&self) -> Option<&Field> {
        self.filter.as_ref()
    }

    pub(crate) fn insert(&mut self, text: &str) {
        if let Some(filter) = self.filter.as_mut() {
            filter.insert(text);
            self.selected = 0;
        }
    }

    pub(crate) fn key(&mut self, key: &KeyEvent) -> bool {
        let count = self.matches().len();
        match key.code {
            KeyCode::Up if count > 0 => self.selected = (self.selected + count - 1) % count,
            KeyCode::Down if count > 0 => self.selected = (self.selected + 1) % count,
            _ => {
                let Some(filter) = self.filter.as_mut() else {
                    return false;
                };
                if !filter.key(key) {
                    return false;
                }
                if typed(key).is_some() || matches!(key.code, KeyCode::Backspace | KeyCode::Delete)
                {
                    self.selected = 0;
                }
            }
        }
        true
    }

    pub(crate) fn choice(&self) -> Option<String> {
        match self.matches().get(self.selected) {
            Some((id, _)) => Some(id.clone()),
            None => self
                .filter
                .as_ref()
                .map(Field::value)
                .filter(|typed| !typed.is_empty()),
        }
    }

    pub(crate) fn lines(&self, width: usize) -> Vec<Line> {
        let matches = self.matches();
        if matches.is_empty() && !self.items.is_empty() {
            return wrap(
                &Line::styled("no match, enter uses what you typed", theme::muted()),
                width,
            );
        }
        let start = (self.selected + 1).saturating_sub(VISIBLE_ITEMS);
        let shown = matches.iter().enumerate().skip(start).take(VISIBLE_ITEMS);
        let name_width = shown
            .clone()
            .map(|(_, (id, _))| width_of(id))
            .max()
            .unwrap_or(0);
        let mut lines: Vec<Line> = shown
            .map(|(index, (id, summary))| {
                prompt::choice(id, summary, index == self.selected, name_width, width)
            })
            .collect();
        let hidden = matches.len().saturating_sub(start + VISIBLE_ITEMS);
        if hidden > 0 {
            lines.push(Line::styled(&format!("  … {hidden} more"), theme::muted()));
        }
        lines
    }
}

#[cfg(test)]
#[path = "fields_tests.rs"]
mod tests;
