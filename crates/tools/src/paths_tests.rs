use std::path::{Path, PathBuf};

use super::*;

fn cwd() -> PathBuf {
    if cfg!(windows) {
        PathBuf::from(r"C:\work\project")
    } else {
        PathBuf::from("/work/project")
    }
}

#[test]
fn relative_paths_join_the_working_directory() {
    assert_eq!(
        resolve(&cwd(), "src/main.rs").unwrap(),
        cwd().join("src").join("main.rs")
    );
}

#[test]
fn dot_segments_are_normalized() {
    assert_eq!(
        resolve(&cwd(), "./src/../Cargo.toml").unwrap(),
        cwd().join("Cargo.toml")
    );
    assert_eq!(normalize(Path::new("/../a")), PathBuf::from("/a"));
}

#[test]
fn empty_path_is_rejected() {
    assert!(resolve(&cwd(), "  ").is_err());
}

#[test]
fn display_is_relative_inside_the_working_directory() {
    assert_eq!(
        display(&cwd(), &cwd().join("src").join("lib.rs")),
        "src/lib.rs"
    );
    assert_eq!(display(&cwd(), &cwd()), ".");
}

#[cfg(windows)]
#[test]
fn msys_drive_paths_become_windows_paths() {
    assert_eq!(
        resolve(&cwd(), "/c/Users/me/file.txt").unwrap(),
        PathBuf::from(r"C:\Users\me\file.txt")
    );
}
