use std::path::PathBuf;

use super::*;
use crate::paths;

fn setup(content: &str) -> (tempfile::TempDir, FileContext, PathBuf) {
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("lib.rs");
    std::fs::write(&path, content).unwrap();
    let ctx = FileContext::new(dir.path().to_path_buf(), false);
    ctx.files
        .record(paths::state_key(&path), content.as_bytes());
    (dir, ctx, path)
}

fn input(old: &str, new: &str, replace_all: bool) -> Input {
    Input {
        path: "lib.rs".to_owned(),
        old_string: old.to_owned(),
        new_string: new.to_owned(),
        replace_all,
    }
}

#[test]
fn replaces_a_unique_block_and_keeps_crlf() {
    let (_dir, ctx, path) = setup("fn a() {\r\n    1\r\n}\r\n");

    let output = run(&ctx, input("    1\n", "    2\n", false));

    assert_eq!(
        output.text(),
        "Updated lib.rs: replaced 1 occurrence, starting at line 2."
    );
    assert_eq!(std::fs::read(&path).unwrap(), b"fn a() {\r\n    2\r\n}\r\n");
}

#[test]
fn consecutive_edits_work_without_rereading() {
    let (_dir, ctx, path) = setup("a\nb\n");

    run(&ctx, input("a", "x", false));
    let second = run(&ctx, input("b", "y", false));

    assert!(!second.is_error);
    assert_eq!(std::fs::read_to_string(&path).unwrap(), "x\ny\n");
}

#[test]
fn ambiguous_matches_are_rejected_unless_replace_all() {
    let (_dir, ctx, path) = setup("let x = 1;\nlet x = 1;\n");

    let ambiguous = run(&ctx, input("let x", "let y", false));
    let all = run(&ctx, input("let x", "let y", true));

    assert!(ambiguous.text().starts_with("error[TEXT_AMBIGUOUS]"));
    assert!(
        ambiguous
            .text()
            .contains("appears 2 times in lib.rs (lines 1, 2)")
    );
    assert_eq!(
        all.text(),
        "Updated lib.rs: replaced 2 occurrences, starting at line 1."
    );
    assert_eq!(
        std::fs::read_to_string(&path).unwrap(),
        "let y = 1;\nlet y = 1;\n"
    );
}

#[test]
fn not_found_hints_at_whitespace_differences() {
    let (_dir, ctx, _path) = setup("fn a() {\n\tcall();\n}\n");

    let output = run(&ctx, input("    call();", "    other();", false));

    assert!(output.is_error);
    assert!(
        output
            .text()
            .contains("matches line(s) 2 when whitespace is ignored")
    );
    assert!(
        output
            .text()
            .contains(r#"next: read {"path":"lib.rs","offset":1,"limit":40}"#),
        "{}",
        output.text()
    );
}

#[test]
fn a_block_that_moved_away_comes_with_a_search_to_find_it() {
    let (_dir, ctx, _path) = setup("fn a() {}\n");

    let output = run(&ctx, input("fn parse_args() {}", "x", false));

    assert!(output.text().starts_with("error[TEXT_NOT_FOUND]"));
    assert!(
        output
            .text()
            .contains(r#"grep {"pattern":"parse_args","path":"lib.rs"}"#),
        "{}",
        output.text()
    );
}

#[test]
fn not_found_detects_copied_line_numbers() {
    let (_dir, ctx, _path) = setup("alpha\nbeta\n");

    let output = run(&ctx, input("1\talpha\n2\tbeta", "x", false));

    assert!(output.text().contains("line prefixes"));
}

#[test]
fn stale_files_are_not_edited() {
    let (_dir, ctx, path) = setup("a\n");
    std::fs::write(&path, "changed\n").unwrap();

    let output = run(&ctx, input("changed", "x", false));

    assert!(output.text().starts_with("error[FILE_CHANGED]"));
    assert_eq!(std::fs::read_to_string(&path).unwrap(), "changed\n");
}

#[test]
fn identical_strings_are_rejected() {
    let (_dir, ctx, _path) = setup("a\n");

    let same = run(&ctx, input("a", "a", false));
    let empty = run(&ctx, input("", "a", false));
    assert!(same.text().starts_with("error[NOTHING_TO_CHANGE]"));
    assert!(empty.text().starts_with("error[BAD_ARGUMENTS]"));
}
