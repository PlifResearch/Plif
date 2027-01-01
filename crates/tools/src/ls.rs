use std::fmt::Write;
use std::fs;

use plif_protocol::{ErrorCode, ToolOutput, ToolSpec};
use serde::Deserialize;
use serde_json::json;
use tokio_util::sync::CancellationToken;

use crate::failure::{Failure, call};
use crate::files::FileContext;

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
pub(crate) struct Input {
    path: Option<String>,
    limit: Option<usize>,
    after: Option<String>,
}

pub(crate) fn spec() -> ToolSpec {
    ToolSpec {
        name: "ls".into(),
        description: "Portable ls -la of one directory, hidden entries included, sorted by name. Shows type, permissions or attributes, bytes and UTC modification time. Not recursive: use find to locate a file by name.".into(),
        parameters: json!({
            "type":"object",
            "properties":{
                "path":{"type":"string","description":"Directory. Defaults to the working directory."},
                "limit":{"type":"integer","minimum":1,"maximum":500,"default":100},
                "after":{"type":"string","description":"Resume after the last file name from the previous page."}
            },
            "required":[], "additionalProperties":false
        }),
    }
}

#[cfg(unix)]
fn attributes(meta: &fs::Metadata) -> String {
    use std::os::unix::fs::MetadataExt;
    let mode = meta.mode();
    let mut bits = String::new();
    for (shift, special) in [(6, 's'), (3, 's'), (0, 't')] {
        bits.push(if mode & (4 << shift) != 0 { 'r' } else { '-' });
        bits.push(if mode & (2 << shift) != 0 { 'w' } else { '-' });
        let flag = mode & (1 << (9 + shift / 3)) != 0;
        bits.push(match (mode & (1 << shift) != 0, flag) {
            (true, true) => special,
            (false, true) => special.to_ascii_uppercase(),
            (true, false) => 'x',
            _ => '-',
        });
    }
    format!("{bits} {:>3} {}:{}", meta.nlink(), meta.uid(), meta.gid())
}

#[cfg(windows)]
fn attributes(meta: &fs::Metadata) -> String {
    use std::os::windows::fs::MetadataExt;
    let bits = meta.file_attributes();
    [(1, 'r'), (2, 'h'), (4, 's'), (32, 'a'), (1024, 'l')]
        .into_iter()
        .map(|(mask, flag)| if bits & mask == 0 { '-' } else { flag })
        .collect()
}

#[cfg(not(any(unix, windows)))]
fn attributes(meta: &fs::Metadata) -> String {
    if meta.permissions().readonly() {
        "ro".into()
    } else {
        "rw".into()
    }
}

pub(crate) fn run(ctx: &FileContext, input: Input, cancel: &CancellationToken) -> ToolOutput {
    list(ctx, &input, cancel).unwrap_or_else(Into::into)
}

fn list(
    ctx: &FileContext,
    input: &Input,
    cancel: &CancellationToken,
) -> Result<ToolOutput, Failure> {
    if cancel.is_cancelled() {
        return Err(Failure::interrupted("ls"));
    }
    let limit = input.limit.unwrap_or(100);
    if !(1..=500).contains(&limit) {
        return Err(Failure::arguments(
            "ls takes a limit of 1 to 500.",
            "For a longer directory, call ls again with after set to the last name you got.",
        ));
    }
    let (path, display) = ctx.locate(input.path.as_deref().unwrap_or("."))?;
    if path.is_file() {
        return Err(Failure::new(
            ErrorCode::NotAFile,
            format!("{display} is a file, and ls lists directories."),
            format!(
                "Open it with {}.",
                call("read", &[("path", json!(display))])
            ),
        ));
    }
    let directory = fs::read_dir(&path).map_err(|error| Failure::io(&error, &display))?;
    let mut page = std::collections::BTreeMap::new();
    let mut more = false;
    for entry in directory {
        if cancel.is_cancelled() {
            return Err(Failure::interrupted("ls"));
        }
        let entry = entry.map_err(|error| Failure::io(&error, &display))?;
        let name = entry.file_name().to_string_lossy().into_owned();
        if input.after.as_ref().is_some_and(|after| &name <= after) {
            continue;
        }
        page.insert(name, entry);
        if page.len() > limit {
            page.pop_last();
            more = true;
        }
    }
    let mut output = format!("{display}\n");
    #[cfg(windows)]
    output.push_str("Attributes: r=readonly h=hidden s=system a=archive l=reparse\n");
    #[cfg(unix)]
    output.push_str("Mode       Links UID:GID\n");
    let mut shown = 0;
    let mut last = "";
    for (name, entry) in &page {
        if cancel.is_cancelled() {
            return Err(Failure::interrupted("ls"));
        }
        if output.len() > 32 * 1024 {
            more = true;
            break;
        }
        let safe = name.replace(char::is_control, "�");
        match entry.metadata() {
            Ok(meta) => {
                let kind = if meta.is_symlink() {
                    'l'
                } else if meta.is_dir() {
                    'd'
                } else if meta.is_file() {
                    '-'
                } else {
                    '?'
                };
                let stamp = meta
                    .modified()
                    .ok()
                    .and_then(|t| jiff::Timestamp::try_from(t).ok())
                    .map_or_else(
                        || "?".into(),
                        |ts| ts.strftime("%Y-%m-%d %H:%M:%SZ").to_string(),
                    );
                let suffix = if meta.is_dir() { "/" } else { "" };
                let _ = writeln!(
                    output,
                    "{kind}{} {:>10} {stamp} {safe}{suffix}",
                    attributes(&meta),
                    meta.len()
                );
            }
            Err(e) => {
                let _ = writeln!(output, "? {safe} ({e})");
            }
        }
        last = name;
        shown += 1;
    }
    if more {
        let _ = writeln!(output, "Continue with after={}", json!(last));
    } else if shown == 0 {
        output.push_str("No entries.\n");
    }
    let noun = if shown == 1 { "entry" } else { "entries" };
    Ok(ToolOutput::ok(
        output.trim_end().to_owned(),
        format!("{shown} {noun}{}", if more { " · more" } else { "" }),
    ))
}
