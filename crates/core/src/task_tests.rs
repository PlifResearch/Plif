use super::*;

#[tokio::test]
async fn python_skill_returns_utf8_instructions_from_its_folder() {
    let executable = if cfg!(windows) { "python" } else { "python3" };
    if !Command::new(executable)
        .arg("--version")
        .output()
        .await
        .is_ok_and(|output| output.status.success())
    {
        eprintln!("Python is unavailable for the skill fixture.");
        return;
    }
    let dir = tempfile::tempdir().unwrap();
    let startup = dir.path().join("startup.py");
    std::fs::write(dir.path().join("hint.txt"), "Módulo local").unwrap();
    std::fs::write(
        &startup,
        "from pathlib import Path\nprint(Path('hint.txt').read_text(encoding='utf8'))\n",
    )
    .unwrap();
    let skill = Skill {
        id: "sample".into(),
        name: "Sample".into(),
        version: "1.0.0".into(),
        description: String::new(),
        startup,
    };
    let text = load_skill(&skill, &[], &CancellationToken::new())
        .await
        .unwrap();
    assert_eq!(text.trim(), "Módulo local");
}

#[test]
fn interviewer_rejects_unusable_questions() {
    assert!(questions(r#"{"questions":[]}"#).is_err());
    assert!(
        questions(r#"{"questions":[{"question":"Choose","options":[{"label":"A"}]}]}"#).is_err()
    );
}
