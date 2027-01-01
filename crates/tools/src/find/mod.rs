mod index;
mod syntax;

use std::fmt::Write as _;
use std::fs::{self, File};
use std::io::Read;
use std::path::Path;

use memchr::memmem::Finder;
use plif_protocol::{ErrorCode, ToolOutput, ToolSpec};
use serde::Deserialize;
use serde_json::json;
use tokio_util::sync::CancellationToken;

use crate::failure::Failure;
use crate::files::FileContext;
use crate::paths;
use crate::text::{self, Decoded};

pub(crate) use index::Cache;

const FILE_BYTES: u64 = 8 * 1024 * 1024;
const SCAN_BYTES: usize = 256 * 1024 * 1024;
const MAX_OUTPUT: usize = 32 * 1024;

#[derive(Deserialize, Default)]
#[serde(deny_unknown_fields)]
pub(crate) struct Input {
    path: Option<String>,
    name: Option<String>,
    line: Option<usize>,
    symbol: Option<String>,
    text: Option<String>,
    limit: Option<usize>,
    #[serde(default)]
    refresh: bool,
}

pub(crate) fn spec() -> ToolSpec {
    ToolSpec {
        name: "find".into(),
        description: "Locate a file, the place a compiler error points to, or a function. name searches file paths. path with a location such as src/lib.rs:42:9 shows that line and 10 around it. symbol shows where a function starts and ends, and text adds the lines around a fragment in it. Folder searches skip hidden, ignored and generated files. An excerpt is not a reading of the file: use read before an edit.".into(),
        parameters: json!({
            "type":"object",
            "properties":{
                "path":{"type":"string","description":"File, directory (default .) or compiler location such as src/lib.rs:42:9."},
                "name":{"type":"string","minLength":1,"description":"Case-insensitive path fragment in a directory, e.g. parser.rs."},
                "line":{"type":"integer","minimum":1,"description":"1-based line in a file. Can focus a named function."},
                "symbol":{"type":"string","minLength":1,"description":"Exact function or method name. Rust, Python, JS, TS, Go, Java, C, C++, C#."},
                "text":{"type":"string","minLength":1,"description":"Literal fragment in a file or named function."},
                "limit":{"type":"integer","minimum":1,"maximum":100},
                "refresh":{"type":"boolean","description":"Rebuild the directory index after external changes."}
            },
            "required":[], "additionalProperties":false
        }),
    }
}

pub fn location(raw: &str) -> (&str, Option<usize>) {
    let numeric = |part: &str| part.parse::<usize>().ok();
    let Some((prefix, tail)) = raw.trim().rsplit_once(':') else {
        return (raw, None);
    };
    let Some(last) = numeric(tail) else {
        return (raw, None);
    };
    if let Some((path, number)) = prefix.rsplit_once(':')
        && let Some(line) = numeric(number)
    {
        return (path, Some(line));
    }
    (prefix, Some(last))
}

pub(crate) fn run(
    ctx: &FileContext,
    input: Input,
    cache: &Cache,
    cancel: &CancellationToken,
) -> ToolOutput {
    find(ctx, input, cache, cancel).unwrap_or_else(Into::into)
}

fn find(
    ctx: &FileContext,
    mut input: Input,
    cache: &Cache,
    cancel: &CancellationToken,
) -> Result<ToolOutput, Failure> {
    if cancel.is_cancelled() {
        return Err(Failure::interrupted("find"));
    }
    let given = input.path.take();
    let (raw, suffix) = location(given.as_deref().unwrap_or("."));
    if suffix.is_some() && input.line.is_some() && suffix != input.line {
        return Err(Failure::arguments(
            "path and line name two different lines.",
            "Give the line once: in path, as in src/lib.rs:42, or in line.",
        ));
    }
    input.line = suffix.or(input.line);
    if input.line == Some(0)
        || input.limit.is_some_and(|n| !(1..=100).contains(&n))
        || [&input.name, &input.symbol, &input.text]
            .into_iter()
            .flatten()
            .any(|v| v.is_empty() || v.len() > 4096)
        || (input.line.is_some() && input.text.is_some())
    {
        return Err(Failure::arguments(
            "find takes line or text but not both, lines from 1, terms of 1 to 4096 bytes and a limit of 1 to 100.",
            "Correct the argument that breaks this and call find again.",
        ));
    }
    let (root, display) = ctx.locate(raw)?;
    let metadata = fs::symlink_metadata(&root).map_err(|error| Failure::io(&error, &display))?;
    if metadata.is_file() {
        if input.name.is_some()
            || (input.line.is_none() && input.symbol.is_none() && input.text.is_none())
        {
            return Err(Failure::arguments(
                format!("{display} is a file, and find needs to know what to look for in it."),
                "Add line, symbol or text. To see the file itself use read.",
            ));
        }
        let mut bytes = Vec::new();
        load(ctx, &root, &display, &mut bytes)?;
        return Ok(match excerpt(&root, &display, &bytes, &input, cancel)? {
            Some(snippet) => ToolOutput::ok(snippet, "1 snippet"),
            None => ToolOutput::ok("No matching definition or text.", "0 matches"),
        });
    }
    if !metadata.is_dir() {
        return Err(Failure::special_file(&display));
    }
    if input.line.is_some()
        || (input.symbol.is_none() && (input.name.is_none() || input.text.is_some()))
    {
        return Err(Failure::arguments(
            format!("{display} is a directory, and find searches directories by name or symbol."),
            "Give name for a file name or symbol for a function. For any other text use grep. For a line, give the path of the file.",
        ));
    }
    let found = directory(ctx, &root, &input, cache, cancel)?;
    if found.nothing_found && found.from_cache && cache.renew(&root, cancel)? {
        return Ok(directory(ctx, &root, &input, cache, cancel)?.output);
    }
    Ok(found.output)
}

fn load(ctx: &FileContext, path: &Path, display: &str, bytes: &mut Vec<u8>) -> Result<(), Failure> {
    bytes.clear();
    let meta = path
        .symlink_metadata()
        .map_err(|error| Failure::io(&error, display))?;
    if !meta.is_file() {
        return Err(Failure::special_file(display));
    }
    let too_large = || {
        Failure::new(
            ErrorCode::FileTooLarge,
            format!("{display} is larger than the 8 MiB that find opens."),
            "Search it with grep, then read the lines around a match with offset and limit.",
        )
    };
    if meta.len() > FILE_BYTES {
        return Err(too_large());
    }
    File::open(path)
        .and_then(|f| f.take(FILE_BYTES + 1).read_to_end(bytes))
        .map_err(|error| Failure::io(&error, display))?;
    if bytes.len() as u64 > FILE_BYTES {
        return Err(too_large());
    }
    if bytes.contains(&0) || std::str::from_utf8(bytes).is_err() {
        let kind = match text::decode(bytes) {
            Decoded::Text(_) => Decoded::Binary,
            other => other,
        };
        return Err(ctx.not_text(&kind, display));
    }
    Ok(())
}

struct Found {
    output: ToolOutput,
    nothing_found: bool,
    from_cache: bool,
}

fn directory(
    ctx: &FileContext,
    root: &Path,
    input: &Input,
    cache: &Cache,
    cancel: &CancellationToken,
) -> Result<Found, Failure> {
    let (index, from_cache) = cache.get(root, input.refresh, cancel)?;
    let filter = input
        .name
        .as_deref()
        .map(|name| {
            regex::RegexBuilder::new(&regex::escape(&name.replace('\\', "/")))
                .case_insensitive(true)
                .build()
        })
        .transpose()
        .map_err(|error| {
            Failure::arguments(
                format!("name cannot be searched: {error}"),
                "Use a shorter part of the file name.",
            )
        })?;
    let symbol = input.symbol.as_deref();
    let needle = symbol.map(Finder::new);
    let limit = input.limit.unwrap_or(if symbol.is_some() { 3 } else { 30 });
    let cacheable = input.name.is_none() && input.text.is_none();
    let known = symbol.filter(|_| cacheable).and_then(|s| index.known(s));
    let candidates: Box<dyn Iterator<Item = usize> + '_> = match &known {
        Some(ids) => Box::new(ids.iter().copied()),
        None => Box::new(0..index.paths.len()),
    };
    let mut output = String::new();
    let mut bytes = Vec::new();
    let mut hits = Vec::new();
    let (mut scanned, mut files) = (0, 0);
    let mut partial = false;
    let mut skipped = index.skipped;
    for id in candidates {
        if cancel.is_cancelled() {
            return Err(Failure::interrupted("find"));
        }
        let relative = &index.paths[id];
        if filter.as_ref().is_some_and(|re| !re.is_match(relative)) {
            continue;
        }
        if hits.len() >= limit || output.len() >= MAX_OUTPUT {
            partial = true;
            break;
        }
        let path = root.join(relative.as_ref());
        if let Some(needle) = &needle {
            if syntax::language(&path).is_none() {
                continue;
            }
            if scanned >= SCAN_BYTES || files >= 20_000 {
                partial = true;
                break;
            }
            files += 1;
            let still_inside = paths::in_project(root, relative);
            if !still_inside || load(ctx, &path, relative, &mut bytes).is_err() {
                skipped += 1;
                continue;
            }
            scanned += bytes.len();
            if needle.find(&bytes).is_none() {
                continue;
            }
            let display = paths::display(&ctx.cwd, &path);
            match excerpt(&path, &display, &bytes, input, cancel) {
                Ok(Some(snippet)) => {
                    if output.len() + snippet.len() > MAX_OUTPUT {
                        partial = true;
                        break;
                    }
                    output.push_str(&snippet);
                }
                Ok(None) => continue,
                Err(_) if cancel.is_cancelled() => return Err(Failure::interrupted("find")),
                Err(_) => {
                    skipped += 1;
                    continue;
                }
            }
        } else {
            if !path.is_file() {
                continue;
            }
            let _ = writeln!(output, "{}", paths::display(&ctx.cwd, &path));
        }
        hits.push(id);
    }
    let count = hits.len();
    if let Some(symbol) = symbol
        && cacheable
        && known.is_none()
        && !partial
        && skipped == 0
        && count > 0
    {
        index.remember(symbol, hits);
    }
    let mut summary = format!("{count} match{}", if count == 1 { "" } else { "es" });
    if count == 0 {
        output.push_str(
            "No matches in the indexed files. Hidden, ignored and generated files are not among them.\n",
        );
    }
    if partial {
        summary.push_str(" · partial");
        output.push_str("Partial results. Narrow the directory or name, or increase limit.\n");
    }
    if skipped > 0 {
        summary.push_str(&format!(" · {skipped} skipped"));
        let _ = writeln!(
            output,
            "Skipped {skipped} unreadable, large or non-text entries."
        );
    }
    Ok(Found {
        output: ToolOutput::ok(output.trim_end().to_owned(), summary),
        nothing_found: count == 0,
        from_cache,
    })
}

fn excerpt(
    path: &Path,
    display: &str,
    bytes: &[u8],
    input: &Input,
    cancel: &CancellationToken,
) -> Result<Option<String>, Failure> {
    let source = String::from_utf8_lossy(bytes);
    let source = source.strip_prefix('\u{feff}').unwrap_or(&source);
    let mut focus = input.line;
    let mut ranges = Vec::new();
    let mut header = display.to_string();
    if input.symbol.is_some() || input.text.is_some() {
        let language = syntax::language(path);
        if input.symbol.is_some() && language.is_none() {
            return Err(Failure::new(
                ErrorCode::SymbolUnsupported,
                format!(
                    "find cannot recognize functions in {display}: its language is not one of the supported ones."
                ),
                "Search with text instead of symbol, or give a line.",
            ));
        }
        let func = match language {
            Some(lang) => syntax::lookup(
                &lang,
                source,
                input.symbol.as_deref(),
                input.text.as_deref(),
                input.line,
                cancel,
            )?,
            None => None,
        };
        if let Some(func) = func {
            let (start, end) = (func.start, func.end);
            focus = func.focus;
            let _ = write!(header, " · {} (lines {start}-{end})", func.name);
            if end - start < 24 {
                ranges.push((start, end));
            } else {
                ranges.push((start, start + 9));
                if let Some(hit) = focus {
                    ranges.push((hit.saturating_sub(3).max(start), (hit + 3).min(end)));
                }
                ranges.push((end - 9, end));
            }
        } else if input.symbol.is_some() {
            return Ok(None);
        } else if let Some(text) = &input.text {
            let Some(offset) = source.find(text) else {
                return Ok(None);
            };
            focus = Some(memchr::memchr_iter(b'\n', &source.as_bytes()[..offset]).count() + 1);
        }
    }
    if ranges.is_empty()
        && let Some(line) = focus
    {
        ranges.push((line.saturating_sub(10).max(1), line.saturating_add(10)));
    }
    if let Some(line) = focus {
        let _ = write!(header, " · line {line}");
    }
    let mut output = format!("{header}\n");
    let stop = ranges.iter().map(|&(_, end)| end).max().unwrap_or(0);
    let mut previous = 0;
    for (i, line) in source.lines().take(stop).enumerate() {
        let number = i + 1;
        if !ranges.iter().any(|&(a, b)| (a..=b).contains(&number)) {
            continue;
        }
        if previous > 0 && previous + 1 < number {
            output.push_str("    …\n");
        }
        let mark = if focus == Some(number) { '>' } else { ' ' };
        let start = input
            .text
            .as_deref()
            .filter(|_| mark == '>')
            .and_then(|text| line.find(text))
            .map_or(0, |at| line.floor_char_boundary(at.saturating_sub(180)));
        let end = line.floor_char_boundary(line.len().min(start + 800));
        let _ = writeln!(
            output,
            "{mark}{number:5} | {}{}{}",
            if start > 0 { "…" } else { "" },
            &line[start..end],
            if end < line.len() { "…" } else { "" }
        );
        previous = number;
    }
    if focus.is_some_and(|n| n > previous) || previous == 0 {
        let total = source.lines().count();
        return Err(Failure::new(
            ErrorCode::PastEnd,
            format!("That line is past the end of {display}, which has {total} lines."),
            "The report you are following may be older than the file. Search for the symbol or text it mentions.",
        ));
    }
    Ok(Some(output))
}

#[cfg(test)]
mod tests;
