use std::borrow::Cow;
use std::ops::Range;

use crossterm::style::Color;
use unicode_segmentation::UnicodeSegmentation;
use unicode_width::UnicodeWidthStr;

const WORD_BREAKS: [char; 13] = [
    '"', '\'', '`', '(', ')', '[', ']', '{', '}', '<', '>', ',', ';',
];

#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub(crate) struct Style {
    pub(crate) fg: Option<Color>,
    pub(crate) bg: Option<Color>,
    pub(crate) bold: bool,
    pub(crate) dim: bool,
    pub(crate) italic: bool,
    pub(crate) underline: bool,
    pub(crate) strike: bool,
}

impl Style {
    pub(crate) fn fg(color: Color) -> Self {
        Self {
            fg: Some(color),
            ..Self::default()
        }
    }

    pub(crate) fn bg(color: Color) -> Self {
        Self {
            bg: Some(color),
            ..Self::default()
        }
    }

    pub(crate) fn bold(mut self) -> Self {
        self.bold = true;
        self
    }

    pub(crate) fn italic(mut self) -> Self {
        self.italic = true;
        self
    }

    pub(crate) fn underline(mut self) -> Self {
        self.underline = true;
        self
    }

    pub(crate) fn strike(mut self) -> Self {
        self.strike = true;
        self
    }

    pub(crate) fn patch(self, other: Style) -> Style {
        Style {
            fg: other.fg.or(self.fg),
            bg: other.bg.or(self.bg),
            bold: self.bold || other.bold,
            dim: self.dim || other.dim,
            italic: self.italic || other.italic,
            underline: self.underline || other.underline,
            strike: self.strike || other.strike,
        }
    }
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) struct Span {
    pub(crate) text: String,
    pub(crate) style: Style,
}

#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub(crate) enum Join {
    #[default]
    Break,
    Space,
    Glue,
    Skip,
}

#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub(crate) struct Line {
    pub(crate) spans: Vec<Span>,
    pub(crate) gutter: usize,
    pub(crate) join: Join,
}

impl Line {
    pub(crate) fn raw(text: &str) -> Self {
        Self::styled(text, Style::default())
    }

    pub(crate) fn styled(text: &str, style: Style) -> Self {
        let mut line = Self::default();
        line.push(text, style);
        line
    }

    pub(crate) fn with(mut self, text: &str, style: Style) -> Self {
        self.push(text, style);
        self
    }

    pub(crate) fn push(&mut self, text: &str, style: Style) {
        self.push_clean(&sanitize(text), style);
    }

    fn push_clean(&mut self, text: &str, style: Style) {
        if text.is_empty() {
            return;
        }
        match self.spans.last_mut() {
            Some(last) if last.style == style => last.text.push_str(text),
            _ => self.spans.push(Span {
                text: text.to_owned(),
                style,
            }),
        }
    }

    pub(crate) fn append(&mut self, other: Line) {
        for span in other.spans {
            match self.spans.last_mut() {
                Some(last) if last.style == span.style => last.text.push_str(&span.text),
                _ => self.spans.push(span),
            }
        }
    }

    pub(crate) fn behind(self, prefix: Line) -> Line {
        let mut line = Line {
            gutter: prefix.width() + self.gutter,
            join: self.join,
            spans: prefix.spans,
        };
        line.append(self);
        line
    }

    fn emptied(&self) -> Line {
        Line {
            spans: Vec::with_capacity(self.spans.len()),
            gutter: self.gutter,
            join: self.join,
        }
    }

    pub(crate) fn decoration(mut self) -> Line {
        self.join = Join::Skip;
        self
    }

    pub(crate) fn width(&self) -> usize {
        self.spans.iter().map(|span| width_of(&span.text)).sum()
    }

    pub(crate) fn text(&self) -> String {
        self.spans.iter().map(|span| span.text.as_str()).collect()
    }

    pub(crate) fn is_blank(&self) -> bool {
        self.spans.iter().all(|span| span.text.trim().is_empty())
    }

    fn trimmed(mut self) -> Line {
        while let Some(last) = self.spans.last_mut() {
            last.text.truncate(last.text.trim_end().len());
            if !last.text.is_empty() {
                break;
            }
            self.spans.pop();
        }
        self
    }

    pub(crate) fn painted(mut self, base: Style) -> Self {
        for span in &mut self.spans {
            span.style = base.patch(span.style);
        }
        self
    }

    pub(crate) fn pad_to(&mut self, width: usize) {
        let current = self.width();
        if current < width {
            self.push_clean(&" ".repeat(width - current), Style::default());
        }
    }

    pub(crate) fn truncate(&self, width: usize) -> Line {
        if self.width() <= width {
            return self.clone();
        }
        let limit = width.saturating_sub(1);
        let mut line = self.emptied();
        for cell in cells(self) {
            if cell.column + cell.width > limit {
                break;
            }
            line.push_clean(cell.text, cell.style);
        }
        if width > 0 {
            let style = line.spans.last().map(|span| span.style).unwrap_or_default();
            line.push_clean("…", style);
        }
        line
    }

    fn selects(&self, cell: &Cell<'_>, columns: &Range<usize>) -> bool {
        cell.column >= self.gutter
            && cell.column < columns.end
            && cell.column + cell.width.max(1) > columns.start
    }

    pub(crate) fn slice(&self, columns: &Range<usize>) -> String {
        cells(self)
            .iter()
            .filter(|cell| self.selects(cell, columns))
            .map(|cell| cell.text)
            .collect()
    }

    pub(crate) fn highlight(&self, columns: &Range<usize>, style: Style) -> Line {
        let mut line = self.emptied();
        for cell in cells(self) {
            let style = if self.selects(&cell, columns) {
                cell.style.patch(style)
            } else {
                cell.style
            };
            line.push_clean(cell.text, style);
        }
        line
    }

    pub(crate) fn word_at(&self, column: usize) -> Option<Range<usize>> {
        let cells = cells(self);
        let inside = |cell: &Cell<'_>| {
            cell.column >= self.gutter && !cell.space && !cell.text.contains(WORD_BREAKS)
        };
        let hit = cells
            .iter()
            .position(|cell| (cell.column..cell.column + cell.width).contains(&column))
            .filter(|&hit| inside(&cells[hit]))?;
        let first = cells[..hit]
            .iter()
            .rposition(|cell| !inside(cell))
            .map_or(0, |index| index + 1);
        let after = cells[hit..]
            .iter()
            .position(|cell| !inside(cell))
            .map_or(cells.len(), |offset| hit + offset);
        let last = &cells[after - 1];
        Some(cells[first].column..last.column + last.width)
    }
}

pub(crate) fn width_of(text: &str) -> usize {
    if text.is_ascii() {
        text.len()
    } else {
        UnicodeWidthStr::width(text)
    }
}

pub(crate) fn sanitize(text: &str) -> Cow<'_, str> {
    if !text.contains(char::is_control) {
        return Cow::Borrowed(text);
    }
    let mut clean = String::with_capacity(text.len());
    for character in text.chars() {
        match character {
            '\t' => clean.push_str("    "),
            character if character.is_control() => {}
            character => clean.push(character),
        }
    }
    Cow::Owned(clean)
}

pub(crate) fn expose_invisible(text: &str) -> String {
    text.chars()
        .map(|character| match character {
            '\u{ad}'
            | '\u{61c}'
            | '\u{180e}'
            | '\u{200b}'..='\u{200f}'
            | '\u{202a}'..='\u{202e}'
            | '\u{2060}'..='\u{206f}'
            | '\u{feff}'
            | '\u{e0000}'..='\u{e007f}' => character.escape_unicode().to_string(),
            visible => visible.to_string(),
        })
        .collect()
}

#[derive(Clone, Copy, PartialEq, Eq)]
pub(crate) struct Cell<'a> {
    pub(crate) text: &'a str,
    pub(crate) style: Style,
    pub(crate) column: usize,
    pub(crate) width: usize,
    space: bool,
}

pub(crate) fn cells(line: &Line) -> Vec<Cell<'_>> {
    let bytes = line.spans.iter().map(|span| span.text.len()).sum();
    let mut cells = Vec::with_capacity(bytes);
    let mut column = 0;
    for span in &line.spans {
        let mut push = |text, width, space| {
            cells.push(Cell {
                text,
                style: span.style,
                column,
                width,
                space,
            });
            column += width;
        };
        if span.text.is_ascii() {
            for (at, byte) in span.text.bytes().enumerate() {
                push(&span.text[at..=at], 1, byte == b' ');
            }
        } else {
            for grapheme in span.text.graphemes(true) {
                let space = grapheme.chars().all(char::is_whitespace);
                push(grapheme, width_of(grapheme), space);
            }
        }
    }
    cells
}

fn line_of(join: Join, cells: &[Cell<'_>]) -> Line {
    let end = cells
        .iter()
        .rposition(|cell| !cell.space)
        .map_or(0, |index| index + 1);
    let mut line = Line {
        join,
        ..Line::default()
    };
    for cell in &cells[..end] {
        line.push_clean(cell.text, cell.style);
    }
    line
}

pub(crate) fn wrap(line: &Line, width: usize) -> Vec<Line> {
    let width = width.max(1);
    if line.width() <= width {
        return vec![line.clone().trimmed()];
    }
    let mut rows: Vec<Line> = Vec::new();
    let mut row: Vec<Cell<'_>> = Vec::new();
    let mut row_width = 0;
    let mut join = Join::Break;
    for cell in cells(line) {
        if cell.space && row.is_empty() && !rows.is_empty() {
            continue;
        }
        if row_width + cell.width <= width {
            row_width += cell.width;
            row.push(cell);
            continue;
        }
        if cell.space {
            rows.push(line_of(join, &row));
            row.clear();
            row_width = 0;
            join = Join::Space;
            continue;
        }
        let breakable = row
            .iter()
            .rposition(|candidate| candidate.space)
            .filter(|&at| row[..at].iter().any(|candidate| !candidate.space));
        if let Some(at) = breakable {
            let tail = row.split_off(at + 1);
            rows.push(line_of(join, &row));
            row_width = tail.iter().map(|candidate| candidate.width).sum();
            row = tail;
            join = Join::Space;
        }
        if row_width + cell.width > width && !row.is_empty() {
            rows.push(line_of(join, &row));
            row.clear();
            row_width = 0;
            join = Join::Glue;
        }
        row_width += cell.width;
        row.push(cell);
    }
    if !row.is_empty() || rows.is_empty() {
        rows.push(line_of(join, &row));
    }
    rows
}

pub(crate) fn wrap_hard(line: &Line, width: usize) -> Vec<Line> {
    let width = width.max(1);
    if line.width() <= width {
        return vec![line.clone()];
    }
    let mut rows = vec![Line::default()];
    let mut row_width = 0;
    for cell in cells(line) {
        if row_width + cell.width > width && row_width > 0 {
            rows.push(Line {
                join: Join::Glue,
                ..Line::default()
            });
            row_width = 0;
        }
        row_width += cell.width;
        if let Some(current) = rows.last_mut() {
            current.push_clean(cell.text, cell.style);
        }
    }
    rows
}

#[cfg(test)]
#[path = "text_tests.rs"]
mod tests;
