use std::path::Path;
use std::time::Duration;

use plif_protocol::{Event, Op, Part, TurnOutcome};
use plif_provider::{Client, ProviderConfig};
use serde_json::{Value, json};
use wiremock::matchers::{method, path};
use wiremock::{Mock, MockServer, ResponseTemplate};

use super::*;

#[path = "session/control_tests.rs"]
mod control;
#[path = "session/crew_tests.rs"]
mod crew;
#[path = "session/flow_tests.rs"]
mod flow;
#[path = "session/prompt_tests.rs"]
mod prompt;

fn sse(chunks: &[Value]) -> String {
    let mut body: String = chunks
        .iter()
        .map(|chunk| format!("data: {chunk}\n\n"))
        .collect();
    body.push_str("data: [DONE]\n\n");
    body
}

fn usage() -> Value {
    json!({ "prompt_tokens": 100, "completion_tokens": 5, "prompt_cache_hit_tokens": 80 })
}

fn text_reply(text: &str) -> String {
    sse(&[
        json!({ "choices": [{ "index": 0, "delta": { "reasoning_content": "thinking" } }] }),
        json!({ "choices": [{ "index": 0, "delta": { "content": text } }] }),
        json!({ "choices": [{ "index": 0, "delta": {}, "finish_reason": "stop" }], "usage": usage() }),
    ])
}

fn tool_reply(id: &str, name: &str, arguments: &str) -> String {
    sse(&[
        json!({ "choices": [{ "index": 0, "delta": { "reasoning_content": "use a tool" } }] }),
        json!({ "choices": [{ "index": 0, "delta": { "tool_calls": [{
            "index": 0, "id": id, "type": "function", "function": { "name": name, "arguments": arguments }
        }] } }] }),
        json!({ "choices": [{ "index": 0, "delta": {}, "finish_reason": "tool_calls" }], "usage": usage() }),
    ])
}

fn stream(body: String) -> ResponseTemplate {
    ResponseTemplate::new(200)
        .insert_header("content-type", "text/event-stream")
        .set_body_string(body)
}

async fn script(server: &MockServer, replies: Vec<String>) {
    for (priority, reply) in (1u8..).zip(replies) {
        Mock::given(method("POST"))
            .and(path("/chat/completions"))
            .respond_with(stream(reply))
            .up_to_n_times(1)
            .with_priority(priority)
            .mount(server)
            .await;
    }
}

fn start(server: &MockServer, cwd: &Path) -> SessionHandle {
    start_with(server, cwd, false)
}

fn client(server: &MockServer) -> Client {
    Client::new(ProviderConfig {
        base_url: server.uri(),
        api_key: "key".to_owned(),
        model: "deepseek-flash".to_owned(),
        reasoning_effort: None,
        strongest_effort: None,
        max_output_tokens: None,
    })
    .unwrap()
}

fn settings(server: &MockServer, cwd: &Path, interactive: bool) -> SessionConfig {
    SessionConfig {
        cwd: cwd.to_path_buf(),
        client: client(server),
        user_instructions: None,
        vision: false,
        hidden_env: Vec::new(),
        home: PlifHome::at(cwd.join("home")),
        permission: Permission::Bypass,
        mcp_servers: BTreeMap::new(),
        auto_compact_tokens: None,
        permissions: plif_config::Permissions::default(),
        interactive,
    }
}

fn start_with(server: &MockServer, cwd: &Path, interactive: bool) -> SessionHandle {
    spawn(settings(server, cwd, interactive))
}

async fn say(handle: &SessionHandle, text: &str) {
    handle
        .ops
        .send(Op::UserInput(vec![Part::text(text)]))
        .await
        .unwrap();
}

async fn submit(handle: &SessionHandle, kind: TaskKind, text: &str) {
    handle
        .ops
        .send(Op::Task(Task {
            kind,
            parts: vec![Part::text(text)],
            ..Task::default()
        }))
        .await
        .unwrap();
}

#[tokio::test]
async fn manual_compaction_replaces_history_without_streaming_the_summary() {
    let server = MockServer::start().await;
    script(
        &server,
        vec![
            text_reply("a very long response"),
            text_reply("handoff: preserve src/main.rs"),
            text_reply("ok"),
        ],
    )
    .await;
    let dir = tempfile::tempdir().unwrap();
    let mut handle = start(&server, dir.path());
    say(&handle, "Look at src/main.rs").await;
    until_turn_end(&mut handle).await;
    submit(&handle, TaskKind::Compact, "/compact").await;
    let (events, outcome, _) = until_turn_end(&mut handle).await;
    assert_eq!(outcome, TurnOutcome::Completed);
    assert!(events.iter().any(|e| matches!(e, Event::Compacted { .. })));
    assert!(!events.iter().any(|e| matches!(e, Event::TextDelta(_))));
    say(&handle, "continue").await;
    until_turn_end(&mut handle).await;
    let requests = bodies(&server).await;
    assert!(requests[1].get("tools").is_none());
    assert!(
        requests[1]["messages"][1]["content"]
            .as_str()
            .unwrap()
            .contains("a very long response")
    );
    assert_eq!(requests[0]["messages"][0], requests[2]["messages"][0]);
    let last = requests[2]["messages"].to_string();
    assert!(last.contains("handoff: preserve src/main.rs") && last.contains("continue"));
    assert!(!last.contains("a very long response"));
}

#[tokio::test]
async fn failed_compaction_keeps_the_old_messages() {
    let server = MockServer::start().await;
    script(
        &server,
        vec![text_reply("keep me"), text_reply("   "), text_reply("ok")],
    )
    .await;
    let dir = tempfile::tempdir().unwrap();
    let mut handle = start(&server, dir.path());
    say(&handle, "question").await;
    until_turn_end(&mut handle).await;
    submit(&handle, TaskKind::Compact, "/compact").await;
    assert!(matches!(
        until_turn_end(&mut handle).await.1,
        TurnOutcome::Failed(_)
    ));
    say(&handle, "next").await;
    until_turn_end(&mut handle).await;
    assert_eq!(
        bodies(&server).await[2]["messages"][2]["content"],
        "keep me"
    );
}

#[tokio::test]
async fn automatic_compaction_continues_after_a_complete_tool_batch_at_600k() {
    let server = MockServer::start().await;
    let call = tool_reply("id", "read", r#"{"path":"note.txt"}"#)
        .replace("\"prompt_tokens\":100", "\"prompt_tokens\":600000");
    script(
        &server,
        vec![
            call,
            text_reply("Spanish. Read note.txt."),
            text_reply("listo"),
        ],
    )
    .await;
    let dir = tempfile::tempdir().unwrap();
    std::fs::write(dir.path().join("note.txt"), "noted").unwrap();
    let mut handle = start(&server, dir.path());
    say(&handle, "lee note.txt").await;
    let (events, outcome, _) = until_turn_end(&mut handle).await;
    assert_eq!(outcome, TurnOutcome::Completed);
    assert!(events.contains(&Event::TextDelta("listo".to_owned())));
    let requests = bodies(&server).await;
    assert_eq!(requests.len(), 3);
    assert!(requests[1]["messages"][1].to_string().contains("noted"));
    assert!(
        requests[2]["messages"][1]
            .to_string()
            .contains("Spanish. Read note.txt.")
    );
    assert_eq!(requests[2]["messages"].as_array().unwrap().len(), 2);
}

#[tokio::test]
async fn review_writes_the_real_report_and_the_next_turn_has_no_review_instructions() {
    let server = MockServer::start().await;
    script(
        &server,
        vec![
            tool_reply(
                "r",
                "finish_review",
                r##"{"content":"# Coverage\nTest results"}"##,
            ),
            text_reply("ok"),
        ],
    )
    .await;
    let dir = tempfile::tempdir().unwrap();
    let mut handle = start(&server, dir.path());
    submit(&handle, TaskKind::UltraReview, "/ultrareview").await;
    assert_eq!(until_turn_end(&mut handle).await.1, TurnOutcome::Completed);
    assert_eq!(
        std::fs::read_to_string(dir.path().join(task::REPORT)).unwrap(),
        "# Coverage\nTest results"
    );
    say(&handle, "next").await;
    until_turn_end(&mut handle).await;
    let requests = bodies(&server).await;
    assert_eq!(requests[0]["messages"][0], requests[1]["messages"][0]);
    assert!(states(&requests[0])[0].contains("# UltraReview"));
    let states = states(&requests[1]);
    assert_eq!(states.len(), 2);
    assert!(!states[1].contains("# UltraReview"));
    assert!(!requests[1]["tools"].to_string().contains("finish_review"));
}

#[tokio::test]
async fn a_goal_keeps_running_past_text_until_it_is_finished() {
    let server = MockServer::start().await;
    script(
        &server,
        vec![
            text_reply("in progress"),
            tool_reply("done", "finish_goal", r#"{"content":"verified the build"}"#),
        ],
    )
    .await;
    let dir = tempfile::tempdir().unwrap();
    let mut handle = start(&server, dir.path());
    submit(&handle, TaskKind::Goal, "/goal build").await;
    let (events, outcome, _) = until_turn_end(&mut handle).await;
    assert_eq!(outcome, TurnOutcome::Completed);
    assert!(events.contains(&Event::TextDelta("verified the build".to_owned())));
    assert_eq!(bodies(&server).await.len(), 2);
}

#[tokio::test]
async fn a_mentioned_skill_only_applies_to_the_selected_turn() {
    let server = MockServer::start().await;
    script(&server, vec![text_reply("ok"), text_reply("ok")]).await;
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("home/skills/sample");
    std::fs::create_dir_all(&path).unwrap();
    std::fs::write(
        path.join("skill.toml"),
        "[skill]\nname='Example'\nversion='1.0.0'\nstartup='start.md'",
    )
    .unwrap();
    std::fs::write(path.join("start.md"), "Custom rule.").unwrap();
    let mut handle = start(&server, dir.path());
    handle
        .ops
        .send(Op::Task(Task {
            skills: vec!["sample".into()],
            parts: vec![Part::text("@sample")],
            ..Task::default()
        }))
        .await
        .unwrap();
    until_turn_end(&mut handle).await;
    say(&handle, "next").await;
    until_turn_end(&mut handle).await;
    let requests = bodies(&server).await;
    assert_eq!(requests[0]["messages"][0], requests[1]["messages"][0]);
    let attached = requests[0]["messages"][1]["content"].as_str().unwrap();
    let skill = attached.split_once("</session_state>").unwrap().1;
    assert!(
        skill.contains("<skill name=\"Example\" version=\"1.0.0\">")
            && skill.contains("Custom rule.")
            && skill.ends_with("</skill>\n\n@sample"),
        "{skill}"
    );
    let messages = requests[1]["messages"].as_array().unwrap();
    assert_eq!(messages.last().unwrap()["content"], "next");
}

fn states(request: &Value) -> Vec<String> {
    request["messages"]
        .as_array()
        .unwrap()
        .iter()
        .filter(|message| message["role"] == "user")
        .map(|message| text_of(&message["content"]))
        .flat_map(|text| {
            text.split("<session_state>")
                .skip(1)
                .map(|state| state.split("</session_state>").next().unwrap().to_owned())
                .collect::<Vec<_>>()
        })
        .collect()
}

fn text_of(content: &Value) -> String {
    match content {
        Value::String(text) => text.clone(),
        Value::Array(parts) => parts
            .iter()
            .filter_map(|part| part["text"].as_str())
            .collect(),
        _ => String::new(),
    }
}

async fn until_turn_end(handle: &mut SessionHandle) -> (Vec<Event>, TurnOutcome, usize) {
    let mut events = Vec::new();
    loop {
        let event = tokio::time::timeout(Duration::from_secs(30), handle.events.recv())
            .await
            .unwrap()
            .unwrap();
        match event {
            Event::TurnEnded {
                outcome,
                armed_monitors,
            } => return (events, outcome, armed_monitors),
            event => events.push(event),
        }
    }
}

async fn bodies(server: &MockServer) -> Vec<Value> {
    server
        .received_requests()
        .await
        .unwrap()
        .iter()
        .map(|request| serde_json::from_slice(&request.body).unwrap())
        .collect()
}

#[tokio::test]
async fn answers_a_plain_question() {
    let server = MockServer::start().await;
    script(&server, vec![text_reply("Hi!")]).await;
    let dir = tempfile::tempdir().unwrap();
    let mut handle = start(&server, dir.path());

    say(&handle, "hello").await;
    let (events, outcome, armed) = until_turn_end(&mut handle).await;

    assert_eq!(outcome, TurnOutcome::Completed);
    assert_eq!(armed, 0);
    assert!(events.contains(&Event::TextDelta("Hi!".to_owned())));
    assert!(
        events
            .iter()
            .any(|event| matches!(event, Event::Usage(usage) if usage.cached_input_tokens == 80))
    );
    let body = &bodies(&server).await[0];
    assert!(
        body["messages"][0]["content"]
            .as_str()
            .unwrap()
            .starts_with("# Plif")
    );
    assert_eq!(body["messages"].as_array().unwrap().len(), 2);
    let first = body["messages"][1]["content"].as_str().unwrap();
    assert!(first.starts_with("<session_state>\n"), "{first}");
    assert!(first.ends_with("</session_state>\n\nhello"), "{first}");
    assert_eq!(body["tools"].as_array().unwrap().len(), 11);
}

#[tokio::test]
async fn runs_tools_and_passes_the_assistant_turn_back() {
    let server = MockServer::start().await;
    script(
        &server,
        vec![
            tool_reply("call_1", "read", r#"{"path":"notes.txt"}"#),
            text_reply("done"),
        ],
    )
    .await;
    let dir = tempfile::tempdir().unwrap();
    std::fs::write(dir.path().join("notes.txt"), "remember the milk\n").unwrap();
    let mut handle = start(&server, dir.path());

    say(&handle, "read my notes").await;
    let (events, outcome, _) = until_turn_end(&mut handle).await;

    assert_eq!(outcome, TurnOutcome::Completed);
    assert!(events.iter().any(
        |event| matches!(event, Event::ToolFinished { name, is_error: false, .. } if name == "read")
    ));
    let second = &bodies(&server).await[1];
    assert_eq!(
        second["messages"][2],
        json!({
            "role": "assistant",
            "content": null,
            "reasoning_content": "use a tool",
            "tool_calls": [{ "id": "call_1", "type": "function", "function": { "name": "read", "arguments": "{\"path\":\"notes.txt\"}" } }]
        })
    );
    assert_eq!(second["messages"][3]["role"], "tool");
    assert_eq!(second["messages"][3]["content"], "1\tremember the milk");
}

#[tokio::test]
async fn circuit_breaker_stops_a_model_stuck_on_a_failing_call() {
    let server = MockServer::start().await;
    let stuck = tool_reply("call_x", "read", r#"{"path":"missing.txt"}"#);
    script(&server, vec![stuck; 8]).await;
    let dir = tempfile::tempdir().unwrap();
    let mut handle = start(&server, dir.path());

    say(&handle, "read missing.txt").await;
    let (_, outcome, _) = until_turn_end(&mut handle).await;

    assert!(
        matches!(&outcome, TurnOutcome::Failed(reason) if reason.starts_with("Stopped")),
        "{outcome:?}"
    );
    let requests = bodies(&server).await;
    assert_eq!(requests.len(), 6);
    let fourth_result = &requests[4]["messages"][9]["content"];
    assert!(
        fourth_result
            .to_string()
            .contains("note[REPEATED_FAILURE]: this exact call has now failed 4 times in a row"),
        "{fourth_result}"
    );
    let fifth_result = &requests[5]["messages"][11]["content"];
    assert!(
        fifth_result
            .to_string()
            .contains("error[REPEATED_FAILURE]: Not run"),
        "{fifth_result}"
    );
}

#[tokio::test]
async fn interrupt_ends_the_turn() {
    let server = MockServer::start().await;
    Mock::given(method("POST"))
        .respond_with(stream(text_reply("slow")).set_delay(Duration::from_secs(30)))
        .mount(&server)
        .await;
    let dir = tempfile::tempdir().unwrap();
    let mut handle = start(&server, dir.path());

    say(&handle, "take your time").await;
    tokio::time::sleep(Duration::from_millis(300)).await;
    handle.ops.send(Op::Interrupt).await.unwrap();
    let (_, outcome, _) = until_turn_end(&mut handle).await;

    assert_eq!(outcome, TurnOutcome::Interrupted);
}

#[tokio::test]
async fn a_finished_background_task_wakes_the_session() {
    let server = MockServer::start().await;
    script(
        &server,
        vec![
            tool_reply(
                "call_1",
                "bash",
                r#"{"command":"sleep 1; echo built","run_in_background":true}"#,
            ),
            tool_reply(
                "call_2",
                "task_monitor",
                r#"{"task_id":"t1","timeout_ms":30000}"#,
            ),
            text_reply("Waiting for the build."),
            text_reply("The build finished."),
        ],
    )
    .await;
    let dir = tempfile::tempdir().unwrap();
    let mut handle = start(&server, dir.path());

    say(&handle, "build it").await;
    let (_, first, armed) = until_turn_end(&mut handle).await;
    let (events, second, armed_after) = until_turn_end(&mut handle).await;

    assert_eq!(first, TurnOutcome::Completed);
    assert_eq!(armed, 1);
    assert_eq!(second, TurnOutcome::Completed);
    assert_eq!(armed_after, 0);
    assert!(events.contains(&Event::TextDelta("The build finished.".to_owned())));
    assert!(events.iter().any(|event| matches!(event, Event::Notice(text) if text.starts_with("Background task t1 finished"))), "{events:?}");
    let wake = &bodies(&server).await[3];
    let messages = wake["messages"].as_array().unwrap();
    let notice = messages.last().unwrap()["content"].as_str().unwrap();
    assert!(
        notice.starts_with("<notice>\nBackground task t1 finished (exit code 0)"),
        "{notice}"
    );
    assert!(notice.contains("built"), "{notice}");
}

#[tokio::test]
async fn a_response_cut_by_the_token_limit_leaves_no_dangling_tool_calls() {
    let server = MockServer::start().await;
    let cut = sse(&[
        json!({ "choices": [{ "index": 0, "delta": { "content": "Let me check" } }] }),
        json!({ "choices": [{ "index": 0, "delta": { "tool_calls": [{
            "index": 0, "id": "call_1", "type": "function", "function": { "name": "read", "arguments": "{\"pa" }
        }] } }] }),
        json!({ "choices": [{ "index": 0, "delta": {}, "finish_reason": "length" }], "usage": usage() }),
    ]);
    script(&server, vec![cut, text_reply("ok")]).await;
    let dir = tempfile::tempdir().unwrap();
    let mut handle = start(&server, dir.path());

    say(&handle, "check it").await;
    let (_, first, _) = until_turn_end(&mut handle).await;
    say(&handle, "go on").await;
    let (_, second, _) = until_turn_end(&mut handle).await;

    assert_eq!(
        first,
        TurnOutcome::Failed("The response hit the output token limit.".to_owned())
    );
    assert_eq!(second, TurnOutcome::Completed);
    let messages = bodies(&server).await[1]["messages"]
        .as_array()
        .unwrap()
        .clone();
    assert_eq!(messages.len(), 4);
    assert_eq!(messages[2]["content"], "Let me check");
    assert!(messages[2]["tool_calls"].is_null());
    let next = messages[3]["content"].as_str().unwrap();
    assert!(
        next.starts_with("<notice>") && next.contains("output token limit"),
        "{next}"
    );
    assert!(next.ends_with("</notice>\n\ngo on"), "{next}");
}

async fn start_background_task(server: &MockServer, handle: &mut SessionHandle) -> String {
    script(
        server,
        vec![
            tool_reply(
                "call_1",
                "bash",
                r#"{"command":"echo built","run_in_background":true}"#,
            ),
            text_reply("started"),
        ],
    )
    .await;
    say(handle, "build it").await;
    until_turn_end(handle).await;
    let requests = bodies(server).await;
    let messages = requests.last().unwrap()["messages"].as_array().unwrap();
    let result = messages.last().unwrap()["content"].as_str().unwrap();
    let log = result
        .lines()
        .find_map(|line| line.strip_prefix("Log: "))
        .unwrap();
    log.to_owned()
}

#[cfg(unix)]
#[tokio::test]
async fn session_files_are_private_to_the_user() {
    use std::os::unix::fs::PermissionsExt;

    let server = MockServer::start().await;
    let dir = tempfile::tempdir().unwrap();
    let mut handle = start(&server, dir.path());
    let log = start_background_task(&server, &mut handle).await;
    let inside = Path::new(&log).strip_prefix(std::env::temp_dir()).unwrap();
    let session = std::env::temp_dir().join(inside.components().next().unwrap());
    let mode = std::fs::metadata(&session).unwrap().permissions().mode();

    assert_eq!(mode & 0o077, 0, "{} is {mode:o}", session.display());
    handle.shutdown().await;
    assert!(!Path::new(&log).exists());
}

#[tokio::test]
async fn a_failed_automatic_compaction_is_not_retried_on_every_step() {
    let server = MockServer::start().await;
    let steps = std::sync::Arc::new(std::sync::atomic::AtomicUsize::new(0));
    let counter = steps.clone();
    Mock::given(method("POST"))
        .and(path("/chat/completions"))
        .respond_with(move |request: &wiremock::Request| {
            let body: Value = serde_json::from_slice(&request.body).unwrap();
            if body["tools"].as_array().is_none_or(Vec::is_empty) {
                return ResponseTemplate::new(400)
                    .set_body_string(r#"{"error":{"message":"bad summary"}}"#);
            }
            let step = counter.fetch_add(1, std::sync::atomic::Ordering::SeqCst);
            if step < 3 {
                stream(tool_reply(
                    &format!("call_{step}"),
                    "read",
                    r#"{"path":"notes.txt"}"#,
                ))
            } else {
                stream(text_reply("done"))
            }
        })
        .mount(&server)
        .await;
    let dir = tempfile::tempdir().unwrap();
    std::fs::write(dir.path().join("notes.txt"), "remember the milk\n").unwrap();
    let mut handle = spawn(SessionConfig {
        cwd: dir.path().to_path_buf(),
        client: client(&server),
        user_instructions: None,
        vision: false,
        hidden_env: Vec::new(),
        home: PlifHome::at(dir.path().join("home")),
        permission: Permission::Bypass,
        mcp_servers: BTreeMap::new(),
        auto_compact_tokens: Some(1),
        permissions: plif_config::Permissions::default(),
        interactive: false,
    });

    say(&handle, "read notes four times").await;
    let (events, outcome, _) = until_turn_end(&mut handle).await;

    assert_eq!(outcome, TurnOutcome::Completed);
    let summaries = bodies(&server)
        .await
        .iter()
        .filter(|body| body["tools"].as_array().is_none_or(Vec::is_empty))
        .count();
    assert_eq!(summaries, 1);
    assert!(
        events
            .iter()
            .any(|event| matches!(event, Event::Warning(_)))
    );
}
