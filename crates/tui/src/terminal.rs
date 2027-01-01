use std::io::{self, Write};

use base64::Engine;
use base64::engine::general_purpose::STANDARD;
use crossterm::style::Colored;

use crate::text::{Cell, Line, Style, cells};

const BEGIN_UPDATE: &str = "\x1b[?2026h";
const END_UPDATE: &str = "\x1b[?2026l";
const HIDE_CURSOR: &str = "\x1b[?25l";
const SHOW_CURSOR: &str = "\x1b[?25h";
const ERASE_TO_LINE_END: &str = "\x1b[K";
const RESET_STYLE: &str = "\x1b[0m";
const RESET_MARGINS: &str = "\x1b[r";
const MIN_SCROLLED_ROWS: usize = 4;

#[derive(Debug, Default, Clone, PartialEq, Eq)]
pub(crate) struct Frame {
    pub(crate) lines: Vec<Line>,
    pub(crate) cursor: Option<(usize, usize)>,
    pub(crate) scrolling: usize,
}

pub(crate) struct Renderer<W: Write> {
    out: W,
    buffer: Vec<u8>,
    width: usize,
    height: usize,
    drawn: Vec<Line>,
    cursor: Option<(usize, usize)>,
}

impl<W: Write> Renderer<W> {
    pub(crate) fn new(out: W, width: u16, height: u16) -> Self {
        let mut renderer = Self {
            out,
            buffer: Vec::new(),
            width: 1,
            height: 1,
            drawn: Vec::new(),
            cursor: None,
        };
        renderer.resize(width, height);
        renderer
    }

    pub(crate) fn width(&self) -> usize {
        self.width
    }

    pub(crate) fn height(&self) -> usize {
        self.height
    }

    pub(crate) fn resize(&mut self, width: u16, height: u16) {
        self.width = usize::from(width).max(1);
        self.height = usize::from(height).max(1);
        self.invalidate();
    }

    pub(crate) fn invalidate(&mut self) {
        self.drawn.clear();
    }

    pub(crate) fn draw(&mut self, frame: Frame) -> io::Result<()> {
        let rows = self.fit(frame.lines);
        let cursor = frame
            .cursor
            .filter(|&(row, column)| row < self.height && column < self.width);
        let repaint = self.drawn.is_empty();
        self.buffer.clear();
        self.buffer.extend_from_slice(BEGIN_UPDATE.as_bytes());
        if repaint || self.cursor.is_some() {
            self.buffer.extend_from_slice(HIDE_CURSOR.as_bytes());
        }
        let untouched = self.buffer.len();
        self.scroll(&rows, frame.scrolling.min(self.height))?;
        for (index, row) in rows.iter().enumerate() {
            let drawn = self.drawn.get(index);
            if drawn.is_none_or(|drawn| drawn.spans != row.spans) {
                write_row(&mut self.buffer, index, drawn, row, self.width)?;
            }
        }
        if !repaint && self.buffer.len() == untouched && cursor == self.cursor {
            return Ok(());
        }
        if let Some((row, column)) = cursor {
            move_to(&mut self.buffer, row, column)?;
            self.buffer.extend_from_slice(SHOW_CURSOR.as_bytes());
        }
        self.buffer.extend_from_slice(END_UPDATE.as_bytes());
        self.out.write_all(&self.buffer)?;
        self.out.flush()?;
        self.drawn = rows;
        self.cursor = cursor;
        Ok(())
    }

    pub(crate) fn copy(&mut self, text: &str) -> io::Result<()> {
        write!(self.out, "\x1b]52;c;{}\x07", STANDARD.encode(text))?;
        self.out.flush()
    }

    fn fit(&self, mut rows: Vec<Line>) -> Vec<Line> {
        rows.resize_with(self.height, Line::default);
        for row in &mut rows {
            if row.width() > self.width {
                *row = row.truncate(self.width);
            }
        }
        rows
    }

    fn scroll(&mut self, rows: &[Line], region: usize) -> io::Result<()> {
        if self.drawn.len() != rows.len() {
            return Ok(());
        }
        let Some(shift) = find_shift(&self.drawn[..region], &rows[..region]) else {
            return Ok(());
        };
        let Shift { up, lines } = shift;
        let direction = if up { 'S' } else { 'T' };
        write!(
            self.buffer,
            "\x1b[1;{region}r\x1b[{lines}{direction}{RESET_MARGINS}"
        )?;
        let moved = &mut self.drawn[..region];
        let exposed = if up {
            moved.rotate_left(lines);
            region - lines..region
        } else {
            moved.rotate_right(lines);
            0..lines
        };
        moved[exposed].fill(Line::default());
        Ok(())
    }

    #[cfg(test)]
    pub(crate) fn output(&mut self) -> &mut W {
        &mut self.out
    }
}

struct Shift {
    up: bool,
    lines: usize,
}

fn find_shift(old: &[Line], new: &[Line]) -> Option<Shift> {
    let changed = old
        .iter()
        .zip(new)
        .filter(|(old, new)| old.spans != new.spans)
        .count();
    if changed < MIN_SCROLLED_ROWS {
        return None;
    }
    let saved = |from: &[Line], to: &[Line], lines: usize| {
        from[lines..]
            .iter()
            .zip(to)
            .filter(|(from, to)| !to.spans.is_empty() && from.spans == to.spans)
            .count()
    };
    (1..=new.len() / 2)
        .rev()
        .flat_map(|lines| {
            [
                (saved(new, old, lines), Shift { up: false, lines }),
                (saved(old, new, lines), Shift { up: true, lines }),
            ]
        })
        .max_by_key(|(saved, _)| *saved)
        .filter(|(saved, _)| saved * 2 > changed)
        .map(|(_, shift)| shift)
}

fn move_to(out: &mut Vec<u8>, row: usize, column: usize) -> io::Result<()> {
    write!(out, "\x1b[{};{}H", row + 1, column + 1)
}

fn write_row(
    out: &mut Vec<u8>,
    index: usize,
    drawn: Option<&Line>,
    row: &Line,
    width: usize,
) -> io::Result<()> {
    let fresh = cells(row);
    let kept = drawn.map_or(0, |drawn| common_prefix(&cells(drawn), &fresh));
    let covered = drawn.map_or(width, Line::width);
    let end = row.width();
    move_to(out, index, fresh.get(kept).map_or(end, |cell| cell.column))?;
    let mut active = Style::default();
    for cell in &fresh[kept..] {
        if cell.style != active {
            write_style(out, cell.style)?;
            active = cell.style;
        }
        out.extend_from_slice(cell.text.as_bytes());
    }
    if active != Style::default() {
        out.extend_from_slice(RESET_STYLE.as_bytes());
    }
    if end < covered {
        out.extend_from_slice(ERASE_TO_LINE_END.as_bytes());
    }
    Ok(())
}

fn common_prefix(old: &[Cell<'_>], new: &[Cell<'_>]) -> usize {
    old.iter()
        .zip(new)
        .take_while(|(old, new)| old == new && new.width == 1 && new.text.chars().count() == 1)
        .count()
}

fn write_style(out: &mut Vec<u8>, style: Style) -> io::Result<()> {
    out.extend_from_slice(b"\x1b[0");
    for (enabled, code) in [
        (style.bold, 1),
        (style.dim, 2),
        (style.italic, 3),
        (style.underline, 4),
        (style.strike, 9),
    ] {
        if enabled {
            write!(out, ";{code}")?;
        }
    }
    let colors = [
        style.fg.map(Colored::ForegroundColor),
        style.bg.map(Colored::BackgroundColor),
    ];
    for color in colors.into_iter().flatten() {
        let code = color.to_string();
        if !code.is_empty() {
            write!(out, ";{code}")?;
        }
    }
    out.push(b'm');
    Ok(())
}

#[cfg(test)]
#[path = "terminal_tests.rs"]
mod tests;
