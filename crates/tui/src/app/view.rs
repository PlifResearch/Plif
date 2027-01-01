use std::io::Write;
use std::time::Duration;

use super::mouse::{Areas, ComposerArea};
use super::{App, PULSE_INTERVAL, Screen, compact_count};
use crate::composer::plain_text;
use crate::home;
use crate::prompt;
use crate::terminal::Frame;
use crate::text::{Line, Style, expose_invisible, width_of, wrap};
use crate::theme;
use crate::transcript::NoteKind;
use crate::workflow::Workflow;

const COMPOSER_ROWS: usize = 10;
const HOME_NOTES: usize = 6;
const SHOWN_QUEUED: usize = 3;
const ROOMY_HEIGHT: usize = 14;
const WORKFLOW_ROWS: usize = 6;
const PLACEHOLDER: &str = "Ask Plif…";
const MARGIN: usize = 2;

impl<W: Write> App<W> {
    pub(super) fn frame(&mut self) -> Frame {
        let (width, height) = (self.renderer.width(), self.renderer.height());
        let pulse = self.pulse();
        if let Some(dialog) = &mut self.dialog {
            self.areas = Areas::default();
            return dialog.frame(width, height);
        }
        if let Some(request) = &mut self.approval {
            self.areas = Areas::default();
            let content_width = width.saturating_sub(4).max(1);
            let body = wrap(
                &Line::raw(&expose_invisible(&request.arguments)),
                content_width,
            );
            let why: Vec<Line> = request.reason.as_ref().map_or_else(Vec::new, |reason| {
                wrap(&Line::raw(&expose_invisible(reason)), content_width)
            });
            let count = height.saturating_sub(4 + why.len()).max(1);
            request.scroll = request.scroll.min(body.len().saturating_sub(count));
            let mut lines = vec![indent(
                Line::styled("Allow once?  ", theme::warning())
                    .with(&request.name, theme::accent().bold()),
            )];
            let total = body.len();
            lines.extend(why.into_iter().map(indent));
            lines.extend(
                body.into_iter()
                    .skip(request.scroll)
                    .take(count)
                    .map(indent),
            );
            lines.push(Line::default());
            lines.push(indent(Line::styled(
                &format!(
                    "y allow · n deny · ↑↓ scroll  {}/{}",
                    (request.scroll + count).min(total),
                    total
                ),
                theme::muted(),
            )));
            return home::page(lines, None, height);
        }
        if let Screen::Setup(setup) = &self.screen {
            self.areas = Areas::default();
            return setup.frame(width, height, pulse);
        }
        let mut bottom = Vec::new();
        if height >= ROOMY_HEIGHT {
            bottom.push(Line::default());
        }
        bottom.extend(self.workflow_lines(width, height));
        bottom.push(self.activity_line(width, pulse));
        bottom.extend(self.queued_lines());
        let (rows, cursor) = self.composer.view(
            prompt::inner_width(width),
            COMPOSER_ROWS.min(height / 3),
            PLACEHOLDER,
        );
        let composer_rows = rows.len();
        let box_top = bottom.len();
        bottom.extend(prompt::boxed(rows, width));
        bottom.extend(self.footer(width));
        let (row_offset, column_offset) = prompt::CURSOR_OFFSET;
        let first_row = box_top + row_offset;
        let hidden = bottom
            .len()
            .saturating_sub(height)
            .min(first_row + cursor.0);
        bottom.drain(..hidden);
        let conversation = height.saturating_sub(bottom.len());
        let above_box = (conversation + box_top).saturating_sub(hidden);
        let popup = self.popup_lines(above_box, width);
        let start = above_box - popup.len();
        let mut lines = match self.screen {
            Screen::Home => {
                let notes = self.transcript.view(width, HOME_NOTES, pulse);
                let available = if popup.is_empty() {
                    conversation
                } else {
                    conversation.min(start.saturating_sub(1))
                };
                home::body(width, available, notes, &self.cwd_label)
            }
            _ => self.transcript.view(width, conversation, pulse),
        };
        lines.resize(conversation, Line::default());
        lines.append(&mut bottom);
        lines.truncate(height);
        if !popup.is_empty() {
            if start > 0 {
                lines[start - 1] = Line::default();
            }
            for (row, line) in lines[start..above_box].iter_mut().zip(popup) {
                *row = line;
            }
        }
        let row = (conversation + first_row).saturating_sub(hidden);
        self.areas = Areas {
            conversation,
            composer: Some(ComposerArea {
                row,
                column: column_offset,
                rows: composer_rows,
            }),
        };
        Frame {
            lines,
            cursor: Some((
                conversation + first_row + cursor.0 - hidden,
                column_offset + cursor.1,
            )),
            scrolling: conversation,
        }
    }

    fn pulse(&self) -> Style {
        let step = self.started.elapsed().as_millis() / PULSE_INTERVAL.as_millis();
        theme::pulse(usize::try_from(step).unwrap_or(0))
    }

    fn popup_lines(&self, height: usize, width: usize) -> Vec<Line> {
        let width = width.saturating_sub(2 * MARGIN);
        let mut popup = if let Some(menu) = &self.menu {
            menu.lines(height, width)
        } else if self.mentions.open() {
            self.mentions.lines(height, width)
        } else {
            self.popup.lines(height, width)
        };
        for row in &mut popup {
            let mut line = std::mem::take(row);
            if line.text().starts_with("› ") {
                line.pad_to(width);
                line = line.painted(theme::active());
            }
            *row = prompt::indented(line, MARGIN);
        }
        popup
    }

    fn activity_line(&self, width: usize, pulse: Style) -> Line {
        let status = self.status(pulse).map_or_else(Line::default, indent);
        let more = if self.transcript.is_following() {
            Line::default()
        } else {
            Line::styled("↓ more below · ctrl+end  ", theme::accent())
        };
        prompt::justified(status, more, width)
    }

    fn status(&self, pulse: Style) -> Option<Line> {
        if let Some(turn) = &self.turn {
            let line = Line::styled("• ", pulse);
            if turn.interrupting {
                return Some(line.with("Interrupting…", theme::muted()));
            }
            if let Some(retry) = &turn.retry {
                let text = format!(
                    "Retrying in {}s ({}/{}): {}",
                    retry.seconds_left(),
                    retry.attempt,
                    retry.max_attempts,
                    retry.reason
                );
                return Some(line.with(&text, theme::warning()));
            }
            let text = format!(
                "Working  ({} · esc to interrupt)",
                elapsed_label(turn.started.elapsed())
            );
            return Some(line.with(&text, theme::muted()));
        }
        let agents = self.agents_awaited();
        let tasks = self.monitors - agents;
        let text = match (agents, tasks) {
            (0, 0) => return None,
            (0, _) => format!("Watching {}", counted(tasks, "background task")),
            (_, 0) => format!(
                "Waiting for {} · esc to interrupt",
                counted(agents, "agent")
            ),
            _ => format!(
                "Waiting for {} and {} · esc to interrupt the agents",
                counted(agents, "agent"),
                counted(tasks, "background task")
            ),
        };
        Some(Line::styled("○ ", theme::accent()).with(&text, theme::muted()))
    }

    pub(super) fn agents_awaited(&self) -> usize {
        self.workflow
            .as_ref()
            .map_or(0, Workflow::active_agents)
            .min(self.monitors)
    }

    fn workflow_lines(&self, width: usize, height: usize) -> Vec<Line> {
        let Some(workflow) = &self.workflow else {
            return Vec::new();
        };
        let rows = if height >= ROOMY_HEIGHT {
            WORKFLOW_ROWS
        } else {
            1
        };
        workflow
            .lines(
                &elapsed_label(workflow.elapsed()),
                width.saturating_sub(2 * MARGIN),
                rows,
            )
            .into_iter()
            .map(indent)
            .collect()
    }

    fn queued_lines(&self) -> Vec<Line> {
        let mut lines: Vec<Line> = self
            .queued
            .iter()
            .take(SHOWN_QUEUED)
            .map(|atoms| {
                let text = plain_text(atoms);
                let first = text
                    .lines()
                    .find(|line| !line.trim().is_empty())
                    .unwrap_or_default();
                indent(Line::styled("→ ", theme::accent()).with(first.trim(), theme::muted()))
            })
            .collect();
        if self.queued.len() > SHOWN_QUEUED {
            let more = self.queued.len() - SHOWN_QUEUED;
            lines.push(indent(Line::styled(
                &format!("  {more} more queued"),
                theme::muted(),
            )));
        }
        lines
    }

    fn footer(&self, width: usize) -> Vec<Line> {
        if let Some(alert) = self.alert() {
            let rows = wrap(&alert, width.saturating_sub(2 * MARGIN));
            return rows.into_iter().map(indent).collect();
        }
        let right = if self.context_tokens > 0 {
            format!("{} tokens  ", compact_count(self.context_tokens))
        } else {
            "/ for commands  ".to_owned()
        };
        let folder = self.cwd.file_name().unwrap_or(self.cwd.as_os_str());
        let room = width.saturating_sub(2 * MARGIN + width_of(&right));
        let effort = self
            .config
            .reasoning_effort
            .as_ref()
            .map(|level| format!(" · {level}"))
            .unwrap_or_default();
        let mode = crate::commands::mode_name(self.permission);
        let sandbox = if self.permission == plif_protocol::Permission::Auto
            && self.config.permissions.sandbox
        {
            " · sandbox"
        } else {
            ""
        };
        let place = [
            format!(
                "{}{effort} · {} · {mode}{sandbox}",
                self.model,
                folder.display()
            ),
            format!("{} · {mode}{sandbox}", self.model),
            format!("{} · {}", self.model, self.cwd_label),
            format!("{} · {}", self.model, folder.display()),
        ]
        .into_iter()
        .find(|place| width_of(place) <= room)
        .unwrap_or_else(|| self.model.clone());
        vec![prompt::justified(
            indent(Line::styled(&self.model, theme::code_block()).with(
                place.strip_prefix(&self.model).unwrap_or_default(),
                theme::muted(),
            )),
            Line::styled(&right, theme::muted()),
            width,
        )]
    }

    fn alert(&self) -> Option<Line> {
        if self.exit_armed.is_some() {
            return Some(Line::styled(
                "Press Ctrl+C again to quit.",
                theme::warning(),
            ));
        }
        self.flash.as_ref().map(|flash| {
            let style = match flash.kind {
                NoteKind::Notice => theme::muted(),
                NoteKind::Warning => theme::warning(),
                NoteKind::Error => theme::failure(),
            };
            Line::styled(&flash.text, style)
        })
    }
}

fn indent(line: Line) -> Line {
    prompt::indented(line, MARGIN)
}

fn counted(count: usize, what: &str) -> String {
    format!("{count} {what}{}", if count == 1 { "" } else { "s" })
}

pub(super) fn elapsed_label(elapsed: Duration) -> String {
    let seconds = elapsed.as_secs();
    if seconds < 60 {
        format!("{seconds}s")
    } else {
        format!("{}m {:02}s", seconds / 60, seconds % 60)
    }
}
