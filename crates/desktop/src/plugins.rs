use std::path::Path;

use plif_config::{Config, McpServer, PlifHome};

use crate::contract::{PluginList, ServerInfo, SkillInfo};

pub(crate) fn skills(home: &PlifHome) -> Vec<SkillInfo> {
    home.skills()
        .unwrap_or_default()
        .into_iter()
        .map(|skill| SkillInfo {
            id: skill.id,
            name: skill.name,
            description: skill.description,
        })
        .collect()
}

pub(crate) fn list(home: &PlifHome, config: &Config) -> PluginList {
    PluginList {
        skills: skills(home),
        servers: config
            .mcp_servers
            .iter()
            .map(|(name, server)| ServerInfo {
                name: name.clone(),
                enabled: true,
                detail: detail(server),
            })
            .collect(),
    }
}

fn detail(server: &McpServer) -> Option<String> {
    match server {
        McpServer::Stdio { command, .. } => Path::new(command)
            .file_name()
            .map(|name| name.to_string_lossy().into_owned()),
        McpServer::Http { url, .. } => {
            let (scheme, rest) = url.split_once("://")?;
            let authority = rest.split(['/', '?', '#']).next()?;
            let host = authority.rsplit('@').next()?;
            Some(format!("{scheme}://{host}"))
        }
    }
}

#[cfg(test)]
#[path = "plugins_tests.rs"]
mod tests;
