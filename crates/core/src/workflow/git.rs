use std::ffi::OsStr;
use std::fmt;
use std::path::{Path, PathBuf};
use std::process::Stdio;
use std::time::Duration;

use tokio::io::AsyncWriteExt;
use tokio::process::Command;

const TIME_LIMIT: Duration = Duration::from_secs(300);
const SHOWN_ERROR: usize = 600;
const NEVER_INHERITED: [&str; 16] = [
    "GIT_DIR",
    "GIT_WORK_TREE",
    "GIT_IMPLICIT_WORK_TREE",
    "GIT_COMMON_DIR",
    "GIT_INDEX_FILE",
    "GIT_OBJECT_DIRECTORY",
    "GIT_ALTERNATE_OBJECT_DIRECTORIES",
    "GIT_NAMESPACE",
    "GIT_PREFIX",
    "GIT_GRAFT_FILE",
    "GIT_SHALLOW_FILE",
    "GIT_REPLACE_REF_BASE",
    "GIT_EXTERNAL_DIFF",
    "GIT_DIFF_OPTS",
    "GIT_AUTHOR_DATE",
    "GIT_COMMITTER_DATE",
];

#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) struct Trouble(pub(crate) String);

impl fmt::Display for Trouble {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        formatter.write_str(&self.0)
    }
}

pub(super) struct Finished {
    pub(super) code: i32,
    pub(super) stdout: Vec<u8>,
    stderr: Vec<u8>,
}

pub(super) struct Git {
    command: Command,
    input: Vec<u8>,
    shown: String,
}

impl Git {
    pub(super) fn at(dir: &Path) -> Self {
        let mut command = Command::new("git");
        for name in NEVER_INHERITED {
            command.env_remove(name);
        }
        command
            .current_dir(dir)
            .env("LC_ALL", "C")
            .env("GIT_TERMINAL_PROMPT", "0")
            .env("GIT_OPTIONAL_LOCKS", "0")
            .env("GIT_AUTHOR_NAME", "Plif")
            .env("GIT_AUTHOR_EMAIL", "plif@localhost")
            .env("GIT_COMMITTER_NAME", "Plif")
            .env("GIT_COMMITTER_EMAIL", "plif@localhost")
            .args(["-c", "core.fsmonitor=false"])
            .args(["-c", "core.quotePath=false"])
            .args(["-c", "core.safecrlf=false"])
            .args(["-c", "gc.auto=0"])
            .args(["-c", "maintenance.auto=false"])
            .args(["-c", "advice.detachedHead=false"])
            .kill_on_drop(true);
        #[cfg(windows)]
        command.creation_flags(0x0800_0000);
        Self {
            command,
            input: Vec::new(),
            shown: String::new(),
        }
        .without_hooks()
    }

    fn without_hooks(mut self) -> Self {
        let nowhere = if cfg!(windows) {
            "core.hooksPath=NUL"
        } else {
            "core.hooksPath=/dev/null"
        };
        self.command.args(["-c", nowhere]);
        self
    }

    pub(super) fn args(mut self, args: &[&str]) -> Self {
        if self.shown.is_empty() {
            self.shown = args
                .first()
                .map(|name| (*name).to_owned())
                .unwrap_or_default();
        }
        self.command.args(args);
        self
    }

    pub(super) fn arg(mut self, arg: impl AsRef<OsStr>) -> Self {
        self.command.arg(arg);
        self
    }

    pub(super) fn index(mut self, path: &Path) -> Self {
        self.command.env("GIT_INDEX_FILE", path);
        self
    }

    pub(super) fn input(mut self, bytes: Vec<u8>) -> Self {
        self.input = bytes;
        self
    }

    pub(super) async fn finish(mut self) -> Result<Finished, Trouble> {
        let name = std::mem::take(&mut self.shown);
        let failed = |why: String| Trouble(format!("git {name} {why}"));
        let mut child = self
            .command
            .stdin(Stdio::piped())
            .stdout(Stdio::piped())
            .stderr(Stdio::piped())
            .spawn()
            .map_err(|error| failed(format!("did not start: {error}")))?;
        let stdin = child.stdin.take();
        let input = std::mem::take(&mut self.input);
        let feed = async move {
            if let Some(mut stdin) = stdin {
                let _ = stdin.write_all(&input).await;
            }
        };
        let run = async { tokio::join!(feed, child.wait_with_output()).1 };
        let output = tokio::time::timeout(TIME_LIMIT, run)
            .await
            .map_err(|_| failed(format!("took more than {}s", TIME_LIMIT.as_secs())))?
            .map_err(|error| failed(format!("was lost: {error}")))?;
        Ok(Finished {
            code: output.status.code().unwrap_or(-1),
            stdout: output.stdout,
            stderr: output.stderr,
        })
    }

    pub(super) async fn bytes(self) -> Result<Vec<u8>, Trouble> {
        let name = self.shown.clone();
        let finished = self.finish().await?;
        if finished.code == 0 {
            Ok(finished.stdout)
        } else {
            Err(finished.trouble(&name))
        }
    }

    pub(super) async fn text(self) -> Result<String, Trouble> {
        let bytes = self.bytes().await?;
        Ok(String::from_utf8_lossy(&bytes).trim_end().to_owned())
    }

    pub(super) async fn done(self) -> Result<(), Trouble> {
        self.bytes().await.map(drop)
    }
}

impl Finished {
    pub(super) fn trouble(&self, name: &str) -> Trouble {
        let said = String::from_utf8_lossy(&self.stderr);
        let said: String = said
            .lines()
            .map(str::trim)
            .filter(|line| !line.is_empty() && !line.starts_with("hint:"))
            .collect::<Vec<_>>()
            .join(" ")
            .chars()
            .take(SHOWN_ERROR)
            .collect();
        Trouble(format!("git {name} failed ({}): {said}", self.code))
    }
}

#[derive(Debug, Clone, PartialEq, Eq, PartialOrd, Ord)]
pub(super) struct Name(Vec<u8>);

impl Name {
    pub(super) fn list(bytes: &[u8]) -> Vec<Self> {
        bytes
            .split(|byte| *byte == 0)
            .filter(|name| !name.is_empty())
            .map(|name| Self(name.to_vec()))
            .collect()
    }

    pub(super) fn joined(names: &[Self]) -> Vec<u8> {
        names
            .iter()
            .flat_map(|name| name.0.iter().copied().chain([0]))
            .collect()
    }

    pub(super) fn shown(&self) -> String {
        String::from_utf8_lossy(&self.0).into_owned()
    }

    #[cfg(unix)]
    pub(super) fn path(&self) -> PathBuf {
        use std::os::unix::ffi::OsStrExt;
        PathBuf::from(OsStr::from_bytes(&self.0))
    }

    #[cfg(not(unix))]
    pub(super) fn path(&self) -> PathBuf {
        PathBuf::from(self.shown())
    }
}

pub(super) async fn version() -> Option<(u32, u32)> {
    let text = Git::at(&std::env::temp_dir())
        .args(&["version"])
        .text()
        .await
        .ok()?;
    parse_version(&text)
}

fn parse_version(text: &str) -> Option<(u32, u32)> {
    let number = text
        .split_whitespace()
        .find(|word| word.starts_with(|first: char| first.is_ascii_digit()))?;
    let mut parts = number.split('.').map(str::parse::<u32>);
    Some((parts.next()?.ok()?, parts.next()?.ok()?))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn versions_of_every_build_are_read() {
        for (text, expected) in [
            ("git version 2.56.1", Some((2, 56))),
            ("git version 2.39.5 (Apple Git-154)", Some((2, 39))),
            ("git version 2.45.1.windows.1", Some((2, 45))),
            ("git version unknown", None),
        ] {
            assert_eq!(parse_version(text), expected, "{text}");
        }
    }
}
