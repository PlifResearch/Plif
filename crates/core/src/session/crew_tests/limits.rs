use super::*;

fn plain() -> Project {
    Project::with(&[("a.txt", "a\n")])
}

#[tokio::test]
async fn nothing_of_this_exists_below_the_effort_plif() {
    let project = plain();
    let cast = Cast::default()
        .main(&[], text_reply("one"))
        .main(&[], call("p", "workflow_plan", &plan(&["Build"])))
        .main(&[], text_reply("two"))
        .main(&[], text_reply("three"))
        .main(&[], text_reply("four"));
    let mut stage = Stage::open(project, cast).await;
    let effort = |level: &str| Op::Effort(Some(level.to_owned()));

    stage.handle.ops.send(effort("max")).await.unwrap();
    stage.run("one").await;
    stage.run("two").await;
    stage.handle.ops.send(effort("plif")).await.unwrap();
    stage.run("three").await;
    stage.handle.ops.send(effort("high")).await.unwrap();
    stage.run("four").await;

    let asked = stage.asked_by("main").await;
    assert_eq!(asked.len(), 5);
    let efforts: Vec<&str> = asked
        .iter()
        .map(|request| request["reasoning_effort"].as_str().unwrap())
        .collect();
    assert_eq!(efforts, ["max", "max", "max", "max", "high"]);
    let counts: Vec<usize> = asked
        .iter()
        .map(|request| tool_names(request).len())
        .collect();
    assert_eq!(counts, [12, 12, 12, 20, 12]);
    assert!(
        asked[..3]
            .iter()
            .all(|request| !request["messages"].to_string().contains("<workflows>"))
    );
    let without = tool_names(&asked[0]);
    assert_eq!(tool_names(&asked[3])[..without.len()], without[..]);
    assert!(asked[2]["messages"].to_string().contains("UNKNOWN_TOOL"));
    let messages = |at: usize| asked[at]["messages"].as_array().unwrap().clone();
    assert_eq!(messages(3)[..messages(2).len()], messages(2)[..]);
    let told = messages(3).last().unwrap()["content"]
        .as_str()
        .unwrap()
        .to_owned();
    assert!(
        told.starts_with("<workflows>\n") && told.ends_with("three"),
        "{told}"
    );
    let left = messages(4).last().unwrap()["content"]
        .as_str()
        .unwrap()
        .to_owned();
    assert!(
        left.contains("The user left the effort Plif") && !left.contains("<workflows>"),
        "{left}"
    );
    stage.handle.shutdown().await;
}

#[tokio::test]
async fn a_folder_without_a_commit_takes_one_editing_agent_at_a_time() {
    for project in [Project::empty(), {
        let project = Project::empty();
        project.git(&["init", "--quiet"]);
        project
    }] {
        let work = |name: &str| {
            call(
                "x",
                "bash",
                &shell(&format!(
                    "test ! -e busy && touch busy && sleep 0.3 && echo {name} >> log.txt && rm busy"
                )),
            )
        };
        let cast = Cast::default()
            .main(&[], call("p", "workflow_plan", &plan(&["Build"])))
            .main(
                &[],
                calls(&[
                    ("s1", "agent_start", agent("One", "edit", "Work.")),
                    ("s2", "agent_start", agent("Two", "edit", "Work.")),
                ]),
            )
            .main(
                &["Agent a1 (One) finished", "Agent a2 (Two) finished"],
                call("d", "agent_diff", &json!({ "agent": "a1" })),
            )
            .main(&[], text_reply("Fine."))
            .agent("a1", work("one"))
            .agent("a1", text_reply("One is done."))
            .agent("a2", work("two"))
            .agent("a2", text_reply("Two is done."));
        let mut stage = Stage::open(project, cast).await;

        assert_eq!(stage.run("Go.").await, TurnOutcome::Completed);

        let mut lines: Vec<String> = stage
            .project
            .read("log.txt")
            .lines()
            .map(str::to_owned)
            .collect();
        lines.sort();
        assert_eq!(lines, ["one", "two"]);
        assert!(!stage.pictures().any(|picture| {
            is(picture, "a1", AgentStatus::Running) && is(picture, "a2", AgentStatus::Running)
        }));
        assert!(stage.events.iter().any(|event| matches!(event, Event::Warning(text) if text.contains("edit your project folder directly, one at a time"))));
        let results = stage.results("main").await;
        assert!(
            results[0].contains("Agents cannot get copies here"),
            "{}",
            results[0]
        );
        assert!(results[3].contains("has no copy"), "{}", results[3]);
        let brief = states(&stage.asked_by("a1").await[0]).remove(0);
        assert!(
            brief.contains("You work in the user's project folder itself"),
            "{brief}"
        );
        stage.handle.shutdown().await;
    }
}

#[tokio::test]
async fn an_approval_carries_the_name_of_the_agent_and_a_no_reaches_only_it() {
    let project = Project::with(&[("old/a.txt", "a\n"), ("old/b.txt", "b\n")]);
    let cast = Cast::default()
        .main(&[], call("p", "workflow_plan", &plan(&["Build"])))
        .main(
            &[],
            call("s", "agent_start", &agent("Cleaner", "edit", "Drop old.")),
        )
        .main(&["Agent a1 (Cleaner) finished"], text_reply("ok"))
        .agent("a1", call("x", "bash", &shell("rm -r old/a.txt")))
        .agent("a1", call("y", "bash", &shell("rm -r old/b.txt")))
        .agent("a1", text_reply("One was allowed."));
    let mut stage = Stage::open_with(
        project,
        cast,
        |config| config.permission = Permission::Auto,
        Duration::from_secs(180),
    )
    .await;
    say(&stage.handle, "Clean.").await;

    for (call_id, answer) in [("a1/x", false), ("a1/y", true)] {
        let asked = stage
            .until(|event| matches!(event, Event::ApprovalRequested { .. }))
            .await;
        let Event::ApprovalRequested {
            id,
            call_id: shown,
            reason,
            ..
        } = asked
        else {
            unreachable!()
        };
        assert_eq!(shown.as_deref(), Some(call_id));
        assert!(
            reason
                .as_deref()
                .unwrap()
                .starts_with("Agent a1 (Cleaner): "),
            "{reason:?}"
        );
        stage
            .until_the_picture(|picture| is(picture, "a1", AgentStatus::Waiting))
            .await;
        stage.handle.approvals.send_replace((id, answer));
    }
    stage.until_everyone_rests().await;

    let results = stage.results("a1").await;
    assert!(results[0].contains("DENIED_BY_USER"), "{}", results[0]);
    assert!(!results[1].contains("error"), "{}", results[1]);
    assert!(
        stage.project.root.join("old/b.txt").exists(),
        "only the copy changed"
    );
    stage.handle.shutdown().await;
}

#[tokio::test]
async fn a_429_in_the_middle_slows_everyone_down_and_loses_nothing() {
    let busy = ResponseTemplate::new(429)
        .insert_header("retry-after", "1")
        .set_body_string("too many requests");
    let cast = Cast::default()
        .main(&[], call("p", "workflow_plan", &plan(&["Build"])))
        .main(
            &[],
            calls(&[
                ("s1", "agent_start", agent("One", "edit", "Work.")),
                ("s2", "agent_start", agent("Two", "edit", "Work.")),
            ]),
        )
        .main(
            &["Agent a1 (One) finished", "Agent a2 (Two) finished"],
            text_reply("Both ended."),
        )
        .agent("a1", call("x", "bash", &shell("echo one > one.txt")))
        .says("a1", &[], busy.clone())
        .says("a1", &[], busy)
        .agent("a1", text_reply("One is done."))
        .agent("a2", call("y", "bash", &shell("echo two > two.txt")))
        .agent("a2", text_reply("Two is done."));
    let mut stage = Stage::open(plain(), cast).await;

    assert_eq!(stage.run("Go.").await, TurnOutcome::Completed);

    assert!(
        stage
            .events
            .contains(&Event::TextDelta("Both ended.".to_owned()))
    );
    assert!(stage.pictures().any(|picture| {
        named(picture, "a1").is_some_and(|agent| {
            agent.status == AgentStatus::Waiting
                && agent.activity.as_deref() == Some("Waiting for the provider's request limit")
        })
    }));
    stage
        .until_the_picture(|picture| {
            is(picture, "a1", AgentStatus::Completed) && is(picture, "a2", AgentStatus::Completed)
        })
        .await;
    stage.handle.shutdown().await;
}

#[tokio::test]
async fn the_main_hears_how_the_agents_are_doing_without_asking() {
    let cast = Cast::default()
        .main(&[], call("p", "workflow_plan", &plan(&["Build"])))
        .main(
            &[],
            call("s", "agent_start", &agent("One", "edit", "Work.")),
        )
        .main(&["Agent a1 (One) finished"], text_reply("Done."))
        .agent(
            "a1",
            call("x", "bash", &shell("echo one > one.txt; sleep 1.5")),
        )
        .agent("a1", text_reply("One is done."));
    let mut stage = Stage::open_with(plain(), cast, |_| {}, Duration::from_millis(600)).await;

    assert_eq!(stage.run("Go.").await, TurnOutcome::Completed);

    let told = stage.asked_by("main").await.pop().unwrap()["messages"].to_string();
    assert!(told.contains("How the agents are doing."), "{told}");
    assert!(told.contains("a1 (One) · working"), "{told}");
    assert!(told.contains("Now: Running echo one"), "{told}");
    stage.handle.shutdown().await;
}

#[tokio::test]
async fn the_configured_limits_hold() {
    let project = plain();
    std::fs::create_dir_all(&project.home).unwrap();
    std::fs::write(
        project.home.join("config.toml"),
        "[workflows]\nparallel_agents = 1\nmax_agents = 2\n",
    )
    .unwrap();
    let cast = Cast::default()
        .main(&[], call("p", "workflow_plan", &plan(&["Build"])))
        .main(
            &[],
            calls(&[
                ("s1", "agent_start", agent("One", "read", "Look.")),
                ("s2", "agent_start", agent("Two", "read", "Look.")),
                ("s3", "agent_start", agent("Three", "read", "Look.")),
            ]),
        )
        .main(
            &["Agent a1 (One) finished", "Agent a2 (Two) finished"],
            text_reply("Both ended."),
        )
        .says(
            "a1",
            &[],
            stream(text_reply("Seen.")).set_delay(Duration::from_millis(500)),
        )
        .says(
            "a2",
            &[],
            stream(text_reply("Seen.")).set_delay(Duration::from_millis(500)),
        );
    let mut stage = Stage::open(project, cast).await;

    stage.run("Look.").await;

    let results = stage.results("main").await;
    assert!(results[0].contains("Up to 1 agents"), "{}", results[0]);
    assert!(results[3].contains("AGENT_LIMIT"), "{}", results[3]);
    assert!(stage.pictures().any(|picture| {
        is(picture, "a1", AgentStatus::Running) && is(picture, "a2", AgentStatus::Queued)
            || is(picture, "a2", AgentStatus::Running) && is(picture, "a1", AgentStatus::Queued)
    }));
    assert!(!stage.pictures().any(|picture| {
        is(picture, "a1", AgentStatus::Running) && is(picture, "a2", AgentStatus::Running)
    }));
    stage.handle.shutdown().await;
}

#[tokio::test]
async fn an_agent_that_needs_an_answer_waits_without_keeping_anyone_busy() {
    let cast = Cast::default()
        .main(&[], call("p", "workflow_plan", &plan(&["Build"])))
        .main(
            &[],
            call("s", "agent_start", &agent("One", "edit", "Work.")),
        )
        .main(
            &["because it needs an answer: which name wins?"],
            text_reply("The user has to say."),
        )
        .main(
            &["Use the old one."],
            call(
                "g",
                "agent_message",
                &json!({ "agent": "a1", "text": "The old name wins." }),
            ),
        )
        .main(&["Agent a1 (One) finished"], text_reply("Good."))
        .agent(
            "a1",
            text_reply("I got this far.\n\n**Needs:** which name wins?"),
        )
        .agent("a1", text_reply("The old name stays."));
    let mut stage = Stage::open(plain(), cast).await;

    assert_eq!(stage.run("Go.").await, TurnOutcome::Completed);
    stage
        .until_the_picture(|picture| is(picture, "a1", AgentStatus::Waiting))
        .await;
    assert_eq!(stage.run("Use the old one.").await, TurnOutcome::Completed);

    assert!(stage.events.contains(&Event::TextDelta("Good.".to_owned())));
    stage.handle.shutdown().await;
}

#[tokio::test]
async fn a_goal_waits_for_its_agents_inside_the_same_turn() {
    let cast = Cast::default()
        .main(&[], call("p", "workflow_plan", &plan(&["Build"])))
        .main(
            &[],
            call("s", "agent_start", &agent("One", "read", "Look.")),
        )
        .main(&[], text_reply("They are looking."))
        .main(
            &["Agent a1 (One) finished"],
            call("f", "finish_goal", &json!({ "content": "Looked." })),
        )
        .says(
            "a1",
            &[],
            stream(text_reply("Seen.")).set_delay(Duration::from_millis(500)),
        );
    let mut stage = Stage::open(plain(), cast).await;
    submit(&stage.handle, TaskKind::Goal, "/goal look").await;

    assert_eq!(stage.until_everyone_rests().await, TurnOutcome::Completed);

    assert_eq!(stage.asked_by("main").await.len(), 4);
    let ended = stage
        .events
        .iter()
        .filter(|event| matches!(event, Event::TurnEnded { .. }))
        .count();
    assert_eq!(ended, 1);
    stage.handle.shutdown().await;
}
