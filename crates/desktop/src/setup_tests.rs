use std::collections::HashMap;

use plif_config::{Config, SecretStore};
use serde_json::json;

use super::*;

struct Saved;

impl SecretStore for Saved {
    fn get(&self, _: &str) -> anyhow::Result<Option<String>> {
        Ok(Some("saved-key".into()))
    }
    fn set(&self, _: &str, _: &str) -> anyhow::Result<()> {
        Ok(())
    }
    fn location(&self) -> &'static str {
        "memory"
    }
}

fn request(provider: &str, base_url: Option<&str>) -> Request {
    Request {
        provider: provider.into(),
        model: "m".into(),
        base_url: base_url.map(str::to_owned),
        api_key: String::new(),
    }
}

fn compatible(url: &str) -> Config {
    configure(None, &request("openai-compatible", Some(url))).unwrap()
}

#[test]
fn app_state_matches_the_contract_json() {
    let value =
        serde_json::to_value(state(&Config::default(), true, &HashMap::new(), vec![])).unwrap();
    assert_eq!(
        value,
        json!({
            "version": "0.1.0",
            "platform": if cfg!(windows) { "windows" } else if cfg!(target_os = "macos") { "macos" } else { "linux" },
            "needs_setup": true,
            "provider": "deepseek",
            "model": "deepseek-flash",
            "models": ["deepseek-flash", "deepseek-v4-pro"],
            "effort": null,
            "efforts": ["none", "low", "high", "max"],
            "sandbox": false,
            "providers": [
                {"id":"deepseek","label":"DeepSeek","needs_base_url":false,"models":["deepseek-flash","deepseek-v4-pro"]},
                {"id":"openai-compatible","label":"OpenAI-compatible","needs_base_url":true,"models":[]}
            ],
            "recent_projects": [],
            "key_saved": true,
            "key_location": ""
        })
    );
}

#[test]
fn accepts_only_web_base_urls() {
    assert_eq!(
        compatible("example.org/v1/chat/completions/").base_url(),
        Some("https://example.org/v1")
    );
    for url in ["file:///etc/passwd", "ftp://x", "http://", "http://a@b.com"] {
        assert!(configure(None, &request("openai-compatible", Some(url))).is_err());
    }
    assert!(configure(None, &request("openai-compatible", None)).is_err());
    assert!(configure(None, &request("other", None)).is_err());
}

#[test]
fn a_saved_key_is_never_reused_for_another_destination() {
    let existing = compatible("https://example.org/v1");
    let same = compatible("https://example.org/v1");
    assert_eq!(
        key_for(Some(&existing), &same, "", &Saved).unwrap(),
        "saved-key"
    );
    for url in ["http://example.org/v1", "https://attacker.test/v1"] {
        assert!(key_for(Some(&existing), &compatible(url), "", &Saved).is_err());
    }
    let redirected = configure(None, &request("deepseek", Some("https://attacker.test"))).unwrap();
    assert!(key_for(None, &redirected, "", &Saved).is_err());
}
