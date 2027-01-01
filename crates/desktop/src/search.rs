use std::path::Path;

use ignore::WalkBuilder;

const RESULTS: usize = 50;
const SCANNED: usize = 100_000;

pub(crate) fn files(project: &Path, query: &str) -> Vec<String> {
    let query = query.replace('\\', "/").to_lowercase();
    let walker = WalkBuilder::new(project)
        .require_git(false)
        .hidden(false)
        .follow_links(false)
        .filter_entry(|entry| {
            entry.depth() == 0
                || !matches!(
                    entry.file_name().to_str(),
                    Some(".git" | "target" | "node_modules" | ".venv" | "__pycache__")
                )
        })
        .build();
    let mut matches: Vec<(u8, usize, String)> = walker
        .flatten()
        .skip(1)
        .take(SCANNED)
        .filter_map(|entry| {
            let kind = entry.file_type()?;
            if !kind.is_file() && !kind.is_dir() {
                return None;
            }
            let path = entry.path().strip_prefix(project).ok()?.to_str()?;
            if path.contains(char::is_control) {
                return None;
            }
            let mut path = path.replace(std::path::MAIN_SEPARATOR, "/");
            let rank = rank(&path.to_lowercase(), &query)?;
            if kind.is_dir() {
                path.push('/');
            }
            Some((rank, path.len(), path))
        })
        .collect();
    matches.sort_unstable();
    matches
        .into_iter()
        .take(RESULTS)
        .map(|(_, _, path)| path)
        .collect()
}

fn rank(path: &str, query: &str) -> Option<u8> {
    let at = path.find(query)?;
    let base = path.rsplit('/').next().unwrap_or(path);
    Some(if base == query {
        0
    } else if base.starts_with(query) {
        1
    } else if at == 0 {
        2
    } else {
        3
    })
}

#[cfg(test)]
#[path = "search_tests.rs"]
mod tests;
