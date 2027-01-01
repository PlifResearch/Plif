use std::env;
use std::path::{Path, PathBuf};

use tokio::process::Command;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum ShellKind {
    Bash,
    #[cfg(not(windows))]
    Sh,
    #[cfg(windows)]
    PowerShell,
}

#[derive(Debug, Clone)]
pub struct Shell {
    kind: ShellKind,
    program: PathBuf,
}

impl Shell {
    pub fn detect() -> Self {
        detect_platform()
    }

    pub fn describe(&self) -> String {
        let program = self.program.display();
        match self.kind {
            #[cfg(windows)]
            ShellKind::Bash => format!("Git Bash ({program})"),
            #[cfg(not(windows))]
            ShellKind::Bash => format!("bash ({program})"),
            #[cfg(not(windows))]
            ShellKind::Sh => format!("sh ({program})"),
            #[cfg(windows)]
            ShellKind::PowerShell => format!("PowerShell ({program})"),
        }
    }

    pub(crate) fn command(
        &self,
        script: &str,
        script_path: &Path,
    ) -> std::io::Result<(Command, Option<PathBuf>)> {
        let mut command = Command::new(&self.program);
        match self.kind {
            #[cfg(windows)]
            ShellKind::PowerShell => {
                command.args([
                    "-NoLogo",
                    "-NoProfile",
                    "-NonInteractive",
                    "-EncodedCommand",
                ]);
                command.arg(encode_powershell(script));
                Ok((command, None))
            }
            #[cfg(windows)]
            ShellKind::Bash => {
                if let Some(parent) = script_path.parent() {
                    crate::scratch::create_private_dir(parent)?;
                }
                std::fs::write(script_path, script)?;
                command.arg(script_path.to_string_lossy().replace('\\', "/"));
                Ok((command, Some(script_path.to_path_buf())))
            }
            #[cfg(not(windows))]
            ShellKind::Bash | ShellKind::Sh => {
                let _ = script_path;
                command.arg("-c").arg(script);
                Ok((command, None))
            }
        }
    }
}

#[cfg(windows)]
fn encode_powershell(script: &str) -> String {
    use base64::Engine;
    let full = format!(
        "$ProgressPreference='SilentlyContinue';[Console]::OutputEncoding=[System.Text.Encoding]::UTF8;{script}"
    );
    let bytes: Vec<u8> = full.encode_utf16().flat_map(u16::to_le_bytes).collect();
    base64::engine::general_purpose::STANDARD.encode(bytes)
}

fn which(name: &str) -> Option<PathBuf> {
    env::split_paths(&env::var_os("PATH")?)
        .map(|dir| dir.join(name))
        .find(|candidate| candidate.is_file())
}

#[cfg(windows)]
fn detect_platform() -> Shell {
    if let Some(program) = git_bash() {
        return Shell {
            kind: ShellKind::Bash,
            program,
        };
    }
    let program = which("pwsh.exe").unwrap_or_else(|| PathBuf::from("powershell.exe"));
    Shell {
        kind: ShellKind::PowerShell,
        program,
    }
}

#[cfg(windows)]
fn git_bash() -> Option<PathBuf> {
    let beside_git = which("git.exe").and_then(|git| {
        let dir = git.parent()?;
        [
            dir.join("bash.exe"),
            dir.join("..").join("bin").join("bash.exe"),
            dir.join("..").join("..").join("bin").join("bash.exe"),
        ]
        .into_iter()
        .find(|candidate| candidate.is_file())
    });
    let installed = || {
        [
            ("ProgramFiles", r"Git\bin\bash.exe"),
            ("ProgramW6432", r"Git\bin\bash.exe"),
            ("LOCALAPPDATA", r"Programs\Git\bin\bash.exe"),
        ]
        .into_iter()
        .filter_map(|(variable, suffix)| {
            env::var_os(variable).map(|base| PathBuf::from(base).join(suffix))
        })
        .find(|candidate| candidate.is_file())
    };
    beside_git
        .or_else(installed)
        .map(|path| crate::paths::normalize(&path))
}

#[cfg(not(windows))]
fn detect_platform() -> Shell {
    match which("bash") {
        Some(program) => Shell {
            kind: ShellKind::Bash,
            program,
        },
        None => Shell {
            kind: ShellKind::Sh,
            program: PathBuf::from("/bin/sh"),
        },
    }
}
