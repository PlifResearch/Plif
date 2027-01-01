use std::fs::{self, File};
use std::io::{BufRead, BufReader};
use std::ops::ControlFlow;
use std::path::Path;

use base64::Engine;
use base64::engine::general_purpose::STANDARD;
use plif_protocol::{ErrorCode, Image, Part, ToolOutput, ToolSpec};
use serde::Deserialize;
use serde_json::json;
use tokio_util::sync::CancellationToken;

use crate::coverage::Coverage;
use crate::failure::Failure;
use crate::files::{FileContext, MAX_WHOLE_FILE};
use crate::lines;
use crate::paths;
use crate::text::{self, Decoded};

const DEFAULT_LIMIT: usize = 2000;
const MAX_LINE_CHARS: usize = 2000;
const MAX_LINE_BYTES: usize = MAX_LINE_CHARS * 4;
const MAX_OUTPUT_CHARS: usize = 100_000;
const MAX_IMAGE_BYTES: usize = 10 * 1024 * 1024;
const MAX_DIR_ENTRIES: usize = 500;
const MEGABYTE: u64 = 1024 * 1024;
const CANCEL_EVERY: usize = 4096;

#[derive(Debug, Deserialize)]
pub(crate) struct Input {
    path: String,
    offset: Option<usize>,
    limit: Option<usize>,
}

pub(crate) fn spec(vision: bool) -> ToolSpec {
    let mut description = include_str!("read.md").trim_end().to_owned();
    if vision {
        description
            .push_str("\n- Images (png, jpg, gif, webp) come back as images for you to look at.");
    }
    ToolSpec {
        name: "read".to_owned(),
        description,
        parameters: json!({
            "type": "object",
            "properties": {
                "path": { "type": "string", "description": "File or directory path, relative to the working directory or absolute." },
                "offset": { "type": "integer", "minimum": 1, "description": "First line to return (1-based)." },
                "limit": { "type": "integer", "minimum": 1, "description": "Maximum number of lines to return. Default 2000." }
            },
            "required": ["path"],
            "additionalProperties": false
        }),
    }
}

pub(crate) fn run(ctx: &FileContext, input: Input, cancel: &CancellationToken) -> ToolOutput {
    read(ctx, &input, cancel).unwrap_or_else(Into::into)
}

fn read(
    ctx: &FileContext,
    input: &Input,
    cancel: &CancellationToken,
) -> Result<ToolOutput, Failure> {
    let (path, display) = ctx.locate(&input.path)?;
    let metadata = fs::metadata(&path).map_err(|error| Failure::io(&error, &display))?;
    if metadata.is_dir() {
        return list_directory(&path, &display);
    }
    if metadata.is_file() && metadata.len() > MAX_WHOLE_FILE {
        return read_part(ctx, &path, &display, metadata.len(), input, cancel);
    }
    let bytes = ctx.load(&path, &display)?;
    if let Some(media_type) = image_type(&bytes) {
        return read_image(ctx, &display, media_type, &bytes);
    }
    let file = match text::decode(&bytes) {
        Decoded::Text(file) => file,
        other => return Err(ctx.not_text(&other, &display)),
    };
    let key = paths::state_key(&path);
    if file.text.is_empty() {
        ctx.files.record(key, &bytes);
        return Ok(ToolOutput::ok(
            format!("{display} is empty."),
            format!("{display} · empty"),
        ));
    }
    let lines: Vec<&str> = file
        .text
        .strip_suffix('\n')
        .unwrap_or(&file.text)
        .split('\n')
        .collect();
    let mut page = Page::new(input);
    for (index, line) in lines.iter().enumerate().skip(page.start - 1) {
        if !page.push(index + 1, line, line.len()) {
            break;
        }
    }
    let (output, seen) = page.finish(&display, lines.len(), "")?;
    ctx.files.record_lines(key, &bytes, seen);
    Ok(output)
}

fn read_part(
    ctx: &FileContext,
    path: &Path,
    display: &str,
    size: u64,
    input: &Input,
    cancel: &CancellationToken,
) -> Result<ToolOutput, Failure> {
    let failed = |error: std::io::Error| Failure::io(&error, display);
    let file = File::open(path).map_err(failed)?;
    let mut reader = BufReader::with_capacity(256 * 1024, file);
    let head = reader.fill_buf().map_err(failed)?;
    if image_type(head).is_some() {
        return Err(image_too_large(display, size));
    }
    let start = &head[..head.len().min(8192)];
    if let decoded @ (Decoded::Binary | Decoded::Utf16) = text::decode(start) {
        return Err(ctx.not_text(&decoded, display));
    }
    let mut page = Page::new(input);
    let total = lines::scan(reader, MAX_LINE_BYTES, |line| {
        if line.number % CANCEL_EVERY == 0 && cancel.is_cancelled() {
            return ControlFlow::Break(());
        }
        if line.number >= page.start {
            page.push(line.number, &line.text(), line.bytes);
        }
        ControlFlow::Continue(())
    })
    .map_err(failed)?;
    if cancel.is_cancelled() {
        return Err(Failure::interrupted("read"));
    }
    let note = format!(
        " This file has {} MB, so Plif can read it in parts but not edit it.",
        size / MEGABYTE
    );
    Ok(page.finish(display, total, &note)?.0)
}

struct Page {
    start: usize,
    limit: usize,
    text: String,
    end: usize,
    full: bool,
    cut: Vec<usize>,
}

impl Page {
    fn new(input: &Input) -> Self {
        let start = input.offset.unwrap_or(1).max(1);
        Self {
            start,
            limit: input.limit.unwrap_or(DEFAULT_LIMIT).max(1),
            text: String::new(),
            end: start - 1,
            full: false,
            cut: Vec::new(),
        }
    }

    fn push(&mut self, number: usize, line: &str, bytes: usize) -> bool {
        if self.full || number - self.start >= self.limit {
            self.full = true;
            return false;
        }
        let mut rendered = format!("{number}\t");
        let cut = match line.char_indices().nth(MAX_LINE_CHARS) {
            Some((at, _)) => Some(at),
            None => (bytes > line.len() + 1).then_some(line.len()),
        };
        match cut {
            Some(at) => {
                rendered.push_str(&line[..at]);
                rendered.push_str(&format!("… [line cut here, {bytes} bytes in all]"));
            }
            None => rendered.push_str(line),
        }
        rendered.push('\n');
        if !self.text.is_empty() && self.text.len() + rendered.len() > MAX_OUTPUT_CHARS {
            self.full = true;
            return false;
        }
        self.cut.extend(cut.map(|_| number));
        self.text.push_str(&rendered);
        self.end = number;
        true
    }

    fn finish(
        self,
        display: &str,
        total: usize,
        note: &str,
    ) -> Result<(ToolOutput, Coverage), Failure> {
        let Self {
            start,
            end,
            mut text,
            cut,
            ..
        } = self;
        if start > total {
            return Err(Failure::new(
                ErrorCode::PastEnd,
                format!("offset {start} is past the end of {display}, which has {total} lines."),
                format!("Use an offset from 1 to {total}, or leave it out to start at the top."),
            ));
        }
        if start > 1 || end < total || !note.is_empty() {
            let more = if end < total {
                format!(" Use offset={} to read more.", end + 1)
            } else {
                String::new()
            };
            text.push_str(&format!("\n[Lines {start}-{end} of {total}.{more}{note}]"));
        }
        let summary = if start == 1 && end == total {
            format!("{display} · {total} lines")
        } else {
            format!("{display} · lines {start}-{end} of {total}")
        };
        let output = ToolOutput::ok(text.trim_end_matches('\n').to_owned(), summary);
        Ok((output, Coverage::lines(start, end, total, cut)))
    }
}

fn read_image(
    ctx: &FileContext,
    display: &str,
    media_type: &str,
    bytes: &[u8],
) -> Result<ToolOutput, Failure> {
    if !ctx.vision {
        return Err(Failure::new(
            ErrorCode::ImageUnsupported,
            format!("{display} is an image and the current model does not accept images."),
            "Work from text: ask the user to describe the image, or to pick a model that accepts images.",
        ));
    }
    if bytes.len() > MAX_IMAGE_BYTES {
        return Err(image_too_large(display, bytes.len() as u64));
    }
    Ok(ToolOutput {
        changes: Vec::new(),
        content: vec![
            Part::text(format!(
                "Image {display} ({} KB)",
                bytes.len().div_ceil(1024)
            )),
            Part::Image(Image {
                media_type: media_type.to_owned(),
                data: STANDARD.encode(bytes),
            }),
        ],
        is_error: false,
        summary: format!("{display} · image"),
    })
}

fn image_too_large(display: &str, bytes: u64) -> Failure {
    Failure::new(
        ErrorCode::FileTooLarge,
        format!(
            "{display} is an image of {} MB and Plif shows images of up to {} MB.",
            bytes / MEGABYTE,
            MAX_IMAGE_BYTES as u64 / MEGABYTE
        ),
        "Ask the user for a smaller copy, or work without the image and say so.",
    )
}

pub(crate) fn image_type(bytes: &[u8]) -> Option<&'static str> {
    if bytes.starts_with(b"\x89PNG\r\n\x1a\n") {
        Some("image/png")
    } else if bytes.starts_with(&[0xFF, 0xD8, 0xFF]) {
        Some("image/jpeg")
    } else if bytes.starts_with(b"GIF87a") || bytes.starts_with(b"GIF89a") {
        Some("image/gif")
    } else if bytes.len() >= 12 && bytes.starts_with(b"RIFF") && &bytes[8..12] == b"WEBP" {
        Some("image/webp")
    } else {
        None
    }
}

fn list_directory(path: &Path, display: &str) -> Result<ToolOutput, Failure> {
    let entries = fs::read_dir(path).map_err(|error| Failure::io(&error, display))?;
    let mut dirs = Vec::new();
    let mut files = Vec::new();
    for entry in entries.flatten() {
        let name = entry.file_name().to_string_lossy().into_owned();
        if entry.file_type().is_ok_and(|kind| kind.is_dir()) {
            dirs.push(format!("{name}/"));
        } else {
            files.push(name);
        }
    }
    dirs.sort_by_key(|name| name.to_lowercase());
    files.sort_by_key(|name| name.to_lowercase());
    let total = dirs.len() + files.len();
    let mut listing: Vec<String> = dirs
        .into_iter()
        .chain(files)
        .take(MAX_DIR_ENTRIES)
        .collect();
    if total > MAX_DIR_ENTRIES {
        listing.push(format!(
            "[{} more entries not shown. Page through all of them with ls and after.]",
            total - MAX_DIR_ENTRIES
        ));
    }
    let header = format!("Directory {display} ({total} entries)");
    Ok(ToolOutput::ok(
        if listing.is_empty() {
            header
        } else {
            format!("{header}\n{}", listing.join("\n"))
        },
        format!("{display} · {total} entries"),
    ))
}

#[cfg(test)]
#[path = "read_tests.rs"]
mod tests;
