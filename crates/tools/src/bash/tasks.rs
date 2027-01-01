use std::collections::HashMap;
use std::fs::File;
use std::io::{Read, Seek, SeekFrom};
use std::path::{Path, PathBuf};
use std::sync::{Arc, Mutex, MutexGuard, PoisonError};
use std::time::{Duration, Instant};

use plif_protocol::ErrorCode;
use process_wrap::tokio::CommandWrap;
use tokio::sync::{mpsc, watch};
use tokio_util::sync::CancellationToken;

use super::exec::describe_exit;
use crate::failure::Failure;
use crate::scratch::create_private_dir;
use crate::text::clean_terminal_output;

const MAX_RUNNING: usize = 16;
const RETENTION: Duration = Duration::from_secs(30 * 60);
const TAIL_BYTES: u64 = 4 * 1024;
const SHOWN_COMMAND: usize = 80;

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct TaskNotice {
    pub task_id: String,
    pub text: String,
}

#[derive(Debug, Clone)]
enum EndStatus {
    Exited(std::process::ExitStatus),
    WaitFailed(String),
    Stopped,
    TimedOut,
}

#[derive(Debug, Clone)]
struct TaskEnd {
    status: EndStatus,
    elapsed: Duration,
    at: Instant,
}

struct Task {
    command: String,
    log: PathBuf,
    stop: CancellationToken,
    end: watch::Receiver<Option<TaskEnd>>,
    monitor: Option<(u64, CancellationToken)>,
}

#[derive(Default)]
struct Registry {
    next_task: u32,
    next_monitor: u64,
    tasks: HashMap<String, Task>,
}

impl Registry {
    fn purge(&mut self) {
        self.tasks.retain(|_, task| {
            task.monitor.is_some()
                || task
                    .end
                    .borrow()
                    .as_ref()
                    .is_none_or(|end| end.at.elapsed() < RETENTION)
        });
    }

    fn running(&self) -> usize {
        self.tasks
            .values()
            .filter(|task| task.end.borrow().is_none())
            .count()
    }

    fn unknown(&self, id: &str) -> Failure {
        let mut known: Vec<String> = self
            .tasks
            .iter()
            .map(|(id, task)| {
                let state = if task.end.borrow().is_none() {
                    "running"
                } else {
                    "finished"
                };
                format!("{id} ({state})")
            })
            .collect();
        known.sort();
        if known.is_empty() {
            Failure::new(
                ErrorCode::TaskUnknown,
                format!("No background task `{id}`. There are no background tasks."),
                "Start one with bash and run_in_background, and use the id it returns.",
            )
        } else {
            Failure::new(
                ErrorCode::TaskUnknown,
                format!(
                    "No background task `{id}`. Known tasks: {}.",
                    known.join(", ")
                ),
                "Use one of those ids. A finished task is forgotten after 30 minutes, but its log stays until the session ends.",
            )
        }
    }
}

impl Drop for Registry {
    fn drop(&mut self) {
        for task in self.tasks.values() {
            task.stop.cancel();
        }
    }
}

pub(crate) enum StartError {
    TooMany(Failure),
    Spawn(String),
}

pub(crate) enum Watch {
    Armed,
    Finished(String),
}

#[derive(Clone)]
pub(crate) struct Tasks {
    registry: Arc<Mutex<Registry>>,
    notices: mpsc::Sender<TaskNotice>,
    log_dir: PathBuf,
}

impl Tasks {
    pub(crate) fn new(log_dir: PathBuf, notices: mpsc::Sender<TaskNotice>) -> Self {
        Self {
            registry: Arc::default(),
            notices,
            log_dir,
        }
    }

    pub(crate) fn start(
        &self,
        mut command: CommandWrap,
        display: &str,
        timeout: Option<Duration>,
        script: Option<PathBuf>,
    ) -> Result<(String, PathBuf), StartError> {
        let mut registry = self.lock();
        registry.purge();
        if registry.running() >= MAX_RUNNING {
            return Err(StartError::TooMany(Failure::new(
                ErrorCode::TaskLimit,
                format!("{MAX_RUNNING} background tasks are already running, which is the limit."),
                "Stop one you no longer need with task_monitor and stop set to true, or wait for one to end.",
            )));
        }
        registry.next_task += 1;
        let id = format!("t{}", registry.next_task);
        let log = self.log_dir.join(format!("{id}.log"));
        let no_log =
            |error: std::io::Error| StartError::Spawn(format!("cannot open its log: {error}"));
        create_private_dir(&self.log_dir).map_err(no_log)?;
        let stdout = File::create(&log).map_err(no_log)?;
        let stderr = stdout.try_clone().map_err(no_log)?;
        command.command_mut().stdout(stdout).stderr(stderr);
        let mut child = command
            .spawn()
            .map_err(|error| StartError::Spawn(error.to_string()))?;
        let stop = CancellationToken::new();
        let (sender, receiver) = watch::channel(None);
        let started = Instant::now();
        let waiter_stop = stop.clone();
        tokio::spawn(async move {
            let status = tokio::select! {
                status = child.inner_mut().wait() => match status {
                    Ok(status) => EndStatus::Exited(status),
                    Err(error) => EndStatus::WaitFailed(error.to_string()),
                },
                () = waiter_stop.cancelled() => EndStatus::Stopped,
                () = sleep_or_forever(timeout) => EndStatus::TimedOut,
            };
            let _ = child.start_kill();
            let _ = tokio::time::timeout(Duration::from_secs(5), child.wait()).await;
            drop(child);
            if let Some(script) = script {
                let _ = std::fs::remove_file(script);
            }
            let _ = sender.send(Some(TaskEnd {
                status,
                elapsed: started.elapsed(),
                at: Instant::now(),
            }));
        });
        registry.tasks.insert(
            id.clone(),
            Task {
                command: display.to_owned(),
                log: log.clone(),
                stop,
                end: receiver,
                monitor: None,
            },
        );
        Ok((id, log))
    }

    pub(crate) fn watch(&self, id: &str, timeout: Duration) -> Result<Watch, Failure> {
        let mut registry = self.lock();
        registry.purge();
        registry.next_monitor += 1;
        let generation = registry.next_monitor;
        let Some(task) = registry.tasks.get_mut(id) else {
            return Err(registry.unknown(id));
        };
        if let Some(end) = task.end.borrow().clone() {
            return Ok(Watch::Finished(describe_end(
                id,
                &task.command,
                &task.log,
                &end,
            )));
        }
        if let Some((_, previous)) = task.monitor.take() {
            previous.cancel();
        }
        let token = CancellationToken::new();
        task.monitor = Some((generation, token.clone()));
        let mut end = task.end.clone();
        let (id, command, log) = (id.to_owned(), task.command.clone(), task.log.clone());
        let notices = self.notices.clone();
        let registry = Arc::downgrade(&self.registry);
        tokio::spawn(async move {
            let text = tokio::select! {
                finished = end.wait_for(Option::is_some) => match finished.ok().and_then(|end| end.clone()) {
                    Some(end) => describe_end(&id, &command, &log, &end),
                    None => return,
                },
                () = tokio::time::sleep(timeout) => describe_expired(&id, &command, &log, timeout),
                () = token.cancelled() => return,
            };
            let _ = notices
                .send(TaskNotice {
                    task_id: id.clone(),
                    text,
                })
                .await;
            let Some(registry) = registry.upgrade() else {
                return;
            };
            let mut registry = registry.lock().unwrap_or_else(PoisonError::into_inner);
            if let Some(task) = registry.tasks.get_mut(&id)
                && task
                    .monitor
                    .as_ref()
                    .is_some_and(|(current, _)| *current == generation)
            {
                task.monitor = None;
            }
        });
        Ok(Watch::Armed)
    }

    pub(crate) async fn stop(&self, id: &str) -> Result<String, Failure> {
        let (stop, mut end, command, log) = {
            let mut registry = self.lock();
            let Some(task) = registry.tasks.get_mut(id) else {
                return Err(registry.unknown(id));
            };
            if let Some((_, monitor)) = task.monitor.take() {
                monitor.cancel();
            }
            (
                task.stop.clone(),
                task.end.clone(),
                task.command.clone(),
                task.log.clone(),
            )
        };
        stop.cancel();
        let finished = tokio::time::timeout(Duration::from_secs(10), end.wait_for(Option::is_some))
            .await
            .ok()
            .and_then(Result::ok)
            .and_then(|end| end.clone());
        match finished {
            Some(end) => Ok(describe_end(id, &command, &log, &end)),
            None => Err(Failure::new(
                ErrorCode::TaskStuck,
                format!(
                    "Task {id} did not stop within 10 seconds, so its processes may still be running."
                ),
                "Read the end of its log and tell the user that the process may need to be closed by hand.",
            )),
        }
    }

    pub(crate) fn running(&self) -> Vec<String> {
        let mut running: Vec<(u32, String)> = self
            .lock()
            .tasks
            .iter()
            .filter(|(_, task)| task.end.borrow().is_none())
            .map(|(id, task)| {
                let command: String = task
                    .command
                    .split_whitespace()
                    .collect::<Vec<_>>()
                    .join(" ")
                    .chars()
                    .take(SHOWN_COMMAND)
                    .collect();
                let order = id.trim_start_matches('t').parse().unwrap_or_default();
                (order, format!("{id} ({command})"))
            })
            .collect();
        running.sort();
        running.into_iter().map(|(_, text)| text).collect()
    }

    pub(crate) fn armed(&self) -> usize {
        self.lock()
            .tasks
            .values()
            .filter(|task| task.monitor.is_some())
            .count()
    }

    pub(crate) async fn shutdown(&self) {
        let mut waiting = Vec::new();
        {
            let mut registry = self.lock();
            for task in registry.tasks.values_mut() {
                if let Some((_, monitor)) = task.monitor.take() {
                    monitor.cancel();
                }
                task.stop.cancel();
                waiting.push(task.end.clone());
            }
        }
        for mut end in waiting {
            let _ =
                tokio::time::timeout(Duration::from_secs(3), end.wait_for(Option::is_some)).await;
        }
    }

    fn lock(&self) -> MutexGuard<'_, Registry> {
        self.registry.lock().unwrap_or_else(PoisonError::into_inner)
    }
}

async fn sleep_or_forever(timeout: Option<Duration>) {
    match timeout {
        Some(timeout) => tokio::time::sleep(timeout).await,
        None => std::future::pending().await,
    }
}

fn describe_end(id: &str, command: &str, log: &Path, end: &TaskEnd) -> String {
    let status = match &end.status {
        EndStatus::Exited(status) => format!("finished ({})", describe_exit(status)),
        EndStatus::WaitFailed(error) => format!("failed ({error})"),
        EndStatus::Stopped => "was stopped".to_owned(),
        EndStatus::TimedOut => "hit its timeout and was killed".to_owned(),
    };
    format!(
        "Background task {id} {status} after {:.1}s.\nCommand: {command}\nLast output:\n{}\nFull log: {}",
        end.elapsed.as_secs_f64(),
        tail(log),
        log.display()
    )
}

fn describe_expired(id: &str, command: &str, log: &Path, timeout: Duration) -> String {
    format!(
        "The monitor for background task {id} expired after {}s; the task is still running.\nCommand: {command}\nRecent output:\n{}\nFull log: {}\nArm task_monitor again to keep waiting, or stop the task.",
        timeout.as_secs(),
        tail(log),
        log.display()
    )
}

fn tail(log: &Path) -> String {
    let Ok(mut file) = File::open(log) else {
        return "(no output)".to_owned();
    };
    let length = file.metadata().map(|metadata| metadata.len()).unwrap_or(0);
    let start = length.saturating_sub(TAIL_BYTES);
    let mut bytes = Vec::new();
    if file.seek(SeekFrom::Start(start)).is_err() || file.read_to_end(&mut bytes).is_err() {
        return "(log unreadable)".to_owned();
    }
    let text = clean_terminal_output(&bytes);
    let text = if start > 0 {
        text.split_once('\n')
            .map_or(text.as_str(), |(_, rest)| rest)
    } else {
        text.as_str()
    };
    let text = text.trim_end();
    if text.is_empty() {
        "(no output)".to_owned()
    } else {
        text.to_owned()
    }
}
