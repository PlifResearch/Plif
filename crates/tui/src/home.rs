use crate::prompt;
use crate::terminal::Frame;
use crate::text::{Line, width_of};
use crate::theme;

const WORDMARK: [&str; 5] = [
    "█████▄  ██      ████  ██████    ",
    "██  ██  ██       ██   ██        ",
    "█████▀  ██       ██   █████     ",
    "██      ██       ██   ██        ",
    "██      ██████  ████  ██     ◢◤ ",
];
const VERSION: &str = concat!("v", env!("CARGO_PKG_VERSION"));

fn title() -> Line {
    Line::styled("Plif", theme::accent().bold()).with(&format!("  {VERSION}"), theme::muted())
}

fn shortcut(key: &str, description: &str) -> Line {
    Line::styled(key, theme::accent()).with(description, theme::muted())
}

fn wide(width: usize, cwd: &str) -> Vec<Line> {
    let panel = (width - 4).min(86);
    let margin = (width - panel) / 2;
    let divider = width_of(WORDMARK[0]) + 7;
    let right = panel - divider - 7;
    let details = [
        title(),
        Line::styled(cwd, theme::muted()),
        Line::default(),
        shortcut("@       ", "Attach files or skills"),
        shortcut("/plan   ", "Plan before editing"),
        shortcut("/help   ", "Commands and guides"),
    ];
    let mut lines = vec![prompt::indented(prompt::edge(panel, true), margin)];
    let spacer = Line::styled(&format!("│{}│", " ".repeat(panel - 2)), theme::border());
    lines.push(prompt::indented(spacer.clone(), margin));
    for (i, detail) in details.into_iter().enumerate() {
        let mut line = Line::styled("│   ", theme::border());
        if let Some(mark) = WORDMARK.get(i) {
            line.push(mark, theme::accent());
        }
        line.pad_to(divider);
        line.push("│   ", theme::border());
        line.append(detail.truncate(right));
        line.pad_to(panel - 1);
        line.push("│", theme::border());
        lines.push(prompt::indented(line, margin));
    }
    lines.push(prompt::indented(spacer, margin));
    lines.push(prompt::indented(prompt::edge(panel, false), margin));
    lines
}

fn stacked(width: usize, room: usize, cwd: &str) -> Vec<Line> {
    let mut lines = Vec::new();
    if room >= 13 && width >= width_of(WORDMARK[0]) + 4 {
        lines.extend(
            WORDMARK
                .iter()
                .map(|row| Line::styled(row, theme::accent())),
        );
        lines.push(Line::default());
    }
    lines.push(title());
    if room >= 4 {
        lines.push(Line::styled(cwd, theme::muted()));
    }
    if room >= 9 && width >= 44 {
        lines.push(Line::default());
        lines.push(
            shortcut("@ ", "Attach files or skills")
                .with("    /plan ", theme::accent())
                .with("Plan", theme::muted()),
        );
    }
    lines
        .into_iter()
        .map(|line| prompt::centered(line.truncate(width), width))
        .collect()
}

pub(crate) fn body(width: usize, height: usize, mut notes: Vec<Line>, cwd: &str) -> Vec<Line> {
    notes.truncate(height);
    let room = height - notes.len();
    let mut lines = vec![Line::default(); room];
    if room > 0 {
        let content = if width >= 80 && room >= 13 {
            wide(width, cwd)
        } else {
            stacked(width, room, cwd)
        };
        let top = (room - content.len()) / 2;
        lines.splice(top..top + content.len(), content);
    }
    lines.append(&mut notes);
    lines
}

pub(crate) fn page(mut lines: Vec<Line>, cursor: Option<(usize, usize)>, height: usize) -> Frame {
    let overflow = lines.len().saturating_sub(height);
    lines.drain(..overflow);
    let top = height.saturating_sub(lines.len()) * 2 / 5;
    let mut placed = vec![Line::default(); top];
    placed.append(&mut lines);
    placed.resize(height, Line::default());
    let cursor =
        cursor.and_then(|(row, column)| row.checked_sub(overflow).map(|row| (row + top, column)));
    Frame {
        lines: placed,
        cursor,
        scrolling: 0,
    }
}

#[cfg(test)]
#[path = "home_tests.rs"]
mod tests;
