use super::*;

use std::num::NonZeroU16;

const ROWS: u16 = 10;
const COLUMNS: u16 = 40;

struct Screen {
    parser: vt100::Parser,
    renderer: Renderer<Vec<u8>>,
}

impl Screen {
    fn new() -> Self {
        Self {
            parser: vt100::Parser::new(
                NonZeroU16::new(ROWS).unwrap(),
                NonZeroU16::new(COLUMNS).unwrap(),
                0,
            ),
            renderer: Renderer::new(Vec::new(), COLUMNS, ROWS),
        }
    }

    fn draw(
        &mut self,
        lines: Vec<Line>,
        cursor: Option<(usize, usize)>,
        scrolling: usize,
    ) -> usize {
        self.renderer
            .draw(Frame {
                lines,
                cursor,
                scrolling,
            })
            .unwrap();
        let bytes = std::mem::take(self.renderer.output());
        self.parser.process(&bytes);
        bytes.len()
    }

    fn show(&mut self, lines: &[&str], cursor: Option<(usize, usize)>) -> usize {
        self.draw(raw(lines), cursor, 0)
    }

    fn rows(&self) -> Vec<String> {
        self.parser
            .screen()
            .rows(0, self.parser.screen().size().1.get())
            .map(|row| row.trim_end().to_owned())
            .collect()
    }

    fn visible(&self) -> Vec<String> {
        let mut rows = self.rows();
        while rows.last().is_some_and(String::is_empty) {
            rows.pop();
        }
        rows
    }
}

fn raw(lines: &[&str]) -> Vec<Line> {
    lines.iter().map(|text| Line::raw(text)).collect()
}

fn numbered(range: std::ops::Range<usize>) -> Vec<Line> {
    range
        .map(|index| Line::raw(&format!("line {index} with some words in it")))
        .collect()
}

#[test]
fn the_first_frame_covers_whatever_was_on_the_screen() {
    let mut screen = Screen::new();
    screen
        .parser
        .process(b"Microsoft Windows\r\n(c) Microsoft Corporation\r\n\r\nC:\\>plif");

    screen.show(&["top", "> hello"], Some((1, 7)));

    assert_eq!(screen.visible(), ["top", "> hello"]);
    assert_eq!(screen.parser.screen().cursor_position(), (1, 7));
}

#[test]
fn an_identical_frame_writes_nothing() {
    let mut screen = Screen::new();
    screen.show(&["status", "> a", "footer"], Some((1, 3)));
    let typed = screen.show(&["status", "> ab", "footer"], Some((1, 4)));
    let same = screen.show(&["status", "> ab", "footer"], Some((1, 4)));

    assert_eq!(screen.visible(), ["status", "> ab", "footer"]);
    assert!(typed > 0);
    assert_eq!(same, 0);
}

#[test]
fn growing_text_sends_only_what_is_new() {
    let mut screen = Screen::new();
    let before = "the quick brown fox jumps";
    screen.show(&[before], None);
    let grown = format!("{before} over");
    let bytes = screen.show(&[grown.as_str()], None);
    assert_eq!(screen.visible(), [grown]);
    assert!(bytes < 40, "{bytes} bytes for five new characters");
}

#[test]
fn shorter_lines_and_missing_rows_are_erased() {
    let mut screen = Screen::new();
    screen.show(&["one long line", "two", "three"], Some((2, 0)));
    screen.show(&["one", "two"], Some((1, 0)));
    assert_eq!(screen.visible(), ["one", "two"]);
}

#[test]
fn the_cursor_hides_when_the_frame_has_none() {
    let mut screen = Screen::new();
    screen.show(&["list"], None);
    assert!(screen.parser.screen().hide_cursor());
    screen.show(&["list"], Some((0, 4)));
    assert!(!screen.parser.screen().hide_cursor());
    screen.show(&["list"], None);
    assert!(screen.parser.screen().hide_cursor());
}

#[test]
fn a_moving_conversation_is_scrolled_instead_of_rewritten() {
    let mut screen = Screen::new();
    let with_footer = |range| {
        let mut lines = numbered(range);
        lines.push(Line::raw("footer"));
        lines
    };
    let full = screen.draw(with_footer(0..9), None, 9);
    for (range, limit) in [(2..11, full / 3), (0..9, full / 3), (4..13, full * 2 / 3)] {
        let bytes = screen.draw(with_footer(range.clone()), None, 9);
        let expected: Vec<String> = with_footer(range).iter().map(Line::text).collect();
        assert_eq!(screen.visible(), expected);
        assert!(bytes < limit, "{bytes} of {full} bytes");
    }
}

#[test]
fn a_new_size_repaints_everything_without_leftovers() {
    let mut screen = Screen::new();
    let edge = "─".repeat(usize::from(COLUMNS));
    screen.show(&[edge.as_str(), "content", edge.as_str()], Some((1, 7)));

    screen.renderer.resize(24, 6);
    screen
        .parser
        .screen_mut()
        .set_size(NonZeroU16::new(6).unwrap(), NonZeroU16::new(24).unwrap());
    let edge = "─".repeat(24);
    screen.show(&[edge.as_str(), "content", edge.as_str()], Some((1, 7)));

    assert_eq!(screen.visible(), [edge.as_str(), "content", edge.as_str()]);
    assert_eq!(screen.parser.screen().cursor_position(), (1, 7));
}

#[test]
fn lines_fill_the_last_column_and_longer_ones_are_cut() {
    let mut screen = Screen::new();
    let width = usize::from(COLUMNS);
    let exact = "x".repeat(width);
    let long = "y".repeat(width + 1);

    screen.show(&[exact.as_str(), long.as_str(), "next"], None);

    assert_eq!(
        screen.visible(),
        [
            exact,
            format!("{}…", "y".repeat(width - 1)),
            "next".to_owned()
        ]
    );
}

#[test]
fn styles_never_leak_into_the_next_line() {
    let mut screen = Screen::new();
    let styled = Line::styled("red", Style::fg(crossterm::style::Color::Red).bold());
    screen.draw(vec![styled, Line::raw("plain")], None, 0);
    let cell = screen.parser.screen().cell(0, 0).unwrap();
    assert!(cell.bold());
    let cell = screen.parser.screen().cell(1, 0).unwrap();
    assert!(!cell.bold());
    assert_eq!(cell.fgcolor(), vt100::Color::Default);
}

#[test]
fn copying_through_the_terminal_encodes_the_text() {
    let mut renderer = Renderer::new(Vec::new(), COLUMNS, ROWS);
    renderer.copy("olá").unwrap();
    assert_eq!(renderer.output(), b"\x1b]52;c;b2zDoQ==\x07");
}

#[test]
fn frames_never_feed_a_line_or_wrap_past_the_edge() {
    let mut renderer = Renderer::new(Vec::new(), COLUMNS, ROWS);
    let full_width = "─".repeat(usize::from(COLUMNS));
    let page = |range| {
        let mut lines = numbered(range);
        lines.push(Line::raw(&full_width));
        lines
    };
    for range in [0..9, 2..11, 5..14, 1..10] {
        renderer
            .draw(Frame {
                lines: page(range),
                cursor: Some((9, 39)),
                scrolling: 9,
            })
            .unwrap();
    }
    renderer.resize(COLUMNS, ROWS);
    renderer.draw(Frame::default()).unwrap();
    let output = std::mem::take(renderer.output());
    assert!(!output.contains(&b'\n') && !output.contains(&b'\r'));
}
