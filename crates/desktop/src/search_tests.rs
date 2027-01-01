use super::*;

#[test]
fn ranks_names_first_and_skips_ignored_and_generated_entries() {
    let dir = tempfile::tempdir().unwrap();
    for path in [
        "src/main.rs",
        "docs/main-notes.md",
        "target/main.rs",
        "skip/main.rs",
    ] {
        let path = dir.path().join(path);
        std::fs::create_dir_all(path.parent().unwrap()).unwrap();
        std::fs::write(path, "").unwrap();
    }
    std::fs::write(dir.path().join(".gitignore"), "skip/\n").unwrap();
    assert_eq!(
        files(dir.path(), "main"),
        ["src/main.rs", "docs/main-notes.md"]
    );
    assert_eq!(files(dir.path(), "src"), ["src/", "src/main.rs"]);
}
