mod danger;
mod hook;
mod rules;
mod shell;

use std::collections::HashSet;
use std::path::{Path, PathBuf};

use plif_config::Permissions;
use plif_protocol::ToolCall;
use tokio_util::sync::CancellationToken;

use crate::refusal::Block;
pub(crate) use danger::{Enclosure, moved};
use danger::{Ground, Risk};
use rules::{argument, secret_url};

#[derive(Debug, PartialEq, Eq)]
pub(super) enum Decision {
    Allow,
    // allowed by name, so it runs outside the guard
    Free,
    Ask(Risk),
    Deny(Block),
    Pass,
}

pub(super) struct Auto {
    pub settings: Permissions,
    ground: Ground,
    approved: HashSet<String>,
    consecutive: u8,
    total: u8,
}

impl Auto {
    pub fn new(cwd: &Path, settings: Permissions) -> Self {
        let ground = Ground {
            cwd: cwd.to_owned(),
            home: std::env::home_dir(),
            temp: std::env::temp_dir(),
            ..Ground::default()
        };
        Self {
            settings,
            ground,
            approved: HashSet::new(),
            consecutive: 0,
            total: 0,
        }
    }

    pub fn places(&mut self, plif_home: PathBuf, session_dir: PathBuf) {
        self.ground.plif_home = Some(plif_home);
        self.ground.session_dir = Some(session_dir);
    }

    pub fn keep_agent_to(&mut self, enclosure: Option<Enclosure>) {
        self.ground.agent = true;
        self.ground.enclosure = enclosure;
    }

    pub fn out_of_bounds(&self, call: &ToolCall) -> Option<&'static str> {
        (self.ground.agent && call.name == "bash")
            .then(|| danger::command(&self.ground, &argument(call, "command")).bounds)
            .flatten()
    }

    pub fn created(&mut self, path: &Path) {
        self.ground.created.insert(path.to_owned());
        // (HotFix) | fixing the \\?\ paths on Windows.
        self.ground.created.extend(dunce::canonicalize(path).ok());
    }

    pub fn remember(&mut self, call: &ToolCall) {
        self.approved.insert(approval_key(call));
    }

    pub fn record(&mut self, denied: bool) -> bool {
        if denied {
            self.consecutive += 1;
            self.total += 1;
        } else {
            self.consecutive = 0;
        }
        self.consecutive >= 3 || self.total >= 20
    }

    pub fn reset_blocks(&mut self) {
        self.consecutive = 0;
        self.total = 0;
    }

    pub async fn rules(
        &self,
        call: &ToolCall,
        hidden: &[String],
        cancel: &CancellationToken,
    ) -> Decision {
        let name = call.name.as_str();
        let analysis = if name == "bash" {
            danger::command(&self.ground, &argument(call, "command"))
        } else {
            danger::Analysis {
                risk: danger::files(&self.ground, name, &call.arguments),
                secret: name == "webfetch" && secret_url(&argument(call, "url")),
                ..danger::Analysis::default()
            }
        };
        let cwd = &self.ground.cwd;
        let targets = rules::targets(cwd, call);
        let cfg = &self.settings;
        let mut spelled = rules::targets(cwd, call);
        if let Some(target) = spelled.first_mut() {
            target.spellings.extend(analysis.commands);
        }
        if let Some(enclosure) = &self.ground.enclosure {
            for target in &mut spelled {
                for project in &enclosure.project {
                    target.also_under(&enclosure.copy, project);
                }
            }
        }
        if let Some(rule) = rules::matching_rule(&cfg.deny, name, &spelled) {
            return Decision::Deny(Block::Rule(rule.to_owned()));
        }
        if analysis.secret {
            return Decision::Deny(Block::SecretExport);
        }
        let mut ask = rules::matching_rule(&cfg.ask, name, &spelled)
            .map(|rule| format!("The ask rule {rule} covers this call"));
        let mut allow = rules::every_target_is_allowed(&cfg.allow, name, &targets);
        for command in &cfg.pre_tool_use {
            let command = self.hook_of_the_project(command);
            match hook::run(&command, cwd, call, hidden, cancel).await {
                Decision::Deny(reason) => return Decision::Deny(reason),
                Decision::Allow => allow = true,
                Decision::Ask(hook) => {
                    ask.get_or_insert(hook.line);
                }
                Decision::Free | Decision::Pass => {}
            }
        }
        if let Some(source) = ask {
            return Decision::Ask(Risk {
                line: format!("{source}. Paused because it asks every time."),
                repeatable: false,
            });
        }
        if allow || self.approved.contains(&approval_key(call)) {
            return Decision::Free;
        }
        analysis.risk.map_or(Decision::Allow, Decision::Ask)
    }
}

impl Auto {
    fn hook_of_the_project(&self, command: &[String]) -> Vec<String> {
        let Some(enclosure) = &self.ground.enclosure else {
            return command.to_vec();
        };
        command
            .iter()
            .map(|part| {
                let there = enclosure.project_cwd.join(part);
                if part.contains('/') && Path::new(part).is_relative() && there.is_file() {
                    there.to_string_lossy().into_owned()
                } else {
                    part.clone()
                }
            })
            .collect()
    }

    pub fn merging(&self, paths: &[PathBuf]) -> Decision {
        let calls: Vec<ToolCall> = paths
            .iter()
            .flat_map(|path| {
                ["write", "update"].map(|name| ToolCall {
                    id: String::new(),
                    name: name.to_owned(),
                    arguments: serde_json::json!({ "path": path }).to_string(),
                })
            })
            .collect();
        let rule = |rules: &[String]| {
            calls.iter().find_map(|call| {
                let targets = rules::targets(&self.ground.cwd, call);
                [call.name.as_str(), "apply_patch"]
                    .iter()
                    .find_map(|name| rules::matching_rule(rules, name, &targets))
                    .map(str::to_owned)
            })
        };
        if let Some(rule) = rule(&self.settings.deny) {
            return Decision::Deny(Block::Rule(rule));
        }
        if let Some(rule) = rule(&self.settings.ask) {
            return Decision::Ask(Risk {
                line: format!(
                    "The ask rule {rule} covers a file of this merge. Paused because it asks every time."
                ),
                repeatable: false,
            });
        }
        calls
            .iter()
            .find_map(|call| danger::files(&self.ground, &call.name, &call.arguments))
            .map_or(Decision::Pass, Decision::Ask)
    }
}

pub(crate) fn holds_secrets(path: &str) -> bool {
    danger::secret_file(path)
}

fn approval_key(call: &ToolCall) -> String {
    let what = match call.name.as_str() {
        "bash" => argument(call, "command").trim().to_owned(),
        name => plif_tools::Toolset::call_paths(name, &call.arguments).join("\n"),
    };
    format!("{}\n{what}", call.name)
}

#[cfg(test)]
#[path = "auto_tests.rs"]
mod tests;
