use std::path::{Path, PathBuf};
use std::sync::Arc;

use plif_protocol::{ErrorCode, Part, ToolOutput, ToolSpec};
use serde::de::DeserializeOwned;
use tokio::sync::mpsc;
use tokio_util::sync::CancellationToken;

use crate::bash::{Bash, Guard, Shell, TaskNotice, Territory};
use crate::failure::Failure;
use crate::files::FileContext;
use crate::webfetch::WebFetch;
use crate::{find, grep, ls, patch, paths, read, update, webfetch, write};

const NOTICE_QUEUE: usize = 32;
const LISTED_CHANGES: usize = 10;

#[derive(Debug, Clone)]
pub struct ToolsetConfig {
    pub cwd: PathBuf,
    pub session_dir: PathBuf,
    pub vision: bool,
    pub hidden_env: Vec<String>,
}

pub struct Toolset {
    files: FileContext,
    index: Arc<find::Cache>,
    web: WebFetch,
    bash: Bash,
}

impl Toolset {
    pub fn new(config: ToolsetConfig) -> (Self, mpsc::Receiver<TaskNotice>) {
        let (notices, receiver) = mpsc::channel(NOTICE_QUEUE);
        let files = FileContext::new(config.cwd.clone(), config.vision);
        let bash = Bash::new(
            Shell::detect(),
            config.cwd,
            config.session_dir,
            config.hidden_env,
            notices,
        );
        let toolset = Self {
            files,
            index: Arc::default(),
            web: WebFetch::default(),
            bash,
        };
        (toolset, receiver)
    }

    pub fn specs(&self) -> Vec<ToolSpec> {
        vec![
            read::spec(self.files.vision),
            find::spec(),
            grep::spec(),
            ls::spec(),
            write::spec(),
            update::spec(),
            patch::spec(),
            webfetch::spec(),
            self.bash.spec(),
            Bash::monitor_spec(),
        ]
    }

    pub fn runs_in_parallel(name: &str) -> bool {
        is_inspection(name) || name == "webfetch"
    }

    pub fn is_file_tool(name: &str) -> bool {
        matches!(name, "write" | "update" | "apply_patch") || is_inspection(name)
    }

    pub fn call_paths(name: &str, arguments: &str) -> Vec<String> {
        let Ok(input) = serde_json::from_str::<serde_json::Value>(or_empty_object(arguments))
        else {
            return Vec::new();
        };
        let path = input["path"].as_str();
        match name {
            "find" => vec![find::location(path.unwrap_or(".")).0.to_owned()],
            "grep" | "ls" => vec![path.unwrap_or(".").to_owned()],
            "read" | "write" | "update" => path.map(str::to_owned).into_iter().collect(),
            "apply_patch" => input["patch"]
                .as_str()
                .map(patch::touched_paths)
                .unwrap_or_default(),
            _ => Vec::new(),
        }
    }

    pub fn in_project(&self, name: &str, arguments: &str) -> bool {
        self.stays_inside(&self.files.cwd, name, arguments)
    }

    pub fn inspects_session_files(&self, name: &str, arguments: &str) -> bool {
        is_inspection(name) && self.stays_inside(self.bash.session_dir(), name, arguments)
    }

    fn stays_inside(&self, root: &Path, name: &str, arguments: &str) -> bool {
        let paths = Self::call_paths(name, arguments);
        !paths.is_empty()
            && paths
                .iter()
                .all(|raw| paths::is_inside(root, &self.files.cwd, raw))
    }

    pub fn set_commands_available(&mut self, available: bool) {
        self.files.commands = available;
    }

    pub fn forget_reads(&self) {
        self.files.files.forget_all();
    }

    pub fn forget_read(&self, path: &str) {
        if let Ok((path, _)) = self.files.locate(path) {
            self.files.files.forget(&paths::state_key(&path));
        }
    }

    pub fn set_sandbox(&mut self, sandbox: Option<(PathBuf, Vec<String>)>) {
        self.bash.sandbox = sandbox;
    }

    pub fn set_guard(&mut self, guard: Option<Guard>) {
        self.bash.guard = guard;
    }

    pub fn set_fence(&mut self, fence: Option<Guard>) {
        self.bash.fence = fence;
    }

    pub fn set_territory(&mut self, territory: Option<Territory>) {
        self.bash.territory = territory;
    }

    pub fn fenced(&self) -> bool {
        self.bash.fence.is_some()
    }

    pub fn guarded(&self) -> bool {
        self.bash.guard.is_some()
    }

    pub fn shell(&self) -> &Shell {
        self.bash.shell()
    }

    pub fn armed_monitors(&self) -> usize {
        self.bash.armed_monitors()
    }

    pub fn running_tasks(&self) -> Vec<String> {
        self.bash.running_tasks()
    }

    pub async fn shutdown(&self) {
        self.bash.shutdown().await;
    }

    pub async fn call(
        &self,
        name: &str,
        arguments: &str,
        cancel: &CancellationToken,
    ) -> ToolOutput {
        self.run(name, arguments, true, cancel).await
    }

    /// For a command that the user or one of their rules allowed by name.
    pub async fn call_outside_guard(
        &self,
        name: &str,
        arguments: &str,
        cancel: &CancellationToken,
    ) -> ToolOutput {
        self.run(name, arguments, false, cancel).await
    }

    async fn run(
        &self,
        name: &str,
        arguments: &str,
        guarded: bool,
        cancel: &CancellationToken,
    ) -> ToolOutput {
        let output = self
            .dispatch(name, arguments, guarded, cancel)
            .await
            .unwrap_or_else(Into::into);
        if matches!(name, "write" | "update" | "apply_patch" | "bash") {
            self.index.clear();
        }
        if name == "bash" {
            return self.with_outside_changes(output).await;
        }
        output
    }

    async fn dispatch(
        &self,
        name: &str,
        arguments: &str,
        guarded: bool,
        cancel: &CancellationToken,
    ) -> Result<ToolOutput, Failure> {
        let stop = cancel.clone();
        match name {
            "read" => {
                self.blocking(name, arguments, move |ctx, input| {
                    read::run(ctx, input, &stop)
                })
                .await
            }
            "find" => {
                let index = Arc::clone(&self.index);
                self.blocking(name, arguments, move |ctx, input| {
                    find::run(ctx, input, &index, &stop)
                })
                .await
            }
            "grep" => {
                self.blocking(name, arguments, move |ctx, input| {
                    grep::run(ctx, input, &stop)
                })
                .await
            }
            "ls" => {
                self.blocking(name, arguments, move |ctx, input| {
                    ls::run(ctx, input, &stop)
                })
                .await
            }
            "write" => self.blocking(name, arguments, write::run).await,
            "update" => self.blocking(name, arguments, update::run).await,
            "apply_patch" => self.blocking(name, arguments, patch::run).await,
            "webfetch" => {
                let input = self.parse(name, arguments)?;
                Ok(self.web.run(input, self.files.vision, cancel).await)
            }
            "bash" => {
                let input = self.parse(name, arguments)?;
                Ok(self.bash.run(input, guarded, cancel).await)
            }
            "task_monitor" => Ok(self.bash.monitor(self.parse(name, arguments)?).await),
            unknown => Err(self.unknown_tool(unknown)),
        }
    }

    async fn blocking<I, F>(
        &self,
        name: &str,
        arguments: &str,
        run: F,
    ) -> Result<ToolOutput, Failure>
    where
        I: DeserializeOwned + Send + 'static,
        F: FnOnce(&FileContext, I) -> ToolOutput + Send + 'static,
    {
        let input = self.parse::<I>(name, arguments)?;
        let context = self.files.clone();
        tokio::task::spawn_blocking(move || run(&context, input))
            .await
            .map_err(|error| {
                Failure::new(
                    ErrorCode::ToolCrashed,
                    format!("{name} crashed inside Plif: {error}."),
                    "This is a defect in Plif, not in your call. Check whether anything changed, get the same result another way, and tell the user.",
                )
            })
    }

    fn parse<I: DeserializeOwned>(&self, name: &str, arguments: &str) -> Result<I, Failure> {
        serde_json::from_str(or_empty_object(arguments)).map_err(|error| {
            let shape = self
                .specs()
                .into_iter()
                .find(|spec| spec.name == name)
                .map_or_else(String::new, |spec| describe_arguments(&spec));
            Failure::arguments(
                format!("Invalid arguments for {name}: {error}."),
                format!("Send one JSON object. {name} takes {shape}."),
            )
        })
    }

    fn unknown_tool(&self, name: &str) -> Failure {
        let names: Vec<String> = self.specs().into_iter().map(|spec| spec.name).collect();
        Failure::new(
            ErrorCode::UnknownTool,
            format!("Unknown tool `{name}`."),
            format!("Use one of these: {}.", names.join(", ")),
        )
    }

    pub async fn note_outside_changes(&self, output: ToolOutput) -> ToolOutput {
        self.index.clear();
        self.with_outside_changes(output).await
    }

    async fn with_outside_changes(&self, mut output: ToolOutput) -> ToolOutput {
        let files = Arc::clone(&self.files.files);
        let changed = tokio::task::spawn_blocking(move || files.changed_by_others())
            .await
            .unwrap_or_default();
        if changed.is_empty() {
            return output;
        }
        let mut names: Vec<String> = changed
            .iter()
            .take(LISTED_CHANGES)
            .map(|path| {
                let state = if path.exists() { "" } else { " (gone)" };
                format!("{}{state}", paths::display(&self.files.cwd, path))
            })
            .collect();
        if changed.len() > LISTED_CHANGES {
            names.push(format!("{} more", changed.len() - LISTED_CHANGES));
        }
        output.content.push(Part::text(format!(
            "note: files you had read are different now: {}. Read them again before you edit them or rely on what they said.",
            names.join(", ")
        )));
        output
    }
}

pub fn describe_arguments(spec: &ToolSpec) -> String {
    let Some(properties) = spec.parameters["properties"].as_object() else {
        return "no arguments".to_owned();
    };
    let kind = |name: &str| properties[name]["type"].as_str().unwrap_or("value");
    let required: Vec<&str> = spec.parameters["required"]
        .as_array()
        .into_iter()
        .flatten()
        .filter_map(|name| name.as_str())
        .filter(|name| properties.contains_key(*name))
        .collect();
    let mut listed: Vec<String> = required
        .iter()
        .map(|name| format!("{name} ({}, required)", kind(name)))
        .collect();
    listed.extend(
        properties
            .keys()
            .filter(|name| !required.contains(&name.as_str()))
            .map(|name| format!("{name} ({})", kind(name))),
    );
    if listed.is_empty() {
        "no arguments".to_owned()
    } else {
        listed.join(", ")
    }
}

fn is_inspection(name: &str) -> bool {
    matches!(name, "read" | "find" | "grep" | "ls")
}

fn or_empty_object(arguments: &str) -> &str {
    if arguments.trim().is_empty() {
        "{}"
    } else {
        arguments
    }
}

#[cfg(test)]
#[path = "toolset_tests.rs"]
mod tests;
