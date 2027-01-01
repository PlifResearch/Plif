use std::ffi::OsString;
use std::path::{Path, PathBuf};
use std::process::Stdio;

use tokio::process::Command;

const PROGRAM: &str = "bwrap";
const PROTECTED: [&str; 10] = [
    ".ssh",
    ".aws",
    ".bashrc",
    ".bash_profile",
    ".profile",
    ".zshrc",
    ".zprofile",
    ".zshenv",
    ".config/autostart",
    ".config/systemd",
];

const KEEPS_CREDENTIALS: &str = "Plif keeps credentials, ~/.plif and the login scripts read only for commands it was not asked about. If that is what failed, tell the user: they can run it themselves or add an allow rule.";
const KEEPS_TO_THE_COPY: &str = "a subagent writes only in its own copy. The project folder, the other copies, ~/.plif, credentials and login scripts are read only for its commands. If that is what failed, get to the goal inside the copy, or name the step in your last reply.";

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Territory {
    pub copy: PathBuf,
    pub project: PathBuf,
    pub git: Vec<PathBuf>,
    pub plif_home: PathBuf,
}

/// Keeps credentials, Plif's own folder and the login scripts read only while
/// a command runs. Everything else stays as it is.
#[derive(Debug, Clone)]
pub struct Guard {
    arguments: Vec<OsString>,
    refusals: Vec<String>,
    pub(crate) keeps: &'static str,
}

impl Guard {
    pub async fn detect(cwd: &Path, plif_home: &Path) -> Option<Self> {
        Self::detect_for(std::env::home_dir().as_deref(), plif_home, cwd).await
    }

    pub(crate) async fn detect_for(
        home: Option<&Path>,
        plif_home: &Path,
        cwd: &Path,
    ) -> Option<Self> {
        let refusals = Self::available().await?;
        let mut guard = Self::over(home, plif_home, cwd);
        guard.refusals.extend(refusals);
        Some(guard)
    }

    pub async fn around(territory: &Territory) -> Option<(Self, Self)> {
        Self::around_for(std::env::home_dir().as_deref(), territory).await
    }

    pub(crate) async fn around_for(
        home: Option<&Path>,
        territory: &Territory,
    ) -> Option<(Self, Self)> {
        let refusals = Self::available().await?;
        let fence = |mut guard: Self| {
            guard.keep_to(territory);
            guard.refusals.extend(refusals.clone());
            guard
        };
        Some((
            fence(Self::over(home, &territory.plif_home, &territory.copy)),
            fence(Self::open()),
        ))
    }

    async fn available() -> Option<Option<String>> {
        if !cfg!(target_os = "linux") {
            return None;
        }
        let works = Command::new(PROGRAM)
            .args(["--dev-bind", "/", "/", "true"])
            .stdin(Stdio::null())
            .stdout(Stdio::null())
            .stderr(Stdio::null())
            .status()
            .await
            .is_ok_and(|status| status.success());
        if works {
            Some(refusal_in_the_system_language().await)
        } else {
            None
        }
    }

    fn open() -> Self {
        Self {
            arguments: ["--dev-bind", "/", "/"].map(OsString::from).into(),
            refusals: vec!["Read-only file system".to_owned(), "EROFS".to_owned()],
            keeps: KEEPS_CREDENTIALS,
        }
    }

    fn bind(&mut self, kind: &str, from: PathBuf, to: PathBuf) {
        self.arguments.extend([kind.into(), from.into(), to.into()]);
    }

    fn keep_to(&mut self, territory: &Territory) {
        let closed = [&territory.plif_home, &territory.project];
        let open = std::iter::once(&territory.copy).chain(&territory.git);
        for (kind, paths) in [
            ("--ro-bind", closed.into_iter().collect::<Vec<_>>()),
            ("--bind", open.collect()),
        ] {
            for path in paths
                .into_iter()
                .filter_map(|path| path.canonicalize().ok())
            {
                self.bind(kind, path.clone(), path);
            }
        }
        if let Ok(keys) = territory.plif_home.join("keys.toml").canonicalize() {
            self.bind("--ro-bind", "/dev/null".into(), keys);
        }
        self.keeps = KEEPS_TO_THE_COPY;
    }

    fn over(home: Option<&Path>, plif_home: &Path, cwd: &Path) -> Self {
        let cwd = cwd.canonicalize().unwrap_or_else(|_| cwd.to_owned());
        let mut guard = Self::open();
        let mut protected: Vec<PathBuf> = home
            .map(|home| PROTECTED.iter().map(|name| home.join(name)).collect())
            .unwrap_or_default();
        protected.push(plif_home.to_owned());
        for path in protected.iter().filter_map(|path| path.canonicalize().ok()) {
            if !cwd.starts_with(&path) {
                guard.bind("--ro-bind", path.clone(), path);
            }
        }
        if let Some(Ok(hosts)) = home.map(|home| home.join(".ssh/known_hosts").canonicalize()) {
            guard.bind("--bind", hosts.clone(), hosts);
        }
        if let Ok(keys) = plif_home.join("keys.toml").canonicalize() {
            guard.bind("--ro-bind", "/dev/null".into(), keys);
        }
        guard
    }

    pub(crate) fn stopped(&self, output: &str) -> bool {
        self.refusals.iter().any(|words| output.contains(words))
    }

    pub(crate) fn wrap(&self, command: &Command) -> Command {
        let command = command.as_std();
        let mut wrapped = Command::new(PROGRAM);
        wrapped
            .args(&self.arguments)
            .arg("--")
            .arg(command.get_program())
            .args(command.get_args());
        wrapped
    }
}

async fn refusal_in_the_system_language() -> Option<String> {
    let folder = std::env::temp_dir();
    let output = Command::new(PROGRAM)
        .args(["--dev-bind", "/", "/", "--ro-bind"])
        .args([&folder, &folder])
        .arg("touch")
        .arg(folder.join("plif-guard-probe"))
        .stdin(Stdio::null())
        .output()
        .await
        .ok()?;
    let text = String::from_utf8_lossy(&output.stderr);
    let words = text.trim().strip_prefix("touch: ")?.rsplit(": ").next()?;
    (!output.status.success() && !words.is_empty()).then(|| words.to_owned())
}
