use super::*;

#[test]
fn every_scratch_folder_has_its_own_name() {
    let first = scratch_dir("session");
    let second = scratch_dir("session");

    assert_ne!(first, second);
    assert!(first.starts_with(std::env::temp_dir()));
    assert!(!first.exists());
}

#[cfg(unix)]
#[test]
fn private_folders_are_closed_to_other_users() {
    use std::os::unix::fs::PermissionsExt;

    let dir = tempfile::tempdir().unwrap();
    let nested = dir.path().join("session/tasks");
    create_private_dir(&nested).unwrap();
    create_private_dir(&nested).unwrap();

    for folder in [nested.as_path(), nested.parent().unwrap()] {
        let mode = std::fs::metadata(folder).unwrap().permissions().mode();
        assert_eq!(mode & 0o777, 0o700, "{}", folder.display());
    }
}
