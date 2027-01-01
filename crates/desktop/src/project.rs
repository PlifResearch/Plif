use std::path::{Path, PathBuf};

use crate::messages;

pub(crate) fn open(raw: &str) -> Result<PathBuf, String> {
    let path = Path::new(raw);
    if !path.is_absolute() || !path.is_dir() {
        return Err(messages::INVALID_PROJECT.to_owned());
    }
    dunce::canonicalize(path).map_err(|_| messages::INVALID_PROJECT.to_owned())
}

pub(crate) fn contains(project: &Path, raw: &str) -> bool {
    plif_tools::resolve_path(project, raw)
        .ok()
        .and_then(|path| dunce::canonicalize(path).ok())
        .is_some_and(|path| path.starts_with(project))
}

pub(crate) fn branch(project: &Path) -> Option<String> {
    let dot_git = project
        .ancestors()
        .map(|dir| dir.join(".git"))
        .find(|path| path.exists())?;
    let git_dir = if dot_git.is_dir() {
        dot_git
    } else {
        let pointer = std::fs::read_to_string(&dot_git).ok()?;
        dot_git
            .parent()?
            .join(pointer.strip_prefix("gitdir:")?.trim())
    };
    let head = std::fs::read_to_string(git_dir.join("HEAD")).ok()?;
    let head = head.trim();
    match head.strip_prefix("ref: refs/heads/") {
        Some(name) => Some(name.to_owned()),
        None => head.get(..7).map(str::to_owned),
    }
}

#[cfg(test)]
#[path = "project_tests.rs"]
mod tests;
