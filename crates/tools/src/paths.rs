use std::path::{Component, Path, PathBuf, Prefix};

pub fn resolve(cwd: &Path, raw: &str) -> Result<PathBuf, String> {
    let raw = raw.trim();
    if raw.is_empty() {
        return Err("path is empty".to_owned());
    }
    let expanded = expand_home(raw)?.unwrap_or_else(|| msys_to_windows(raw));
    let joined = if expanded.is_absolute() {
        expanded
    } else {
        cwd.join(expanded)
    };
    Ok(normalize(&joined))
}

fn expand_home(raw: &str) -> Result<Option<PathBuf>, String> {
    let Some(rest) = raw.strip_prefix('~') else {
        return Ok(None);
    };
    if !(rest.is_empty() || rest.starts_with('/') || rest.starts_with('\\')) {
        return Ok(None);
    }
    let home = std::env::home_dir().ok_or("cannot expand ~: the home directory is unknown")?;
    Ok(Some(home.join(rest.trim_start_matches(['/', '\\']))))
}

#[cfg(windows)]
pub fn msys_to_windows(raw: &str) -> PathBuf {
    let bytes = raw.as_bytes();
    let is_drive_path = bytes.len() >= 2
        && bytes[0] == b'/'
        && bytes[1].is_ascii_alphabetic()
        && (bytes.len() == 2 || bytes[2] == b'/');
    if is_drive_path {
        let drive = char::from(bytes[1]).to_ascii_uppercase();
        let rest = raw.get(3..).unwrap_or_default();
        return PathBuf::from(format!("{drive}:\\{}", rest.replace('/', "\\")));
    }
    PathBuf::from(raw)
}

#[cfg(not(windows))]
pub fn msys_to_windows(raw: &str) -> PathBuf {
    PathBuf::from(raw)
}

pub(crate) fn normalize(path: &Path) -> PathBuf {
    let mut normalized = PathBuf::new();
    for component in path.components() {
        match component {
            Component::CurDir => {}
            Component::ParentDir => {
                if !matches!(
                    normalized.components().next_back(),
                    None | Some(Component::RootDir | Component::Prefix(_))
                ) {
                    normalized.pop();
                }
            }
            other => normalized.push(other),
        }
    }
    normalized
}

pub(crate) fn display(cwd: &Path, path: &Path) -> String {
    match path.strip_prefix(cwd) {
        Ok(relative) if !relative.as_os_str().is_empty() => relative
            .components()
            .map(|component| component.as_os_str().to_string_lossy())
            .collect::<Vec<_>>()
            .join("/"),
        Ok(_) => ".".to_owned(),
        Err(_) => path.display().to_string(),
    }
}

pub(crate) fn state_key(path: &Path) -> PathBuf {
    if let Ok(canonical) = dunce::canonicalize(path) {
        return canonical;
    }
    match (path.parent(), path.file_name()) {
        (Some(parent), Some(name)) => dunce::canonicalize(parent)
            .map(|parent| parent.join(name))
            .unwrap_or_else(|_| path.to_path_buf()),
        _ => path.to_path_buf(),
    }
}

pub(crate) fn in_project(cwd: &Path, raw: &str) -> bool {
    is_inside(cwd, cwd, raw)
}

pub(crate) fn is_inside(root: &Path, cwd: &Path, raw: &str) -> bool {
    dunce::canonicalize(root)
        .is_ok_and(|root| real_path(cwd, raw).is_some_and(|path| path.starts_with(root)))
}

pub fn real_path(cwd: &Path, raw: &str) -> Option<PathBuf> {
    let path = resolve(cwd, raw).ok()?;
    if is_network_path(&path) && !path.starts_with(cwd) {
        return None;
    }
    for existing in path.ancestors() {
        match existing.symlink_metadata() {
            Ok(_) => {
                let real = dunce::canonicalize(existing).ok()?;
                let missing = path.strip_prefix(existing).ok()?;
                return Some(if missing.as_os_str().is_empty() {
                    real
                } else {
                    real.join(missing)
                });
            }
            Err(error) if error.kind() == std::io::ErrorKind::NotFound => continue,
            Err(_) => return None,
        }
    }
    None
}

// Windows sends the user's credentials to a share as soon as its path is opened
fn is_network_path(path: &Path) -> bool {
    matches!(
        path.components().next(),
        Some(Component::Prefix(prefix)) if matches!(
            prefix.kind(),
            Prefix::UNC(..) | Prefix::VerbatimUNC(..) | Prefix::DeviceNS(..)
        )
    )
}

#[cfg(test)]
#[path = "paths_tests.rs"]
mod tests;
