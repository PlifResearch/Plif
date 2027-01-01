use crate::text::{Line, Style, width_of};
use crate::theme;

const MARK: &str = "› ";
const INSET: usize = 2;
const MARK_WIDTH: usize = 2;
const SUMMARY_GAP: usize = 3;
const MIN_SUMMARY_WIDTH: usize = 12;

pub(crate) const CURSOR_OFFSET: (usize, usize) = (1, INSET + MARK_WIDTH);

pub(crate) fn inner_width(width: usize) -> usize {
    width.saturating_sub(2 * INSET + MARK_WIDTH).max(1)
}

pub(crate) fn edge(width: usize, top: bool) -> Line {
    let (left, right) = if top { ("╭", "╮") } else { ("╰", "╯") };
    let rule = "─".repeat(width.saturating_sub(2));
    Line::styled(&format!("{left}{rule}{right}"), theme::border()).truncate(width)
}

pub(crate) fn boxed(rows: Vec<Line>, width: usize) -> Vec<Line> {
    let background = theme::panel();
    let mut lines = Vec::with_capacity(rows.len() + 2);
    lines.push(edge(width, true));
    for (index, row) in rows.into_iter().enumerate() {
        let mut content = Line::styled("│ ", theme::border());
        content.push(if index == 0 { MARK } else { "  " }, theme::accent().bold());
        content.append(row.truncate(inner_width(width)));
        content.pad_to(width.saturating_sub(INSET));
        content.push(" │", theme::border());
        lines.push(content.truncate(width).painted(background));
    }
    lines.push(edge(width, false));
    lines
}

pub(crate) fn choice(
    name: &str,
    summary: &str,
    chosen: bool,
    name_width: usize,
    width: usize,
) -> Line {
    let accent = theme::accent().bold();
    let mut line = if chosen {
        Line::styled(MARK, accent).with(name, accent)
    } else {
        Line::raw(&" ".repeat(MARK_WIDTH)).with(name, Style::default())
    };
    let summary_at = (MARK_WIDTH + name_width).max(line.width()) + SUMMARY_GAP;
    let summary_width = width_of(summary).min(MIN_SUMMARY_WIDTH);
    if summary_width > 0 && summary_at + summary_width <= width {
        line.pad_to(summary_at);
        line.push(
            summary,
            if chosen {
                theme::panel().patch(theme::active())
            } else {
                theme::muted()
            },
        );
    }
    let line = line.truncate(width);
    if chosen {
        line.painted(theme::active())
    } else {
        line
    }
}

pub(crate) fn centered(line: Line, width: usize) -> Line {
    let left = width.saturating_sub(line.width()) / 2;
    indented(line, left)
}

pub(crate) fn indented(line: Line, left: usize) -> Line {
    if line.is_blank() {
        return Line::default();
    }
    line.behind(Line::raw(&" ".repeat(left)))
}

pub(crate) fn justified(mut left: Line, right: Line, width: usize) -> Line {
    let start = width.saturating_sub(right.width());
    if !right.is_blank() && left.width() + 2 <= start {
        left.pad_to(start);
        left.append(right);
    }
    left
}

#[cfg(test)]
#[path = "prompt_tests.rs"]
mod tests;
