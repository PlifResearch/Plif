use std::collections::BTreeMap;
use std::hash::{DefaultHasher, Hash, Hasher};

use super::git::{Git, Name, Trouble};
use super::repo::Repo;

const PAGE_BYTES: usize = 40_000;
const FILE_BYTES: usize = 24_000;
const LISTED: usize = 200;
const LOCK_FILE_BYTES: usize = 2_000;
const LOCK_FILES: [&str; 10] = [
    "Cargo.lock",
    "package-lock.json",
    "npm-shrinkwrap.json",
    "pnpm-lock.yaml",
    "yarn.lock",
    "bun.lock",
    "poetry.lock",
    "uv.lock",
    "composer.lock",
    "go.sum",
];

#[derive(Debug, Clone, PartialEq, Eq)]
pub(super) struct FilePatch {
    pub(super) status: char,
    pub(super) name: String,
    pub(super) from: Option<String>,
    pub(super) added: usize,
    pub(super) removed: usize,
    text: String,
}

impl FilePatch {
    pub(super) fn line(&self) -> String {
        let from = self
            .from
            .as_ref()
            .map_or_else(String::new, |from| format!(" (was {from})"));
        format!(
            "{} {}{from} +{} -{}",
            self.status, self.name, self.added, self.removed
        )
    }

    fn page(&self, from: usize) -> (String, Option<usize>) {
        let start = self.text.ceil_char_boundary(from.min(self.text.len()));
        let rest = &self.text[start..];
        if rest.len() <= FILE_BYTES {
            return (rest.to_owned(), None);
        }
        let cut = rest.floor_char_boundary(FILE_BYTES);
        let cut = rest[..cut].rfind('\n').map_or(cut, |line| line + 1);
        (rest[..cut].to_owned(), Some(start + cut))
    }
}

impl Repo {
    pub(super) async fn diff_text(&self, from: &str, to: &str) -> Result<String, Trouble> {
        self.diff("--patch")
            .args(&["--no-textconv", from, to])
            .text()
            .await
    }

    fn diff(&self, form: &str) -> Git {
        Git::at(&self.root).args(&["diff", form, "-M", "--no-color", "--no-ext-diff"])
    }

    pub(super) async fn patch(&self, from: &str, to: &str) -> Result<Vec<FilePatch>, Trouble> {
        let names = self
            .diff("--name-status")
            .args(&["-z", from, to])
            .bytes()
            .await?;
        let text = self
            .diff("--patch")
            .args(&[
                "--no-textconv",
                "--src-prefix=a/",
                "--dst-prefix=b/",
                from,
                to,
            ])
            .bytes()
            .await?;
        Ok(split(&names, &String::from_utf8_lossy(&text)))
    }
}

fn split(names: &[u8], text: &str) -> Vec<FilePatch> {
    let mut sections = Vec::new();
    let mut start = 0;
    for (at, _) in text.match_indices("\ndiff --git ") {
        sections.push(&text[start..=at]);
        start = at + 1;
    }
    if !text.is_empty() {
        sections.push(&text[start..]);
    }
    let mut names = Name::list(names).into_iter();
    let mut files = Vec::new();
    while let Some(status) = names.next() {
        let status = status.shown().chars().next().unwrap_or('M');
        let from = matches!(status, 'R' | 'C')
            .then(|| names.next())
            .flatten()
            .map(|name| name.shown());
        let Some(name) = names.next() else { break };
        let text = sections.get(files.len()).copied().unwrap_or_default();
        let body = text.find("\n@@").map_or("", |at| &text[at..]);
        let count = |mark: char| body.lines().filter(|line| line.starts_with(mark)).count();
        files.push(FilePatch {
            status,
            name: name.shown(),
            from,
            added: count('+'),
            removed: count('-'),
            text: without_the_bulk_of_a_lock_file(&name.shown(), text),
        });
    }
    files
}

fn without_the_bulk_of_a_lock_file(name: &str, text: &str) -> String {
    let file = name.rsplit('/').next().unwrap_or(name);
    if text.len() <= LOCK_FILE_BYTES || !LOCK_FILES.contains(&file) {
        return text.to_owned();
    }
    let cut = text.floor_char_boundary(LOCK_FILE_BYTES);
    let cut = text[..cut].rfind('\n').map_or(cut, |line| line + 1);
    format!(
        "{}[The other {} bytes of this lock file are left out.]\n",
        &text[..cut],
        text.len() - cut
    )
}

#[derive(Debug, Default)]
pub(super) struct Seen(BTreeMap<String, Reading>);

#[derive(Debug)]
struct Reading {
    of: u64,
    from: Option<String>,
    up_to: usize,
    whole: bool,
}

fn fingerprint(file: &FilePatch) -> u64 {
    let mut hasher = DefaultHasher::new();
    file.text.hash(&mut hasher);
    hasher.finish()
}

impl Seen {
    pub(super) fn paths(&self) -> impl Iterator<Item = &str> {
        self.0
            .iter()
            .flat_map(|(name, reading)| std::iter::once(name).chain(&reading.from))
            .map(String::as_str)
    }

    fn reading(&self, file: &FilePatch) -> Option<&Reading> {
        self.0
            .get(&file.name)
            .filter(|reading| reading.of == fingerprint(file))
    }

    fn has(&self, file: &FilePatch) -> bool {
        self.reading(file).is_some_and(|reading| reading.whole)
    }

    pub(super) fn missing(&self, files: &[FilePatch]) -> Vec<String> {
        files
            .iter()
            .filter(|file| !self.has(file))
            .map(|file| file.name.clone())
            .collect()
    }

    pub(super) fn show(&mut self, files: &[FilePatch], wanted: Option<&str>) -> Option<String> {
        let chosen: Vec<&FilePatch> = match wanted {
            Some(path) => files
                .iter()
                .filter(|file| under(&file.name, path) || file.from.as_deref() == Some(path))
                .collect(),
            None => files.iter().filter(|file| !self.has(file)).collect(),
        };
        if chosen.is_empty() {
            return None;
        }
        let mut text = String::new();
        let mut later = Vec::new();
        for file in chosen {
            let before = self.reading(file);
            let was_whole = before.is_some_and(|reading| reading.whole);
            let from = before.map_or(0, |reading| reading.up_to);
            let (page, next) = file.page(from);
            if !text.is_empty() && text.len() + page.len() > PAGE_BYTES {
                later.push(file.name.as_str());
                continue;
            }
            text.push_str(&page);
            if let Some(next) = next {
                text.push_str(&format!(
                    "[{} goes on for {} more bytes. Ask for this path to read them.]\n",
                    file.name,
                    file.text.len() - next
                ));
            }
            self.0.insert(
                file.name.clone(),
                Reading {
                    of: fingerprint(file),
                    from: file.from.clone(),
                    up_to: next.unwrap_or(0),
                    whole: was_whole || next.is_none(),
                },
            );
        }
        if !later.is_empty() {
            text.push_str(&format!(
                "[Not shown yet: {}. Call agent_diff again for the next page.]\n",
                later.join(", ")
            ));
        }
        Some(text)
    }
}

fn under(name: &str, path: &str) -> bool {
    let path = path.trim_start_matches("./").trim_end_matches('/');
    path.is_empty()
        || path == "."
        || name
            .strip_prefix(path)
            .is_some_and(|rest| rest.is_empty() || rest.starts_with('/'))
}

pub(super) fn list(files: &[FilePatch]) -> String {
    let mut lines: Vec<String> = files.iter().take(LISTED).map(FilePatch::line).collect();
    if files.len() > LISTED {
        lines.push(format!("and {} more files", files.len() - LISTED));
    }
    lines.join("\n")
}

#[cfg(test)]
#[path = "patch_tests.rs"]
mod tests;
