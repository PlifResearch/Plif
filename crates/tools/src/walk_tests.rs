use super::*;

fn scene(files: &[(&str, &str)]) -> tempfile::TempDir {
    let dir = tempfile::tempdir().unwrap();
    for (path, text) in files {
        let path = dir.path().join(path);
        std::fs::create_dir_all(path.parent().unwrap()).unwrap();
        std::fs::write(path, text).unwrap();
    }
    dir
}

fn seen(root: &Path) -> Vec<String> {
    let mut names: Vec<String> = walker(root)
        .build()
        .flatten()
        .filter(|entry| entry.file_type().is_some_and(|kind| kind.is_file()))
        .map(|entry| {
            let path = entry.path().strip_prefix(root).unwrap();
            path.to_string_lossy().replace('\\', "/")
        })
        .collect();
    names.sort();
    names
}

const FILES: &[(&str, &str)] = &[
    (".gitignore", "*\n"),
    ("repo/.git/HEAD", "ref: refs/heads/main\n"),
    ("repo/.gitignore", "node_modules/\ndist/\n*.log\n"),
    ("repo/web/app.ts", ""),
    ("repo/web/build.log", ""),
    ("repo/web/dist/app.js", ""),
    ("repo/web/node_modules/react/index.js", ""),
    ("repo/web/node_modules/react/dist/react.js", ""),
];

#[test]
fn a_folder_follows_the_ignore_rules_of_the_repository_above_it() {
    let dir = scene(FILES);
    assert_eq!(seen(&dir.path().join("repo/web")), ["app.ts"]);
    assert_eq!(seen(&dir.path().join("repo")), ["web/app.ts"]);
}

#[test]
fn an_ignored_folder_that_is_named_is_searched_whole() {
    let dir = scene(FILES);
    assert_eq!(
        seen(&dir.path().join("repo/web/node_modules/react")),
        ["dist/react.js", "index.js"]
    );
    assert_eq!(seen(&dir.path().join("repo/web/dist")), ["app.js"]);
}

#[test]
fn rules_outside_a_repository_reach_nothing_below() {
    let dir = scene(&[
        (".gitignore", "*\n"),
        ("project/.gitignore", "out/\n"),
        ("project/a.txt", ""),
        ("project/out/b.txt", ""),
        ("project/sub/c.txt", ""),
    ]);
    assert_eq!(seen(&dir.path().join("project")), ["a.txt", "sub/c.txt"]);
    assert_eq!(seen(&dir.path().join("project/sub")), ["c.txt"]);
}
