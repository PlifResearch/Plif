use std::path::Path;
use std::time::Duration;

use tokio::sync::mpsc;
use tokio_util::sync::CancellationToken;

use super::*;

fn bash(dir: &Path) -> (Bash, mpsc::Receiver<TaskNotice>) {
    let (sender, receiver) = mpsc::channel(8);
    let tool = Bash::new(
        Shell::detect(),
        dir.to_path_buf(),
        dir.join(".session"),
        vec!["PLIF_TEST_SECRET".to_owned()],
        sender,
    );
    (tool, receiver)
}

fn input(command: &str, timeout_ms: Option<u64>, run_in_background: bool) -> Input {
    Input {
        command: command.to_owned(),
        timeout_ms,
        run_in_background,
    }
}

fn watch(task_id: &str, timeout_ms: Option<u64>, stop: bool) -> MonitorInput {
    MonitorInput {
        task_id: task_id.to_owned(),
        timeout_ms,
        stop,
    }
}

#[tokio::test]
async fn foreground_returns_output_and_exit_code() {
    let dir = tempfile::tempdir().unwrap();
    let (tool, _notices) = bash(dir.path());

    let ok = tool
        .run(
            input("echo hello; echo oops >&2", Some(10_000), false),
            false,
            &CancellationToken::new(),
        )
        .await;
    let failed = tool
        .run(
            input("echo bad; exit 3", Some(10_000), false),
            false,
            &CancellationToken::new(),
        )
        .await;

    assert!(!ok.is_error);
    assert!(
        ok.text().contains("hello") && ok.text().contains("oops"),
        "{}",
        ok.text()
    );
    assert!(ok.text().contains("\n[exit code 0 · "), "{}", ok.text());
    assert!(failed.is_error);
    assert!(
        failed.text().contains("bad\n[exit code 3 · "),
        "{}",
        failed.text()
    );
}

#[tokio::test]
async fn foreground_requires_a_timeout() {
    let dir = tempfile::tempdir().unwrap();
    let (tool, _notices) = bash(dir.path());

    let output = tool
        .run(
            input("echo hi", None, false),
            false,
            &CancellationToken::new(),
        )
        .await;

    assert!(output.is_error);
    assert!(output.text().contains("timeout_ms is required"));
}

#[tokio::test]
async fn timeout_kills_the_whole_process_tree() {
    let dir = tempfile::tempdir().unwrap();
    let (tool, _notices) = bash(dir.path());

    let output = tool
        .run(
            input(
                "(sleep 2; echo late > marker.txt) & sleep 20",
                Some(1_000),
                false,
            ),
            false,
            &CancellationToken::new(),
        )
        .await;
    tokio::time::sleep(Duration::from_secs(3)).await;

    assert!(
        output.text().contains("timed out after 1s"),
        "{}",
        output.text()
    );
    assert!(!dir.path().join("marker.txt").exists());
}

#[tokio::test]
async fn processes_left_behind_by_a_finished_command_are_killed() {
    let dir = tempfile::tempdir().unwrap();
    let (tool, _notices) = bash(dir.path());

    let output = tool
        .run(
            input(
                "(sleep 2; echo late > orphan.txt) & echo started",
                Some(10_000),
                false,
            ),
            false,
            &CancellationToken::new(),
        )
        .await;
    tokio::time::sleep(Duration::from_secs(3)).await;

    assert!(
        output.text().starts_with("started\n[exit code 0"),
        "{}",
        output.text()
    );
    assert!(!dir.path().join("orphan.txt").exists());
}

#[tokio::test]
async fn cancelling_interrupts_the_command() {
    let dir = tempfile::tempdir().unwrap();
    let (tool, _notices) = bash(dir.path());
    let cancel = CancellationToken::new();
    let trigger = cancel.clone();
    tokio::spawn(async move {
        tokio::time::sleep(Duration::from_millis(300)).await;
        trigger.cancel();
    });

    let output = tool
        .run(input("sleep 20", Some(60_000), false), false, &cancel)
        .await;

    assert!(
        output.text().contains("interrupted by the user"),
        "{}",
        output.text()
    );
}

#[tokio::test]
async fn background_task_wakes_the_monitor_when_it_ends() {
    let dir = tempfile::tempdir().unwrap();
    let (tool, mut notices) = bash(dir.path());

    let started = tool
        .run(
            input("sleep 1; echo built", None, true),
            false,
            &CancellationToken::new(),
        )
        .await;
    assert!(
        started.text().starts_with("Started background task t1."),
        "{}",
        started.text()
    );
    let armed = tool.monitor(watch("t1", Some(30_000), false)).await;
    assert!(
        armed.text().starts_with("Monitoring t1."),
        "{}",
        armed.text()
    );
    assert_eq!(tool.armed_monitors(), 1);

    let notice = tokio::time::timeout(Duration::from_secs(15), notices.recv())
        .await
        .unwrap()
        .unwrap();

    assert_eq!(notice.task_id, "t1");
    assert!(
        notice.text.contains("finished (exit code 0)"),
        "{}",
        notice.text
    );
    assert!(notice.text.contains("built"), "{}", notice.text);
    let again = tool.monitor(watch("t1", Some(5_000), false)).await;
    assert!(
        again.text().contains("finished (exit code 0)"),
        "{}",
        again.text()
    );
}

#[cfg(target_os = "linux")]
#[tokio::test]
async fn a_toolset_that_is_dropped_takes_its_background_tasks_with_it() {
    let dir = tempfile::tempdir().unwrap();
    let (bash, _notices) = bash(dir.path());
    let cancel = CancellationToken::new();
    let started = bash
        .run(
            input("sleep 300 & echo $! > pid; wait", None, true),
            false,
            &cancel,
        )
        .await;
    assert!(!started.is_error, "{}", started.text());
    let armed = bash.monitor(watch("t1", Some(60_000), false)).await;
    assert!(!armed.is_error, "{}", armed.text());
    let mut pid = String::new();
    for _ in 0..100 {
        pid = std::fs::read_to_string(dir.path().join("pid")).unwrap_or_default();
        if !pid.trim().is_empty() {
            break;
        }
        tokio::time::sleep(Duration::from_millis(50)).await;
    }
    let stat = format!("/proc/{}/stat", pid.trim());
    let alive = || std::fs::read_to_string(&stat).is_ok_and(|stat| !stat.contains(") Z "));
    assert!(alive(), "the task runs");

    drop(bash);

    for _ in 0..60 {
        if !alive() {
            return;
        }
        tokio::time::sleep(Duration::from_millis(100)).await;
    }
    panic!("the task outlived its toolset");
}

#[tokio::test]
async fn monitors_expire_and_tasks_can_be_stopped() {
    let dir = tempfile::tempdir().unwrap();
    let (tool, mut notices) = bash(dir.path());

    tool.run(
        input("echo working; sleep 60", None, true),
        false,
        &CancellationToken::new(),
    )
    .await;
    tool.monitor(watch("t1", Some(1_000), false)).await;
    let notice = tokio::time::timeout(Duration::from_secs(10), notices.recv())
        .await
        .unwrap()
        .unwrap();
    assert_eq!(tool.running_tasks(), ["t1 (echo working; sleep 60)"]);
    let stopped = tool.monitor(watch("t1", None, true)).await;
    assert!(tool.running_tasks().is_empty());

    assert!(
        notice
            .text
            .contains("expired after 1s; the task is still running"),
        "{}",
        notice.text
    );
    assert!(
        stopped.text().contains("Background task t1 was stopped"),
        "{}",
        stopped.text()
    );
    assert!(
        tool.monitor(watch("t9", Some(1_000), false))
            .await
            .text()
            .contains("Known tasks: t1 (finished)")
    );
}

#[test]
fn provider_secrets_are_removed_from_the_environment() {
    let dir = tempfile::tempdir().unwrap();
    let (tool, _notices) = bash(dir.path());

    let (command, _) = tool.command("echo hi", 1, None).unwrap();

    let removed = command
        .command()
        .as_std()
        .get_envs()
        .any(|(key, value)| key == "PLIF_TEST_SECRET" && value.is_none());
    assert!(removed);
}

#[cfg(target_os = "linux")]
#[tokio::test]
async fn the_guard_keeps_credentials_read_only_and_leaves_the_rest_writable() {
    let root = tempfile::tempdir().unwrap();
    let home = root.path().join("home");
    let project = root.path().join("project");
    for folder in [home.join(".ssh"), home.join(".plif"), project.clone()] {
        std::fs::create_dir_all(folder).unwrap();
    }
    std::fs::write(home.join(".plif/keys.toml"), "secret").unwrap();
    std::fs::write(home.join(".bashrc"), "old\n").unwrap();
    let Some(guard) = Guard::detect_for(Some(&home), &home.join(".plif"), &project).await else {
        return;
    };
    let (mut tool, _notices) = bash(&project);
    tool.guard = Some(guard);
    let script = format!(
        "cd '{}'; echo x >> .bashrc; echo x > .ssh/authorized_keys; echo x > .plif/config.toml; cat .plif/keys.toml; echo fine > note.txt",
        home.display()
    );

    let output = tool
        .run(
            input(&script, Some(10_000), false),
            true,
            &CancellationToken::new(),
        )
        .await;

    assert_eq!(
        std::fs::read_to_string(home.join(".bashrc")).unwrap(),
        "old\n"
    );
    assert!(!home.join(".ssh/authorized_keys").exists());
    assert!(!home.join(".plif/config.toml").exists());
    assert!(home.join("note.txt").exists());
    assert!(!output.text().contains("secret"), "{}", output.text());
}

#[tokio::test]
async fn a_write_stopped_by_the_guard_is_explained_in_any_system_language() {
    let root = tempfile::tempdir().unwrap();
    let home = root.path().join("home");
    let project = root.path().join("project");
    std::fs::create_dir_all(home.join(".ssh")).unwrap();
    std::fs::create_dir_all(&project).unwrap();
    let Some(guard) = Guard::detect_for(Some(&home), &home.join(".plif"), &project).await else {
        return;
    };
    let (mut tool, _notices) = bash(&project);
    tool.guard = Some(guard);
    let run = async |script: String| {
        tool.run(
            input(&script, Some(10_000), false),
            true,
            &CancellationToken::new(),
        )
        .await
        .text()
    };

    let stopped = run(format!("touch '{}/.ssh/config'", home.display())).await;
    assert!(
        stopped.contains("note[SANDBOXED]: Plif keeps credentials"),
        "{stopped}"
    );
    let ordinary = run("ls no-such-file".to_owned()).await;
    assert!(!ordinary.contains("note[SANDBOXED]"), "{ordinary}");
}

fn territory(root: &Path) -> Territory {
    let project = root.join("project");
    let plif_home = root.join("home/.plif");
    let territory = Territory {
        copy: plif_home.join("worktrees/fix/a1"),
        git: vec![project.join(".git/objects")],
        project,
        plif_home,
    };
    for folder in [
        &territory.copy,
        &territory.git[0],
        &territory.plif_home.join("worktrees/fix/a2"),
        &root.join("home/.ssh"),
    ] {
        std::fs::create_dir_all(folder).unwrap();
    }
    std::fs::write(territory.plif_home.join("keys.toml"), "secret").unwrap();
    territory
}

#[cfg(target_os = "linux")]
#[tokio::test]
async fn an_agent_writes_in_its_copy_and_not_in_the_project_even_when_allowed() {
    let root = tempfile::tempdir().unwrap();
    let territory = territory(root.path());
    let home = root.path().join("home");
    let Some((guard, fence)) = Guard::around_for(Some(&home), &territory).await else {
        return;
    };
    let (mut tool, _notices) = bash(&territory.copy);
    tool.guard = Some(guard);
    tool.fence = Some(fence);
    let script = format!(
        "echo x > mine.txt; echo x > '{project}/.git/objects/new'; echo x > ../a2/other.txt; echo x > '{home}/.plif/config.toml'; cat '{home}/.plif/keys.toml'; echo x > '{home}/.ssh/config'; echo x > '{project}/theirs.txt'",
        project = territory.project.display(),
        home = home.display(),
    );

    for guarded in [true, false] {
        let output = tool
            .run(
                input(&script, Some(10_000), false),
                guarded,
                &CancellationToken::new(),
            )
            .await
            .text();
        assert!(
            output.contains("note[SANDBOXED]: a subagent writes only"),
            "{output}"
        );
        assert!(!output.contains("secret"), "{output}");
        assert!(territory.copy.join("mine.txt").is_file());
        assert!(territory.git[0].join("new").is_file());
        assert!(!territory.project.join("theirs.txt").exists());
        assert!(!territory.copy.join("../a2/other.txt").exists());
        assert!(!territory.plif_home.join("config.toml").exists());
        assert_eq!(home.join(".ssh/config").exists(), !guarded);
    }
}

#[test]
fn the_sandbox_of_an_agent_opens_its_copy_and_keeps_the_keys_closed() {
    let root = tempfile::tempdir().unwrap();
    let territory = territory(root.path());
    let shown = |path: &Path| path.display().to_string();

    let ordinary = sandbox_folders(None);
    assert_eq!(ordinary["allowWrite"], json!(["."]));
    assert!(ordinary["denyRead"].to_string().contains("~/.plif"));

    let agent = sandbox_folders(Some(&territory));
    assert_eq!(agent["allowWrite"], json!([".", shown(&territory.git[0])]));
    let keys = shown(&territory.plif_home.join("keys.toml"));
    for list in ["denyRead", "denyWrite"] {
        let list = agent[list].as_array().unwrap();
        assert!(list.contains(&json!(keys)) && list.contains(&json!("~/.ssh")));
        assert!(!list.contains(&json!("~/.plif")));
        assert!(!list.contains(&json!(shown(&territory.plif_home.join("worktrees")))));
    }
}
