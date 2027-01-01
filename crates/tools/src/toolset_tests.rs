use tokio_util::sync::CancellationToken;

use super::*;

fn toolset(dir: &tempfile::TempDir) -> Toolset {
    Toolset::new(ToolsetConfig {
        cwd: dir.path().to_path_buf(),
        session_dir: dir.path().join(".session"),
        vision: false,
        hidden_env: Vec::new(),
    })
    .0
}

#[test]
fn exposes_the_tools_in_a_stable_order() {
    let dir = tempfile::tempdir().unwrap();
    let names: Vec<String> = toolset(&dir)
        .specs()
        .into_iter()
        .map(|spec| spec.name)
        .collect();
    assert_eq!(
        names,
        [
            "read",
            "find",
            "grep",
            "ls",
            "write",
            "update",
            "apply_patch",
            "webfetch",
            "bash",
            "task_monitor"
        ]
    );
}

#[tokio::test]
async fn grep_globs_choose_several_endings_or_leave_files_out() {
    let dir = tempfile::tempdir().unwrap();
    std::fs::create_dir(dir.path().join("src")).unwrap();
    for name in ["src/a.ts", "src/a.test.ts", "src/b.tsx", "c.js"] {
        std::fs::write(dir.path().join(name), "createUser\n").unwrap();
    }
    let tools = toolset(&dir);
    let cancel = CancellationToken::new();
    for (glob, expected) in [
        (
            "*.{ts,tsx}",
            &["src/a.test.ts", "src/a.ts", "src/b.tsx"][..],
        ),
        ("!*.test.ts", &["c.js", "src/a.ts", "src/b.tsx"][..]),
        ("src/**/*.ts", &["src/a.test.ts", "src/a.ts"][..]),
    ] {
        let args = serde_json::json!({"pattern": "createUser", "glob": glob}).to_string();
        let output = tools.call("grep", &args, &cancel).await;
        let mut files: Vec<String> = output
            .text()
            .lines()
            .filter_map(|line| Some(line.split_once(":1:")?.0.to_owned()))
            .collect();
        files.sort();
        assert_eq!(files, expected, "{glob}: {}", output.text());
    }
}

#[tokio::test]
async fn an_empty_search_says_which_files_it_left_out() {
    let dir = tempfile::tempdir().unwrap();
    std::fs::write(dir.path().join(".env.example"), "API_KEY=\n").unwrap();
    std::fs::write(dir.path().join("a.rs"), "fn main() {}\n").unwrap();
    let tools = toolset(&dir);
    let cancel = CancellationToken::new();
    for (name, args, expected) in [
        (
            "grep",
            r#"{"pattern":"API_KEY"}"#,
            "No matches in the searched text.\nHidden and ignored files were not part of it.",
        ),
        (
            "grep",
            r#"{"pattern":"nowhere","hidden":true}"#,
            "No matches in the searched text.\nIgnored files were not part of it.",
        ),
        (
            "grep",
            r#"{"pattern":"nowhere","path":"a.rs"}"#,
            "No matches in the searched text.",
        ),
        (
            "find",
            r#"{"name":"env.example"}"#,
            "No matches in the indexed files. Hidden, ignored and generated files are not among them.",
        ),
    ] {
        let output = tools.call(name, args, &cancel).await;
        assert_eq!(output.text(), expected, "{name} {args}");
    }
}

#[tokio::test]
async fn portable_inspection_never_substitutes_for_read_before_an_edit() {
    let dir = tempfile::tempdir().unwrap();
    std::fs::write(
        dir.path().join("a.rs"),
        "fn main() {\r\n // Água[0]\r\n}\r\n",
    )
    .unwrap();
    std::fs::write(dir.path().join("bad.bin"), b"\0main").unwrap();
    std::fs::write(dir.path().join(".note"), "main").unwrap();
    std::fs::write(dir.path().join("a.md"), "Água[0]").unwrap();
    let tools = toolset(&dir);
    let cancel = CancellationToken::new();
    let hits = tools
        .call(
            "grep",
            r#"{"pattern":"água[0]","glob":"*.rs","ignore_case":true,"literal":true}"#,
            &cancel,
        )
        .await;
    assert_eq!(hits.text(), "a.rs:2: // Água[0]");
    let files = tools.call("ls", r#"{"limit":1}"#, &cancel).await;
    assert!(files.text().contains(".note"));
    assert!(files.text().contains("after=\".note\""));
    let page = tools.call("ls", r#"{"after":".note"}"#, &cancel).await;
    assert!(!page.text().contains(".note"));
    assert!(page.text().contains("a.rs"));
    let found = tools.call("find", r#"{"path":"a.rs:2:4"}"#, &cancel).await;
    assert!(found.text().contains(">    2 |"));
    let edit = tools
        .call(
            "update",
            r#"{"path":"a.rs","old_string":"main","new_string":"f"}"#,
            &cancel,
        )
        .await;
    assert!(edit.is_error);
    let hidden = tools
        .call("grep", r#"{"pattern":"main","hidden":true}"#, &cancel)
        .await;
    assert!(hidden.text().contains(".note:1:main"));
    assert!(!hidden.text().contains("bad.bin"));
    let invalid = tools.call("grep", r#"{"pattern":"["}"#, &cancel).await;
    assert!(invalid.is_error);
    let partial = tools
        .call(
            "grep",
            r#"{"pattern":"main","hidden":true,"limit":1}"#,
            &cancel,
        )
        .await;
    assert!(partial.text().contains("Partial results"));
}

#[tokio::test]
async fn searches_obey_project_boundaries_and_cancellation() {
    let dir = tempfile::tempdir().unwrap();
    let tools = toolset(&dir);
    let cancel = CancellationToken::new();
    cancel.cancel();
    for (name, args) in [
        ("grep", r#"{"pattern":"a"}"#),
        ("find", r#"{"name":"x"}"#),
        ("ls", "{}"),
    ] {
        assert!(tools.in_project(name, args));
        assert!(Toolset::runs_in_parallel(name));
        assert!(!tools.in_project(name, r#"{"path":"../"}"#));
        assert!(tools.call(name, args, &cancel).await.is_error);
    }
    assert!(!tools.in_project("find", r#"{"path":"../other.rs:3:4"}"#));
}

#[tokio::test]
async fn writes_invalidate_the_directory_index() {
    let dir = tempfile::tempdir().unwrap();
    let tools = toolset(&dir);
    let cancel = CancellationToken::new();
    let args = r#"{"name":"new.rs"}"#;
    assert!(
        tools
            .call("find", args, &cancel)
            .await
            .text()
            .contains("No matches")
    );
    let creation = tools
        .call(
            "write",
            r#"{"path":"new.rs","content":"fn foo() {}"}"#,
            &cancel,
        )
        .await;
    assert!(!creation.is_error);
    assert_eq!(tools.call("find", args, &cancel).await.text(), "new.rs");
}

#[tokio::test]
async fn read_then_update_round_trip() {
    let dir = tempfile::tempdir().unwrap();
    std::fs::write(dir.path().join("a.txt"), "hello world\n").unwrap();
    let tools = toolset(&dir);
    let cancel = CancellationToken::new();

    let before = tools
        .call(
            "update",
            r#"{"path":"a.txt","old_string":"world","new_string":"plif"}"#,
            &cancel,
        )
        .await;
    tools.call("read", r#"{"path":"a.txt"}"#, &cancel).await;
    let after = tools
        .call(
            "update",
            r#"{"path":"a.txt","old_string":"world","new_string":"plif"}"#,
            &cancel,
        )
        .await;

    assert!(before.is_error);
    assert!(!after.is_error, "{}", after.text());
    assert_eq!(
        std::fs::read_to_string(dir.path().join("a.txt")).unwrap(),
        "hello plif\n"
    );
}

#[tokio::test]
async fn bad_arguments_and_unknown_tools_are_actionable() {
    let dir = tempfile::tempdir().unwrap();
    let tools = toolset(&dir);
    let cancel = CancellationToken::new();

    let missing = tools.call("read", "{}", &cancel).await;
    let broken = tools.call("write", "{not json", &cancel).await;
    let unknown = tools.call("delete_everything", "{}", &cancel).await;

    assert!(
        missing
            .text()
            .starts_with("error[BAD_ARGUMENTS]: Invalid arguments for read: missing field `path`"),
        "{}",
        missing.text()
    );
    assert!(missing.text().contains("path (string, required)"));
    assert!(
        broken
            .text()
            .starts_with("error[BAD_ARGUMENTS]: Invalid arguments for write:"),
        "{}",
        broken.text()
    );
    assert!(
        unknown
            .text()
            .starts_with("error[UNKNOWN_TOOL]: Unknown tool `delete_everything`")
    );
    assert!(unknown.text().contains("read, find, grep"));
}

#[test]
fn omitted_arguments_still_belong_to_the_project() {
    let dir = tempfile::tempdir().unwrap();
    assert!(toolset(&dir).in_project("ls", ""));
}

#[cfg(unix)]
#[tokio::test]
async fn pipes_and_devices_are_refused_without_waiting_for_data() {
    let dir = tempfile::tempdir().unwrap();
    let made = std::process::Command::new("mkfifo")
        .arg(dir.path().join("pipe"))
        .status()
        .unwrap();
    assert!(made.success());
    let tools = toolset(&dir);
    let cancel = CancellationToken::new();
    let patch = "*** Begin Patch\n*** Update File: pipe\n@@\n-a\n+b\n*** End Patch";
    for (name, arguments) in [
        ("read", serde_json::json!({"path":"pipe"})),
        ("read", serde_json::json!({"path":"/dev/zero"})),
        ("write", serde_json::json!({"path":"pipe","content":"x"})),
        (
            "update",
            serde_json::json!({"path":"pipe","old_string":"a","new_string":"b"}),
        ),
        ("apply_patch", serde_json::json!({"patch":patch})),
    ] {
        let arguments = arguments.to_string();
        let call = tools.call(name, &arguments, &cancel);
        let output = tokio::time::timeout(std::time::Duration::from_secs(5), call)
            .await
            .unwrap_or_else(|_| panic!("{name} is waiting on the pipe"));
        assert!(output.is_error, "{name}: {}", output.text());
        assert!(
            output.text().contains("not a regular file"),
            "{name}: {}",
            output.text()
        );
    }
}
