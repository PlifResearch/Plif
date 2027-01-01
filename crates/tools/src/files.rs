use std::fs;
use std::io::{self, Write};
use std::path::{Path, PathBuf};
use std::sync::Arc;

use plif_protocol::ErrorCode;

use crate::failure::Failure;
use crate::file_state::FileState;
use crate::paths;
use crate::text::{self, Decoded, TextFile};

pub(crate) const MAX_WHOLE_FILE: u64 = 20 * 1024 * 1024;

#[derive(Debug, Clone)]
pub(crate) struct FileContext {
    pub(crate) cwd: PathBuf,
    pub(crate) files: Arc<FileState>,
    pub(crate) vision: bool,
    pub(crate) commands: bool,
}

pub(crate) struct Editable {
    pub(crate) key: PathBuf,
    pub(crate) file: TextFile,
}

impl FileContext {
    pub(crate) fn new(cwd: PathBuf, vision: bool) -> Self {
        Self {
            cwd,
            files: Arc::default(),
            vision,
            commands: true,
        }
    }

    pub(crate) fn locate(&self, raw: &str) -> Result<(PathBuf, String), Failure> {
        let path = paths::resolve(&self.cwd, raw).map_err(|reason| {
            Failure::arguments(
                format!("`{raw}` cannot be used as a path: {reason}."),
                "Give a path relative to the working directory, or an absolute one.",
            )
        })?;
        let display = paths::display(&self.cwd, &path);
        Ok((path, display))
    }

    pub(crate) fn load(&self, path: &Path, display: &str) -> Result<Vec<u8>, Failure> {
        let metadata = fs::metadata(path).map_err(|error| Failure::io(&error, display))?;
        if metadata.is_dir() {
            return Err(Failure::directory(display));
        }
        if !metadata.is_file() {
            return Err(Failure::special_file(display));
        }
        if metadata.len() > MAX_WHOLE_FILE {
            return Err(self.too_large_to_edit(display, metadata.len()));
        }
        fs::read(path).map_err(|error| Failure::io(&error, display))
    }

    pub(crate) fn load_to_edit(&self, path: &Path, display: &str) -> Result<Editable, Failure> {
        let bytes = self.load(path, display)?;
        let key = paths::state_key(path);
        self.files
            .verify(&key, &bytes)
            .map_err(|staleness| staleness.explain(display))?;
        match text::decode(&bytes) {
            Decoded::Text(file) => Ok(Editable { key, file }),
            other => Err(self.not_text(&other, display)),
        }
    }

    pub(crate) fn not_text(&self, decoded: &Decoded, display: &str) -> Failure {
        let next = if self.commands {
            "Open it with a program that knows the format, through bash. For an encoding other than UTF-8, convert a copy with iconv and read the copy."
        } else {
            "Nothing in this mode can open it. Use the size and date that ls shows, and tell the user which file you could not read."
        };
        Failure::new(
            ErrorCode::FileNotText,
            format!("{display} is {}.", text::not_text_reason(decoded)),
            next,
        )
    }

    fn too_large_to_edit(&self, display: &str, bytes: u64) -> Failure {
        let next = if self.commands {
            "Change it with a script through bash, after a copy of it exists, and check the result with read or grep."
        } else {
            "Tell the user the exact change to make."
        };
        Failure::new(
            ErrorCode::FileTooLarge,
            format!(
                "{display} is {} MB and Plif edits files of up to {} MB.",
                bytes / (1024 * 1024),
                MAX_WHOLE_FILE / (1024 * 1024)
            ),
            next,
        )
    }
}

pub(crate) fn write_atomic(path: &Path, bytes: &[u8]) -> io::Result<()> {
    let target = dunce::canonicalize(path).unwrap_or_else(|_| path.to_path_buf());
    write_atomic_like(&target, &target, bytes)
}

pub(crate) fn write_atomic_like(model: &Path, path: &Path, bytes: &[u8]) -> io::Result<()> {
    let permissions = fs::metadata(model)
        .ok()
        .map(|metadata| metadata.permissions());
    let dir = path
        .parent()
        .filter(|parent| !parent.as_os_str().is_empty())
        .unwrap_or(Path::new("."));
    fs::create_dir_all(dir)?;
    let mut builder = tempfile::Builder::new();
    builder.prefix(".plif-").suffix(".tmp");
    #[cfg(unix)]
    if permissions.is_none() {
        use std::os::unix::fs::PermissionsExt;
        builder.permissions(fs::Permissions::from_mode(0o666));
    }
    let mut temp = builder.tempfile_in(dir)?;
    temp.write_all(bytes)?;
    temp.as_file().sync_all()?;
    if let Some(permissions) = permissions {
        let _ = fs::set_permissions(temp.path(), permissions);
    }
    match temp.persist(path) {
        Ok(_) => Ok(()),
        Err(error) if error.error.kind() == io::ErrorKind::PermissionDenied && path.exists() => {
            fs::write(path, bytes)
        }
        Err(error) => Err(error.error),
    }
}
