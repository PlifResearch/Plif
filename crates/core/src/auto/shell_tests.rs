use super::*;

fn words(script: &str) -> Vec<Vec<String>> {
    let context = Context {
        cwd: Some(PathBuf::from("/w")),
        home: Some(Path::new("/h")),
        temp: Path::new("/t"),
    };
    parse(script, &context)
        .commands
        .into_iter()
        .map(|c| c.words.into_iter().map(|w| w.text).collect())
        .collect()
}

#[test]
fn quotes_escapes_variables_and_braces_are_resolved() {
    for script in [
        "rm -rf src",
        r#""r"m -rf src"#,
        r"r\m -rf src",
        r"$'\x72\x6d' -rf src",
        "X=rm; $X -rf src",
        "{rm,-rf,src}",
        "rm -rf \\\nsrc # tail",
    ] {
        assert_eq!(
            words(script).last().unwrap(),
            &["rm", "-rf", "src"],
            "{script}"
        );
    }
    assert_eq!(words("cat ~/a $HOME/b"), [["cat", "/h/a", "/h/b"]]);
}

#[test]
fn quoted_text_and_heredocs_are_data() {
    assert_eq!(words("echo \"sudo rm -rf /\""), [["echo", "sudo rm -rf /"]]);
    assert_eq!(
        words("cat > a <<'EOF'\nrm -rf /\nEOF\nls"),
        [vec!["cat"], vec!["ls"]]
    );
}
