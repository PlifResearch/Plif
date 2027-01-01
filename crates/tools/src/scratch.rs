use std::fs::DirBuilder;
use std::hash::{BuildHasher, RandomState};
use std::io;
use std::path::{Path, PathBuf};

pub fn scratch_dir(kind: &str) -> PathBuf {
    let unpredictable = RandomState::new().hash_one(std::process::id());
    std::env::temp_dir().join(format!("plif-{kind}-{unpredictable:016x}"))
}

pub fn create_private_dir(path: &Path) -> io::Result<()> {
    let mut builder = DirBuilder::new();
    builder.recursive(true);
    #[cfg(unix)]
    {
        use std::os::unix::fs::DirBuilderExt;
        builder.mode(0o700);
    }
    builder.create(path)
}

#[cfg(test)]
#[path = "scratch_tests.rs"]
mod tests;
