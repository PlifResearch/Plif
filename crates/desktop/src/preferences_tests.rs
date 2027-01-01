use super::*;
use crate::contract::Permission;

#[test]
fn preferences_survive_a_restart() {
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("plif").join("desktop.json");
    let saved = Preferences {
        palette: "night".to_owned(),
        text_size: "large".to_owned(),
        sidebar_open: Some(false),
        expanded_projects: vec!["/work/app".to_owned()],
        permission: Permission::Plan,
        last_project: Some("/work/app".to_owned()),
    };

    write(&path, &saved).unwrap();

    assert_eq!(read(&path), saved);
}

#[test]
fn a_missing_or_broken_file_gives_the_defaults() {
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("desktop.json");
    assert_eq!(read(&path), Preferences::default());

    std::fs::write(&path, "{ not json").unwrap();
    assert_eq!(read(&path), Preferences::default());
}

#[test]
fn bypass_is_never_restored() {
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("desktop.json");
    let saved = Preferences {
        permission: Permission::Bypass,
        ..Preferences::default()
    };
    write(&path, &saved).unwrap();
    assert_eq!(read(&path).permission, Permission::Auto);

    std::fs::write(&path, r#"{"permission":"bypass","palette":"clay"}"#).unwrap();
    let restored = read(&path);
    assert_eq!(restored.permission, Permission::Auto);
    assert_eq!(restored.palette, "clay");
}
