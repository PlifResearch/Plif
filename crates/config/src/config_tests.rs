use super::*;

fn home() -> (tempfile::TempDir, PlifHome) {
    let dir = tempfile::tempdir().unwrap();
    let home = PlifHome::at(dir.path().join(".plif"));
    (dir, home)
}

#[test]
fn a_missing_file_means_no_configuration_yet() {
    let (_dir, home) = home();
    assert_eq!(home.load_config().unwrap(), None);
    assert_eq!(home.instructions().unwrap(), None);
}

#[test]
fn saved_configuration_loads_back_without_noise() {
    let (_dir, home) = home();
    let config = Config {
        model: "deepseek-v4-pro".to_owned(),
        reasoning_effort: Some("max".to_owned()),
        ..Config::default()
    };

    home.save_config(&config).unwrap();

    let text = std::fs::read_to_string(home.config_path()).unwrap();
    assert_eq!(
        text,
        "provider = \"deepseek\"\nmodel = \"deepseek-v4-pro\"\nreasoning_effort = \"max\"\n"
    );
    assert_eq!(home.load_config().unwrap(), Some(config));
}

#[test]
fn typos_are_reported() {
    let (_dir, home) = home();
    std::fs::create_dir_all(home.config_path().parent().unwrap()).unwrap();
    std::fs::write(home.config_path(), "modle = \"x\"\n").unwrap();

    let error = format!("{:#}", home.load_config().unwrap_err());

    assert!(error.contains("modle"), "{error}");
}

#[test]
fn deepseek_defaults_fill_the_gaps() {
    let config = Config::default();

    assert_eq!(config.base_url(), Some("https://api.deepseek.com"));
    assert_eq!(config.key_env(), Some("DEEPSEEK_API_KEY"));
    assert_eq!(config.key_account(), "deepseek");
    assert!(config.vision_for("deepseek-flash"));
    assert!(config.vision_for("deepseek-v4-flash"));
    assert!(!config.vision_for("deepseek-v4-pro"));
}

#[test]
fn compatible_providers_are_keyed_by_host() {
    let config = Config {
        provider: ProviderKind::OpenaiCompatible,
        model: "qwen3-coder".to_owned(),
        base_url: Some("https://openrouter.ai/api/v1".to_owned()),
        ..Config::default()
    };

    assert_eq!(config.key_account(), "openai-compatible@openrouter.ai");
    assert_eq!(config.key_env(), None);
    assert!(!config.vision_for("qwen3-coder"));
    assert!(
        Config {
            vision: Some(true),
            ..config
        }
        .vision_for("qwen3-coder")
    );
}

#[cfg(unix)]
#[test]
fn saving_through_a_link_keeps_the_link() {
    let dir = tempfile::tempdir().unwrap();
    let home = PlifHome::at(dir.path().join(".plif"));
    let real = dir.path().join("dotfiles.toml");
    std::fs::create_dir_all(dir.path().join(".plif")).unwrap();
    std::fs::write(&real, "model = \"old\"\n").unwrap();
    std::os::unix::fs::symlink(&real, home.config_path()).unwrap();

    home.save_config(&Config {
        model: "new".to_owned(),
        ..Config::default()
    })
    .unwrap();

    assert!(home.config_path().symlink_metadata().unwrap().is_symlink());
    assert!(std::fs::read_to_string(&real).unwrap().contains("new"));
}

#[test]
fn keys_of_providers_that_are_not_in_use_stay_hidden_from_commands() {
    let config = Config {
        provider: ProviderKind::OpenaiCompatible,
        api_key_env: Some("ROUTER_KEY".to_owned()),
        ..Config::default()
    };

    let hidden = config.hidden_env();

    assert!(hidden.contains(&"ROUTER_KEY".to_owned()));
    assert!(hidden.contains(&"DEEPSEEK_API_KEY".to_owned()));
}

#[test]
fn workflow_limits_load_with_modest_defaults_and_stay_in_range() {
    let (_dir, home) = home();
    let load = |text: &str| {
        std::fs::create_dir_all(home.root()).unwrap();
        std::fs::write(home.config_path(), text).unwrap();
        home.load_config().unwrap().unwrap()
    };

    let config = load("reasoning_effort = \"plif\"\n");
    assert_eq!(
        (config.workflows.at_once(), config.workflows.in_total()),
        (3, 16)
    );
    let config = load("[workflows]\nparallel_agents = 5\n");
    assert_eq!(
        (config.workflows.at_once(), config.workflows.in_total()),
        (5, 16)
    );
    home.save_config(&config).unwrap();
    assert_eq!(home.load_config().unwrap(), Some(config));
    let config = load("[workflows]\nparallel_agents = 0\nmax_agents = 5000\n");
    assert_eq!(
        (config.workflows.at_once(), config.workflows.in_total()),
        (1, 64)
    );
}

#[test]
fn the_strongest_effort_of_another_provider_reaches_the_client() {
    let config = Config {
        provider: ProviderKind::OpenaiCompatible,
        base_url: Some("https://openrouter.ai/api/v1".to_owned()),
        reasoning_effort: Some("plif".to_owned()),
        max_reasoning_effort: Some("xhigh".to_owned()),
        ..Config::default()
    };

    let provider = config.provider_config("key".to_owned(), "model").unwrap();

    assert_eq!(provider.reasoning_effort.as_deref(), Some("plif"));
    assert_eq!(provider.strongest_effort.as_deref(), Some("xhigh"));
}
