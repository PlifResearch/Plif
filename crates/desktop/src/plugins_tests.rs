use plif_config::{Config, McpServer, PlifHome};

use super::list;

#[test]
fn lists_skills_and_servers_without_their_secrets() {
    let home = tempfile::tempdir().unwrap();
    let skill = home.path().join("skills/review");
    std::fs::create_dir_all(&skill).unwrap();
    std::fs::write(
        skill.join("skill.toml"),
        "[skill]\nname = \"Review\"\nversion = \"1.0.0\"\nstartup = \"run.md\"\ndescription = \"Reads\"\n",
    )
    .unwrap();
    std::fs::write(skill.join("run.md"), "steps").unwrap();
    let mut config = Config::default();
    config.mcp_servers.insert(
        "local".into(),
        McpServer::Stdio {
            command: "/opt/tools/server".into(),
            args: vec!["--token=hidden".into()],
            env: [("TOKEN".into(), "hidden".into())].into(),
            cwd: None,
        },
    );
    config.mcp_servers.insert(
        "remote".into(),
        McpServer::Http {
            url: "https://user:hidden@example.test:8443/mcp?key=hidden".into(),
            bearer_token_env: Some("TOKEN_ENV".into()),
            headers: [("authorization".into(), "hidden".into())].into(),
        },
    );
    let plugins = list(&PlifHome::at(home.path().to_path_buf()), &config);
    let shown = serde_json::to_string(&plugins).unwrap();
    assert!(!shown.contains("hidden"));
    assert_eq!(plugins.skills[0].id, "review");
    assert_eq!(plugins.servers[0].detail.as_deref(), Some("server"));
    assert_eq!(
        plugins.servers[1].detail.as_deref(),
        Some("https://example.test:8443")
    );
}
