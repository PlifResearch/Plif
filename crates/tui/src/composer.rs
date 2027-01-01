use crossterm::event::{KeyCode, KeyEvent, KeyModifiers};
use unicode_segmentation::UnicodeSegmentation;

use crate::input::typed;
use crate::mentions::Mention;
use crate::text::{Line, Style, sanitize, width_of};
use crate::theme;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum Attachment {
    Content { id: usize, lines: usize },
    Image { id: usize },
}

impl Attachment {
    pub(crate) fn label(self) -> String {
        match self {
            Attachment::Content { id, lines: 1 } => format!("[ Pasted Content #{id} | 1 Line ]"),
            Attachment::Content { id, lines } => {
                format!("[ Pasted Content #{id} | {lines} Lines ]")
            }
            Attachment::Image { id } => format!("[ Pasted Image #{id} ]"),
        }
    }
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) enum Atom {
    Text(String),
    Attachment(Attachment),
    Mention(Mention),
}

impl Atom {
    fn is_newline(&self) -> bool {
        matches!(self, Atom::Text(text) if text == "\n")
    }

    fn is_space(&self) -> bool {
        matches!(self, Atom::Text(text) if text.chars().all(char::is_whitespace))
    }

    fn display(&self) -> (String, Style) {
        match self {
            Atom::Text(text) => (text.clone(), Style::default()),
            Atom::Attachment(attachment) => (attachment.label(), theme::accent()),
            Atom::Mention(mention) => (mention.label(), theme::accent().bold()),
        }
    }
}

pub(crate) fn plain_text(atoms: &[Atom]) -> String {
    atoms
        .iter()
        .map(|atom| match atom {
            Atom::Text(text) => text.clone(),
            Atom::Attachment(attachment) => attachment.label(),
            Atom::Mention(mention) => mention.label(),
        })
        .collect()
}

struct Layout {
    rows: Vec<Line>,
    positions: Vec<(usize, usize)>,
}

impl Layout {
    fn nearest(&self, row: usize, column: usize) -> Option<usize> {
        self.positions
            .iter()
            .enumerate()
            .filter(|(_, (candidate, _))| *candidate == row)
            .min_by_key(|(_, (_, candidate))| candidate.abs_diff(column))
            .map(|(index, _)| index)
    }
}

#[derive(Debug, Default)]
pub(crate) struct Composer {
    atoms: Vec<Atom>,
    cursor: usize,
    history: Vec<Vec<Atom>>,
    recall: Option<usize>,
    draft: Vec<Atom>,
    column: Option<usize>,
    width: usize,
    scroll: usize,
}

impl Composer {
    pub(crate) fn is_empty(&self) -> bool {
        self.atoms.is_empty()
    }

    pub(crate) fn is_blank(&self) -> bool {
        self.atoms.iter().all(Atom::is_space)
    }

    pub(crate) fn atoms(&self) -> &[Atom] {
        &self.atoms
    }

    pub(crate) fn cursor(&self) -> usize {
        self.cursor
    }

    pub(crate) fn text(&self) -> String {
        plain_text(&self.atoms)
    }

    pub(crate) fn slash_query(&self) -> Option<String> {
        let text = match self.atoms.first() {
            Some(Atom::Text(first)) if first == "/" => self.text(),
            _ => return None,
        };
        let plain = self.atoms.iter().all(|atom| matches!(atom, Atom::Text(_)));
        (plain && !text.chars().any(char::is_whitespace)).then_some(text)
    }

    pub(crate) fn mention_query(&self) -> Option<String> {
        let word = &self.atoms[self.word_start()..self.cursor];
        if !matches!(word.first(), Some(Atom::Text(s)) if s == "@")
            || word
                .iter()
                .any(|a| !matches!(a, Atom::Text(_)) || a.is_space())
        {
            return None;
        }
        Some(plain_text(&word[1..]))
    }

    pub(crate) fn complete_mention(&mut self, mention: Mention) {
        if self.mention_query().is_none() {
            return;
        }
        let start = self.word_start();
        let end = self.cursor
            + self.atoms[self.cursor..]
                .iter()
                .take_while(|a| matches!(a, Atom::Text(_)) && !a.is_space())
                .count();
        self.atoms.splice(start..end, [Atom::Mention(mention)]);
        self.cursor = start + 1;
        self.edited();
        if self.cursor == self.atoms.len() {
            self.insert_str(" ");
        } else if self.atoms[self.cursor].is_space() {
            self.right();
        }
    }

    pub(crate) fn set_text(&mut self, text: &str) {
        self.atoms.clear();
        self.cursor = 0;
        self.insert_str(text);
    }

    pub(crate) fn clear(&mut self) {
        self.atoms.clear();
        self.cursor = 0;
        self.recall = None;
        self.column = None;
        self.scroll = 0;
    }

    pub(crate) fn take(&mut self) -> Vec<Atom> {
        let atoms = std::mem::take(&mut self.atoms);
        if self.history.last() != Some(&atoms) {
            self.history.push(atoms.clone());
        }
        self.clear();
        atoms
    }

    pub(crate) fn restore(&mut self, messages: impl IntoIterator<Item = Vec<Atom>>) {
        let mut atoms: Vec<Atom> = Vec::new();
        for message in messages {
            if !atoms.is_empty() {
                atoms.push(Atom::Text("\n".to_owned()));
            }
            atoms.extend(message);
        }
        if atoms.is_empty() {
            return;
        }
        if !self.atoms.is_empty() {
            atoms.push(Atom::Text("\n".to_owned()));
        }
        atoms.append(&mut self.atoms);
        self.atoms = atoms;
        self.cursor = self.atoms.len();
        self.edited();
    }

    pub(crate) fn insert_str(&mut self, text: &str) {
        let text = text.replace("\r\n", "\n").replace('\r', "\n");
        let mut inserted = Vec::new();
        for (index, line) in text.split('\n').enumerate() {
            if index > 0 {
                inserted.push(Atom::Text("\n".to_owned()));
            }
            let clean = sanitize(line);
            inserted.extend(
                clean
                    .graphemes(true)
                    .map(|grapheme| Atom::Text(grapheme.to_owned())),
            );
        }
        self.insert_atoms(inserted);
    }

    pub(crate) fn insert_char(&mut self, character: char) {
        self.insert_str(character.encode_utf8(&mut [0; 4]));
    }

    pub(crate) fn insert_attachment(&mut self, attachment: Attachment) {
        self.insert_atoms(vec![Atom::Attachment(attachment)]);
    }

    fn insert_atoms(&mut self, atoms: Vec<Atom>) {
        let count = atoms.len();
        self.atoms.splice(self.cursor..self.cursor, atoms);
        self.cursor += count;
        self.edited();
    }

    fn edited(&mut self) {
        self.recall = None;
        self.column = None;
    }

    pub(crate) fn backspace(&mut self) {
        if self.cursor > 0 {
            self.cursor -= 1;
            self.atoms.remove(self.cursor);
            self.edited();
        }
    }

    pub(crate) fn delete(&mut self) {
        if self.cursor < self.atoms.len() {
            self.atoms.remove(self.cursor);
            self.edited();
        }
    }

    pub(crate) fn edit_key(&mut self, key: &KeyEvent) -> bool {
        if let Some(character) = typed(key) {
            self.insert_char(character);
            return true;
        }
        let control = key.modifiers.contains(KeyModifiers::CONTROL);
        let alt = key.modifiers.contains(KeyModifiers::ALT);
        match key.code {
            KeyCode::Backspace if control || alt => self.delete_word_back(),
            KeyCode::Backspace => self.backspace(),
            KeyCode::Delete => self.delete(),
            KeyCode::Left if control || alt => self.word_left(),
            KeyCode::Right if control || alt => self.word_right(),
            KeyCode::Left => self.left(),
            KeyCode::Right => self.right(),
            KeyCode::Home => self.home(),
            KeyCode::End => self.end(),
            KeyCode::Char('a') if control => self.home(),
            KeyCode::Char('e') if control => self.end(),
            KeyCode::Char('b') if control => self.left(),
            KeyCode::Char('f') if control => self.right(),
            KeyCode::Char('b') if alt => self.word_left(),
            KeyCode::Char('f') if alt => self.word_right(),
            KeyCode::Char('h') if control => self.backspace(),
            KeyCode::Char('d') if control => self.delete(),
            KeyCode::Char('w') if control => self.delete_word_back(),
            KeyCode::Char('u') if control => self.delete_to_line_start(),
            KeyCode::Char('k') if control => self.delete_to_line_end(),
            _ => return false,
        }
        true
    }

    pub(crate) fn left(&mut self) {
        self.cursor = self.cursor.saturating_sub(1);
        self.column = None;
    }

    pub(crate) fn right(&mut self) {
        self.cursor = (self.cursor + 1).min(self.atoms.len());
        self.column = None;
    }

    fn word_start(&self) -> usize {
        let mut index = self.cursor;
        while index > 0 && self.atoms[index - 1].is_space() {
            index -= 1;
        }
        while index > 0 && !self.atoms[index - 1].is_space() {
            index -= 1;
        }
        index
    }

    fn word_end(&self) -> usize {
        let mut index = self.cursor;
        while index < self.atoms.len() && self.atoms[index].is_space() {
            index += 1;
        }
        while index < self.atoms.len() && !self.atoms[index].is_space() {
            index += 1;
        }
        index
    }

    pub(crate) fn word_left(&mut self) {
        self.cursor = self.word_start();
        self.column = None;
    }

    pub(crate) fn word_right(&mut self) {
        self.cursor = self.word_end();
        self.column = None;
    }

    pub(crate) fn delete_word_back(&mut self) {
        let start = self.word_start();
        self.atoms.drain(start..self.cursor);
        self.cursor = start;
        self.edited();
    }

    fn line_start(&self) -> usize {
        self.atoms[..self.cursor]
            .iter()
            .rposition(Atom::is_newline)
            .map_or(0, |index| index + 1)
    }

    fn line_end(&self) -> usize {
        self.atoms[self.cursor..]
            .iter()
            .position(Atom::is_newline)
            .map_or(self.atoms.len(), |offset| self.cursor + offset)
    }

    pub(crate) fn home(&mut self) {
        self.cursor = self.line_start();
        self.column = None;
    }

    pub(crate) fn end(&mut self) {
        self.cursor = self.line_end();
        self.column = None;
    }

    pub(crate) fn delete_to_line_start(&mut self) {
        let start = self.line_start();
        self.atoms.drain(start..self.cursor);
        self.cursor = start;
        self.edited();
    }

    pub(crate) fn delete_to_line_end(&mut self) {
        let end = self.line_end();
        self.atoms.drain(self.cursor..end);
        self.edited();
    }

    pub(crate) fn up(&mut self) {
        if !self.move_row(-1) {
            self.recall_older();
        }
    }

    pub(crate) fn down(&mut self) {
        if !self.move_row(1) {
            self.recall_newer();
        }
    }

    fn move_row(&mut self, step: isize) -> bool {
        let layout = self.layout(self.width.max(1));
        let (row, column) = layout.positions[self.cursor];
        let Some(target) = row
            .checked_add_signed(step)
            .filter(|&target| target < layout.rows.len())
        else {
            return false;
        };
        let wanted = *self.column.get_or_insert(column);
        if let Some(index) = layout.nearest(target, wanted) {
            self.cursor = index;
        }
        true
    }

    pub(crate) fn place(&mut self, row: usize, column: usize) {
        let layout = self.layout(self.width.max(1));
        let row = (row + self.scroll).min(layout.rows.len() - 1);
        if let Some(index) = layout.nearest(row, column) {
            self.cursor = index;
            self.column = None;
        }
    }

    fn recall_older(&mut self) {
        let index = match self.recall {
            Some(0) => return,
            Some(index) => index - 1,
            None if self.history.is_empty() => return,
            None => {
                self.draft = self.atoms.clone();
                self.history.len() - 1
            }
        };
        self.show_recalled(index);
    }

    fn recall_newer(&mut self) {
        let Some(index) = self.recall else {
            return;
        };
        if index + 1 < self.history.len() {
            self.show_recalled(index + 1);
        } else {
            self.atoms = std::mem::take(&mut self.draft);
            self.cursor = self.atoms.len();
            self.recall = None;
        }
    }

    fn show_recalled(&mut self, index: usize) {
        self.atoms = self.history[index].clone();
        self.cursor = self.atoms.len();
        self.recall = Some(index);
        self.column = None;
    }

    fn layout(&self, width: usize) -> Layout {
        let mut rows = vec![Line::default()];
        let mut positions = Vec::with_capacity(self.atoms.len() + 1);
        let mut used = 0;
        for atom in &self.atoms {
            if atom.is_newline() {
                positions.push((rows.len() - 1, used));
                rows.push(Line::default());
                used = 0;
                continue;
            }
            let (text, style) = atom.display();
            let cells = width_of(&text);
            if used > 0 && used + cells > width {
                rows.push(Line::default());
                used = 0;
            }
            positions.push((rows.len() - 1, used));
            if let Some(row) = rows.last_mut() {
                row.push(&text, style);
            }
            used += cells;
        }
        if used >= width {
            rows.push(Line::default());
            used = 0;
        }
        positions.push((rows.len() - 1, used));
        Layout { rows, positions }
    }

    pub(crate) fn view(
        &mut self,
        width: usize,
        max_rows: usize,
        placeholder: &str,
    ) -> (Vec<Line>, (usize, usize)) {
        self.width = width.max(1);
        let max_rows = max_rows.max(1);
        if self.atoms.is_empty() {
            return (vec![Line::styled(placeholder, theme::muted())], (0, 0));
        }
        let layout = self.layout(self.width);
        let (row, column) = layout.positions[self.cursor];
        if row < self.scroll {
            self.scroll = row;
        } else if row >= self.scroll + max_rows {
            self.scroll = row + 1 - max_rows;
        }
        self.scroll = self.scroll.min(layout.rows.len().saturating_sub(max_rows));
        let visible = layout
            .rows
            .into_iter()
            .skip(self.scroll)
            .take(max_rows)
            .collect();
        (visible, (row - self.scroll, column))
    }
}

#[cfg(test)]
#[path = "composer_tests.rs"]
mod tests;
