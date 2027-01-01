use plif_protocol::{ErrorCode, ToolOutput, ToolSpec};
use serde::Deserialize;
use serde_json::json;

use crate::failure::{Failure, call};
use crate::files::{Editable, FileContext, write_atomic};
use crate::text;

#[derive(Debug, Deserialize)]
pub(crate) struct Input {
    path: String,
    old_string: String,
    new_string: String,
    #[serde(default)]
    replace_all: bool,
}

pub(crate) fn spec() -> ToolSpec {
    ToolSpec {
        name: "update".to_owned(),
        description: include_str!("update.md").trim_end().to_owned(),
        parameters: json!({
            "type": "object",
            "properties": {
                "path": { "type": "string", "description": "File path, relative to the working directory or absolute." },
                "old_string": { "type": "string", "description": "Exact text to replace, unique in the file unless replace_all is true." },
                "new_string": { "type": "string", "description": "Replacement text." },
                "replace_all": { "type": "boolean", "description": "Replace every occurrence of old_string. Default false." }
            },
            "required": ["path", "old_string", "new_string"],
            "additionalProperties": false
        }),
    }
}

pub(crate) fn run(ctx: &FileContext, input: Input) -> ToolOutput {
    update(ctx, &input).unwrap_or_else(Into::into)
}

fn update(ctx: &FileContext, input: &Input) -> Result<ToolOutput, Failure> {
    let (path, display) = ctx.locate(&input.path)?;
    let old = text::normalize_newlines(&input.old_string);
    let new = text::normalize_newlines(&input.new_string);
    if old.is_empty() {
        return Err(Failure::arguments(
            "old_string is empty, so there is nothing to locate.",
            "Copy the text to replace from read. To insert, use a neighboring line as old_string and repeat it in new_string. For a new file use write.",
        ));
    }
    if old == new {
        return Err(Failure::new(
            ErrorCode::NothingToChange,
            "old_string and new_string are identical, so nothing would change.",
            "Check whether the change is already in the file. If it is, move on.",
        ));
    }
    let Editable { key, file } = ctx.load_to_edit(&path, &display)?;
    let positions: Vec<usize> = file
        .text
        .match_indices(&old)
        .map(|(index, _)| index)
        .collect();
    let Some(&first) = positions.first() else {
        return Err(not_found(&file.text, &old, &display));
    };
    if positions.len() > 1 && !input.replace_all {
        let lines: Vec<String> = positions
            .iter()
            .take(10)
            .map(|&index| text::line_of(&file.text, index).to_string())
            .collect();
        return Err(Failure::new(
            ErrorCode::TextAmbiguous,
            format!(
                "old_string appears {} times in {display} (lines {}), so Plif cannot tell which one you mean.",
                positions.len(),
                lines.join(", ")
            ),
            "Add neighboring lines to old_string until only one place matches, or set replace_all to true to change every one of them.",
        ));
    }
    let updated = if input.replace_all {
        file.text.replace(&old, &new)
    } else {
        file.text.replacen(&old, &new, 1)
    };
    let bytes = text::encode(&updated, file.bom, file.crlf);
    write_atomic(&path, &bytes).map_err(|error| Failure::io(&error, &display))?;
    ctx.files.record_edit(key, &bytes);
    let line = text::line_of(&file.text, first);
    let count = if input.replace_all {
        positions.len()
    } else {
        1
    };
    let occurrences = if count == 1 {
        "1 occurrence".to_owned()
    } else {
        format!("{count} occurrences")
    };
    Ok(ToolOutput::ok(
        format!("Updated {display}: replaced {occurrences}, starting at line {line}."),
        format!("{display} · {occurrences} at line {line}"),
    )
    .with_change(path, Some(file.text), updated))
}

fn not_found(text: &str, old: &str, display: &str) -> Failure {
    let read_near = |line: usize| {
        call(
            "read",
            &[
                ("path", json!(display)),
                ("offset", json!(line.saturating_sub(3).max(1))),
                ("limit", json!(40)),
            ],
        )
    };
    let fail = |detail: &str, next: String| {
        Failure::new(
            ErrorCode::TextNotFound,
            format!("old_string was not found in {display}.{detail}"),
            next,
        )
    };
    let numbered = old
        .lines()
        .filter(|line| !line.trim().is_empty())
        .all(|line| {
            line.split_once('\t')
                .is_some_and(|(prefix, _)| prefix.trim().parse::<usize>().is_ok())
        });
    if numbered {
        return fail(
            " It carries the `N<TAB>` line prefixes that read adds.",
            "Send the same text without the numbers and tabs at the start of each line.".to_owned(),
        );
    }
    let candidates: Vec<usize> = old
        .lines()
        .map(str::trim)
        .find(|line| !line.is_empty())
        .map(|first_line| {
            text.lines()
                .enumerate()
                .filter(|(_, line)| line.trim() == first_line)
                .take(5)
                .map(|(index, _)| index + 1)
                .collect()
        })
        .unwrap_or_default();
    match candidates.first() {
        Some(&line) => fail(
            &format!(
                " Its first line matches line(s) {} when whitespace is ignored, so the indentation or a later line differs.",
                candidates
                    .iter()
                    .map(usize::to_string)
                    .collect::<Vec<_>>()
                    .join(", ")
            ),
            format!("{} and copy the block exactly.", read_near(line)),
        ),
        None => fail(
            " Not even its first line is there: the text moved, changed or never existed.",
            match longest_word(old) {
                Some(word) => format!(
                    "Locate it with {}, read that part and copy the block exactly.",
                    call(
                        "grep",
                        &[("pattern", json!(word)), ("path", json!(display))]
                    )
                ),
                None => format!(
                    "{} again and copy the block exactly.",
                    call("read", &[("path", json!(display))])
                ),
            },
        ),
    }
}

fn longest_word(text: &str) -> Option<&str> {
    text.split(|character: char| !(character.is_alphanumeric() || character == '_'))
        .max_by_key(|word| word.len())
        .filter(|word| word.len() > 2)
}

#[cfg(test)]
#[path = "update_tests.rs"]
mod tests;
