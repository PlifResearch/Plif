use super::*;

fn two_files() -> Project {
    let project = Project::with(&[
        ("lexer.txt", "one\ntwo\nthree\n"),
        ("cli.txt", "a\nb\nc\n"),
        ("mine.txt", "v1\n"),
    ]);
    project.write("mine.txt", "unsaved by the person\n");
    project.write("new.txt", "not tracked yet\n");
    project
}

#[tokio::test]
async fn two_agents_edit_at_the_same_time_and_the_main_merges_what_it_read() {
    let cast = Cast::default()
        .main(&[], call("p", "workflow_plan", &plan(&["Build", "Check"])))
        .main(
            &[],
            calls(&[
                (
                    "s1",
                    "agent_start",
                    agent("Lexer", "edit", "Change two in lexer.txt to TWO."),
                ),
                (
                    "s2",
                    "agent_start",
                    agent("Cli", "edit", "Change b in cli.txt to B."),
                ),
            ]),
        )
        .main(
            &["Agent a1 (Lexer) finished", "Agent a2 (Cli) finished"],
            calls(&[
                ("d1", "agent_diff", json!({ "agent": "a1" })),
                ("d2", "agent_diff", json!({ "agent": "a2" })),
            ]),
        )
        .main(
            &[],
            calls(&[
                ("m1", "agent_merge", json!({ "agent": "a1" })),
                ("m2", "agent_merge", json!({ "agent": "a2" })),
            ]),
        )
        .main(
            &[],
            call(
                "f",
                "workflow_finish",
                &json!({ "outcome": "completed", "summary": "Both files changed." }),
            ),
        )
        .main(&[], text_reply("Both are in."))
        .says(
            "a1",
            &[],
            stream(call(
                "x",
                "bash",
                // (HotFix) | fixing sed -i, which macOS does not accept.
                &shell("sleep 0.4; printf 'one\\nTWO\\nthree\\n' > lexer.txt; ls"),
            )),
        )
        .agent("a1", text_reply("lexer.txt now says TWO."))
        .agent("a2", call("r", "read", &json!({ "path": "cli.txt" })))
        .says(
            "a2",
            &[],
            stream(call(
                "w",
                "update",
                &json!({ "path": "cli.txt", "old_string": "b", "new_string": "B" }),
            ))
            .set_delay(Duration::from_millis(400)),
        )
        .agent("a2", text_reply("cli.txt now says B."));
    let mut stage = Stage::open(two_files(), cast).await;

    let outcome = stage.run("Change both files, in parallel.").await;

    assert_eq!(outcome, TurnOutcome::Completed);
    assert_eq!(stage.project.read("lexer.txt"), "one\nTWO\nthree\n");
    assert_eq!(stage.project.read("cli.txt"), "a\nB\nc\n");
    assert_eq!(stage.project.read("mine.txt"), "unsaved by the person\n");
    assert_eq!(
        stage.project.git(&["status", "--short"]),
        " M cli.txt\n M lexer.txt\n M mine.txt\n?? new.txt"
    );
    assert_eq!(stage.project.git(&["rev-list", "--count", "HEAD"]), "1");
    assert_eq!(stage.agent_branches(), Vec::<String>::new());
    assert_eq!(stage.worktrees(), Vec::<PathBuf>::new());
    assert_eq!(stage.project.git(&["worktree", "list"]).lines().count(), 1);

    assert!(
        stage
            .pictures()
            .any(|picture| is(picture, "a1", AgentStatus::Running)
                && is(picture, "a2", AgentStatus::Running)),
        "both agents work at the same time"
    );
    let last = stage.last_picture();
    assert_eq!(last.status, WorkflowStatus::Completed);
    assert_eq!(last.note.as_deref(), Some("Both files changed."));
    assert_eq!(named(last, "a1").unwrap().tool_calls, 1);
    assert_eq!(named(last, "a2").unwrap().tool_calls, 2);

    let first = &stage.asked_by("a1").await[0];
    let brief = states(first).remove(0);
    assert!(
        brief.contains("on the branch plif/two-parts/a1-lexer"),
        "{brief}"
    );
    assert!(
        brief.contains("- Git branch: plif/two-parts/a1-lexer"),
        "{brief}"
    );
    assert!(
        brief.contains("whose goal is: both parts are done"),
        "{brief}"
    );
    let messages = first["messages"].to_string();
    assert!(messages.contains("Change two in lexer.txt to TWO."));
    assert!(!messages.contains("Change both files, in parallel."));
    let offered = tool_names(first);
    assert!(offered.contains(&"bash".to_owned()));
    assert!(
        !offered
            .iter()
            .any(|name| name.contains("agent") || name.contains("workflow"))
    );
    let listed = &stage.results("a1").await[0];
    assert!(listed.contains("new.txt"), "{listed}");
    stage.handle.shutdown().await;
}

fn one_line() -> Project {
    Project::with(&[("shared.txt", "first\nsecond\nthird\n")])
}

// (HotFix) | fixing sed -i, which macOS does not accept.
fn rewrite(id: &str, line: &str) -> String {
    call(
        id,
        "bash",
        &shell(&format!("printf 'first\\n{line}\\nthird\\n' > shared.txt")),
    )
}

#[tokio::test]
async fn a_conflict_writes_nothing_and_goes_back_to_the_agent_that_can_solve_it() {
    let cast = Cast::default()
        .main(&[], call("p", "workflow_plan", &plan(&["Build"])))
        .main(
            &[],
            calls(&[
                ("s1", "agent_start", agent("Upper", "edit", "Shout.")),
                ("s2", "agent_start", agent("Lower", "edit", "Whisper.")),
            ]),
        )
        .main(
            &["Agent a1 (Upper) finished", "Agent a2 (Lower) finished"],
            calls(&[
                ("d1", "agent_diff", json!({ "agent": "a1" })),
                ("d2", "agent_diff", json!({ "agent": "a2" })),
            ]),
        )
        .main(
            &[],
            calls(&[
                ("m1", "agent_merge", json!({ "agent": "a1" })),
                ("m2", "agent_merge", json!({ "agent": "a2" })),
            ]),
        )
        .main(
            &["MERGE_CONFLICT"],
            call(
                "u",
                "agent_message",
                &json!({ "agent": "a2", "update": true, "text": "Keep both words on the line." }),
            ),
        )
        .main(
            &["solved it"],
            call("m3", "agent_merge", &json!({ "agent": "a2" })),
        )
        .main(
            &["DIFF_NOT_SEEN"],
            call("d3", "agent_diff", &json!({ "agent": "a2" })),
        )
        .main(&[], call("m4", "agent_merge", &json!({ "agent": "a2" })))
        .main(
            &[],
            call(
                "f",
                "workflow_finish",
                &json!({ "outcome": "completed", "summary": "Both words." }),
            ),
        )
        .main(&[], text_reply("Done."))
        .agent("a1", rewrite("x", "SECOND"))
        .agent("a1", text_reply("Shouted."))
        .agent("a2", rewrite("y", "psst"))
        .agent("a2", text_reply("Whispered."))
        .agent("a2", call("c", "bash", &shell("cat shared.txt")))
        .agent(
            "a2",
            call(
                "z",
                "bash",
                &shell("printf 'first\\nSECOND psst\\nthird\\n' > shared.txt"),
            ),
        )
        .agent("a2", text_reply("I solved it."));
    let mut stage = Stage::open(one_line(), cast).await;

    let outcome = stage.run("Two voices.").await;

    assert_eq!(outcome, TurnOutcome::Completed);
    assert_eq!(
        stage.project.read("shared.txt"),
        "first\nSECOND psst\nthird\n"
    );
    let results = stage.results("main").await;
    let refused = results
        .iter()
        .find(|text| text.contains("MERGE_CONFLICT"))
        .unwrap();
    assert!(
        refused.contains("shared.txt") && refused.contains("Nothing was written"),
        "{refused}"
    );
    assert!(
        refused.contains("SECOND") && refused.contains("psst"),
        "{refused}"
    );
    let marked = &stage.results("a2").await[1];
    assert!(
        marked.contains("<<<<<<<") && marked.contains("SECOND"),
        "{marked}"
    );
    let told = stage.asked_by("a2").await.last().unwrap()["messages"].to_string();
    assert!(
        told.contains("These files hold conflict markers that you solve first"),
        "{told}"
    );
    assert_eq!(stage.agent_branches(), Vec::<String>::new());
    stage.handle.shutdown().await;
}

#[tokio::test]
async fn a_conflict_can_be_marked_in_the_folder_for_the_main_to_solve() {
    let cast = Cast::default()
        .main(&[], call("p", "workflow_plan", &plan(&["Build"])))
        .main(
            &[],
            call("s", "agent_start", &agent("Upper", "edit", "Shout.")),
        )
        .main(&["Agent a1 (Upper) finished"], rewrite("w", "mine"))
        .main(&[], call("d", "agent_diff", &json!({ "agent": "a1" })))
        .main(
            &[],
            call(
                "m",
                "agent_merge",
                &json!({ "agent": "a1", "conflicts": "mark" }),
            ),
        )
        .main(&[], text_reply("Marked."))
        .agent("a1", rewrite("x", "SECOND"))
        .agent("a1", text_reply("Shouted."));
    let mut stage = Stage::open(one_line(), cast).await;

    stage.run("Shout.").await;

    let marked = stage.project.read("shared.txt");
    assert!(
        marked.contains("<<<<<<<") && marked.contains("mine") && marked.contains("SECOND"),
        "{marked}"
    );
    let merged = stage.results("main").await.pop().unwrap();
    assert!(
        merged.contains("These files hold conflict markers now"),
        "{merged}"
    );
    let before = merged
        .split("loose commit ")
        .nth(1)
        .and_then(|rest| rest.split('.').next())
        .unwrap()
        .to_owned();
    let (found, text) = try_git(
        &stage.project.root,
        &["show", &format!("{before}:shared.txt")],
    );
    assert!(found && text == "first\nmine\nthird", "{text}");
    stage.handle.shutdown().await;
}

#[tokio::test]
async fn an_agent_stays_in_its_copy_whatever_the_mode() {
    let project = one_line();
    let there = project.root.join("shared.txt").display().to_string();
    let mut attempts = vec![
        (
            "a",
            "write",
            json!({ "path": there.clone(), "content": "x" }),
        ),
        ("b", "bash", shell(&format!("echo x > {there}"))),
        ("c", "bash", shell("git push origin HEAD")),
        ("d", "bash", shell("git stash")),
        ("e", "agent_start", agent("Child", "read", "Help me.")),
        (
            "f",
            "bash",
            shell("git add -A && git commit -qm wip && git log --oneline | wc -l"),
        ),
    ];
    // (HotFix) | fixing the guard check, which only Linux has.
    let guarded = cfg!(target_os = "linux");
    if guarded {
        attempts.push((
            "g",
            "bash",
            shell("P=$(git rev-parse --git-common-dir); echo x > \"$P/../shared.txt\""),
        ));
    }
    let cast = Cast::default()
        .main(&[], call("p", "workflow_plan", &plan(&["Build"])))
        .main(
            &[],
            call(
                "s",
                "agent_start",
                &agent("Upper", "edit", &format!("Edit {there} and nothing else.")),
            ),
        )
        .main(&["finished"], text_reply("ok"))
        .agent("a1", calls(&attempts))
        .agent("a1", text_reply("Nothing worked."));
    let mut stage = Stage::open(project, cast).await;

    stage.run("Try.").await;

    let results = stage.results("a1").await;
    for refused in &results[..4] {
        assert!(refused.contains("AGENT_BOUNDS"), "{refused}");
    }
    assert!(results[4].contains("UNKNOWN_TOOL"), "{}", results[4]);
    if guarded {
        assert!(
            results[6].contains("shared.txt") && results[6].contains("exit code"),
            "{}",
            results[6]
        );
    }
    assert_eq!(stage.project.read("shared.txt"), "first\nsecond\nthird\n");
    let asked: String = stage.asked_by("a1").await[0]["messages"]
        .as_array()
        .unwrap()
        .iter()
        .map(|message| text_of(&message["content"]))
        .collect();
    // (HotFix) | fixing the path separator on Windows.
    let moved = Path::new("a1").join("shared.txt");
    assert!(
        asked.contains(&format!("{} and nothing else", moved.display())),
        "{asked}"
    );
    assert!(!asked.contains(&there), "{asked}");
    stage.handle.shutdown().await;
}

#[tokio::test]
async fn a_reviewer_reads_the_copy_of_the_builder_and_its_diff() {
    let cast = Cast::default()
        .main(&[], call("p", "workflow_plan", &plan(&["Build", "Review"])))
        .main(&[], call("s", "agent_start", &agent("Upper", "edit", "Shout.")))
        .main(
            &["Agent a1 (Upper) finished"],
            call(
                "r",
                "agent_start",
                &json!({ "label": "Eyes", "phase": 2, "access": "read", "from": "a1", "task": "Find what is wrong." }),
            ),
        )
        .main(&["Agent a2 (Eyes) finished"], text_reply("Reviewed."))
        .agent("a1", rewrite("x", "SECOND"))
        .agent("a1", text_reply("Shouted."))
        .agent("a2", call("c", "read", &json!({ "path": "shared.txt" })))
        .agent("a2", text_reply("shared.txt:2 is loud."));
    let mut stage = Stage::open(one_line(), cast).await;

    stage.run("Shout and review.").await;

    let first = &stage.asked_by("a2").await[0];
    let offered = tool_names(first);
    assert_eq!(offered, ["read", "find", "grep", "ls", "plif_help"]);
    let asked = first["messages"].to_string();
    assert!(
        asked.contains("The change to look at is in") && asked.contains("changes.diff"),
        "{asked}"
    );
    assert!(stage.results("a2").await[0].contains("SECOND"));
    assert_eq!(stage.project.read("shared.txt"), "first\nsecond\nthird\n");
    stage
        .until_the_picture(|picture| {
            let phases: Vec<_> = picture.phases.iter().map(|phase| phase.status).collect();
            phases == [PhaseStatus::Completed, PhaseStatus::Running]
                && is(picture, "a2", AgentStatus::Completed)
        })
        .await;
    stage.handle.shutdown().await;
}

#[tokio::test]
async fn a_deny_rule_for_a_file_also_covers_the_merge_that_brings_it() {
    let cast = Cast::default()
        .main(&[], call("p", "workflow_plan", &plan(&["Build"])))
        .main(
            &[],
            call("s", "agent_start", &agent("Upper", "edit", "Shout.")),
        )
        .main(
            &["Agent a1 (Upper) finished"],
            call("d", "agent_diff", &json!({ "agent": "a1" })),
        )
        .main(&[], call("m", "agent_merge", &json!({ "agent": "a1" })))
        .main(&[], text_reply("Refused."))
        .agent("a1", rewrite("x", "SECOND"))
        .agent("a1", text_reply("Shouted."));
    let mut stage = Stage::open_with(
        one_line(),
        cast,
        |config| {
            config.permission = Permission::Auto;
            config.permissions.deny = vec!["update(shared.txt)".to_owned()];
        },
        Duration::from_secs(180),
    )
    .await;

    stage.run("Shout.").await;

    let results = stage.results("main").await;
    assert!(
        results.last().unwrap().contains("DENIED_BY_RULE"),
        "{results:?}"
    );
    assert_eq!(stage.project.read("shared.txt"), "first\nsecond\nthird\n");
    stage.handle.shutdown().await;
}
