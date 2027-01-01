use std::io::Write;
use std::path::Path;

use crate::contract::{Permission, Preferences};

pub(crate) fn read(path: &Path) -> Preferences {
    std::fs::read(path)
        .ok()
        .and_then(|bytes| serde_json::from_slice(&bytes).ok())
        .map(without_bypass)
        .unwrap_or_default()
}

fn without_bypass(mut preferences: Preferences) -> Preferences {
    if preferences.permission == Permission::Bypass {
        preferences.permission = Permission::Auto;
    }
    preferences
}

pub(crate) fn write(path: &Path, preferences: &Preferences) -> Result<(), String> {
    let unsaved = |error: String| format!("Não foi possível salvar as preferências: {error}");
    let dir = path
        .parent()
        .ok_or_else(|| unsaved("the file has no folder".to_owned()))?;
    std::fs::create_dir_all(dir).map_err(|error| unsaved(error.to_string()))?;
    let bytes = serde_json::to_vec_pretty(&without_bypass(preferences.clone()))
        .map_err(|error| unsaved(error.to_string()))?;
    let mut file =
        tempfile::NamedTempFile::new_in(dir).map_err(|error| unsaved(error.to_string()))?;
    file.write_all(&bytes)
        .and_then(|()| file.as_file().sync_all())
        .map_err(|error| unsaved(error.to_string()))?;
    file.persist(path)
        .map(drop)
        .map_err(|error| unsaved(error.to_string()))
}

#[cfg(test)]
#[path = "preferences_tests.rs"]
mod tests;
