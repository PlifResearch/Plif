use std::fmt::Display;

use crate::{ErrorCode, Part};

const MAX_CHANGE_BYTES: usize = 512 * 1024;
const MAX_SUMMARY_CHARS: usize = 120;

#[derive(Debug, Clone, PartialEq)]
pub struct ToolSpec {
    pub name: String,
    pub description: String,
    pub parameters: serde_json::Value,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct FileChange {
    pub path: std::path::PathBuf,
    pub old: Option<String>,
    pub new: String,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ToolOutput {
    pub changes: Vec<FileChange>,
    pub content: Vec<Part>,
    pub is_error: bool,
    pub summary: String,
}

impl ToolOutput {
    pub fn with_change(
        mut self,
        path: std::path::PathBuf,
        old: Option<String>,
        new: String,
    ) -> Self {
        if new.len() + old.as_ref().map_or(0, String::len) <= MAX_CHANGE_BYTES {
            self.changes.push(FileChange { path, old, new });
        }
        self
    }

    pub fn ok(text: impl Into<String>, summary: impl Into<String>) -> Self {
        Self {
            changes: Vec::new(),
            content: vec![Part::Text(text.into())],
            is_error: false,
            summary: summary.into(),
        }
    }

    pub fn error(text: impl Into<String>) -> Self {
        let text = text.into();
        let summary = headline(&text);
        Self {
            changes: Vec::new(),
            content: vec![Part::Text(text)],
            is_error: true,
            summary,
        }
    }

    pub fn failure(code: ErrorCode, what: impl Display, next: impl Display) -> Self {
        let what = what.to_string();
        let mut output = Self::error(format!("error[{code}]: {what}\nnext: {next}"));
        output.summary = headline(&what);
        output
    }

    pub fn text(&self) -> String {
        self.content
            .iter()
            .filter_map(|part| match part {
                Part::Text(text) => Some(text.as_str()),
                Part::Image(_) => None,
            })
            .collect::<Vec<_>>()
            .join("\n")
    }
}

fn headline(text: &str) -> String {
    text.lines()
        .next()
        .unwrap_or_default()
        .chars()
        .take(MAX_SUMMARY_CHARS)
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_failure_carries_code_cause_and_next_step_and_shows_people_only_the_cause() {
        let output = ToolOutput::failure(
            ErrorCode::FileChanged,
            "a.txt changed on disk.\nSecond line.",
            "Read it again.",
        );
        assert!(output.is_error);
        assert_eq!(
            output.text(),
            "error[FILE_CHANGED]: a.txt changed on disk.\nSecond line.\nnext: Read it again."
        );
        assert_eq!(output.summary, "a.txt changed on disk.");
    }
}
