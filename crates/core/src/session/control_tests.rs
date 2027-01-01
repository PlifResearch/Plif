use super::*;

#[tokio::test]
async fn read_only_navigation_resolves_diagnostics_and_blocks_parent_paths() {
    let server = MockServer::start().await;
    let parent = tempfile::tempdir().unwrap();
    let root = parent.path().join("workspace");
    std::fs::create_dir(&root).unwrap();
    std::fs::write(root.join("lib.rs"), "fn local() {}\n").unwrap();
    std::fs::write(parent.path().join("outside.rs"), "private-sentinel").unwrap();
    script(
        &server,
        vec![
            tool_reply("l", "ls", "{}"),
            tool_reply("g", "grep", r#"{"pattern":"local"}"#),
            tool_reply("f", "find", r#"{"path":"lib.rs:1:5"}"#),
            tool_reply("outside", "find", r#"{"path":"../outside.rs:1:5"}"#),
            text_reply("ok"),
        ],
    )
    .await;
    let mut handle = start(&server, &root);
    handle
        .ops
        .send(Op::Permission(Permission::ReadOnly))
        .await
        .unwrap();
    say(&handle, "Inspect a diagnostic").await;
    let (events, outcome, _) = until_turn_end(&mut handle).await;
    assert_eq!(outcome, TurnOutcome::Completed);
    let finished: Vec<_> = events
        .into_iter()
        .filter_map(|event| match event {
            Event::ToolFinished { name, is_error, .. } => Some((name, is_error)),
            _ => None,
        })
        .collect();
    assert_eq!(
        finished,
        [
            ("ls".into(), false),
            ("grep".into(), false),
            ("find".into(), false),
            ("find".into(), true)
        ]
    );
    let requests = bodies(&server).await;
    let last = requests.last().unwrap()["messages"].to_string();
    assert!(last.contains(">    1 | fn local()"));
    assert!(last.contains("error[OUT_OF_PROJECT]: ../outside.rs is outside the project"));
    assert!(!last.contains("private-sentinel"));
    handle.shutdown().await;
}

#[cfg(unix)]
#[tokio::test]
async fn a_link_that_leaves_the_project_is_reported_as_a_link() {
    let server = MockServer::start().await;
    let parent = tempfile::tempdir().unwrap();
    let root = parent.path().join("workspace");
    std::fs::create_dir(&root).unwrap();
    std::fs::write(parent.path().join("outside.txt"), "private-sentinel").unwrap();
    std::os::unix::fs::symlink("../outside.txt", root.join("notes.txt")).unwrap();
    script(
        &server,
        vec![
            tool_reply("link", "read", r#"{"path":"notes.txt"}"#),
            text_reply("ok"),
        ],
    )
    .await;
    let mut handle = start(&server, &root);
    handle
        .ops
        .send(Op::Permission(Permission::ReadOnly))
        .await
        .unwrap();
    say(&handle, "Read the notes").await;
    until_turn_end(&mut handle).await;
    let requests = bodies(&server).await;
    let last = requests.last().unwrap()["messages"].to_string();
    assert!(
        last.contains(
            "error[OUT_OF_PROJECT]: notes.txt (a link that leads elsewhere) is outside the project"
        ),
        "{last}"
    );
    assert!(!last.contains("private-sentinel"));
    handle.shutdown().await;
}

#[cfg(unix)]
#[tokio::test]
async fn a_broken_link_is_reported_as_missing_and_not_as_outside() {
    let server = MockServer::start().await;
    let root = tempfile::tempdir().unwrap();
    std::os::unix::fs::symlink("../gone.txt", root.path().join("notes.txt")).unwrap();
    script(
        &server,
        vec![
            tool_reply("link", "read", r#"{"path":"notes.txt"}"#),
            text_reply("ok"),
        ],
    )
    .await;
    let mut handle = start(&server, root.path());
    handle
        .ops
        .send(Op::Permission(Permission::ReadOnly))
        .await
        .unwrap();
    say(&handle, "Read the notes").await;
    until_turn_end(&mut handle).await;
    let requests = bodies(&server).await;
    let last = requests.last().unwrap()["messages"].to_string();
    assert!(last.contains("error[FILE_NOT_FOUND]"), "{last}");
    assert!(!last.contains("OUT_OF_PROJECT]"), "{last}");
    handle.shutdown().await;
}

#[tokio::test]
async fn built_in_help_is_available_in_read_only_without_exposing_private_files() {
    let server = MockServer::start().await;
    script(
        &server,
        vec![
            tool_reply("manual", "plif_help", r#"{"topic":"memory"}"#),
            text_reply("Use the preferences file."),
        ],
    )
    .await;
    let dir = tempfile::tempdir().unwrap();
    std::fs::create_dir(dir.path().join("home")).unwrap();
    std::fs::write(dir.path().join("home/config.toml"), "private test sentinel").unwrap();
    let mut handle = start(&server, dir.path());
    handle
        .ops
        .send(Op::Permission(Permission::ReadOnly))
        .await
        .unwrap();
    say(&handle, "What does Plif remember?").await;
    let (_, outcome, _) = until_turn_end(&mut handle).await;
    assert_eq!(outcome, TurnOutcome::Completed);
    let requests = bodies(&server).await;
    let guide = crate::help::topic("memory").unwrap();
    assert!(
        !requests[0]["messages"][0]["content"]
            .as_str()
            .unwrap()
            .contains(guide)
    );
    assert_eq!(requests[1]["messages"][3]["content"], guide);
    assert!(!requests[1].to_string().contains("private test sentinel"));
    handle.shutdown().await;
}

#[tokio::test]
async fn permissions_are_enforced_even_if_the_model_calls_a_hidden_tool() {
    let server = MockServer::start().await;
    let write = tool_reply(
        "a",
        "write",
        r#"{"path":"no.txt","content":"must not write"}"#,
    );
    script(
        &server,
        vec![write.clone(), text_reply("ok"), write, text_reply("plan")],
    )
    .await;
    let dir = tempfile::tempdir().unwrap();
    let mut handle = start(&server, dir.path());
    for mode in [Permission::ReadOnly, Permission::Plan] {
        handle.ops.send(Op::Permission(mode)).await.unwrap();
        say(&handle, "look").await;
        let (events, _, _) = until_turn_end(&mut handle).await;
        assert!(
            events
                .iter()
                .any(|e| matches!(e, Event::ToolFinished { is_error: true, .. }))
        );
    }
    let requests = bodies(&server).await;
    let tools: Vec<_> = requests[0]["tools"]
        .as_array()
        .unwrap()
        .iter()
        .map(|tool| tool["function"]["name"].as_str().unwrap())
        .collect();
    assert_eq!(tools, ["read", "find", "grep", "ls", "plif_help"]);
    assert_eq!(requests[0]["messages"][0], requests[2]["messages"][0]);
    assert_eq!(requests[0]["tools"], requests[2]["tools"]);
    let states = states(&requests[2]);
    assert_eq!(states.len(), 2);
    assert!(states[0].contains("# Mode: Read Only"));
    assert!(states[1].contains("# Mode: Plan"));
    for (request, step) in [(1, "ready to apply"), (3, "Write this step into the plan")] {
        let messages = requests[request]["messages"].as_array().unwrap();
        let refusal = messages.last().unwrap()["content"].as_str().unwrap();
        assert!(
            refusal.starts_with("error[TOOL_NOT_IN_MODE]: write is not offered in"),
            "{refusal}"
        );
        assert!(refusal.contains(step), "{refusal}");
    }
    assert!(!dir.path().join("no.txt").exists());
}

#[tokio::test]
async fn auto_approval_is_bound_to_the_requested_call() {
    let server = MockServer::start().await;
    script(
        &server,
        vec![
            tool_reply("b", "bash", r#"{"command":"rmdir gone","timeout_ms":3000}"#),
            text_reply("ok"),
        ],
    )
    .await;
    let dir = tempfile::tempdir().unwrap();
    let mut handle = start_with(&server, dir.path(), true);
    handle
        .ops
        .send(Op::Permission(Permission::Auto))
        .await
        .unwrap();
    say(&handle, "test").await;
    while let Some(event) = tokio::time::timeout(Duration::from_secs(10), handle.events.recv())
        .await
        .unwrap()
    {
        if let Event::ApprovalRequested {
            id, name, reason, ..
        } = event
        {
            assert_eq!(name, "bash");
            assert_eq!(
                reason.as_deref(),
                Some("Deletes gone. Paused because this cannot be undone.")
            );
            handle.approvals.send_replace((id, false));
            break;
        }
    }
    until_turn_end(&mut handle).await;
    assert!(
        bodies(&server).await[1]["messages"][3]["content"]
            .as_str()
            .unwrap()
            .starts_with("error[DENIED_BY_USER]: The user said no to this call.")
    );
}

#[tokio::test]
async fn interview_precedes_saved_plan_and_approval_restarts_with_only_the_plan() {
    let server = MockServer::start().await;
    let question = json!({"questions":[{"question":"Choose a format","options":[{"label":"Markdown"},{"label":"Plain text"}]}]});
    script(
        &server,
        vec![
            tool_reply("q", "AskUserQuestion", &question.to_string()),
            text_reply("Plan for Markdown"),
            text_reply("Implemented"),
        ],
    )
    .await;
    let dir = tempfile::tempdir().unwrap();
    let mut handle = start_with(&server, dir.path(), true);
    handle
        .ops
        .send(Op::Permission(Permission::Plan))
        .await
        .unwrap();
    say(&handle, "explore this feature").await;
    loop {
        let event = tokio::time::timeout(Duration::from_secs(20), handle.events.recv())
            .await
            .unwrap()
            .unwrap();
        match event {
            Event::Interaction {
                id,
                request: Interaction::Questions(questions),
            } => {
                assert_eq!(questions[0].options.len(), 2);
                handle
                    .replies
                    .send_replace((id, Reply::Answers(vec![vec!["Markdown".into()]])));
            }
            Event::Interaction {
                id,
                request: Interaction::Plan { path, markdown },
            } => {
                assert_eq!(std::fs::read_to_string(path).unwrap(), "Plan for Markdown");
                assert_eq!(bodies(&server).await.len(), 2);
                handle.replies.send_replace((
                    id,
                    Reply::Approve {
                        markdown,
                        clear: true,
                    },
                ));
            }
            Event::TurnEnded { outcome, .. } => {
                assert_eq!(outcome, TurnOutcome::Completed);
                break;
            }
            _ => {}
        }
    }
    let requests = bodies(&server).await;
    assert_eq!(requests.len(), 3);
    assert!(
        !requests[1]["tools"]
            .to_string()
            .contains("\"name\":\"write\"")
    );
    assert!(
        requests[2]["tools"]
            .to_string()
            .contains("\"name\":\"write\"")
    );
    assert!(
        requests[2]["messages"]
            .to_string()
            .contains("Plan for Markdown")
    );
    assert!(
        !requests[2]["messages"]
            .to_string()
            .contains("explore this feature")
    );
    let answered = requests[1]["messages"].as_array().unwrap().last().unwrap();
    assert_eq!(
        answered["content"],
        "The user answered.\nQuestion: Choose a format\nAnswer: Markdown"
    );
    let start = requests[2]["messages"][1]["content"].as_str().unwrap();
    assert!(
        start.starts_with("<approved_plan>\nPlan for Markdown\n</approved_plan>"),
        "{start}"
    );
    assert!(start.contains("nothing counts as read"), "{start}");
    let states = states(&requests[2]);
    assert_eq!(states.len(), 1);
    assert!(states[0].contains("# Mode: Auto"));
}

// Git, a build and a write outside the project: only the model's own requests
#[tokio::test]
async fn auto_runs_ordinary_work_without_a_question_or_another_request() {
    let server = MockServer::start().await;
    let outside = tempfile::tempdir().unwrap();
    let note = outside.path().join("note.txt");
    let bash = |id: &str, command: &str| {
        tool_reply(
            id,
            "bash",
            &json!({"command": command, "timeout_ms": 20000}).to_string(),
        )
    };
    script(
        &server,
        vec![
            bash(
                "g",
                "git init -q . && git add -A && git -c user.name=a -c user.email=a@b commit -qm x",
            ),
            bash("c", "git status && git checkout -qb feat"),
            bash("b", "printf 'fn main() {}' > m.rs && echo build"),
            tool_reply(
                "w",
                "write",
                &json!({"path": note, "content": "hi"}).to_string(),
            ),
            text_reply("done"),
        ],
    )
    .await;
    let dir = tempfile::tempdir().unwrap();
    std::fs::write(dir.path().join("a.txt"), "a").unwrap();
    let mut handle = start_with(&server, dir.path(), true);
    handle
        .ops
        .send(Op::Permission(Permission::Auto))
        .await
        .unwrap();
    say(&handle, "commit and build").await;
    let (events, outcome, _) = until_turn_end(&mut handle).await;
    assert_eq!(outcome, TurnOutcome::Completed);
    assert!(
        !events
            .iter()
            .any(|e| matches!(e, Event::ApprovalRequested { .. }))
    );
    for event in &events {
        if let Event::ToolFinished {
            is_error, content, ..
        } = event
        {
            assert!(!is_error, "{content:?}");
        }
    }
    assert_eq!(bodies(&server).await.len(), 5);
    assert_eq!(std::fs::read_to_string(note).unwrap(), "hi");
    handle.shutdown().await;
}

#[tokio::test]
async fn auto_asks_before_rm_rmdir_and_sudo_and_nothing_runs_on_a_no() {
    let server = MockServer::start().await;
    let bash = |id: &str, command: &str| {
        tool_reply(
            id,
            "bash",
            &json!({"command": command, "timeout_ms": 3000}).to_string(),
        )
    };
    script(
        &server,
        vec![
            bash("a", "rm keep.txt"),
            bash("b", "rmdir empty"),
            text_reply("ok"),
            bash("c", "sudo -n true"),
            text_reply("ok"),
        ],
    )
    .await;
    let dir = tempfile::tempdir().unwrap();
    std::fs::write(dir.path().join("keep.txt"), "a").unwrap();
    std::fs::create_dir(dir.path().join("empty")).unwrap();
    let mut handle = start_with(&server, dir.path(), true);
    handle
        .ops
        .send(Op::Permission(Permission::Auto))
        .await
        .unwrap();
    let mut asked = Vec::new();
    for text in ["clean", "again"] {
        say(&handle, text).await;
        loop {
            let event = tokio::time::timeout(Duration::from_secs(10), handle.events.recv())
                .await
                .unwrap()
                .unwrap();
            match event {
                Event::ApprovalRequested {
                    id,
                    arguments,
                    reason,
                    ..
                } => {
                    asked.push((arguments, reason.unwrap()));
                    handle.approvals.send_replace((id, false));
                }
                Event::TurnEnded { .. } => break,
                _ => {}
            }
        }
    }
    assert_eq!(asked.len(), 3, "{asked:?}");
    assert!(
        asked[2]
            .1
            .starts_with("Runs as administrator: sudo -n true")
    );
    assert!(dir.path().join("keep.txt").exists() && dir.path().join("empty").exists());
    handle.shutdown().await;
}

#[tokio::test]
async fn auto_reads_the_logs_that_the_session_created() {
    let server = MockServer::start().await;
    let dir = tempfile::tempdir().unwrap();
    let mut handle = start(&server, dir.path());
    let log = start_background_task(&server, &mut handle).await;
    tokio::time::sleep(Duration::from_secs(1)).await;
    let before = bodies(&server).await.len();
    script(
        &server,
        vec![
            tool_reply("log", "read", &json!({ "path": log }).to_string()),
            tool_reply(
                "forged",
                "write",
                &json!({ "path": log, "content": "forged" }).to_string(),
            ),
            text_reply("done"),
        ],
    )
    .await;
    handle
        .ops
        .send(Op::Permission(Permission::Auto))
        .await
        .unwrap();
    say(&handle, "check the log").await;
    let (events, _, _) = until_turn_end(&mut handle).await;
    let errors: Vec<_> = events
        .iter()
        .filter_map(|event| match event {
            Event::ToolFinished { name, is_error, .. } => Some((name.as_str(), *is_error)),
            _ => None,
        })
        .collect();

    assert_eq!(errors, [("read", false), ("write", false)]);
    let requests = bodies(&server).await;
    assert!(
        requests[before + 1]["messages"]
            .to_string()
            .contains("1\\tbuilt")
    );
    handle.shutdown().await;
}
