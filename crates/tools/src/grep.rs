use std::fs::{self, File};
use std::io::{BufRead, BufReader, Read};
use std::ops::ControlFlow;
use std::path::Path;

use ignore::Walk;
use ignore::overrides::{Override, OverrideBuilder};
use plif_protocol::{ToolOutput, ToolSpec};
use regex::{Regex, RegexBuilder};
use serde::Deserialize;
use serde_json::json;
use tokio_util::sync::CancellationToken;

use crate::failure::Failure;
use crate::files::FileContext;
use crate::lines;
use crate::paths;
use crate::walk::walker;

const MAX_FILE: u64 = 8 * 1024 * 1024;
const MAX_SCAN: usize = 256 * 1024 * 1024;
const MAX_ENTRIES: usize = 50_000;
const MAX_OUTPUT: usize = 32 * 1024;
const MAX_LINE: usize = 64 * 1024;
const CANCEL_EVERY: usize = 512;

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
pub(crate) struct Input {
    pattern: String,
    path: Option<String>,
    glob: Option<String>,
    #[serde(default)]
    literal: bool,
    #[serde(default)]
    ignore_case: bool,
    #[serde(default)]
    hidden: bool,
    limit: Option<usize>,
}

pub(crate) fn spec() -> ToolSpec {
    ToolSpec {
        name: "grep".into(),
        description: "Find the lines that match a pattern in one file or a whole folder. Returns path:line:text. Skips hidden and ignored files, links, binaries, and files above 8 MiB unless path names that very file. A match is not a reading of the file: use read before an edit.".into(),
        parameters: json!({
            "type":"object",
            "properties":{
                "pattern":{"type":"string","minLength":1,"description":"Rust regex, or plain text with literal=true."},
                "path":{"type":"string","description":"File or directory. Defaults to the working directory."},
                "glob":{"type":"string","description":"Filter file names, e.g. *.rs, *.{ts,tsx} or src/**/*.ts. A ! in front leaves them out: !*.test.ts."},
                "literal":{"type":"boolean"},
                "ignore_case":{"type":"boolean"},
                "hidden":{"type":"boolean","description":"Include hidden entries. Default false."},
                "limit":{"type":"integer","minimum":1,"maximum":200,"default":50}
            },
            "required":["pattern"],"additionalProperties":false
        }),
    }
}

pub(crate) fn run(ctx: &FileContext, input: Input, cancel: &CancellationToken) -> ToolOutput {
    grep(ctx, input, cancel).unwrap_or_else(Into::into)
}

fn grep(
    ctx: &FileContext,
    input: Input,
    cancel: &CancellationToken,
) -> Result<ToolOutput, Failure> {
    if cancel.is_cancelled() {
        return Err(Failure::interrupted("grep"));
    }
    let limit = input.limit.unwrap_or(50);
    if !(1..=200).contains(&limit) || input.pattern.is_empty() {
        return Err(Failure::arguments(
            "grep needs a nonempty pattern and a limit of 1 to 200 lines.",
            "Correct the argument and call grep again.",
        ));
    }
    let regex = compile(&input)?;
    let (root, display) = ctx.locate(input.path.as_deref().unwrap_or("."))?;
    let meta = fs::symlink_metadata(&root).map_err(|error| Failure::io(&error, &display))?;
    if !meta.is_file() && !meta.is_dir() {
        return Err(Failure::special_file(&display));
    }
    let base = if meta.is_file() {
        root.parent().unwrap_or(&root)
    } else {
        &root
    };
    let filter = glob_filter(base, input.glob.as_deref())?;
    let mut hits = Hits::new(limit);
    if meta.is_dir() {
        hits.left_out = Some(if input.hidden {
            "Ignored files"
        } else {
            "Hidden and ignored files"
        });
    }
    if meta.is_file() && meta.len() > MAX_FILE {
        search_large_file(&root, &display, &regex, &mut hits, cancel)?;
        return Ok(hits.finish());
    }
    let mut scanned = 0;
    let mut bytes = Vec::new();
    for (index, entry) in walk(&root, input.hidden).enumerate() {
        if cancel.is_cancelled() {
            return Err(Failure::interrupted("grep"));
        }
        if index >= MAX_ENTRIES || scanned >= MAX_SCAN {
            hits.truncated = true;
            break;
        }
        let Ok(entry) = entry else {
            hits.skipped += 1;
            continue;
        };
        if !entry.file_type().is_some_and(|kind| kind.is_file())
            || filter.matched(entry.path(), false).is_ignore()
        {
            continue;
        }
        let path = entry.path();
        if entry.metadata().is_ok_and(|m| m.len() > MAX_FILE) {
            hits.skipped += 1;
            continue;
        }
        bytes.clear();
        if let Err(error) =
            File::open(path).and_then(|file| file.take(MAX_FILE + 1).read_to_end(&mut bytes))
        {
            if meta.is_file() {
                return Err(Failure::io(&error, &display));
            }
            hits.skipped += 1;
            continue;
        }
        scanned += bytes.len();
        if bytes.len() as u64 > MAX_FILE || bytes.contains(&0) {
            hits.skipped += 1;
            continue;
        }
        let Ok(text) = std::str::from_utf8(&bytes) else {
            hits.skipped += 1;
            continue;
        };
        let shown = paths::display(&ctx.cwd, path);
        let mut counted = false;
        for (i, line) in text.trim_start_matches('\u{feff}').lines().enumerate() {
            if i % CANCEL_EVERY == 0 && cancel.is_cancelled() {
                return Err(Failure::interrupted("grep"));
            }
            if !hits.check(&regex, &shown, i + 1, line, &mut counted) {
                return Ok(hits.finish());
            }
        }
    }
    Ok(hits.finish())
}

fn compile(input: &Input) -> Result<Regex, Failure> {
    let pattern = if input.literal {
        regex::escape(&input.pattern)
    } else {
        input.pattern.clone()
    };
    RegexBuilder::new(&pattern)
        .case_insensitive(input.ignore_case)
        .build()
        .map_err(|error| {
            Failure::arguments(
                format!("Invalid grep pattern: {error}"),
                "Correct the regex, or set literal to true to search the text exactly as written.",
            )
        })
}

fn glob_filter(base: &Path, glob: Option<&str>) -> Result<Override, Failure> {
    let invalid = |error: ignore::Error| {
        Failure::arguments(
            format!("Invalid grep glob: {error}"),
            "Use a file pattern such as *.rs or src/**/*.ts.",
        )
    };
    let mut filter = OverrideBuilder::new(base);
    if let Some(glob) = glob {
        filter.add(glob).map_err(invalid)?;
    }
    filter.build().map_err(invalid)
}

fn walk(root: &Path, hidden: bool) -> Walk {
    // a positive glob given to WalkBuilder::overrides would bypass .gitignore
    walker(root)
        .hidden(!hidden)
        .sort_by_file_name(|a, b| a.cmp(b))
        .filter_entry(|entry| entry.depth() == 0 || entry.file_name() != ".git")
        .build()
}

fn search_large_file(
    path: &Path,
    display: &str,
    regex: &Regex,
    hits: &mut Hits,
    cancel: &CancellationToken,
) -> Result<(), Failure> {
    let failed = |error: std::io::Error| Failure::io(&error, display);
    let mut reader = BufReader::with_capacity(256 * 1024, File::open(path).map_err(failed)?);
    let head = reader.fill_buf().map_err(failed)?;
    if head.iter().take(8192).any(|&byte| byte == 0) {
        hits.skipped += 1;
        return Ok(());
    }
    let mut counted = false;
    lines::scan(reader, MAX_LINE, |line| {
        if line.number % CANCEL_EVERY == 0 && cancel.is_cancelled() {
            return ControlFlow::Break(());
        }
        if hits.check(regex, display, line.number, &line.text(), &mut counted) {
            ControlFlow::Continue(())
        } else {
            ControlFlow::Break(())
        }
    })
    .map_err(failed)?;
    if cancel.is_cancelled() {
        return Err(Failure::interrupted("grep"));
    }
    Ok(())
}

struct Hits {
    limit: usize,
    text: String,
    lines: usize,
    files: usize,
    skipped: usize,
    truncated: bool,
    left_out: Option<&'static str>,
}

impl Hits {
    fn new(limit: usize) -> Self {
        Self {
            limit,
            text: String::new(),
            lines: 0,
            files: 0,
            skipped: 0,
            truncated: false,
            left_out: None,
        }
    }

    fn check(
        &mut self,
        regex: &Regex,
        path: &str,
        number: usize,
        line: &str,
        counted: &mut bool,
    ) -> bool {
        let Some(found) = regex.find(line) else {
            return true;
        };
        let start = line.floor_char_boundary(found.start().saturating_sub(160));
        let end = line.floor_char_boundary((start + 512).min(line.len()));
        let before = if start > 0 { "…" } else { "" };
        let after = if end < line.len() { "…" } else { "" };
        let row = format!("{path}:{number}:{before}{}{after}\n", &line[start..end]);
        if self.lines == self.limit || self.text.len() + row.len() > MAX_OUTPUT {
            self.truncated = true;
            return false;
        }
        if !*counted {
            *counted = true;
            self.files += 1;
        }
        self.lines += 1;
        self.text.push_str(&row);
        true
    }

    fn finish(self) -> ToolOutput {
        let Self {
            mut text,
            lines,
            files,
            skipped,
            truncated,
            left_out,
            ..
        } = self;
        let mut summary = format!(
            "{lines} matching line{} in {files} file{}",
            if lines == 1 { "" } else { "s" },
            if files == 1 { "" } else { "s" }
        );
        if lines == 0 {
            text.push_str("No matches in the searched text.\n");
            if let Some(files) = left_out {
                text.push_str(&format!("{files} were not part of it.\n"));
            }
        }
        if truncated {
            summary.push_str(" · partial");
            text.push_str("Partial results. Narrow the path, glob or pattern.\n");
        }
        if skipped > 0 {
            text.push_str(&format!(
                "Skipped {skipped} unreadable, large or non-text entries.\n"
            ));
            summary.push_str(&format!(" · {skipped} skipped"));
        }
        ToolOutput::ok(text.trim_end_matches('\n').to_owned(), summary)
    }
}
