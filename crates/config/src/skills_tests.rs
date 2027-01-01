use super::*;

#[test]
fn discovers_only_valid_skills_with_local_startups() {
    let dir = tempfile::tempdir().unwrap();
    let home = PlifHome::at(dir.path().to_owned());
    for (id, version, startup) in [
        ("good", "0.0.0", "go.md"),
        ("code", "1.0.0", "go.py"),
        ("invalid", "something", "go.md"),
        ("missing", "1.0.2", "missing.py"),
        ("escape", "1.2.3", "../good/go.md"),
        ("other", "1.2.3", "go.txt"),
    ] {
        let path = dir.path().join("skills").join(id);
        std::fs::create_dir_all(&path).unwrap();
        std::fs::write(path.join("skill.toml"), format!(
            "[skill]\nname = 'Example'\nversion = '{version}'\nstartup = '{startup}'\ndescription = 'Test skill'\n"
        )).unwrap();
        for file in ["go.md", "go.py", "go.txt"] {
            std::fs::write(path.join(file), "example").unwrap();
        }
    }
    let skills = home.skills().unwrap();
    assert_eq!(
        skills.iter().map(|s| s.id.as_str()).collect::<Vec<_>>(),
        ["code", "good"]
    );
    assert!(home.skill("../good").is_err());
    assert!(home.skill("good/../code").is_err());
}

#[test]
fn mcp_servers_round_trip_with_provider_settings() {
    let temp = tempfile::tempdir().unwrap();
    let home = PlifHome::at(temp.path().to_owned());
    std::fs::write(
        home.config_path(),
        r#"
auto_compact_tokens = 600000
[mcp_servers.local]
command = "helper"
args = ["--stdio"]
[mcp_servers.docs]
url = "https://example.org/mcp"
bearer_token_env = "DOCS_TOKEN"
"#,
    )
    .unwrap();
    let config = home.load_config().unwrap().unwrap();
    assert_eq!(config.mcp_servers.len(), 2);
    assert!(config.hidden_env().contains(&"DOCS_TOKEN".to_owned()));
    home.save_config(&config).unwrap();
    assert_eq!(home.load_config().unwrap().unwrap(), config);
}
