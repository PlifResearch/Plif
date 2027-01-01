use std::time::Instant;

use super::*;

const SILENCE: Duration = Duration::from_secs(2);
const TIME_TO_DIE: Duration = Duration::from_secs(8);

// (HotFix) | fixing the /proc check, which only Linux has.
async fn alive(pulse: &Path) -> bool {
    let beats = || std::fs::metadata(pulse).map_or(0, |file| file.len());
    let (before, started) = (beats(), Instant::now());
    while started.elapsed() < SILENCE {
        tokio::time::sleep(Duration::from_millis(50)).await;
        if beats() > before {
            return true;
        }
    }
    false
}

async fn gone(pulse: &Path) -> bool {
    let started = Instant::now();
    while started.elapsed() < TIME_TO_DIE {
        if !alive(pulse).await {
            return true;
        }
    }
    false
}

async fn both_gone(one: &Path, two: &Path) -> bool {
    let (one, two) = tokio::join!(gone(one), gone(two));
    one && two
}

fn busy_agents(pulses: &Path) -> Cast {
    // (HotFix) | fixing the Windows path inside a bash command.
    let pulses = pulses.display().to_string().replace('\\', "/");
    let note = |name: &str| {
        format!(
            "echo work > {name}.txt; (while sleep 0.1; do echo >> '{pulses}/{name}'; done) & wait"
        )
    };
    Cast::default()
        .main(&[], call("p", "workflow_plan", &plan(&["Build"])))
        .main(
            &[],
            calls(&[
                ("s1", "agent_start", agent("One", "edit", "Work.")),
                ("s2", "agent_start", agent("Two", "edit", "Work.")),
            ]),
        )
        .agent(
            "a1",
            call(
                "x",
                "bash",
                &json!({ "command": note("one"), "timeout_ms": 300_000 }),
            ),
        )
        .agent(
            "a2",
            call(
                "y",
                "bash",
                &json!({ "command": note("two"), "run_in_background": true }),
            ),
        )
        .agent(
            "a2",
            call(
                "z",
                "task_monitor",
                &json!({ "task_id": "t1", "timeout_ms": 300_000 }),
            ),
        )
        .agent("a2", text_reply("Waiting for the task."))
}

async fn pulse(folder: &Path, name: &str) -> PathBuf {
    let pulse = folder.join(name);
    for _ in 0..200 {
        if pulse.exists() {
            return pulse;
        }
        tokio::time::sleep(Duration::from_millis(50)).await;
    }
    panic!("{name} did not start");
}

#[tokio::test]
async fn an_interruption_stops_every_agent_with_its_processes_and_keeps_the_work() {
    let pulses = tempfile::tempdir().unwrap();
    let cast = busy_agents(pulses.path())
        .main(
            &["Go on with the first one."],
            call(
                "g",
                "agent_message",
                &json!({ "agent": "a1", "text": "The user wants it after all." }),
            ),
        )
        .main(&["Agent a1 (One) finished"], text_reply("Good."))
        .agent("a1", text_reply("Whole now."));
    let mut stage = Stage::open(Project::with(&[("a.txt", "a\n")]), cast).await;
    say(&stage.handle, "Go.").await;
    let one = pulse(pulses.path(), "one").await;
    let two = pulse(pulses.path(), "two").await;
    stage
        .until(|event| {
            matches!(
                event,
                Event::TurnEnded {
                    armed_monitors: 2,
                    ..
                }
            )
        })
        .await;

    stage.handle.ops.send(Op::Interrupt).await.unwrap();

    assert_eq!(stage.until_everyone_rests().await, TurnOutcome::Interrupted);
    let picture = stage.last_picture();
    assert_eq!(picture.status, WorkflowStatus::Stopped);
    assert!(is(picture, "a1", AgentStatus::Stopped) && is(picture, "a2", AgentStatus::Stopped));
    assert!(both_gone(&one, &two).await);
    let before = bodies(&stage.server).await.len();
    tokio::time::sleep(Duration::from_millis(600)).await;
    assert_eq!(
        bodies(&stage.server).await.len(),
        before,
        "nobody goes on alone"
    );
    assert_eq!(stage.run("What happened?").await, TurnOutcome::Completed);
    let told = stage.asked_by("main").await.pop().unwrap()["messages"].to_string();
    assert!(
        told.contains(
            "The user interrupted, and that stopped every agent at work: a1 (One), a2 (Two)"
        ),
        "{told}"
    );

    stage.run("Go on with the first one.").await;
    let resumed = stage.asked_by("a1").await.pop().unwrap()["messages"].to_string();
    let stopped = resumed.find("You were stopped here.").unwrap();
    let again = resumed.find("The user wants it after all.").unwrap();
    assert!(stopped < again, "{resumed}");

    let kept = stage.handle.into_history().await.unwrap();

    assert_eq!(kept.kept_work().len(), 2, "{:?}", kept.kept_work());
    assert!(kept.kept_work()[0].contains("a1 (One): branch plif/two-parts/a1-one"));
    let branch = stage
        .project
        .git(&["show", "plif/two-parts/a1-one:one.txt"]);
    assert_eq!(branch, "work");
    assert!(!stage.project.root.join("one.txt").exists());
    assert_eq!(stage.project.git(&["worktree", "list"]).lines().count(), 1);
}

#[tokio::test]
async fn closing_the_session_ends_the_agents_and_the_next_one_tells_what_was_kept() {
    let pulses = tempfile::tempdir().unwrap();
    let stage = Stage::open(
        Project::with(&[("a.txt", "a\n")]),
        busy_agents(pulses.path()),
    )
    .await;
    say(&stage.handle, "Go.").await;
    let one = pulse(pulses.path(), "one").await;
    let two = pulse(pulses.path(), "two").await;

    let started = std::time::Instant::now();
    let kept = stage.handle.into_history().await.unwrap();

    assert!(
        started.elapsed() < Duration::from_secs(5),
        "{:?}",
        started.elapsed()
    );
    assert!(!alive(&one).await && !alive(&two).await);
    assert_eq!(kept.kept_work().len(), 2);
    let mut next = launch(
        Interface::Terminal,
        leading(&stage.server, &stage.project),
        Conversation::default(),
        Duration::from_secs(180),
    );
    let told = tokio::time::timeout(Duration::from_secs(10), next.events.recv())
        .await
        .unwrap()
        .unwrap();
    assert!(
        matches!(&told, Event::Notice(text) if text.contains("plif/two-parts/a1-one") && text.contains("plif/two-parts/a2-two")),
        "{told:?}"
    );
    next.shutdown().await;
}

#[tokio::test]
async fn a_session_that_is_dropped_takes_its_agents_with_it() {
    let pulses = tempfile::tempdir().unwrap();
    let stage = Stage::open(
        Project::with(&[("a.txt", "a\n")]),
        busy_agents(pulses.path()),
    )
    .await;
    say(&stage.handle, "Go.").await;
    let one = pulse(pulses.path(), "one").await;
    let two = pulse(pulses.path(), "two").await;

    stage.handle.task.abort();

    assert!(both_gone(&one, &two).await);
}

#[tokio::test]
async fn the_user_stops_one_agent_and_the_main_hears_about_it() {
    let pulses = tempfile::tempdir().unwrap();
    let cast = busy_agents(pulses.path()).main(
        &["The user stopped an agent: a1 (One)"],
        text_reply("Noted."),
    );
    let mut stage = Stage::open(Project::with(&[("a.txt", "a\n")]), cast).await;
    say(&stage.handle, "Go.").await;
    let one = pulse(pulses.path(), "one").await;
    let two = pulse(pulses.path(), "two").await;

    stage
        .handle
        .ops
        .send(Op::StopWorkflow {
            workflow: "w1".to_owned(),
            agent: Some("a1".to_owned()),
        })
        .await
        .unwrap();

    stage
        .until(|event| matches!(event, Event::TextDelta(text) if text == "Noted."))
        .await;
    assert!(gone(&one).await && alive(&two).await);
    stage
        .until_the_picture(|picture| {
            is(picture, "a1", AgentStatus::Stopped) && is(picture, "a2", AgentStatus::Running)
        })
        .await;
    stage.handle.shutdown().await;
    assert!(!alive(&two).await);
}

#[tokio::test]
async fn read_only_stops_the_agents_that_edit() {
    let pulses = tempfile::tempdir().unwrap();
    let mut stage = Stage::open(
        Project::with(&[("a.txt", "a\n")]),
        busy_agents(pulses.path()),
    )
    .await;
    say(&stage.handle, "Go.").await;
    let one = pulse(pulses.path(), "one").await;
    let two = pulse(pulses.path(), "two").await;
    stage
        .until(|event| {
            matches!(
                event,
                Event::TurnEnded {
                    armed_monitors: 2,
                    ..
                }
            )
        })
        .await;

    stage
        .handle
        .ops
        .send(Op::Permission(Permission::ReadOnly))
        .await
        .unwrap();

    assert_eq!(stage.until_everyone_rests().await, TurnOutcome::Interrupted);
    assert!(both_gone(&one, &two).await);
    stage.run("And now?").await;
    let asked = stage.asked_by("main").await.pop().unwrap();
    assert!(
        asked["messages"]
            .to_string()
            .contains("The user switched to Read Only, and that stopped the agents that edit")
    );
    let offered = tool_names(&asked);
    assert!(offered.contains(&"agent_start".to_owned()));
    assert!(!offered.contains(&"agent_merge".to_owned()));
    stage.handle.shutdown().await;
}

#[tokio::test]
async fn an_agent_that_fails_is_reported_and_can_go_on() {
    let cast = Cast::default()
        .main(&[], call("p", "workflow_plan", &plan(&["Build"])))
        .main(
            &[],
            call("s", "agent_start", &agent("One", "edit", "Work.")),
        )
        .says(
            "main",
            &["Agent a1 (One) failed"],
            stream(call(
                "g",
                "agent_message",
                &json!({ "agent": "a1", "text": "The key is back. Go on." }),
            ))
            .set_delay(Duration::from_millis(600)),
        )
        .main(&["Agent a1 (One) finished"], text_reply("Good."))
        .agent("a1", call("x", "bash", &shell("echo half > a.txt")))
        .says(
            "a1",
            &[],
            ResponseTemplate::new(403).set_body_string("the key was turned off"),
        )
        .agent("a1", text_reply("Whole now."));
    let mut stage = Stage::open(Project::with(&[("a.txt", "a\n")]), cast).await;

    assert_eq!(stage.run("Go.").await, TurnOutcome::Completed);

    assert!(stage.pictures().any(|picture| {
        named(picture, "a1").is_some_and(|agent| {
            agent.status == AgentStatus::Failed
                && agent
                    .summary
                    .as_deref()
                    .is_some_and(|text| text.contains("turned off"))
                && agent.changed_files == 1
        })
    }));
    let asked = stage.asked_by("a1").await.pop().unwrap()["messages"].to_string();
    assert!(
        asked.contains("Work.") && asked.contains("The key is back. Go on."),
        "{asked}"
    );
    stage.handle.shutdown().await;
}
