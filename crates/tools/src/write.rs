use std::path::Path;
use std::{fs, io};

use plif_protocol::{ToolOutput, ToolSpec};
use serde::Deserialize;
use serde_json::json;

use crate::failure::Failure;
use crate::files::{FileContext, write_atomic};
use crate::paths;
use crate::text::{self, Decoded, TextFile};

#[derive(Debug, Deserialize)]
pub(crate) struct Input {
    path: String,
    content: String,
}

pub(crate) fn spec() -> ToolSpec {
    ToolSpec {
        name: "write".to_owned(),
        description: include_str!("write.md").trim_end().to_owned(),
        parameters: json!({
            "type": "object",
            "properties": {
                "path": { "type": "string", "description": "File path, relative to the working directory or absolute." },
                "content": { "type": "string", "description": "The complete new content of the file." }
            },
            "required": ["path", "content"],
            "additionalProperties": false
        }),
    }
}

pub(crate) fn run(ctx: &FileContext, input: Input) -> ToolOutput {
    write(ctx, &input).unwrap_or_else(Into::into)
}

fn write(ctx: &FileContext, input: &Input) -> Result<ToolOutput, Failure> {
    let (path, display) = ctx.locate(&input.path)?;
    let old = match fs::metadata(&path) {
        Err(error) if error.kind() == io::ErrorKind::NotFound => None,
        _ => Some(current(ctx, &path, &display)?),
    };
    let (bom, crlf) = old
        .as_ref()
        .map_or((false, false), |file| (file.bom, file.crlf));
    let bytes = text::encode(&input.content, bom, crlf);
    write_atomic(&path, &bytes).map_err(|error| Failure::io(&error, &display))?;
    ctx.files.record(paths::state_key(&path), &bytes);
    let lines = input.content.lines().count();
    let verb = if old.is_some() {
        "Overwrote"
    } else {
        "Created"
    };
    Ok(ToolOutput::ok(
        format!("{verb} {display} ({lines} lines)."),
        format!("{} {display} · {lines} lines", verb.to_lowercase()),
    )
    .with_change(
        path,
        old.map(|file| file.text),
        text::normalize_newlines(&input.content),
    ))
}

fn current(ctx: &FileContext, path: &Path, display: &str) -> Result<TextFile, Failure> {
    let bytes = ctx.load(path, display)?;
    let file = match text::decode(&bytes) {
        Decoded::Text(file) => file,
        other => return Err(ctx.not_text(&other, display)),
    };
    ctx.files
        .verify_whole(&paths::state_key(path), &bytes)
        .map_err(|staleness| staleness.explain(display))?;
    Ok(file)
}

#[cfg(test)]
#[path = "write_tests.rs"]
mod tests;
