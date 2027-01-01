use crossterm::event::{KeyCode, KeyEvent, KeyModifiers};
use plif_protocol::{Interaction, Reply};

use crate::composer::Composer;
use crate::home;
use crate::prompt;
use crate::terminal::Frame;
use crate::text::{Line, Style, sanitize, wrap};
use crate::theme;

pub(super) struct Dialog {
    pub id: u64,
    request: Interaction,
    answers: Vec<Vec<String>>,
    selected: usize,
    checked: [bool; 4],
    input: Composer,
    editing: bool,
    scroll: usize,
}

impl Dialog {
    pub fn new(id: u64, request: Interaction) -> Self {
        Self {
            id,
            request,
            answers: Vec::new(),
            selected: 0,
            checked: [false; 4],
            input: Composer::default(),
            editing: false,
            scroll: 0,
        }
    }

    pub fn paste(&mut self, text: &str) {
        if let Interaction::Questions(q) = &self.request {
            self.selected = q[self.answers.len()].options.len();
        } else if !self.editing {
            self.selected = 2;
        }
        self.input.insert_str(text);
    }

    pub fn key(&mut self, key: &KeyEvent) -> Option<Reply> {
        let ctrl_g =
            key.code == KeyCode::Char('g') && key.modifiers.contains(KeyModifiers::CONTROL);
        if self.editing {
            if ctrl_g || key.code == KeyCode::Esc {
                if ctrl_g
                    && !self.input.is_blank()
                    && let Interaction::Plan { markdown, .. } = &mut self.request
                {
                    *markdown = self.input.text();
                }
                self.input.clear();
                self.editing = false;
            } else {
                match key.code {
                    KeyCode::Up => self.input.up(),
                    KeyCode::Down => self.input.down(),
                    KeyCode::Enter => self.input.insert_str("\n"),
                    _ => {
                        self.input.edit_key(key);
                    }
                }
            }
            return None;
        }
        if key.code == KeyCode::Esc {
            return Some(Reply::Cancel);
        }
        let count = match &self.request {
            Interaction::Questions(q) => q[self.answers.len()].options.len() + 1,
            Interaction::Plan { markdown, .. } => {
                if ctrl_g {
                    self.editing = true;
                    self.input.set_text(markdown);
                    return None;
                }
                if key.code == KeyCode::PageDown {
                    self.scroll = self.scroll.saturating_add(6);
                    return None;
                }
                if key.code == KeyCode::PageUp {
                    self.scroll = self.scroll.saturating_sub(6);
                    return None;
                }
                3
            }
        };
        match key.code {
            KeyCode::Up => self.selected = (self.selected + count - 1) % count,
            KeyCode::Down | KeyCode::Tab => self.selected = (self.selected + 1) % count,
            KeyCode::Enter => match &self.request {
                Interaction::Plan { markdown, .. } => {
                    if self.selected < 2 {
                        return Some(Reply::Approve {
                            markdown: markdown.clone(),
                            clear: self.selected == 1,
                        });
                    }
                    if self.input.is_blank() {
                        return Some(Reply::Cancel);
                    }
                    return Some(Reply::Revise(self.input.text()));
                }
                Interaction::Questions(questions) => {
                    let q = &questions[self.answers.len()];
                    let mut answers: Vec<_> = q
                        .options
                        .iter()
                        .enumerate()
                        .filter(|(i, _)| self.checked[*i])
                        .map(|(_, opt)| opt.label.clone())
                        .collect();
                    if self.selected == q.options.len() {
                        if !self.input.is_blank() {
                            answers.push(self.input.text());
                        }
                        if answers.is_empty() {
                            return None;
                        }
                    } else if answers.is_empty() {
                        answers.push(q.options[self.selected].label.clone());
                    }
                    self.answers.push(answers);
                    if self.answers.len() == questions.len() {
                        return Some(Reply::Answers(std::mem::take(&mut self.answers)));
                    }
                    self.checked = [false; 4];
                    self.selected = 0;
                    self.input.clear();
                }
            },
            _ if self.selected + 1 == count => {
                self.input.edit_key(key);
            }
            KeyCode::Char(' ') if matches!(&self.request, Interaction::Questions(q) if q[self.answers.len()].multi_select) =>
            {
                self.checked[self.selected] = !self.checked[self.selected];
            }
            _ => {}
        }
        None
    }

    pub fn frame(&mut self, width: usize, height: usize) -> Frame {
        let w = width.saturating_sub(4).max(1);
        let mut lines = Vec::new();
        let heading = |s: &str| Line::styled(s, theme::accent().bold());
        let hint = |s: &str| Line::styled(s, theme::muted());
        let input = if self.editing {
            lines.push(heading("Edit plan · ctrl+g save draft · esc discard"));
            true
        } else {
            match &self.request {
                Interaction::Questions(questions) => {
                    let q = &questions[self.answers.len()];
                    lines.push(heading(&format!(
                        "Question {} of {}",
                        self.answers.len() + 1,
                        questions.len()
                    )));
                    lines.extend(wrap(
                        &Line::styled(&sanitize(&q.question), Style::default().bold()),
                        w,
                    ));
                    lines.push(Line::default());
                    for (i, option) in q.options.iter().enumerate() {
                        let check = if !q.multi_select {
                            ""
                        } else if self.checked[i] {
                            "[x] "
                        } else {
                            "[ ] "
                        };
                        let title = format!("{check}{}", sanitize(&option.label));
                        lines.push(prompt::choice(&title, "", self.selected == i, 0, w));
                        if !option.description.is_empty() {
                            lines.extend(wrap(
                                &hint(&format!("  {}", sanitize(&option.description))),
                                w,
                            ));
                        }
                    }
                    let other = self.selected == q.options.len();
                    lines.push(prompt::choice("Other", "", other, 0, w));
                    let controls = if q.multi_select {
                        "↑↓ move · space toggle · enter confirm · esc cancel"
                    } else {
                        "↑↓ choose · enter confirm · esc cancel"
                    };
                    lines.push(hint(controls));
                    other
                }
                Interaction::Plan { path, markdown } => {
                    lines.push(heading("Review plan"));
                    lines.push(hint(path).truncate(w));
                    let preview: Vec<_> = markdown
                        .lines()
                        .flat_map(|s| wrap(&Line::raw(&sanitize(s)), w))
                        .collect();
                    let rows = height
                        .saturating_sub(if self.selected == 2 { 13 } else { 9 })
                        .max(1);
                    self.scroll = self.scroll.min(preview.len().saturating_sub(rows));
                    lines.extend(preview.into_iter().skip(self.scroll).take(rows));
                    lines.push(Line::default());
                    for (i, label) in [
                        "Approve and execute in Auto",
                        "Approve with a fresh context",
                        "Keep planning",
                    ]
                    .into_iter()
                    .enumerate()
                    {
                        lines.push(prompt::choice(label, "", self.selected == i, 0, w));
                    }
                    lines.push(hint(
                        "↑↓ choose · enter confirm · pgup/dn read · ctrl+g edit · esc pause",
                    ));
                    self.selected == 2
                }
            }
        };
        let mut cursor = None;
        if input {
            let placeholder = if matches!(self.request, Interaction::Plan { .. }) {
                "What should change?"
            } else {
                "Type an answer"
            };
            let rows = height.saturating_sub(lines.len() + 2).max(1);
            let (body, (r, c)) = self.input.view(prompt::inner_width(w), rows, placeholder);
            cursor = Some((lines.len() + 1 + r, 2 + prompt::CURSOR_OFFSET.1 + c));
            lines.extend(prompt::boxed(body, w));
        }
        home::page(
            lines
                .into_iter()
                .map(|line| prompt::indented(line, 2).truncate(width))
                .collect(),
            cursor,
            height,
        )
    }
}

#[cfg(test)]
#[path = "dialog_tests.rs"]
mod tests;
