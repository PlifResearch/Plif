use std::io::Write;
use std::path::PathBuf;
use std::sync::{Mutex, PoisonError};

const LIMIT: usize = 100;

pub(crate) struct Recents {
    file: PathBuf,
    writing: Mutex<()>,
}

impl Recents {
    pub(crate) fn new(file: PathBuf) -> Self {
        Self {
            file,
            writing: Mutex::default(),
        }
    }

    pub(crate) fn list(&self) -> Vec<String> {
        let mut projects = self.stored();
        projects.retain(|project| std::path::Path::new(project).is_dir());
        projects
    }

    pub(crate) fn remember(&self, project: &str) {
        let _guard = self.writing.lock().unwrap_or_else(PoisonError::into_inner);
        let mut projects = self.stored();
        projects.retain(|known| known != project);
        projects.insert(0, project.to_owned());
        projects.truncate(LIMIT);
        let _ = self.write(&projects);
    }

    pub(crate) fn forget(&self, project: &str) {
        let _guard = self.writing.lock().unwrap_or_else(PoisonError::into_inner);
        let mut projects = self.stored();
        projects.retain(|known| known != project);
        let _ = self.write(&projects);
    }

    fn stored(&self) -> Vec<String> {
        std::fs::read(&self.file)
            .ok()
            .and_then(|bytes| serde_json::from_slice(&bytes).ok())
            .unwrap_or_default()
    }

    fn write(&self, projects: &[String]) -> std::io::Result<()> {
        let Some(dir) = self.file.parent() else {
            return Ok(());
        };
        std::fs::create_dir_all(dir)?;
        let mut file = tempfile::NamedTempFile::new_in(dir)?;
        file.write_all(&serde_json::to_vec_pretty(projects)?)?;
        file.persist(&self.file)?;
        Ok(())
    }
}

#[cfg(test)]
#[path = "recents_tests.rs"]
mod tests;
