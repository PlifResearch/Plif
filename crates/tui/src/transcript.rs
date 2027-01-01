mod tool;

use std::ops::Range;
use std::time::Instant;

use plif_protocol::{FileChange, Part};
use tool::Tool;

use crate::commands;
use crate::markdown;
use crate::text::{Join, Line, Style, width_of, wrap};
use crate::theme;

const INDENT: &str = "  ";
const PROMPT: &str = "› ";
const RIGHT_MARGIN: usize = 2;
const LINE_END: usize = usize::MAX;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum NoteKind {
    Notice,
    Warning,
    Error,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Kind {
    User,
    Reply,
    Tool,
    Note,
}

#[derive(Default)]
struct Reply {
    text: String,
    revealed: usize,
    closed: bool,
    settled: usize,
    settled_lines: usize,
    laid: Option<(usize, bool)>,
}

impl Reply {
    fn push(&mut self, delta: &str) {
        if self.text.is_empty() {
            self.text.push_str(delta.trim_start_matches(['\n', '\r']));
        } else {
            self.text.push_str(delta);
        }
    }

    fn hidden_chars(&self) -> usize {
        self.text[self.revealed..].chars().count()
    }

    fn reveal(&mut self, chars: usize) -> usize {
        let hidden = &self.text[self.revealed..];
        match hidden.char_indices().nth(chars) {
            Some((offset, _)) => {
                self.revealed += offset;
                chars
            }
            None => {
                let count = hidden.chars().count();
                self.revealed = self.text.len();
                count
            }
        }
    }

    fn lay_out(&mut self, width: usize, lines: &mut Vec<Line>, fresh: bool) {
        let width = width.saturating_sub(width_of(INDENT));
        if !fresh {
            lines.clear();
            let settled = markdown::render(&self.text[..self.settled], width);
            append_indented(lines, settled.lines);
            self.settled_lines = lines.len();
            self.laid = None;
        }
        let state = (self.revealed, self.closed);
        if self.laid == Some(state) {
            return;
        }
        lines.truncate(self.settled_lines);
        let growing = markdown::render(&self.text[self.settled..self.revealed], width);
        let first = append_indented(lines, growing.lines);
        if self.closed && self.revealed == self.text.len() {
            self.settled = self.text.len();
            self.settled_lines = lines.len();
        } else if growing.last_line > 0 {
            self.settled += growing.last_block;
            self.settled_lines = first + growing.last_line;
        }
        self.laid = Some(state);
    }
}

fn append_indented(lines: &mut Vec<Line>, rendered: Vec<Line>) -> usize {
    if !lines.is_empty() && !rendered.is_empty() {
        lines.push(Line::default());
    }
    let first = lines.len();
    lines.extend(rendered.into_iter().enumerate().map(|(i, line)| {
        if line.is_blank() {
            Line::default()
        } else if first == 0 && i == 0 {
            line.behind(Line::styled("• ", theme::accent()))
        } else {
            line.behind(Line::raw(INDENT))
        }
    }));
    first
}

enum Content {
    User(String),
    Note(NoteKind, String),
    Help,
    Guide(&'static str),
    Reply(Reply),
    Tool(Tool),
}

struct Cell {
    content: Content,
    lines: Vec<Line>,
    fresh: bool,
}

impl Cell {
    fn new(content: Content) -> Self {
        Self {
            content,
            lines: Vec::new(),
            fresh: false,
        }
    }

    fn kind(&self) -> Kind {
        match self.content {
            Content::User(_) => Kind::User,
            Content::Note(..) | Content::Help | Content::Guide(_) => Kind::Note,
            Content::Reply(_) => Kind::Reply,
            Content::Tool(_) => Kind::Tool,
        }
    }

    fn is_empty(&self) -> bool {
        matches!(&self.content, Content::Reply(reply) if reply.text[..reply.revealed].trim().is_empty())
    }

    fn lay_out(&mut self, width: usize, pulse: Style) {
        match &mut self.content {
            Content::Reply(reply) => reply.lay_out(width, &mut self.lines, self.fresh),
            Content::Tool(tool) if tool.result.is_none() || !self.fresh => {
                self.lines = tool.lines(width, pulse);
            }
            _ if self.fresh => return,
            Content::Tool(_) => {}
            Content::User(text) => {
                self.lines = hanging(
                    text,
                    width,
                    (PROMPT, theme::accent().bold()),
                    Style::default(),
                );
                for line in &mut self.lines {
                    line.pad_to(width);
                    *line = std::mem::take(line).painted(theme::panel());
                }
            }
            Content::Note(kind, text) => {
                let (mark, style) = match kind {
                    NoteKind::Notice => ("  · ", theme::muted()),
                    NoteKind::Warning => ("  ! ", theme::warning()),
                    NoteKind::Error => ("  × ", theme::failure()),
                };
                self.lines = hanging(text, width, (mark, style), style);
            }
            Content::Help => self.lines = commands::help_lines(width),
            Content::Guide(source) => {
                let rendered = markdown::render(source, width.saturating_sub(4));
                self.lines = rendered
                    .lines
                    .into_iter()
                    .map(|line| line.behind(Line::raw(INDENT)))
                    .collect();
            }
        }
        self.fresh = true;
    }
}

fn hanging(text: &str, width: usize, (mark, mark_style): (&str, Style), style: Style) -> Vec<Line> {
    let indent = " ".repeat(width_of(mark));
    let available = width.saturating_sub(width_of(mark));
    text.split('\n')
        .flat_map(|line| wrap(&Line::styled(line, style), available))
        .enumerate()
        .map(|(index, row)| {
            row.behind(if index == 0 {
                Line::styled(mark, mark_style)
            } else {
                Line::raw(&indent)
            })
        })
        .collect()
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord)]
struct Position {
    cell: usize,
    line: usize,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord)]
struct Point {
    position: Position,
    column: usize,
}

struct Selection {
    anchor: Point,
    head: Point,
    active: bool,
}

impl Selection {
    fn ends(&self) -> (Point, Point) {
        (self.anchor.min(self.head), self.anchor.max(self.head))
    }

    fn columns(&self, position: Position) -> Option<Range<usize>> {
        let (from, to) = self.ends();
        if !self.active || position < from.position || position > to.position {
            return None;
        }
        let start = if position == from.position {
            from.column
        } else {
            0
        };
        let end = if position == to.position {
            to.column.saturating_add(1)
        } else {
            LINE_END
        };
        Some(start..end)
    }
}

#[derive(Default)]
pub(crate) struct Transcript {
    cells: Vec<Cell>,
    width: usize,
    height: usize,
    pulse: Style,
    top: Option<Position>,
    shown: Vec<Position>,
    selection: Option<Selection>,
}

impl Transcript {
    pub(crate) fn user(&mut self, text: String) {
        self.close_reply();
        self.cells.push(Cell::new(Content::User(text)));
    }

    pub(crate) fn note(&mut self, kind: NoteKind, text: impl Into<String>) {
        self.cells.push(Cell::new(Content::Note(kind, text.into())));
    }

    pub(crate) fn help(&mut self) {
        self.cells.push(Cell::new(Content::Help));
    }

    pub(crate) fn guide(&mut self, text: &'static str) {
        let cell = self.cells.len();
        self.cells.push(Cell::new(Content::Guide(text)));
        self.top = Some(Position {
            cell,
            line: usize::from(self.has_gap(cell)),
        });
    }

    fn open_reply(&mut self) -> Option<&mut Reply> {
        self.cells
            .iter_mut()
            .rev()
            .find_map(|cell| match &mut cell.content {
                Content::Reply(reply) if !reply.closed => Some(reply),
                _ => None,
            })
    }

    pub(crate) fn text(&mut self, delta: &str) {
        match self.open_reply() {
            Some(reply) => reply.push(delta),
            None => {
                let mut reply = Reply::default();
                reply.push(delta);
                self.cells.push(Cell::new(Content::Reply(reply)));
            }
        }
    }

    fn close_reply(&mut self) {
        if let Some(reply) = self.open_reply() {
            reply.closed = true;
        }
    }

    pub(crate) fn drop_open_reply(&mut self) {
        if let Some(index) = self
            .cells
            .iter()
            .rposition(|cell| matches!(&cell.content, Content::Reply(reply) if !reply.closed))
        {
            self.cells[index] = Cell::new(Content::Reply(Reply {
                closed: true,
                ..Reply::default()
            }));
            self.selection = None;
        }
    }

    pub(crate) fn tool_started(&mut self, call_id: String, name: String, preview: String) {
        self.close_reply();
        self.cells.push(Cell::new(Content::Tool(Tool {
            call_id,
            name,
            preview,
            started: None,
            result: None,
            details: Vec::new(),
        })));
    }

    pub(crate) fn tool_running(&mut self, call_id: &str) {
        for cell in self.cells.iter_mut().rev() {
            if let Content::Tool(tool) = &mut cell.content
                && tool.call_id == call_id
                && tool.result.is_none()
            {
                tool.started = Some(Instant::now());
                break;
            }
        }
    }

    fn finish_tools(
        &mut self,
        call_id: Option<&str>,
        is_error: bool,
        summary: &str,
        parts: &[Part],
        changes: &[FileChange],
    ) {
        for cell in &mut self.cells {
            if let Content::Tool(tool) = &mut cell.content
                && tool.result.is_none()
                && call_id.is_none_or(|id| tool.call_id == id)
            {
                tool.finish(is_error, summary, parts, changes);
                cell.fresh = false;
            }
        }
    }

    pub(crate) fn tool_finished(
        &mut self,
        call_id: &str,
        is_error: bool,
        summary: &str,
        parts: &[Part],
        changes: &[FileChange],
    ) {
        self.finish_tools(Some(call_id), is_error, summary, parts, changes);
    }

    pub(crate) fn end_turn(&mut self) {
        self.close_reply();
        self.finish_tools(None, true, "stopped", &[], &[]);
    }

    pub(crate) fn has_running_tools(&self) -> bool {
        self.cells
            .iter()
            .any(|cell| matches!(&cell.content, Content::Tool(tool) if tool.result.is_none()))
    }

    pub(crate) fn backlog(&self) -> usize {
        self.cells
            .iter()
            .map(|cell| match &cell.content {
                Content::Reply(reply) => reply.hidden_chars(),
                _ => 0,
            })
            .sum()
    }

    pub(crate) fn reveal(&mut self, mut chars: usize) {
        for cell in &mut self.cells {
            let Content::Reply(reply) = &mut cell.content else {
                continue;
            };
            if chars == 0 {
                return;
            }
            chars -= reply.reveal(chars);
            if reply.revealed < reply.text.len() {
                return;
            }
        }
    }

    fn has_gap(&self, index: usize) -> bool {
        let cell = &self.cells[index];
        self.cells[..index]
            .iter()
            .rev()
            .find(|previous| !previous.is_empty())
            .is_none_or(|previous| {
                previous.kind() != cell.kind() || !matches!(cell.kind(), Kind::Tool | Kind::Note)
            })
    }

    fn rows_in(&mut self, index: usize) -> usize {
        let width = self.width.saturating_sub(RIGHT_MARGIN);
        self.cells[index].lay_out(width, self.pulse);
        match self.cells[index].lines.len() {
            0 => 0,
            lines => lines + usize::from(self.has_gap(index)),
        }
    }

    fn rows_from(&mut self, top: Position, count: usize) -> Vec<Position> {
        let mut rows = Vec::with_capacity(count);
        for cell in top.cell..self.cells.len() {
            let first = if cell == top.cell { top.line } else { 0 };
            for line in first..self.rows_in(cell) {
                if rows.len() == count {
                    return rows;
                }
                rows.push(Position { cell, line });
            }
        }
        rows
    }

    fn rows_before(&mut self, bottom: Position, count: usize) -> Vec<Position> {
        let mut rows = Vec::with_capacity(count);
        for cell in (0..self.cells.len().min(bottom.cell + 1)).rev() {
            let mut last = self.rows_in(cell);
            if cell == bottom.cell {
                last = last.min(bottom.line);
            }
            for line in (0..last).rev() {
                if rows.len() == count {
                    rows.reverse();
                    return rows;
                }
                rows.push(Position { cell, line });
            }
        }
        rows.reverse();
        rows
    }

    fn last_rows(&mut self, count: usize) -> Vec<Position> {
        let end = Position {
            cell: self.cells.len(),
            line: 0,
        };
        self.rows_before(end, count)
    }

    fn line_at(&self, position: Position) -> Line {
        let gap = usize::from(self.has_gap(position.cell));
        position
            .line
            .checked_sub(gap)
            .and_then(|line| self.cells[position.cell].lines.get(line))
            .cloned()
            .unwrap_or_default()
    }

    fn set_width(&mut self, width: usize) {
        if width == self.width {
            return;
        }
        let before = self.top.map(|top| (top, self.rows_in(top.cell)));
        self.width = width;
        self.selection = None;
        for cell in &mut self.cells {
            cell.fresh = false;
        }
        if let Some((top, before)) = before {
            let after = self.rows_in(top.cell);
            self.top = Some(Position {
                cell: top.cell,
                line: (top.line * after / before.max(1)).min(after.saturating_sub(1)),
            });
        }
    }

    fn place(&mut self) {
        if let Some(top) = self.top {
            let mut rows = self.rows_from(top, self.height + 1);
            if rows.len() > self.height {
                rows.pop();
                self.shown = rows;
                return;
            }
            self.top = None;
        }
        self.shown = self.last_rows(self.height);
    }

    pub(crate) fn view(&mut self, width: usize, height: usize, pulse: Style) -> Vec<Line> {
        self.set_width(width);
        self.height = height;
        self.pulse = pulse;
        self.place();
        self.shown
            .iter()
            .map(|&position| {
                let line = self.line_at(position);
                match self
                    .selection
                    .as_ref()
                    .and_then(|selection| selection.columns(position))
                {
                    Some(columns) => line.highlight(&columns, theme::selection()),
                    None => line,
                }
            })
            .collect()
    }

    pub(crate) fn is_following(&self) -> bool {
        self.top.is_none()
    }

    pub(crate) fn scroll(&mut self, lines: isize) {
        let step = lines.unsigned_abs();
        if lines < 0 {
            let rows = match self.top {
                Some(top) => self.rows_before(top, step),
                None => self.last_rows(self.height + step),
            };
            let moves = self.top.is_some() || rows.len() > self.height;
            if let Some(&first) = rows.first().filter(|_| moves) {
                self.top = Some(first);
            }
        } else if let Some(top) = self.top {
            let rows = self.rows_from(top, step + self.height + 1);
            self.top = (rows.len() > step + self.height).then(|| rows[step]);
        }
        self.place();
    }

    pub(crate) fn scroll_page(&mut self, pages: isize) {
        let page = isize::try_from(self.height.saturating_sub(2).max(1)).unwrap_or(1);
        self.scroll(pages * page);
    }

    pub(crate) fn scroll_to_start(&mut self) {
        let start = Position { cell: 0, line: 0 };
        if self.rows_from(start, self.height + 1).len() > self.height {
            self.top = Some(start);
        }
        self.place();
    }

    pub(crate) fn scroll_to_end(&mut self) {
        self.top = None;
        self.place();
    }

    fn point(&self, row: usize, column: usize) -> Option<Point> {
        match self.shown.get(row) {
            Some(&position) => Some(Point { position, column }),
            None => self.shown.last().map(|&position| Point {
                position,
                column: LINE_END,
            }),
        }
    }

    pub(crate) fn press(&mut self, row: usize, column: usize) {
        self.selection = self.point(row, column).map(|point| Selection {
            anchor: point,
            head: point,
            active: false,
        });
    }

    pub(crate) fn press_word(&mut self, row: usize, column: usize) {
        self.press(row, column);
        let Some(selection) = &mut self.selection else {
            return;
        };
        let position = selection.anchor.position;
        if let Some(word) = self.line_at(position).word_at(column) {
            self.selection = Some(Selection {
                anchor: Point {
                    position,
                    column: word.start,
                },
                head: Point {
                    position,
                    column: word.end - 1,
                },
                active: true,
            });
        }
    }

    pub(crate) fn drag(&mut self, row: usize, column: usize) {
        if let Some(head) = self.point(row, column)
            && let Some(selection) = &mut self.selection
            && selection.head != head
        {
            selection.head = head;
            selection.active = true;
        }
    }

    pub(crate) fn clear_selection(&mut self) {
        self.selection = None;
    }

    pub(crate) fn selected_text(&mut self) -> Option<String> {
        let selection = self.selection.take_if(|selection| selection.active)?;
        let (from, to) = selection.ends();
        let mut text = String::new();
        let mut started = false;
        for cell in from.position.cell..=to.position.cell {
            for line in 0..self.rows_in(cell) {
                let position = Position { cell, line };
                let Some(columns) = selection.columns(position) else {
                    continue;
                };
                let line = self.line_at(position);
                if line.join == Join::Skip {
                    continue;
                }
                if started {
                    match line.join {
                        Join::Break => {
                            text.truncate(text.trim_end_matches(' ').len());
                            text.push('\n');
                        }
                        Join::Space => text.push(' '),
                        Join::Glue | Join::Skip => {}
                    }
                }
                started = true;
                text.push_str(&line.slice(&columns));
            }
        }
        self.selection = Some(selection);
        let text = text.trim_matches('\n').trim_end();
        (!text.trim().is_empty()).then(|| text.to_owned())
    }
}

#[cfg(test)]
#[path = "transcript_tests.rs"]
mod tests;
