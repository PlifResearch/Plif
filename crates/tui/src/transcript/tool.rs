use std::time::Instant;

use plif_protocol::{FileChange, Part};
use plif_tools::tool_verb;

use crate::text::{Line, Style, width_of};
use crate::theme;

pub(super) struct Tool {
    pub call_id: String,
    pub name: String,
    pub preview: String,
    pub started: Option<Instant>,
    pub result: Option<(bool, String)>,
    pub details: Vec<String>,
}

impl Tool {
    pub fn finish(&mut self, failed: bool, summary: &str, parts: &[Part], changes: &[FileChange]) {
        let mut note = summary;
        let path_is_in_the_header = matches!(self.name.as_str(), "read" | "write" | "update");
        if !failed
            && path_is_in_the_header
            && let Some((_, after_path)) = summary.rsplit_once(" · ")
        {
            note = after_path;
        }
        if !failed
            && matches!(
                self.name.as_str(),
                "plif_help" | "finish_goal" | "finish_review"
            )
        {
            note = "";
        }
        let mut text = parts
            .iter()
            .filter_map(|part| match part {
                Part::Text(s) => Some(s.as_str()),
                Part::Image(_) => None,
            })
            .flat_map(str::lines)
            .map(str::trim_end)
            .filter(|line| !line.is_empty());
        if self.name == "bash" {
            let status = format!("[{summary}]");
            let rows = text
                .filter(|line| *line != status)
                .filter(|line| *line != "(no output)" && *line != summary);
            let mut count = 0;
            for row in rows {
                count += 1;
                if self.details.len() < 3 {
                    self.details.push(clipped(row));
                }
            }
            if count > 3 {
                self.details.push(format!("… {} more lines", count - 3));
            }
        } else if !failed && self.name == "find" {
            if let Some(hit) = text.find(|line| line.starts_with('>')) {
                self.details.push(clipped(hit));
            }
        } else if !failed && let Some(change) = changes.first() {
            self.details = first_changed_region(change);
            if changes.len() > 1 {
                self.details
                    .push(format!("… {} more files", changes.len() - 1));
            }
        }
        self.result = Some((failed, clipped(note)));
    }

    pub fn lines(&self, width: usize, pulse: Style) -> Vec<Line> {
        let active = self.result.is_none();
        let failed = matches!(self.result, Some((true, _)));
        let (mark, style) = if failed {
            ("× ", theme::failure())
        } else if active {
            ("• ", pulse)
        } else {
            ("· ", theme::success())
        };
        let verb = if failed && self.started.is_none() {
            &self.name
        } else {
            tool_verb(&self.name, active)
        };
        let mut head = Line::raw("  ").with(mark, style);
        head.push(
            verb,
            if failed {
                theme::failure()
            } else {
                theme::accent().bold()
            },
        );
        let suffix = match &self.result {
            Some((false, s)) if !s.is_empty() => format!(" ({s})"),
            None => self
                .started
                .map(|t| t.elapsed().as_secs())
                .filter(|&s| s > 0)
                .map_or_else(String::new, |s| format!(" ({s}s)")),
            _ => String::new(),
        };
        let room = width.saturating_sub(head.width() + 1);
        let reserve = if room >= width_of(&suffix) + 8 {
            width_of(&suffix)
        } else {
            0
        };
        if !self.preview.is_empty() && room > 0 {
            head.push(" ", Style::default());
            head.append(Line::styled(&self.preview, theme::code_block()).truncate(room - reserve));
        }
        if head.width() + width_of(&suffix) <= width {
            head.push(&suffix, theme::muted());
        }
        let mut lines = vec![head.truncate(width)];
        let mut detail = |text: &str, style| {
            let branch = if lines.len() == 1 {
                "    └ "
            } else {
                "      "
            };
            lines.push(
                Line::styled(branch, theme::border())
                    .with(text, style)
                    .truncate(width),
            );
        };
        if let Some((true, message)) = &self.result {
            detail(message, theme::failure());
        }
        for row in &self.details {
            detail(row, theme::muted());
        }
        lines
    }
}

fn clipped(line: &str) -> String {
    line.chars().take(240).collect()
}

fn first_changed_region(change: &FileChange) -> Vec<String> {
    let old = change.old.as_deref().unwrap_or("");
    let common = old
        .lines()
        .zip(change.new.lines())
        .take_while(|(a, b)| a == b)
        .count();
    let before = old.lines().skip(common).collect::<Vec<_>>();
    let after = change.new.lines().skip(common).collect::<Vec<_>>();
    let suffix = before
        .iter()
        .rev()
        .zip(after.iter().rev())
        .take_while(|(a, b)| a == b)
        .count();
    let mut lines = Vec::new();
    if before.len() > suffix {
        lines.push(format!("− {}  {}", common + 1, clipped(before[0])));
    }
    if after.len() > suffix {
        lines.push(format!("+ {}  {}", common + 1, clipped(after[0])));
    }
    lines
}
