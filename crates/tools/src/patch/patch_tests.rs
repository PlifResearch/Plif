use std::path::Path;

use super::parse::{FileOp, Hunk, parse};
use super::*;

fn context(dir: &Path) -> FileContext {
    FileContext::new(dir.to_path_buf(), false)
}

fn seed(ctx: &FileContext, name: &str, content: &str) {
    let path = ctx.cwd.join(name);
    std::fs::write(&path, content).unwrap();
    ctx.files
        .record(paths::state_key(&path), content.as_bytes());
}

fn patch(body: &str) -> Input {
    Input {
        patch: format!("*** Begin Patch\n{body}\n*** End Patch"),
    }
}

#[test]
fn parses_every_operation() {
    let ops = parse(
        "*** Begin Patch\n*** Add File: a.txt\n+hello\n*** Update File: b.rs\n*** Move to: c.rs\n@@ fn main\n ctx\n-old\n+new\n*** End of File\n*** Delete File: d.rs\n*** End Patch",
    )
    .unwrap();

    assert_eq!(
        ops,
        vec![
            FileOp::Add {
                path: "a.txt".to_owned(),
                contents: "hello\n".to_owned()
            },
            FileOp::Update {
                path: "b.rs".to_owned(),
                move_to: Some("c.rs".to_owned()),
                hunks: vec![Hunk {
                    anchor: Some("fn main".to_owned()),
                    old: vec!["ctx".to_owned(), "old".to_owned()],
                    new: vec!["ctx".to_owned(), "new".to_owned()],
                    at_eof: true,
                }],
            },
            FileOp::Delete {
                path: "d.rs".to_owned()
            },
        ]
    );
}

#[test]
fn rejects_missing_envelope_and_bad_lines() {
    assert!(
        parse("*** Update File: a\n-x")
            .unwrap_err()
            .contains("must start")
    );
    assert!(
        parse("*** Begin Patch\n*** Update File: a\n-x")
            .unwrap_err()
            .contains("must end")
    );
    assert!(
        parse("*** Begin Patch\n*** Update File: a\n@@\nbad line\n*** End Patch")
            .unwrap_err()
            .contains("hunk lines must start")
    );
}

#[test]
fn updates_several_hunks_in_order() {
    let dir = tempfile::tempdir().unwrap();
    let ctx = context(dir.path());
    seed(&ctx, "lib.rs", "fn a() {\n    1\n}\n\nfn b() {\n    1\n}\n");

    let output = run(
        &ctx,
        patch("*** Update File: lib.rs\n@@ fn a() {\n-    1\n+    2\n@@ fn b() {\n-    1\n+    3"),
    );

    assert_eq!(output.text(), "Patch applied:\nM lib.rs");
    assert_eq!(
        std::fs::read_to_string(dir.path().join("lib.rs")).unwrap(),
        "fn a() {\n    2\n}\n\nfn b() {\n    3\n}\n"
    );
}

#[test]
fn tolerates_trailing_whitespace_and_smart_quotes() {
    let dir = tempfile::tempdir().unwrap();
    let ctx = context(dir.path());
    seed(&ctx, "a.py", "print(\u{201C}hi\u{201D})   \nx = 1\n");

    let output = run(
        &ctx,
        patch("*** Update File: a.py\n@@\n-print(\"hi\")\n+print(\"bye\")\n x = 1"),
    );

    assert!(!output.is_error, "{}", output.text());
    assert_eq!(
        std::fs::read_to_string(dir.path().join("a.py")).unwrap(),
        "print(\"bye\")\nx = 1\n"
    );
}

#[test]
fn adds_deletes_and_moves_files() {
    let dir = tempfile::tempdir().unwrap();
    let ctx = context(dir.path());
    seed(&ctx, "old.rs", "keep\n");
    seed(&ctx, "gone.rs", "bye\n");

    let output = run(
        &ctx,
        patch(
            "*** Add File: new/mod.rs\n+pub mod x;\n*** Delete File: gone.rs\n*** Update File: old.rs\n*** Move to: moved.rs\n@@\n-keep\n+kept",
        ),
    );

    assert_eq!(
        output.text(),
        "Patch applied:\nA new/mod.rs\nD gone.rs\nR old.rs -> moved.rs"
    );
    assert_eq!(
        std::fs::read_to_string(dir.path().join("new/mod.rs")).unwrap(),
        "pub mod x;\n"
    );
    assert!(!dir.path().join("gone.rs").exists());
    assert!(!dir.path().join("old.rs").exists());
    assert_eq!(
        std::fs::read_to_string(dir.path().join("moved.rs")).unwrap(),
        "kept\n"
    );
}

#[test]
fn failed_hunk_changes_nothing() {
    let dir = tempfile::tempdir().unwrap();
    let ctx = context(dir.path());
    seed(&ctx, "a.rs", "one\n");
    seed(&ctx, "b.rs", "two\n");

    let output = run(
        &ctx,
        patch("*** Update File: a.rs\n@@\n-one\n+1\n*** Update File: b.rs\n@@\n-missing\n+2"),
    );

    assert!(output.is_error);
    assert!(output.text().contains("Hunk 1 in b.rs"));
    assert_eq!(
        std::fs::read_to_string(dir.path().join("a.rs")).unwrap(),
        "one\n"
    );
}

#[test]
fn unread_files_are_refused() {
    let dir = tempfile::tempdir().unwrap();
    let ctx = context(dir.path());
    std::fs::write(dir.path().join("a.rs"), "one\n").unwrap();

    let output = run(&ctx, patch("*** Update File: a.rs\n@@\n-one\n+1"));

    assert!(output.text().contains("have not read a.rs"));
}

#[test]
fn add_refuses_to_overwrite() {
    let dir = tempfile::tempdir().unwrap();
    let ctx = context(dir.path());
    seed(&ctx, "a.rs", "x\n");

    let output = run(&ctx, patch("*** Add File: a.rs\n+y"));

    assert!(output.text().contains("already exists"));
}

#[test]
fn pure_insertion_goes_after_the_anchor() {
    let dir = tempfile::tempdir().unwrap();
    let ctx = context(dir.path());
    seed(&ctx, "a.rs", "use a;\nfn main() {}\n");

    let output = run(&ctx, patch("*** Update File: a.rs\n@@ use a;\n+use b;"));

    assert!(!output.is_error, "{}", output.text());
    assert_eq!(
        std::fs::read_to_string(dir.path().join("a.rs")).unwrap(),
        "use a;\nuse b;\nfn main() {}\n"
    );
}

#[test]
fn an_insertion_at_the_end_accepts_earlier_hunks_after_it() {
    let dir = tempfile::tempdir().unwrap();
    let ctx = context(dir.path());
    seed(&ctx, "a.rs", "one\ntwo\nthree\n");

    let output = run(
        &ctx,
        patch("*** Update File: a.rs\n@@\n+four\n@@\n-one\n-two\n+1"),
    );

    assert!(!output.is_error, "{}", output.text());
    assert_eq!(
        std::fs::read_to_string(dir.path().join("a.rs")).unwrap(),
        "1\nthree\nfour\n"
    );
}

#[test]
fn inserting_into_an_empty_file_adds_no_blank_line() {
    let dir = tempfile::tempdir().unwrap();
    let ctx = context(dir.path());
    seed(&ctx, "a.rs", "");

    let output = run(&ctx, patch("*** Update File: a.rs\n@@\n+fn main() {}"));

    assert!(!output.is_error, "{}", output.text());
    assert_eq!(
        std::fs::read_to_string(dir.path().join("a.rs")).unwrap(),
        "fn main() {}\n"
    );
}

#[test]
fn two_sections_cannot_write_the_same_destination() {
    let dir = tempfile::tempdir().unwrap();
    let ctx = context(dir.path());
    seed(&ctx, "old.rs", "moved\n");

    let output = run(
        &ctx,
        patch("*** Add File: new.rs\n+added\n*** Update File: old.rs\n*** Move to: new.rs"),
    );

    assert!(
        output.text().contains("more than once"),
        "{}",
        output.text()
    );
    assert!(!dir.path().join("new.rs").exists());
    assert!(dir.path().join("old.rs").exists());
}

#[cfg(unix)]
#[test]
fn moving_a_script_keeps_it_executable() {
    use std::os::unix::fs::PermissionsExt;

    let dir = tempfile::tempdir().unwrap();
    let ctx = context(dir.path());
    seed(&ctx, "run.sh", "echo 1\n");
    std::fs::set_permissions(
        dir.path().join("run.sh"),
        std::fs::Permissions::from_mode(0o755),
    )
    .unwrap();

    run(
        &ctx,
        patch("*** Update File: run.sh\n*** Move to: start.sh\n@@\n-echo 1\n+echo 2"),
    );

    let mode = std::fs::metadata(dir.path().join("start.sh"))
        .unwrap()
        .permissions()
        .mode();
    assert_eq!(mode & 0o777, 0o755);
}
