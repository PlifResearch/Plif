mod capture;
mod exec;
mod guard;
mod shell;
mod tasks;

use std::path::{Path, PathBuf};
use std::process::Stdio;
use std::sync::atomic::{AtomicU64, Ordering};
use std::time::Duration;

use plif_protocol::{ErrorCode, ToolOutput, ToolSpec};
#[cfg(unix)]
use process_wrap::tokio::ProcessGroup;
use process_wrap::tokio::{CommandWrap, KillOnDrop};
#[cfg(windows)]
use process_wrap::tokio::{CreationFlags, JobObject};
use serde::Deserialize;
use serde_json::json;
use tokio::sync::mpsc;
use tokio_util::sync::CancellationToken;

use exec::Status;
pub use guard::{Guard, Territory};
pub use shell::Shell;
pub use tasks::TaskNotice;
use tasks::{StartError, Tasks, Watch};

use crate::failure::Failure;
use crate::scratch::create_private_dir;

const MAX_TIMEOUT_MS: u64 = 600_000;
const MIN_MONITOR_MS: u64 = 1_000;
const MAX_MONITOR_MS: u64 = 3_600_000;
#[cfg(windows)]
const CREATE_NEW_PROCESS_GROUP: u32 = 0x0000_0200;
#[cfg(windows)]
const CREATE_NO_WINDOW: u32 = 0x0800_0000;

#[derive(Debug, Deserialize)]
pub(crate) struct Input {
    command: String,
    timeout_ms: Option<u64>,
    #[serde(default)]
    run_in_background: bool,
}

#[derive(Debug, Deserialize)]
pub(crate) struct MonitorInput {
    task_id: String,
    timeout_ms: Option<u64>,
    #[serde(default)]
    stop: bool,
}

pub(crate) struct Bash {
    shell: Shell,
    cwd: PathBuf,
    session_dir: PathBuf,
    hidden_env: Vec<String>,
    tasks: Tasks,
    counter: AtomicU64,
    pub(crate) sandbox: Option<(PathBuf, Vec<String>)>,
    pub(crate) guard: Option<Guard>,
    pub(crate) fence: Option<Guard>,
    pub(crate) territory: Option<Territory>,
}

impl Bash {
    pub(crate) fn new(
        shell: Shell,
        cwd: PathBuf,
        session_dir: PathBuf,
        hidden_env: Vec<String>,
        notices: mpsc::Sender<TaskNotice>,
    ) -> Self {
        let tasks = Tasks::new(session_dir.join("tasks"), notices);
        Self {
            shell,
            cwd,
            session_dir,
            hidden_env,
            tasks,
            counter: AtomicU64::new(0),
            sandbox: None,
            guard: None,
            fence: None,
            territory: None,
        }
    }

    pub(crate) fn shell(&self) -> &Shell {
        &self.shell
    }

    pub(crate) fn session_dir(&self) -> &Path {
        &self.session_dir
    }

    pub(crate) fn spec(&self) -> ToolSpec {
        ToolSpec {
            name: "bash".to_owned(),
            description: include_str!("bash.md")
                .trim_end()
                .replace("{shell}", &self.shell.describe()),
            parameters: json!({
                "type": "object",
                "properties": {
                    "command": { "type": "string", "description": "The command or script to run." },
                    "timeout_ms": {
                        "type": "integer",
                        "minimum": 1,
                        "description": "Kill the command after this many milliseconds. Required in the foreground, at most 600000. Optional in the background, with no upper limit."
                    },
                    "run_in_background": { "type": "boolean", "description": "Start the command as a background task and return immediately. Default false." }
                },
                "required": ["command"],
                "additionalProperties": false
            }),
        }
    }

    pub(crate) fn monitor_spec() -> ToolSpec {
        ToolSpec {
            name: "task_monitor".to_owned(),
            description: include_str!("task_monitor.md").trim_end().to_owned(),
            parameters: json!({
                "type": "object",
                "properties": {
                    "task_id": { "type": "string", "description": "The id returned by bash, such as t1." },
                    "timeout_ms": {
                        "type": "integer",
                        "minimum": MIN_MONITOR_MS,
                        "maximum": MAX_MONITOR_MS,
                        "description": "Wake up after this many milliseconds even if the task is still running. Required unless stop is true."
                    },
                    "stop": { "type": "boolean", "description": "Kill the task and its child processes instead of watching it." }
                },
                "required": ["task_id"],
                "additionalProperties": false
            }),
        }
    }

    pub(crate) async fn run(
        &self,
        input: Input,
        guarded: bool,
        cancel: &CancellationToken,
    ) -> ToolOutput {
        let guard = self
            .guard
            .as_ref()
            .filter(|_| guarded)
            .or(self.fence.as_ref());
        self.execute(input, guard, cancel)
            .await
            .unwrap_or_else(Into::into)
    }

    async fn execute(
        &self,
        input: Input,
        guard: Option<&Guard>,
        cancel: &CancellationToken,
    ) -> Result<ToolOutput, Failure> {
        let script = input.command.trim();
        if script.is_empty() {
            return Err(Failure::arguments(
                "command is empty.",
                "Send the command to run.",
            ));
        }
        let id = self.counter.fetch_add(1, Ordering::Relaxed) + 1;
        if input.run_in_background {
            return self.start_background(script, input.timeout_ms, id, guard);
        }
        let timeout_ms = match input.timeout_ms {
            Some(timeout_ms) if (1..=MAX_TIMEOUT_MS).contains(&timeout_ms) => timeout_ms,
            given => {
                return Err(Failure::arguments(
                    if given.is_none() {
                        "timeout_ms is required for a foreground command.".to_owned()
                    } else {
                        format!(
                            "timeout_ms must be between 1 and {MAX_TIMEOUT_MS} in the foreground."
                        )
                    },
                    format!(
                        "Add timeout_ms with the time this command needs, up to {MAX_TIMEOUT_MS}. For a server or a longer job set run_in_background to true."
                    ),
                ));
            }
        };
        let (command, script_file) = self.command(script, id, guard)?;
        let spill = self.session_dir.join("output").join(format!("{id}.log"));
        let result = exec::run(command, spill, Duration::from_millis(timeout_ms), cancel).await;
        if let Some(script_file) = script_file {
            let _ = std::fs::remove_file(script_file);
        }
        let finished = result.map_err(|error| self.did_not_start(&error))?;
        let mut output = render(finished, self.sandbox.as_ref().map(|(_, domains)| domains));
        if output.is_error
            && let Some(guard) = guard.filter(|guard| guard.stopped(&output.text()))
        {
            output.content.push(plif_protocol::Part::text(format!(
                "note[{}]: {}",
                ErrorCode::Sandboxed,
                guard.keeps
            )));
        }
        Ok(output)
    }

    pub(crate) async fn monitor(&self, input: MonitorInput) -> ToolOutput {
        self.watch(input).await.unwrap_or_else(Into::into)
    }

    async fn watch(&self, input: MonitorInput) -> Result<ToolOutput, Failure> {
        let id = input.task_id.trim();
        if input.stop {
            let report = self.tasks.stop(id).await?;
            return Ok(ToolOutput::ok(report, format!("stopped {id}")));
        }
        let timeout_ms = input
            .timeout_ms
            .filter(|timeout_ms| (MIN_MONITOR_MS..=MAX_MONITOR_MS).contains(timeout_ms))
            .ok_or_else(|| {
                Failure::arguments(
                    format!("Watching a task takes a timeout_ms from {MIN_MONITOR_MS} to {MAX_MONITOR_MS}."),
                    "Add the time after which you want to be woken even if the task still runs, or set stop to true to end the task.",
                )
            })?;
        Ok(
            match self.tasks.watch(id, Duration::from_millis(timeout_ms))? {
                Watch::Finished(report) => ToolOutput::ok(report, format!("{id} already finished")),
                Watch::Armed => ToolOutput::ok(
                    format!(
                        "Monitoring {id}. You will get a notice when it finishes or after {}s. Keep working. With nothing else to do, end your turn, unless this is /goal or /ultrareview: there, hold the turn with a foreground sleep instead.",
                        timeout_ms / 1000
                    ),
                    format!("watching {id} · {}s", timeout_ms / 1000),
                ),
            },
        )
    }

    pub(crate) fn armed_monitors(&self) -> usize {
        self.tasks.armed()
    }

    pub(crate) fn running_tasks(&self) -> Vec<String> {
        self.tasks.running()
    }

    pub(crate) async fn shutdown(&self) {
        self.tasks.shutdown().await;
    }

    fn start_background(
        &self,
        script: &str,
        timeout_ms: Option<u64>,
        id: u64,
        guard: Option<&Guard>,
    ) -> Result<ToolOutput, Failure> {
        let (command, script_file) = self.command(script, id, guard)?;
        let timeout = timeout_ms.filter(|&ms| ms > 0).map(Duration::from_millis);
        let (task_id, log) = self
            .tasks
            .start(command, script, timeout, script_file)
            .map_err(|error| match error {
                StartError::TooMany(failure) => failure,
                StartError::Spawn(reason) => self.did_not_start(&reason),
            })?;
        Ok(ToolOutput::ok(
            format!(
                "Started background task {task_id}.\nLog: {}\nCall task_monitor with task_id \"{task_id}\" to be woken when it finishes, or read the log to check progress.",
                log.display()
            ),
            format!("started {task_id} in background"),
        ))
    }

    fn did_not_start(&self, reason: &str) -> Failure {
        match &self.sandbox {
            Some((runtime, _)) => Failure::new(
                ErrorCode::SandboxUnavailable,
                format!(
                    "The sandbox is on and its runtime `{}` could not run the command: {reason}",
                    runtime.display()
                ),
                "No command can run until the user fixes this. They can install the Sandbox Runtime, set sandbox_runtime in ~/.plif/config.toml, or turn the sandbox off with /sandbox in the terminal app. The file tools keep working.",
            ),
            None => Failure::new(
                ErrorCode::ShellFailed,
                format!(
                    "{} could not run the command: {reason}",
                    self.shell.describe()
                ),
                "The command itself did not run. Try once more; if it fails the same way, tell the user what the system answered.",
            ),
        }
    }

    fn command(
        &self,
        script: &str,
        id: u64,
        guard: Option<&Guard>,
    ) -> Result<(CommandWrap, Option<PathBuf>), Failure> {
        let unprepared = |error: std::io::Error| {
            self.did_not_start(&format!("could not prepare the command: {error}"))
        };
        let script_path = self.session_dir.join("scripts").join(format!("{id}.sh"));
        let (mut command, script_file) = if let Some((program, domains)) = &self.sandbox {
            let settings = self.session_dir.join(format!("sandbox-{id}.json"));
            let config = json!({
                "network":{"allowedDomains":domains,"deniedDomains":[]},
                "filesystem":sandbox_folders(self.territory.as_ref())
            });
            create_private_dir(&self.session_dir).map_err(unprepared)?;
            std::fs::write(&settings, config.to_string()).map_err(unprepared)?;
            let mut child = if program.extension().is_some_and(|s| s == "js") {
                let mut node = tokio::process::Command::new("node");
                node.arg(program);
                node
            } else {
                tokio::process::Command::new(program)
            };
            child.arg("--settings").arg(&settings).arg("-c").arg(script);
            (child, Some(settings))
        } else {
            let (command, script_file) = self
                .shell
                .command(script, &script_path)
                .map_err(unprepared)?;
            match guard {
                Some(guard) => (guard.wrap(&command), script_file),
                None => (command, script_file),
            }
        };
        command
            .current_dir(&self.cwd)
            .stdin(Stdio::null())
            .stdout(Stdio::piped())
            .stderr(Stdio::piped());
        for key in &self.hidden_env {
            command.env_remove(key);
        }
        command
            .env("PAGER", "cat")
            .env("GIT_PAGER", "cat")
            .env("GIT_TERMINAL_PROMPT", "0")
            .env("GCM_INTERACTIVE", "never")
            .env("NO_COLOR", "1");
        let mut wrapped = CommandWrap::from(command);
        #[cfg(windows)]
        wrapped
            .wrap(CreationFlags(CREATE_NO_WINDOW | CREATE_NEW_PROCESS_GROUP))
            .wrap(JobObject);
        #[cfg(unix)]
        wrapped.wrap(ProcessGroup::leader());
        wrapped.wrap(KillOnDrop);
        Ok((wrapped, script_file))
    }
}

fn sandbox_folders(territory: Option<&Territory>) -> serde_json::Value {
    let mut writes = vec![".".to_owned()];
    let mut never_written = [".git/hooks", ".git/config", ".env", ".env.local"]
        .map(str::to_owned)
        .to_vec();
    let mut private = vec!["~/.plif".to_owned()];
    if let Some(territory) = territory {
        let shown = |path: &Path| path.display().to_string();
        writes.extend(territory.git.iter().map(|path| shown(path)));
        never_written = [".git", ".env", ".env.local"].map(str::to_owned).to_vec();
        private = std::fs::read_dir(&territory.plif_home)
            .into_iter()
            .flatten()
            .flatten()
            .map(|entry| entry.path())
            .filter(|path| !territory.copy.starts_with(path))
            .map(|path| shown(&path))
            .collect();
    }
    let keys = ["~/.ssh", "~/.aws"].map(str::to_owned);
    never_written.extend(private.iter().chain(&keys).cloned());
    private.extend(keys);
    private.extend(["~/.gnupg", ".env", ".env.local"].map(str::to_owned));
    json!({"allowWrite":writes,"denyWrite":never_written,"denyRead":private})
}

fn render(finished: exec::Finished, sandbox: Option<&Vec<String>>) -> ToolOutput {
    let elapsed = finished.elapsed.as_secs_f64();
    let (status, failure) = match &finished.status {
        Status::Exited(status) => (
            exec::describe_exit(status),
            (!status.success())
                .then(|| sandbox.map(|domains| sandboxed(domains)))
                .flatten(),
        ),
        Status::WaitFailed(error) => (
            "wait failed".to_owned(),
            Some(coded(
                ErrorCode::ShellFailed,
                &format!("the system lost track of the command: {error}"),
                "Check what it left behind before running it again.",
            )),
        ),
        Status::TimedOut(timeout) => (
            "timed out".to_owned(),
            Some(coded(
                ErrorCode::CommandTimeout,
                &format!(
                    "timed out after {}s; the command and every process it started were killed, so files it was writing may be incomplete.",
                    timeout.as_secs_f64()
                ),
                "Check what it left behind. If it only needed more time, raise timeout_ms (up to 600000) or start it with run_in_background and watch it with task_monitor.",
            )),
        ),
        Status::Interrupted => (
            "interrupted".to_owned(),
            Some(coded(
                ErrorCode::CommandInterrupted,
                "interrupted by the user; the command was killed, so its work may be half done.",
                "Follow the user's next message. Before building on this command, check what it left behind.",
            )),
        ),
    };
    let is_error = !matches!(&finished.status, Status::Exited(status) if status.success());
    let output = if finished.output.trim().is_empty() {
        "(no output)"
    } else {
        finished.output.as_str()
    };
    let summary = format!("{status} · {elapsed:.1}s");
    let mut text = format!("{output}\n[{summary}]");
    if let Some(failure) = failure {
        text.push('\n');
        text.push_str(&failure);
    }
    ToolOutput {
        changes: Vec::new(),
        content: vec![plif_protocol::Part::text(text)],
        is_error,
        summary,
    }
}

fn coded(code: ErrorCode, what: &str, next: &str) -> String {
    format!("error[{code}]: {what}\nnext: {next}")
}

fn sandboxed(domains: &[String]) -> String {
    let network = if domains.is_empty() {
        "no network host".to_owned()
    } else {
        format!("only these network hosts: {}", domains.join(", "))
    };
    format!(
        "note[{}]: this command ran inside the sandbox. It can write in the project except .git/hooks, .git/config, .env and .env.local, cannot read ~/.plif, ~/.ssh, ~/.aws, ~/.gnupg or the .env files, and reaches {network}. If the output shows one of these limits, that is the cause: tell the user instead of working around it.",
        ErrorCode::Sandboxed
    )
}

#[cfg(test)]
#[path = "bash_tests.rs"]
mod tests;
