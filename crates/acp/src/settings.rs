use std::collections::{BTreeMap, HashSet};
use std::path::{Path, PathBuf};

use agent_client_protocol::v1::schema as acp;
use agent_client_protocol::{Error, Result};
use plif_config::{ApiKey, Config, FallbackStore, McpServer, PlifHome, resolve_api_key};
use plif_core::SessionConfig;
use plif_protocol::Permission;
use plif_provider::Client;
use tokio::sync::oneshot;
use url::Url;

use crate::{internal, invalid};

const MODES: [(Permission, &str, &str); 4] = [
    (Permission::ReadOnly, "read-only", "Read Only"),
    (Permission::Plan, "plan", "Plan"),
    (Permission::Auto, "auto", "Auto"),
    (Permission::Bypass, "bypass", "Bypass"),
];

pub(crate) struct Defaults {
    pub persist_sessions: bool,
    pub home: PlifHome,
    pub permission: Permission,
    pub model: Option<String>,
}

impl Defaults {
    pub fn config(&self) -> Result<Config> {
        Ok(self
            .home
            .load_config()
            .map_err(internal)?
            .unwrap_or_default())
    }

    pub fn settings(&self, config: &Config) -> Settings {
        let model = self.model.clone().unwrap_or_else(|| config.model.clone());
        let mut models = vec![model.clone()];
        for choice in config.provider.models() {
            if choice.id != model {
                models.push(choice.id.to_owned());
            }
        }
        Settings {
            max_mode: self.permission,
            mode: self.permission,
            model,
            models,
            effort: config.reasoning_effort.clone(),
        }
    }
}

#[derive(Clone)]
pub(crate) struct Settings {
    pub mode: Permission,
    max_mode: Permission,
    pub model: String,
    models: Vec<String>,
    pub effort: Option<String>,
}

impl Settings {
    pub fn mode_id(&self) -> &'static str {
        match self.mode {
            Permission::ReadOnly => "read-only",
            Permission::Auto => "auto",
            Permission::Plan => "plan",
            Permission::Bypass => "bypass",
        }
    }

    fn modes(&self) -> impl Iterator<Item = (Permission, &'static str, &'static str)> {
        MODES.into_iter().filter(|(m, _, _)| match self.max_mode {
            Permission::Bypass => true,
            Permission::ReadOnly => *m == Permission::ReadOnly,
            _ => *m != Permission::Bypass,
        })
    }

    pub fn mode_state(&self) -> acp::SessionModeState {
        acp::SessionModeState::new(
            self.mode_id(),
            self.modes()
                .map(|(_, id, name)| acp::SessionMode::new(id, name))
                .collect(),
        )
    }

    fn efforts(&self) -> Vec<&str> {
        let mut levels = vec!["default", "none", "low", "high", "max", "plif"];
        if let Some(extra) = self.effort.as_deref()
            && !levels.contains(&extra)
        {
            levels.push(extra);
        }
        levels
    }

    pub fn options(&self) -> Vec<acp::SessionConfigOption> {
        use acp::{
            SessionConfigOption as Option, SessionConfigOptionCategory as Category,
            SessionConfigSelectOption as Choice, SessionConfigSelectOptions::Ungrouped,
        };
        vec![
            Option::select(
                "mode",
                "Permissions",
                self.mode_id(),
                Ungrouped(
                    self.modes()
                        .map(|(_, id, name)| Choice::new(id, name))
                        .collect(),
                ),
            )
            .category(Category::Mode),
            Option::select(
                "model",
                "Model",
                self.model.clone(),
                Ungrouped(
                    self.models
                        .iter()
                        .map(|id| Choice::new(id.clone(), id))
                        .collect(),
                ),
            )
            .category(Category::Model),
            Option::select(
                "effort",
                "Reasoning effort",
                self.effort.as_deref().unwrap_or("default").to_owned(),
                Ungrouped(
                    self.efforts()
                        .into_iter()
                        .map(|id| Choice::new(id.to_owned(), id))
                        .collect(),
                ),
            )
            .category(Category::ThoughtLevel),
        ]
    }

    pub fn set(&mut self, key: &str, value: &str) -> Result<()> {
        match key {
            "mode" => {
                let mode = self
                    .modes()
                    .find(|(_, id, _)| *id == value)
                    .ok_or_else(|| invalid("Unknown or unavailable permission mode"))?
                    .0;
                self.mode = mode;
            }
            "model" if self.models.iter().any(|id| id == value) => self.model = value.to_owned(),
            "effort" if self.efforts().contains(&value) => {
                self.effort = (value != "default").then(|| value.to_owned());
            }
            _ => return Err(invalid("Invalid configuration option or value")),
        }
        Ok(())
    }

    pub fn initial(&mut self, entries: Vec<acp::InitialSessionConfigOption>) -> Result<()> {
        let mut seen = HashSet::new();
        for entry in entries {
            let id = entry.config_id.to_string();
            if !seen.insert(id.clone()) {
                return Err(invalid("Duplicate configId"));
            }
            if let acp::SessionConfigOptionValue::ValueId { value } = entry.value {
                // ACP requires choices that no longer exist to be ignored
                let _ = self.set(&id, &value.to_string());
            }
        }
        Ok(())
    }

    pub fn commands(&self) -> acp::SessionUpdate {
        let mut commands = vec![
            acp::AvailableCommand::new("compact", "Summarize the conversation"),
            acp::AvailableCommand::new("goal", "Keep working until the goal is verified"),
        ];
        if self.max_mode != Permission::ReadOnly {
            commands.push(acp::AvailableCommand::new(
                "plan",
                "Prepare a plan for review",
            ));
        }
        if matches!(self.mode, Permission::Auto | Permission::Bypass) {
            commands.push(acp::AvailableCommand::new(
                "ultrareview",
                "Review the project and save a report",
            ));
        }
        acp::SessionUpdate::AvailableCommandsUpdate(acp::AvailableCommandsUpdate::new(commands))
    }
}

pub(crate) fn directory(path: &Path, extra: &[PathBuf]) -> Result<PathBuf> {
    if !extra.is_empty() || !path.is_absolute() || !path.is_dir() {
        return Err(invalid("Expected one absolute, existing project directory"));
    }
    dunce::canonicalize(path).map_err(|_| invalid("Cannot open project directory"))
}

pub(crate) fn instructions(prompt: Option<acp::SystemPrompt>) -> Result<Option<String>> {
    let Some(prompt) = prompt else {
        return Ok(None);
    };
    if prompt.mode != acp::SystemPromptMode::Append || prompt.content.is_empty() {
        return Err(invalid("systemPrompt requires append mode and text"));
    }
    let mut parts = Vec::new();
    for part in prompt.content {
        let acp::ContentBlock::Text(text) = part else {
            return Err(invalid("systemPrompt accepts only text"));
        };
        parts.push(text.text);
    }
    Ok(Some(parts.join("\n")))
}

pub(crate) fn servers(list: Vec<acp::McpServer>) -> Result<BTreeMap<String, McpServer>> {
    let mut servers = BTreeMap::new();
    for item in list {
        let (name, server) = match item {
            acp::McpServer::Stdio(s) => {
                let command = s
                    .command
                    .into_os_string()
                    .into_string()
                    .map_err(|_| invalid("Invalid MCP command"))?;
                if command.trim().is_empty() {
                    return Err(invalid("Empty MCP command"));
                }
                (
                    s.name,
                    McpServer::Stdio {
                        command,
                        args: s.args,
                        cwd: None,
                        env: s.env.into_iter().map(|v| (v.name, v.value)).collect(),
                    },
                )
            }
            acp::McpServer::Http(s) => {
                if !Url::parse(&s.url)
                    .is_ok_and(|u| matches!(u.scheme(), "http" | "https") && u.has_host())
                {
                    return Err(invalid("Invalid HTTP MCP URL"));
                }
                (
                    s.name,
                    McpServer::Http {
                        url: s.url,
                        bearer_token_env: None,
                        headers: s.headers.into_iter().map(|h| (h.name, h.value)).collect(),
                    },
                )
            }
            _ => return Err(invalid("Unsupported MCP transport")),
        };
        if name.trim().is_empty() || servers.insert(name, server).is_some() {
            return Err(invalid("MCP names must be nonempty and unique"));
        }
    }
    Ok(servers)
}

pub(crate) async fn find_key(config: &Config) -> Result<Option<ApiKey>> {
    let config = config.clone();
    let (answer, found) = oneshot::channel();
    std::thread::spawn(move || {
        let found = PlifHome::locate()
            .and_then(|home| resolve_api_key(&config, &FallbackStore::system(&home)));
        let _ = answer.send(found);
    });
    found.await.map_err(internal)?.map_err(internal)
}

pub(crate) async fn api_key(config: &Config) -> Result<String> {
    find_key(config).await?
        .map(|key| key.value)
        .ok_or_else(|| Error::auth_required().data(serde_json::json!({
            "message": format!("Run plif in a terminal to configure {} and retry.", config.provider.name())
        })))
}

pub(crate) struct Engine {
    pub home: PlifHome,
    pub config: Config,
    pub cwd: PathBuf,
    pub instructions: Option<String>,
}

impl Engine {
    pub async fn prepare(&self, settings: &Settings) -> Result<SessionConfig> {
        let mut user_instructions = self.home.instructions().map_err(internal)?;
        if let Some(append) = &self.instructions {
            user_instructions
                .get_or_insert_with(String::new)
                .push_str(&format!("\n\n# ACP client instructions\n{append}"));
        }
        let config = &self.config;
        let mut provider = config
            .provider_config(api_key(config).await?, &settings.model)
            .map_err(internal)?;
        provider.reasoning_effort.clone_from(&settings.effort);
        Ok(SessionConfig {
            client: Client::new(provider).map_err(internal)?,
            cwd: self.cwd.clone(),
            home: self.home.clone(),
            user_instructions,
            vision: config.vision_for(&settings.model),
            hidden_env: config.hidden_env(),
            auto_compact_tokens: config.auto_compact_tokens,
            mcp_servers: config.mcp_servers.clone(),
            permissions: config.permissions.clone(),
            permission: settings.mode,
            interactive: true,
        })
    }
}
