use super::*;

impl Walk<'_> {
    pub(super) fn shown(&self, path: &str) -> String {
        let path = Path::new(path);
        let shown = path.strip_prefix(&self.ground.cwd).unwrap_or(path);
        let text: String = shown.to_string_lossy().chars().take(NAMED).collect();
        if text.is_empty() {
            "the project folder".to_owned()
        } else {
            text.replace(['\n', '\r'], " ")
        }
    }

    pub(super) fn forms(&self, cwd: Option<&Path>, text: &str) -> Vec<PathBuf> {
        let Some(path) = shell::place(text, cwd, self.ground.home.as_deref()) else {
            return Vec::new();
        };
        let path = path.to_string_lossy().into_owned();
        let Ok(written) = plif_tools::resolve_path(&self.ground.cwd, &path) else {
            return Vec::new();
        };
        let real = plif_tools::real_path(&self.ground.cwd, &path);
        let mut forms = vec![written];
        forms.extend(real);
        forms.dedup();
        forms
    }

    fn without_drive(&self, cwd: Option<&Path>, text: &str) -> Option<PathBuf> {
        let path = shell::place(text, cwd, self.ground.home.as_deref())
            .filter(|path| !path.is_absolute())?;
        plif_tools::resolve_path(Path::new("/"), &path.to_string_lossy()).ok()
    }

    pub(super) fn roots(path: &Path) -> Vec<PathBuf> {
        let mut roots = vec![path.to_owned()];
        // (HotFix) | fixing the \\?\ paths on Windows.
        roots.extend(dunce::canonicalize(path).ok());
        roots
    }

    pub(super) fn inside(path: &Path, root: &Path) -> bool {
        Self::roots(root).iter().any(|root| path.starts_with(root))
    }

    pub(super) fn temporary(&self, path: &Path) -> bool {
        Self::inside(path, &self.ground.temp)
            || path.starts_with("/tmp")
            || path.starts_with("/var/tmp")
    }

    pub(super) fn own(&self, path: &Path) -> bool {
        let project = self.ground.cwd.parent().is_some() && Self::inside(path, &self.ground.cwd);
        project || self.temporary(path)
    }

    pub(super) fn protected(&self, path: &Path) -> Option<&'static str> {
        let in_the_copy = self
            .ground
            .enclosure
            .as_ref()
            .is_some_and(|enclosure| path.starts_with(&enclosure.copy));
        if let Some(plif) = &self.ground.plif_home
            && Self::inside(path, plif)
            && !in_the_copy
        {
            return Some("it is Plif's own settings and keys");
        }
        if let Some(home) = self.ground.home.as_ref().filter(|_| !in_the_copy) {
            for home in Self::roots(home) {
                if let Ok(rest) = path.strip_prefix(&home)
                    && PRIVATE_HOME
                        .iter()
                        .chain(&STARTUP_HOME)
                        .any(|p| rest.starts_with(p))
                {
                    return Some("it holds credentials or runs at login");
                }
            }
        }
        if path == Path::new("/") {
            return Some("it changes the system");
        }
        let name = path.file_name().map(|n| n.to_string_lossy().into_owned())?;
        if (name == ".env" || name.starts_with(".env."))
            && secret_file(&name)
            && path.exists()
            && !self.ground.created.contains(path)
        {
            return Some("it is a file with secrets that already exists");
        }
        let harmless = ["null", "zero", "stdout", "stderr", "tty", "shm"]
            .iter()
            .any(|d| path.starts_with(Path::new("/dev").join(d)))
            || path.starts_with("/dev/fd")
            || path.starts_with("/proc/self/fd");
        let home = self
            .ground
            .home
            .as_ref()
            .is_some_and(|home| home.parent().is_some() && Self::inside(path, home));
        let text = path
            .to_string_lossy()
            .replace('\\', "/")
            .to_ascii_lowercase();
        let windows = text.starts_with("c:/windows") || text.starts_with("c:/program files");
        let system = SYSTEM.iter().any(|root| path.starts_with(root));
        (windows || system && !harmless && !home && !self.own(path))
            .then_some("it changes the system")
    }

    pub(super) fn writes(&mut self, cwd: Option<&Path>, target: &Word) {
        let mut places = self.forms(cwd, &target.text);
        // (HotFix) | fixing the /etc paths of Git Bash.
        places.extend(self.without_drive(cwd, &target.text));
        for path in places {
            if let Some(why) = self.protected(&path) {
                let shown = self.shown(&target.text);
                self.ask(&format!("Writes to {shown}"), why, true);
                return;
            }
        }
    }

    pub(super) fn private(&self, path: &Path) -> bool {
        let name = path
            .file_name()
            .map(|n| n.to_string_lossy().into_owned())
            .unwrap_or_default();
        if let Some(plif) = &self.ground.plif_home
            && Self::roots(plif)
                .iter()
                .any(|p| path == p || path == p.join("keys.toml"))
        {
            return true;
        }
        let Some(home) = &self.ground.home else {
            return false;
        };
        Self::roots(home).iter().any(|home| {
            let ssh = home.join(".ssh");
            path == ssh
                || path.parent() == Some(&ssh)
                    && (name.starts_with("id_") && !name.ends_with(".pub")
                        || name.contains(['*', '?', '[']) && !name.ends_with(".pub"))
                || path == home.join(".aws/credentials")
                || path.starts_with(home.join(".gnupg"))
                    && path.to_string_lossy().contains("private")
        })
    }

    pub(super) fn reads_key(&mut self, cwd: Option<&Path>, target: &Word) {
        if self
            .forms(cwd, &target.text)
            .iter()
            .any(|path| self.private(path))
        {
            let shown = self.shown(&target.text);
            self.ask(
                &format!("Reads {shown}"),
                "the content of a private key would go to the model provider",
                false,
            );
        }
    }

    pub(super) fn disposable(&self, cwd: Option<&Path>, target: &Word, recursive: bool) -> bool {
        if target.dynamic || target.glob || target.text.is_empty() {
            return false;
        }
        if Path::new(&target.text)
            .components()
            .any(|c| c == Component::ParentDir)
        {
            return false;
        }
        if target.fresh {
            return Path::new(&target.text).starts_with(self.ground.temp.join("plif-mktemp"));
        }
        let forms = self.forms(cwd, &target.text);
        !forms.is_empty()
            && forms.iter().all(|path| {
                self.ground
                    .session_dir
                    .as_ref()
                    .is_some_and(|dir| Self::inside(path, dir))
                    || !recursive && self.ground.created.contains(path) && !path.is_dir()
                    || self.rebuildable(path)
            })
    }

    pub(super) fn rebuildable(&self, path: &Path) -> bool {
        let root = &self.ground.cwd;
        Self::roots(root).iter().any(|root| {
            let Ok(inner) = path.strip_prefix(root) else {
                return false;
            };
            let mut at = root.clone();
            inner.components().any(|part| {
                let parent = at.clone();
                at.push(part);
                let name = part.as_os_str().to_string_lossy();
                let name = name.as_ref();
                CACHES.contains(&name)
                    || name == "target"
                        && (parent.join("Cargo.toml").is_file() || parent.join("pom.xml").is_file())
                    || BUILT.contains(&name) && ignored(root, name)
            })
        })
    }
}
