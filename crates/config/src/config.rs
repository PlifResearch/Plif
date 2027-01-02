use std::collections::BTreeMap;
use std::io::Write;
use std::path::{Path, PathBuf};

use anyhow::{Context, Result};
use plif_provider::ProviderConfig;
use serde::{Deserialize, Serialize};

use crate::provider::ProviderKind;

#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(default, deny_unknown_fields)]
pub struct Permissions {
    pub deny: Vec<String>,
    pub ask: Vec<String>,
    pub allow: Vec<String>,
    pub pre_tool_use: Vec<Vec<String>>,
    pub allowed_domains: Vec<String>,
    pub sandbox: bool,
    pub sandbox_runtime: Option<PathBuf>,
    pub guard: Option<bool>,
    pub project_recap: Option<String>,
}

impl Permissions {
    fn is_empty(&self) -> bool {
        self == &Self::default()
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(default, deny_unknown_fields)]
pub struct Workflows {
    pub parallel_agents: usize,
    pub max_agents: usize,
}

impl Default for Workflows {
    fn default() -> Self {
        Self {
            parallel_agents: 3,
            max_agents: 16,
        }
    }
}

impl Workflows {
    pub fn at_once(self) -> usize {
        self.parallel_agents.clamp(1, 16)
    }

    pub fn in_total(self) -> usize {
        self.max_agents.clamp(1, 64)
    }

    fn is_default(&self) -> bool {
        self == &Self::default()
    }
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(untagged, deny_unknown_fields)]
pub enum McpServer {
    Stdio {
        command: String,
        #[serde(default)]
        args: Vec<String>,
        #[serde(default)]
        env: BTreeMap<String, String>,
        cwd: Option<PathBuf>,
    },
    Http {
        url: String,
        bearer_token_env: Option<String>,
        #[serde(default)]
        headers: BTreeMap<String, String>,
    },
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(default, deny_unknown_fields)]
pub struct Config {
    pub provider: ProviderKind,
    pub model: String,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub base_url: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub api_key_env: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub reasoning_effort: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub max_reasoning_effort: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub max_output_tokens: Option<u32>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub vision: Option<bool>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub auto_compact_tokens: Option<u64>,
    #[serde(skip_serializing_if = "Workflows::is_default")]
    pub workflows: Workflows,
    #[serde(skip_serializing_if = "BTreeMap::is_empty")]
    pub mcp_servers: BTreeMap<String, McpServer>,
    #[serde(skip_serializing_if = "Permissions::is_empty")]
    pub permissions: Permissions,
}

impl Default for Config {
    fn default() -> Self {
        Self {
            provider: ProviderKind::Deepseek,
            model: "deepseek-flash".to_owned(),
            base_url: None,
            api_key_env: None,
            reasoning_effort: None,
            max_reasoning_effort: None,
            max_output_tokens: None,
            vision: None,
            auto_compact_tokens: None,
            workflows: Workflows::default(),
            mcp_servers: BTreeMap::new(),
            permissions: Permissions::default(),
        }
    }
}

impl Config {
    pub fn base_url(&self) -> Option<&str> {
        self.base_url
            .as_deref()
            .filter(|url| !url.trim().is_empty())
            .or_else(|| self.provider.default_base_url())
    }

    pub fn key_env(&self) -> Option<&str> {
        self.api_key_env
            .as_deref()
            .filter(|name| !name.trim().is_empty())
            .or_else(|| self.provider.key_env())
    }

    pub fn vision_for(&self, model: &str) -> bool {
        self.vision
            .unwrap_or_else(|| self.provider.sees_images(model))
    }

    pub fn provider_config(&self, api_key: String, model: &str) -> Result<ProviderConfig> {
        let base_url = self.base_url().context(
            "base_url is required for an OpenAI-compatible provider in ~/.plif/config.toml",
        )?;
        Ok(ProviderConfig {
            base_url: base_url.to_owned(),
            api_key,
            model: model.to_owned(),
            reasoning_effort: self.reasoning_effort.clone(),
            strongest_effort: self.max_reasoning_effort.clone(),
            max_output_tokens: self.max_output_tokens,
        })
    }

    pub fn hidden_env(&self) -> Vec<String> {
        let mut hidden: Vec<_> = ProviderKind::ALL
            .iter()
            .filter_map(|provider| provider.key_env())
            .chain(self.key_env())
            .map(str::to_owned)
            .collect();
        for server in self.mcp_servers.values() {
            if let McpServer::Http {
                bearer_token_env: Some(name),
                ..
            } = server
            {
                hidden.push(name.clone());
            }
        }
        hidden
    }

    pub fn key_account(&self) -> String {
        match self.provider {
            ProviderKind::Deepseek => "deepseek".to_owned(),
            ProviderKind::OpenaiCompatible => {
                let host = self.base_url().map(host_of).unwrap_or_default();
                format!("openai-compatible@{host}")
            }
        }
    }
}

fn host_of(url: &str) -> &str {
    let without_scheme = url.split_once("://").map_or(url, |(_, rest)| rest);
    without_scheme
        .split(['/', '?', '#'])
        .next()
        .unwrap_or_default()
}

#[derive(Debug, Clone)]
pub struct PlifHome {
    pub(crate) root: PathBuf,
}

impl PlifHome {
    pub fn locate() -> Result<Self> {
        let home = std::env::home_dir().context("cannot find the home directory")?;
        let plif = Self::at(home.join(".plif"));
        plif.install_built_in_skills()?;
        Ok(plif)
    }

    pub fn at(root: PathBuf) -> Self {
        Self { root }
    }

    pub fn root(&self) -> &Path {
        &self.root
    }

    pub fn config_path(&self) -> PathBuf {
        self.root.join("config.toml")
    }

    pub fn keys_path(&self) -> PathBuf {
        self.root.join("keys.toml")
    }

    pub fn preferences_path(&self) -> PathBuf {
        self.root.join("desktop.json")
    }

    pub fn load_config(&self) -> Result<Option<Config>> {
        let path = self.config_path();
        match read_optional(&path)? {
            Some(text) => toml::from_str(&text)
                .map(Some)
                .with_context(|| format!("invalid {}", path.display())),
            None => Ok(None),
        }
    }

    pub fn save_config(&self, config: &Config) -> Result<()> {
        std::fs::create_dir_all(&self.root)
            .with_context(|| format!("cannot create {}", self.root.display()))?;
        let text = toml::to_string(config).context("cannot serialize the configuration")?;
        let path = self.config_path();
        let path = std::fs::canonicalize(&path).unwrap_or(path);
        let mut file = tempfile::NamedTempFile::new_in(path.parent().unwrap_or(&self.root))
            .with_context(|| format!("cannot write {}", path.display()))?;
        file.write_all(text.as_bytes())
            .and_then(|()| file.as_file().sync_all())
            .with_context(|| format!("cannot write {}", path.display()))?;
        file.persist(&path)
            .with_context(|| format!("cannot write {}", path.display()))?;
        Ok(())
    }

    pub fn save_plan(&self, markdown: &str) -> Result<PathBuf> {
        let dir = self.root.join("plans");
        std::fs::create_dir_all(&dir)?;
        let mut plan = tempfile::Builder::new()
            .prefix("plan-")
            .suffix(".md")
            .tempfile_in(dir)?;
        plan.write_all(markdown.as_bytes())?;
        plan.as_file().sync_all()?;
        Ok(plan.keep()?.1)
    }

    pub fn instructions(&self) -> Result<Option<String>> {
        read_optional(&self.root.join("plif.md"))
    }
}

fn read_optional(path: &Path) -> Result<Option<String>> {
    match std::fs::read_to_string(path) {
        Ok(text) => Ok(Some(text)),
        Err(error) if error.kind() == std::io::ErrorKind::NotFound => Ok(None),
        Err(error) => Err(error).with_context(|| format!("cannot read {}", path.display())),
    }
}

#[cfg(test)]
#[path = "config_tests.rs"]
mod tests;
