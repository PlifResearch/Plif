use std::collections::HashMap;
use std::path::{Path, PathBuf};
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant};

use ignore::WalkState;
use tokio_util::sync::CancellationToken;

use crate::failure::Failure;
use crate::walk::walker;

const MAX_AGE: Duration = Duration::from_secs(120);

#[derive(Default)]
pub(crate) struct Cache(Mutex<Option<Arc<Index>>>);

pub(super) struct Index {
    root: PathBuf,
    built: Instant,
    pub paths: Vec<Box<str>>,
    pub skipped: usize,
    symbols: Mutex<HashMap<String, Arc<[usize]>>>,
}

impl Cache {
    pub fn clear(&self) {
        self.0.lock().unwrap_or_else(|e| e.into_inner()).take();
    }

    pub(super) fn get(
        &self,
        root: &Path,
        refresh: bool,
        cancel: &CancellationToken,
    ) -> Result<(Arc<Index>, bool), Failure> {
        let mut slot = self.0.lock().unwrap_or_else(|e| e.into_inner());
        if !refresh
            && let Some(index) = slot.as_ref()
            && index.root == root
            && index.built.elapsed() < MAX_AGE
        {
            return Ok((Arc::clone(index), true));
        }
        *slot = None;
        let index = Arc::new(Index::build(root, cancel)?);
        *slot = Some(Arc::clone(&index));
        Ok((index, false))
    }

    pub(super) fn renew(&self, root: &Path, cancel: &CancellationToken) -> Result<bool, Failure> {
        let (old, _) = self.get(root, false, cancel)?;
        let (new, _) = self.get(root, true, cancel)?;
        Ok(old.paths != new.paths)
    }
}

#[derive(Default)]
struct Entries {
    paths: Vec<Box<str>>,
    skipped: usize,
}

struct WorkerBatch<'a> {
    local: Entries,
    sink: &'a Mutex<Entries>,
}

impl Drop for WorkerBatch<'_> {
    fn drop(&mut self) {
        let mut all = self.sink.lock().unwrap_or_else(|e| e.into_inner());
        all.paths.append(&mut self.local.paths);
        all.skipped += self.local.skipped;
    }
}

impl Index {
    fn build(root: &Path, cancel: &CancellationToken) -> Result<Self, Failure> {
        let sink = Mutex::new(Entries::default());
        let workers = std::thread::available_parallelism().map_or(2, |n| n.get().clamp(2, 8));
        walker(root)
            .threads(workers)
            .filter_entry(|e| {
                e.depth() == 0
                    || !matches!(
                        e.file_name().to_str(),
                        Some(".git" | "target" | "node_modules" | "__pycache__" | ".venv")
                    )
            })
            .build_parallel()
            .run(|| {
                let mut batch = WorkerBatch {
                    local: Entries::default(),
                    sink: &sink,
                };
                Box::new(move |entry| {
                    if cancel.is_cancelled() {
                        return WalkState::Quit;
                    }
                    let Ok(entry) = entry else {
                        batch.local.skipped += 1;
                        return WalkState::Continue;
                    };
                    if entry.file_type().is_some_and(|ty| ty.is_file()) {
                        let Ok(path) = entry.path().strip_prefix(root) else {
                            return WalkState::Continue;
                        };
                        if let Some(name) = path.to_str() {
                            #[cfg(windows)]
                            let name = name.replace('\\', "/");
                            batch.local.paths.push(name.into());
                        } else {
                            batch.local.skipped += 1;
                        }
                    }
                    WalkState::Continue
                })
            });
        if cancel.is_cancelled() {
            return Err(Failure::interrupted("find"));
        }
        let Entries { paths, skipped } = sink.into_inner().unwrap_or_else(|e| e.into_inner());
        Ok(Self::from_paths(root, paths, skipped))
    }

    fn from_paths(root: &Path, mut paths: Vec<Box<str>>, skipped: usize) -> Self {
        paths.sort_unstable();
        Self {
            root: root.to_owned(),
            built: Instant::now(),
            paths,
            skipped,
            symbols: Mutex::default(),
        }
    }

    pub fn known(&self, symbol: &str) -> Option<Arc<[usize]>> {
        self.symbols
            .lock()
            .unwrap_or_else(|e| e.into_inner())
            .get(symbol)
            .cloned()
    }

    pub fn remember(&self, symbol: &str, ids: Vec<usize>) {
        let mut map = self.symbols.lock().unwrap_or_else(|e| e.into_inner());
        if map.len() >= 256 {
            map.clear();
        }
        map.insert(symbol.to_owned(), ids.into());
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::files::FileContext;
    use crate::find::{Input, directory};

    #[test]
    #[ignore = "manual timing with two million synthetic paths, no large disk fixture"]
    fn benchmark_two_million_paths() {
        let dir = tempfile::tempdir().unwrap();
        let root = dir.path();
        let ctx = FileContext::new(root.to_owned(), false);
        let cancel = CancellationToken::new();
        let start = Instant::now();
        let mut paths = (0..1_999_999)
            .map(|i| format!("src/pkg_{:05}/unit_{i}.rs", i % 8192).into_boxed_str())
            .collect::<Vec<_>>();
        paths.push("z_final.rs".into());
        std::fs::write(root.join("z_final.rs"), "fn last() {}").unwrap();
        let generated = start.elapsed();
        let start = Instant::now();
        let index = Index::from_paths(root, paths, 0);
        let sorted = start.elapsed();
        let cache = Cache(Mutex::new(Some(Arc::new(index))));
        let input = Input {
            name: Some("z_final.rs".into()),
            ..Input::default()
        };
        let start = Instant::now();
        let hit = directory(&ctx, root, &input, &cache, &cancel).unwrap();
        let lookup = start.elapsed();
        assert_eq!(hit.output.text(), "z_final.rs");
        println!(
            "2,000,000 synthetic paths in memory — generate {generated:?}, sort {sorted:?}, query {lookup:?}"
        );
    }

    #[test]
    #[ignore = "manual cold walk and repeated query on an existing directory"]
    fn benchmark_disk_index() {
        let root = std::env::var_os("PLIF_BENCH_ROOT")
            .map(PathBuf::from)
            .unwrap_or_else(|| PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../.."));
        let root = root.canonicalize().unwrap();
        let ctx = FileContext::new(root.clone(), false);
        let cancel = CancellationToken::new();
        let cache = Cache::default();
        let start = Instant::now();
        let (index, _) = cache.get(&root, false, &cancel).unwrap();
        let walk = start.elapsed();
        let input = Input {
            name: Some("__plif_no_such_source__.rs".into()),
            ..Input::default()
        };
        let start = Instant::now();
        let result = directory(&ctx, &root, &input, &cache, &cancel).unwrap();
        assert!(!result.output.is_error);
        println!(
            "{} real paths, {} skipped — cold walk + sort {walk:?}, warm query {:?}",
            index.paths.len(),
            index.skipped,
            start.elapsed()
        );
    }
}
