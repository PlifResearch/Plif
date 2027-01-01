use std::path::{Path, PathBuf};
use std::process::Command;

use super::repo::Repo;

pub(crate) struct Project {
    _dir: tempfile::TempDir,
    pub(crate) root: PathBuf,
    pub(crate) home: PathBuf,
}

impl Project {
    pub(crate) fn empty() -> Self {
        let dir = tempfile::tempdir().unwrap();
        // (HotFix) | fixing the \\?\ paths that git refuses.
        let place = dunce::canonicalize(dir.path()).unwrap();
        let root = place.join("project");
        std::fs::create_dir(&root).unwrap();
        Self {
            _dir: dir,
            root,
            home: place.join("home/.plif"),
        }
    }

    pub(crate) fn with(files: &[(&str, &str)]) -> Self {
        let project = Self::empty();
        project.git(&["init", "--quiet", "--initial-branch=main"]);
        // (HotFix) | fixing the CRLF that git writes on Windows.
        project.git(&["config", "core.autocrlf", "false"]);
        for (name, content) in files {
            project.write(name, content);
        }
        project.git(&["add", "--all"]);
        project.git(&["commit", "--quiet", "--allow-empty", "-m", "first"]);
        project
    }

    pub(crate) fn git(&self, args: &[&str]) -> String {
        git(&self.root, args)
    }

    pub(crate) fn write(&self, name: &str, content: &str) {
        write(&self.root, name, content);
    }

    pub(crate) fn read(&self, name: &str) -> String {
        std::fs::read_to_string(self.root.join(name)).unwrap()
    }

    pub(crate) async fn repo(&self) -> Repo {
        Repo::open(&self.root, &self.home, &self.home.join("scratch"))
            .await
            .unwrap()
    }
}

pub(crate) fn write(root: &Path, name: &str, content: &str) {
    let path = root.join(name);
    std::fs::create_dir_all(path.parent().unwrap()).unwrap();
    std::fs::write(path, content).unwrap();
}

pub(crate) fn git(dir: &Path, args: &[&str]) -> String {
    let (worked, text) = try_git(dir, args);
    assert!(worked, "git {args:?}: {text}");
    text
}

pub(crate) fn try_git(dir: &Path, args: &[&str]) -> (bool, String) {
    let output = Command::new("git")
        .current_dir(dir)
        .args([
            "-c",
            "user.name=Person",
            "-c",
            "user.email=person@example.org",
        ])
        .args(["-c", "commit.gpgsign=false"])
        .args(args)
        .env("LC_ALL", "C")
        .output()
        .unwrap();
    let text = [output.stdout, output.stderr].concat();
    (
        output.status.success(),
        String::from_utf8_lossy(&text).trim_end().to_owned(),
    )
}
