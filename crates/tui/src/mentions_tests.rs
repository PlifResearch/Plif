use super::*;
use crate::composer::Composer;

#[test]
fn at_search_attaches_one_atom_and_preserves_surrounding_text() {
    let mut composer = Composer::default();
    composer.insert_str("compare me@example.org");
    assert!(composer.mention_query().is_none());
    composer.insert_str(" @so after");
    for _ in 0..6 {
        composer.left();
    }
    assert_eq!(composer.mention_query().as_deref(), Some("so"));
    composer.complete_mention(Mention::Path {
        path: "src/some file.rs".into(),
        directory: false,
    });
    assert_eq!(
        composer.text(),
        "compare me@example.org @src/some file.rs after"
    );
    let mut task = Task::default();
    attach(composer.atoms(), &mut task);
    assert_eq!(task.paths, ["src/some file.rs"]);
    composer.left();
    composer.backspace();
    assert_eq!(composer.text(), "compare me@example.org  after");
    let _ = composer.take();
    composer.up();
    assert!(composer.text().contains("after"));
}

#[test]
fn searches_folders_files_and_skills_respecting_gitignore() {
    let dir = tempfile::tempdir().unwrap();
    let root = dir.path();
    let cwd = root.join("project");
    std::fs::create_dir_all(cwd.join("src")).unwrap();
    std::fs::write(cwd.join(".gitignore"), "generated.txt\n").unwrap();
    std::fs::write(cwd.join("generated.txt"), "").unwrap();
    std::fs::write(cwd.join("src/main.rs"), "").unwrap();
    let skill = root.join("skills/guide");
    std::fs::create_dir_all(&skill).unwrap();
    std::fs::write(
        skill.join("skill.toml"),
        "[skill]\nname='My helper'\nversion='0.0.0'\nstartup='run.md'",
    )
    .unwrap();
    std::fs::write(skill.join("run.md"), "Instructions").unwrap();
    let mut menu = Mentions::default();
    assert!(menu.sync(Some("MAIN".to_owned())));
    menu.loaded(index(&cwd, &PlifHome::at(root.to_owned())));
    assert_eq!(menu.choice().unwrap().label(), "@src/main.rs");
    menu.sync(Some("generated".into()));
    assert!(menu.choice().is_none());
    menu.sync(Some("helper".into()));
    assert_eq!(menu.choice().unwrap().label(), "@guide");
    menu.sync(Some("src".into()));
    assert_eq!(menu.choice().unwrap().label(), "@src/");
    menu.step(false);
    assert_eq!(menu.choice().unwrap().label(), "@src/main.rs");
    menu.dismiss();
    assert!(!menu.open());
}
