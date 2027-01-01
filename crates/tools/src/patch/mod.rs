mod apply;
mod parse;

use std::collections::HashSet;
use std::fs;
use std::path::PathBuf;

use plif_protocol::{ErrorCode, ToolOutput, ToolSpec};
use serde::Deserialize;
use serde_json::json;

use crate::failure::{Failure, call};
use crate::files::{Editable, FileContext, write_atomic, write_atomic_like};
use crate::paths;
use crate::text::{self, Decoded};
use parse::FileOp;

#[derive(Debug, Deserialize)]
pub(crate) struct Input {
    patch: String,
}

pub(crate) fn touched_paths(patch: &str) -> Vec<String> {
    parse::parse(patch)
        .unwrap_or_default()
        .iter()
        .flat_map(|op| [Some(op.path()), op.destination()])
        .flatten()
        .map(str::to_owned)
        .collect()
}

pub(crate) fn spec() -> ToolSpec {
    ToolSpec {
        name: "apply_patch".to_owned(),
        description: include_str!("apply_patch.md").trim_end().to_owned(),
        parameters: json!({
            "type": "object",
            "properties": {
                "patch": { "type": "string", "description": "The full patch, from *** Begin Patch to *** End Patch." }
            },
            "required": ["patch"],
            "additionalProperties": false
        }),
    }
}

enum Action {
    Write {
        path: PathBuf,
        old: Option<String>,
        bytes: Vec<u8>,
    },
    Delete {
        path: PathBuf,
    },
    Move {
        from: PathBuf,
        to: PathBuf,
        old: String,
        bytes: Vec<u8>,
    },
}

pub(crate) fn run(ctx: &FileContext, input: Input) -> ToolOutput {
    match plan_all(ctx, &input.patch) {
        Ok(steps) => apply_all(ctx, steps),
        Err(mut failure) => {
            failure.what.push_str("\nNo file was changed.");
            failure.into()
        }
    }
}

fn plan_all(ctx: &FileContext, patch: &str) -> Result<Vec<(Action, String)>, Failure> {
    let ops = parse::parse(patch).map_err(|error| {
        Failure::new(
            ErrorCode::PatchInvalid,
            format!("Invalid patch: {error}"),
            "Fix that line and send the whole patch again.",
        )
    })?;
    let mut planned = Vec::with_capacity(ops.len());
    let mut seen = HashSet::new();
    for op in ops {
        let (path, display) = ctx.locate(op.path())?;
        let destination = op
            .destination()
            .map(|raw| ctx.locate(raw))
            .transpose()?
            .map(|(path, _)| path);
        for path in [Some(&path), destination.as_ref()].into_iter().flatten() {
            if !seen.insert(paths::state_key(path)) {
                return Err(Failure::new(
                    ErrorCode::PatchInvalid,
                    format!(
                        "{} appears more than once in the patch.",
                        paths::display(&ctx.cwd, path)
                    ),
                    "Merge its changes into one section, with the hunks in the order of the file.",
                ));
            }
        }
        planned.push(plan(ctx, op, path, destination, &display)?);
    }
    Ok(planned)
}

fn apply_all(ctx: &FileContext, planned: Vec<(Action, String)>) -> ToolOutput {
    let mut applied = Vec::new();
    let mut output = ToolOutput::ok("", "");
    for (action, line) in planned {
        if let Err(cause) = execute(ctx, &action) {
            let mut failure = ToolOutput::from(stopped_at(&line, &applied, cause));
            failure.changes = output.changes;
            return failure;
        }
        match action {
            Action::Write { path, bytes, old } => {
                if let Decoded::Text(new) = text::decode(&bytes) {
                    output = output.with_change(path, old, new.text);
                }
            }
            Action::Move {
                from,
                to,
                old,
                bytes,
            } => {
                if let Decoded::Text(new) = text::decode(&bytes) {
                    output = output
                        .with_change(from, Some(old), String::new())
                        .with_change(to, None, new.text);
                }
            }
            Action::Delete { .. } => {}
        }
        applied.push(line);
    }
    let summary = applied.join(", ");
    output.content = vec![plif_protocol::Part::text(format!(
        "Patch applied:\n{}",
        applied.join("\n")
    ))];
    output.summary = summary;
    output
}

fn stopped_at(line: &str, applied: &[String], cause: Failure) -> Failure {
    if applied.is_empty() {
        return Failure::new(
            cause.code,
            format!(
                "{} This was the first step, so no file was changed.",
                cause.what
            ),
            cause.next,
        );
    }
    Failure::new(
        ErrorCode::PatchPartial,
        format!(
            "The patch stopped halfway, at `{line}`: {}\nAlready applied:\n{}",
            cause.what,
            applied.join("\n")
        ),
        format!(
            "Keep what was applied and send a new patch with only the remaining sections. About the step that failed: {}",
            cause.next
        ),
    )
}

fn plan(
    ctx: &FileContext,
    op: FileOp,
    path: PathBuf,
    destination: Option<PathBuf>,
    display: &str,
) -> Result<(Action, String), Failure> {
    match op {
        FileOp::Add { contents, .. } => {
            if path.exists() {
                return Err(Failure::new(
                    ErrorCode::FileExists,
                    format!("{display} already exists, and *** Add File only creates new files."),
                    "Read it, then use *** Update File for part of it or write to replace all of it.",
                ));
            }
            Ok((
                Action::Write {
                    path,
                    old: None,
                    bytes: text::encode(&contents, false, false),
                },
                format!("A {display}"),
            ))
        }
        FileOp::Delete { .. } => {
            let metadata = fs::metadata(&path).map_err(|error| Failure::io(&error, display))?;
            if metadata.is_dir() {
                return Err(Failure::directory(display));
            }
            if !metadata.is_file() {
                return Err(Failure::special_file(display));
            }
            Ok((Action::Delete { path }, format!("D {display}")))
        }
        FileOp::Update { hunks, .. } => {
            let Editable { file, .. } = ctx.load_to_edit(&path, display)?;
            let updated = apply::apply_hunks(&file.text, &hunks, display).map_err(|what| {
                Failure::new(
                    ErrorCode::PatchMismatch,
                    what,
                    format!(
                        "{} again and resend the patch with lines copied from it.",
                        call("read", &[("path", json!(display))])
                    ),
                )
            })?;
            let bytes = text::encode(&updated, file.bom, file.crlf);
            match destination {
                Some(to) => {
                    let target_display = paths::display(&ctx.cwd, &to);
                    if to.exists() {
                        return Err(Failure::new(
                            ErrorCode::FileExists,
                            format!(
                                "Cannot move {display} to {target_display}: the target already exists."
                            ),
                            "Pick another name, or ask the user whether the existing file can go.",
                        ));
                    }
                    Ok((
                        Action::Move {
                            from: path,
                            to,
                            old: file.text,
                            bytes,
                        },
                        format!("R {display} -> {target_display}"),
                    ))
                }
                None => Ok((
                    Action::Write {
                        path,
                        bytes,
                        old: Some(file.text),
                    },
                    format!("M {display}"),
                )),
            }
        }
    }
}

fn execute(ctx: &FileContext, action: &Action) -> Result<(), Failure> {
    let describe = |error: std::io::Error, path: &PathBuf| {
        Failure::io(&error, &paths::display(&ctx.cwd, path))
    };
    match action {
        Action::Write { path, bytes, .. } => {
            write_atomic(path, bytes).map_err(|error| describe(error, path))?;
            ctx.files.record_edit(paths::state_key(path), bytes);
        }
        Action::Delete { path } => {
            let key = paths::state_key(path);
            fs::remove_file(path).map_err(|error| describe(error, path))?;
            ctx.files.forget(&key);
        }
        Action::Move {
            from, to, bytes, ..
        } => {
            write_atomic_like(from, to, bytes).map_err(|error| describe(error, to))?;
            let key = paths::state_key(from);
            fs::remove_file(from).map_err(|error| describe(error, from))?;
            ctx.files.renamed(&key, paths::state_key(to), bytes);
        }
    }
    Ok(())
}

#[cfg(test)]
#[path = "patch_tests.rs"]
mod tests;
