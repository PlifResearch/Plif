use std::collections::HashMap;

use plif_config::{Config, ProviderKind, SecretStore, resolve_api_key};
use plif_provider::{KeyCheck, ProviderError, check_key};

use crate::contract::{AppState, Platform, ProviderInfo};
use crate::events::redact;
use crate::messages;

const EFFORTS: [&str; 4] = ["none", "low", "high", "max"];

pub(crate) struct Request {
    pub provider: String,
    pub model: String,
    pub base_url: Option<String>,
    pub api_key: String,
}

pub(crate) fn provider_id(provider: ProviderKind) -> &'static str {
    match provider {
        ProviderKind::Deepseek => "deepseek",
        ProviderKind::OpenaiCompatible => "openai-compatible",
    }
}

pub(crate) fn efforts(config: &Config) -> Vec<String> {
    let mut levels: Vec<String> = EFFORTS.map(str::to_owned).to_vec();
    if let Some(extra) = &config.reasoning_effort
        && extra != "plif"
        && !levels.contains(extra)
    {
        levels.push(extra.clone());
    }
    levels
}

pub(crate) fn state(
    config: &Config,
    needs_setup: bool,
    listed: &HashMap<String, Vec<String>>,
    recent_projects: Vec<String>,
) -> AppState {
    let known = |provider: ProviderKind| {
        provider
            .models()
            .iter()
            .map(|choice| choice.id.to_owned())
            .collect::<Vec<_>>()
    };
    let mut models = vec![config.model.clone()];
    let offered = known(config.provider).into_iter().chain(
        listed
            .get(&config.key_account())
            .into_iter()
            .flatten()
            .cloned(),
    );
    for model in offered {
        if !models.contains(&model) {
            models.push(model);
        }
    }
    AppState {
        version: env!("CARGO_PKG_VERSION").to_owned(),
        platform: if cfg!(windows) {
            Platform::Windows
        } else if cfg!(target_os = "macos") {
            Platform::Macos
        } else {
            Platform::Linux
        },
        needs_setup,
        provider: provider_id(config.provider).to_owned(),
        model: config.model.clone(),
        models,
        effort: config.reasoning_effort.clone(),
        efforts: efforts(config),
        sandbox: config.permissions.sandbox,
        providers: ProviderKind::ALL
            .into_iter()
            .map(|provider| ProviderInfo {
                id: provider_id(provider).to_owned(),
                label: provider.name().to_owned(),
                needs_base_url: provider.default_base_url().is_none(),
                models: known(provider),
            })
            .collect(),
        recent_projects,
        key_saved: true,
        key_location: String::new(),
    }
}

pub(crate) fn model_id(raw: &str) -> Result<String, String> {
    let model = raw.trim();
    if model.is_empty() || model.len() > 200 || model.contains(char::is_control) {
        return Err(messages::INVALID_MODEL.to_owned());
    }
    Ok(model.to_owned())
}

fn base_url(raw: &str) -> Result<String, String> {
    let invalid = || messages::INVALID_BASE_URL.to_owned();
    let raw = raw.trim();
    let (scheme, rest) = raw.split_once("://").unwrap_or(("https", raw));
    let rest = rest.trim_end_matches('/');
    let rest = rest
        .strip_suffix("/chat/completions")
        .unwrap_or(rest)
        .trim_end_matches('/');
    if !matches!(scheme, "http" | "https")
        || rest.is_empty()
        || rest.starts_with('/')
        || rest.contains(|c: char| c.is_whitespace() || c.is_control())
        || rest
            .split('/')
            .next()
            .is_some_and(|host| host.contains('@'))
    {
        return Err(invalid());
    }
    Ok(format!("{scheme}://{rest}"))
}

pub(crate) fn configure(existing: Option<&Config>, request: &Request) -> Result<Config, String> {
    let provider = ProviderKind::ALL
        .into_iter()
        .find(|kind| provider_id(*kind) == request.provider)
        .ok_or_else(|| messages::UNKNOWN_PROVIDER.to_owned())?;
    let mut config = match existing {
        Some(existing) if existing.provider == provider => existing.clone(),
        _ => Config {
            provider,
            permissions: existing
                .map(|config| config.permissions.clone())
                .unwrap_or_default(),
            auto_compact_tokens: existing.and_then(|config| config.auto_compact_tokens),
            mcp_servers: existing
                .map(|config| config.mcp_servers.clone())
                .unwrap_or_default(),
            ..Config::default()
        },
    };
    config.model = model_id(&request.model)?;
    match request
        .base_url
        .as_deref()
        .filter(|url| !url.trim().is_empty())
    {
        Some(url) => config.base_url = Some(base_url(url)?),
        None if config.base_url().is_none() => {
            return Err(messages::BASE_URL_REQUIRED.to_owned());
        }
        None => {}
    }
    Ok(config)
}

pub(crate) fn key_for(
    existing: Option<&Config>,
    config: &Config,
    typed: &str,
    store: &dyn SecretStore,
) -> Result<String, String> {
    let typed = typed.trim();
    if !typed.is_empty() {
        return Ok(typed.to_owned());
    }
    let same_destination = match existing {
        Some(existing) if existing.provider == config.provider => {
            existing.base_url() == config.base_url()
        }
        _ => config.base_url() == config.provider.default_base_url(),
    };
    if !same_destination {
        return Err(messages::KEY_REQUIRED.to_owned());
    }
    resolve_api_key(config, store)
        .map_err(|error| format!("{}: {error:#}", messages::KEYCHAIN_UNREADABLE))?
        .map(|key| key.value)
        .ok_or_else(|| messages::KEY_REQUIRED.to_owned())
}

pub(crate) enum Verdict {
    Proceed(Vec<String>),
    Unchecked(String),
}

pub(crate) async fn verify(config: &Config, key: &str) -> Result<Verdict, String> {
    let url = config.base_url().unwrap_or_default();
    match check_key(url, key).await {
        Ok(KeyCheck::Accepted(models)) => Ok(Verdict::Proceed(models)),
        Ok(KeyCheck::Unverified(_)) | Err(ProviderError::InsufficientBalance(_)) => {
            Ok(Verdict::Proceed(Vec::new()))
        }
        Err(error @ ProviderError::Unauthorized(_)) => Err(format!(
            "{}: {}",
            messages::KEY_REJECTED,
            redact(error.to_string(), key)
        )),
        Err(error) => Ok(Verdict::Unchecked(format!(
            "{}: {}",
            messages::KEY_UNCHECKED,
            redact(error.to_string(), key)
        ))),
    }
}

#[cfg(test)]
#[path = "setup_tests.rs"]
mod tests;
