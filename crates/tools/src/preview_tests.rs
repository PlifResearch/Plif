use super::*;

#[test]
fn previews_show_what_the_call_touches() {
    assert_eq!(call_preview("ls", "{}"), ".");
    assert_eq!(
        call_preview("find", r#"{"path":"src/main.rs","line":12}"#),
        "src/main.rs:12"
    );
    assert_eq!(
        call_preview("grep", r#"{"pattern":"sum","glob":"*.rs"}"#),
        "“sum” in . (*.rs)"
    );
    assert_eq!(
        call_preview("find", r#"{"symbol":"parse","text":"count"}"#),
        "parse · count"
    );
    assert_eq!(
        call_preview("read", r#"{"path":"src/main.rs"}"#),
        "src/main.rs"
    );
    assert_eq!(
        call_preview("webfetch", r#"{"url":"https://docs.rs"}"#),
        "https://docs.rs"
    );
    assert_eq!(
        call_preview(
            "bash",
            r#"{"command":"cargo build\ncargo test","timeout_ms":1}"#
        ),
        "cargo build"
    );
    assert_eq!(
        call_preview(
            "bash",
            r#"{"command":"npm run dev","run_in_background":true}"#
        ),
        "npm run dev  (background)"
    );
    assert_eq!(
        call_preview("task_monitor", r#"{"task_id":"t2","stop":true}"#),
        "t2 (stop)"
    );
    assert_eq!(
        call_preview(
            "apply_patch",
            "{\"patch\":\"*** Begin Patch\\n*** Update File: a.rs\\n*** Add File: b.rs\\n*** End Patch\"}"
        ),
        "a.rs, b.rs"
    );
    assert_eq!(
        call_preview("agent_start", r#"{"label":"Parser","task":"long text"}"#),
        "Parser"
    );
    assert_eq!(
        call_preview("agent_diff", r#"{"agent":"a1","path":"src"}"#),
        "a1 · src"
    );
    assert_eq!(
        call_preview("workflow_finish", r#"{"summary":"long text"}"#),
        ""
    );
}

#[test]
fn long_previews_are_cut() {
    let command = "x".repeat(300);
    let preview = call_preview("bash", &format!(r#"{{"command":"{command}"}}"#));
    assert_eq!(preview.chars().count(), MAX_PREVIEW_CHARS + 1);
    assert!(preview.ends_with('…'));
}
