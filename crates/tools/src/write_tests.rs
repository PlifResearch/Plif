use super::*;
use crate::coverage::Coverage;

fn context(dir: &tempfile::TempDir) -> FileContext {
    FileContext::new(dir.path().to_path_buf(), false)
}

fn input(path: &str, content: &str) -> Input {
    Input {
        path: path.to_owned(),
        content: content.to_owned(),
    }
}

#[test]
fn creates_new_files_with_parent_directories() {
    let dir = tempfile::tempdir().unwrap();

    let output = run(&context(&dir), input("src/deep/new.rs", "fn main() {}\n"));

    assert_eq!(output.text(), "Created src/deep/new.rs (1 lines).");
    assert_eq!(
        std::fs::read_to_string(dir.path().join("src/deep/new.rs")).unwrap(),
        "fn main() {}\n"
    );
}

#[test]
fn overwriting_requires_a_read_first() {
    let dir = tempfile::tempdir().unwrap();
    std::fs::write(dir.path().join("a.txt"), "old").unwrap();

    let output = run(&context(&dir), input("a.txt", "new"));

    assert!(output.is_error);
    assert!(output.text().starts_with("error[FILE_NOT_READ]"));
    assert!(output.text().contains("have not read a.txt"));
    assert_eq!(
        std::fs::read_to_string(dir.path().join("a.txt")).unwrap(),
        "old"
    );
}

#[test]
fn overwrite_keeps_crlf_and_allows_follow_up_edits() {
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("a.txt");
    std::fs::write(&path, "old\r\n").unwrap();
    let ctx = context(&dir);
    ctx.files.record(paths::state_key(&path), b"old\r\n");

    let first = run(&ctx, input("a.txt", "one\ntwo\n"));
    let second = run(&ctx, input("a.txt", "three\n"));

    assert_eq!(first.text(), "Overwrote a.txt (2 lines).");
    assert!(!second.is_error);
    assert_eq!(std::fs::read(&path).unwrap(), b"three\r\n");
}

#[test]
fn external_changes_block_the_overwrite() {
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("a.txt");
    std::fs::write(&path, "v1").unwrap();
    let ctx = context(&dir);
    ctx.files.record(paths::state_key(&path), b"v1");
    std::fs::write(&path, "v2 from the editor").unwrap();

    let output = run(&ctx, input("a.txt", "v3"));

    assert!(output.text().starts_with("error[FILE_CHANGED]"));
    assert!(output.text().contains("changed on disk"));
    assert_eq!(
        std::fs::read_to_string(&path).unwrap(),
        "v2 from the editor"
    );
}

#[test]
fn lines_nobody_saw_are_not_overwritten() {
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("a.txt");
    std::fs::write(&path, "1\n2\n3\n").unwrap();
    let ctx = context(&dir);
    let key = paths::state_key(&path);
    ctx.files
        .record_lines(key.clone(), b"1\n2\n3\n", Coverage::lines(1, 2, 3, vec![]));

    let refused = run(&ctx, input("a.txt", "one\ntwo\n"));
    assert!(
        refused.text().starts_with("error[FILE_PARTLY_READ]"),
        "{}",
        refused.text()
    );
    assert!(
        refused
            .text()
            .contains(r#"read {"path":"a.txt","offset":3}"#)
    );
    assert_eq!(std::fs::read_to_string(&path).unwrap(), "1\n2\n3\n");

    ctx.files
        .record_lines(key, b"1\n2\n3\n", Coverage::lines(3, 3, 3, vec![]));
    assert!(!run(&ctx, input("a.txt", "one\n")).is_error);
}

#[test]
fn a_binary_file_is_not_mistaken_for_an_unread_one() {
    let dir = tempfile::tempdir().unwrap();
    std::fs::write(dir.path().join("a.bin"), [0u8, 1]).unwrap();

    let output = run(&context(&dir), input("a.bin", "x"));

    assert!(output.text().starts_with("error[FILE_NOT_TEXT]"));
    assert_eq!(std::fs::read(dir.path().join("a.bin")).unwrap(), [0, 1]);
}

#[cfg(unix)]
#[test]
fn new_files_get_the_same_permissions_as_any_other_program_gives() {
    use std::os::unix::fs::PermissionsExt;

    let dir = tempfile::tempdir().unwrap();
    std::fs::write(dir.path().join("reference"), "").unwrap();
    run(&context(&dir), input("new.txt", "x"));

    let mode = |name: &str| {
        std::fs::metadata(dir.path().join(name))
            .unwrap()
            .permissions()
            .mode()
    };
    assert_eq!(mode("new.txt"), mode("reference"));
}

#[cfg(unix)]
#[test]
fn writing_through_a_link_keeps_the_link() {
    let dir = tempfile::tempdir().unwrap();
    let target = dir.path().join("CLAUDE.md");
    let link = dir.path().join("AGENTS.md");
    std::fs::write(&target, "old").unwrap();
    std::os::unix::fs::symlink("CLAUDE.md", &link).unwrap();
    let ctx = context(&dir);
    ctx.files.record(paths::state_key(&link), b"old");

    let output = run(&ctx, input("AGENTS.md", "new"));

    assert!(!output.is_error, "{}", output.text());
    assert!(link.symlink_metadata().unwrap().is_symlink());
    assert_eq!(std::fs::read_to_string(&target).unwrap(), "new");
}
