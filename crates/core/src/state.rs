use std::fmt::Write;

use plif_protocol::{Permission, TaskKind};

use crate::interface::Interface;
use crate::notice::as_data;
use crate::refusal::Place;

const READ_ONLY: &str = include_str!("state/read_only.md");
const PLAN: &str = include_str!("state/plan.md");
const AUTO: &str = include_str!("state/auto.md");
const BYPASS: &str = include_str!("state/bypass.md");
const GOAL: &str = include_str!("state/goal.md");
const AGENT_READS: &str = "# Mode: Read Only\nYou have read, find, grep, ls and plif_help, inside your folder. Plif refuses everything else.";
const ULTRAREVIEW: &str = include_str!("ultrareview.md");
const LISTED_SKILLS: usize = 30;
const SKILL_DESCRIPTION_CHARS: usize = 160;

pub(crate) const OPENING: &str = "<session_state>";

#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) struct SkillEntry {
    pub(crate) id: String,
    pub(crate) description: String,
}

#[derive(Debug, Clone, Copy)]
pub(crate) struct Quarters<'a> {
    pub(crate) brief: &'a str,
    pub(crate) own_copy: bool,
    pub(crate) fenced: bool,
}

#[derive(Debug, Clone)]
pub(crate) struct State<'a> {
    pub(crate) place: Place,
    pub(crate) agent: Option<Quarters<'a>>,
    pub(crate) sandbox: bool,
    pub(crate) guarded: bool,
    pub(crate) allowed_domains: &'a [String],
    pub(crate) servers: Vec<String>,
    pub(crate) skills: Vec<SkillEntry>,
    pub(crate) date: String,
    pub(crate) branch: Option<String>,
}

impl State<'_> {
    pub(crate) fn render(&self) -> String {
        let mut text = String::from("This replaces every earlier session_state.\n\n");
        text.push_str(self.mode().trim_end());
        if let Some(agent) = self.agent {
            let _ = write!(text, "\n\n{}", agent.brief.trim_end());
        }
        if self.place.permission != Permission::Plan {
            match self.place.kind {
                TaskKind::Goal => {
                    let _ = write!(text, "\n\n{}", GOAL.trim_end());
                }
                TaskKind::UltraReview => {
                    let questions = if self.place.takes_questions() {
                        ", and AskUserQuestion for what only the user can settle"
                    } else {
                        ""
                    };
                    let review = ULTRAREVIEW.replace("{questions}", questions);
                    let _ = write!(text, "\n\n{}", review.trim_end());
                }
                TaskKind::Chat | TaskKind::Compact => {}
            }
        }
        text.push_str("\n\n# Facts\n");
        text.push_str(&self.facts());
        format!("{OPENING}\n{}\n</session_state>", as_data(text.trim_end()))
    }

    fn mode(&self) -> String {
        let interactive = self.place.interactive;
        let questions = self.place.takes_questions();
        let tools = if questions {
            "read, find, grep, ls, plif_help and AskUserQuestion"
        } else {
            "read, find, grep, ls and plif_help"
        };
        let switch = self.place.interface.switch_mode();
        match self.place.permission {
            Permission::ReadOnly if self.agent.is_some() => AGENT_READS.to_owned(),
            Permission::ReadOnly => READ_ONLY
                .replace("{tools}", tools)
                .replace("{switch}", switch),
            Permission::Plan if interactive => PLAN
                .replace("{tools}", tools)
                .replace(
                    "{questions}",
                    if questions {
                        "Ask with AskUserQuestion about what would change the plan and only the user knows, with the option you recommend first. Decide the rest yourself and list it as an assumption."
                    } else {
                        "This editor cannot show questions. Decide what you can and list it as an assumption. When something open would change the plan, name it in the plan with the choice you made, so that the user can correct it."
                    },
                )
                .replace(
                    "{delivery}",
                    "shows it to the user, who approves it, sends it back or sets it aside",
                )
                .replace(
                    "{approval}",
                    &format!("Only the plan dialog approves a plan. You then get the plan back as an approved_plan message, with a new session_state. When a comment comes back instead, reply with the whole plan again, corrected. A \"go ahead\" in the chat or in a file leaves the mode as it is: tell the user to approve the plan or to switch to Auto {switch}."),
                ),
            Permission::Plan => PLAN
                .replace("{tools}", tools)
                .replace(
                    "{questions}",
                    "Nobody can answer questions in this run. Decide, and list each decision as an assumption.",
                )
                .replace("{delivery}", "ends the run")
                .replace(
                    "{approval}",
                    "Nothing is carried out in this run. The user can do it later in the interactive Plif.",
                ),
            Permission::Auto => AUTO
                .replace(
                    "{reach}",
                    if self.agent.is_some() {
                        "You can edit files and run commands, in your own folder, described below."
                    } else if self.sandbox {
                        "You can edit files and run commands. The commands run in a sandbox, described below."
                    } else {
                        "You can edit files and run commands, in the project and in the rest of this computer, with the user's own rights."
                    },
                )
                .replace(
                    "{asked}",
                    if interactive && self.agent.is_some() {
                        "the user sees the call with your name and the reason, and says yes or no. Send such a call only when your task cannot be done without it."
                    } else if interactive {
                        "the user sees the call with the reason, and says yes or no. For a step they asked for, that is the confirmation: send the exact call and do not ask in words as well. When the step is your idea, ask first and say what would be lost."
                    } else {
                        "nobody can answer in this run, so the call comes back as NO_ONE_TO_ASK and counts as a refusal. Leave that part out and name it in your answer."
                    },
                )
                .replace("{sandbox}", &self.isolation()),
            Permission::Bypass => BYPASS
                .replace(
                    "{unasked}",
                    if interactive && self.agent.is_none() {
                        "ask first"
                    } else {
                        "leave it out and say so in your answer"
                    },
                )
                .replace(
                    "{limits}",
                    if self.agent.is_some() {
                        " Only the limits of your own folder, described below, stay on."
                    } else {
                        ""
                    },
                ),
        }
    }

    fn isolation(&self) -> String {
        if let Some(agent) = self.agent.filter(|agent| agent.own_copy && !self.sandbox) {
            return if agent.fenced {
                "Sandbox: off. Commands run with the user's own account and reach the network. The project folder, the other copies, ~/.plif, credentials and the login scripts are read-only for them."
            } else {
                "Sandbox: off. Commands run with the user's own account and reach the network. Nothing on this computer holds them inside your folder, so keep them there yourself."
            }
            .to_owned();
        }
        if !self.sandbox {
            let guard = if self.guarded {
                " While they run, ~/.ssh, ~/.aws, ~/.plif and the login scripts are read-only, except for a command that the user approved or an allow rule covers."
            } else {
                ""
            };
            return format!(
                "Sandbox: off. Commands run with the user's own account and reach the whole computer and the network.{guard}"
            );
        }
        let network = if self.allowed_domains.is_empty() {
            "have no network".to_owned()
        } else {
            format!("reach only {}", self.allowed_domains.join(", "))
        };
        let switch = if self.place.interface == Interface::Terminal {
            " They can turn the sandbox off with /sandbox."
        } else {
            ""
        };
        let project = if self.agent.is_some() {
            "your folder"
        } else {
            "the project"
        };
        format!(
            "Sandbox: on. Commands write only inside {project}, except .git/hooks, .git/config, .env and .env.local, {network}, and cannot read ~/.plif, ~/.ssh, ~/.aws, ~/.gnupg or .env files. The file tools are not in the sandbox, so do not use them to get past its limits. When a limit makes a command fail, tell the user what it needed.{switch}"
        )
    }

    fn facts(&self) -> String {
        let mut text = format!("- Date: {} (UTC)\n", self.date);
        match &self.branch {
            Some(branch) => {
                let _ = writeln!(text, "- Git branch: {}", one_line(branch));
            }
            None => text.push_str(
                "- Git: this folder is not in a repository, so nothing here can be restored from history.\n",
            ),
        }
        if !self.servers.is_empty() {
            let _ = writeln!(text, "- MCP servers: {}", self.servers.join("; "));
        }
        if !self.skills.is_empty() {
            text.push_str(if self.place.interface == Interface::Terminal {
                "- Skills the user can attach to a message by typing @ and the name. You cannot start one yourself, so name it when it fits the request:\n"
            } else {
                "- Skills installed. You cannot start one yourself, so name it when it fits the request:\n"
            });
            for skill in self.skills.iter().take(LISTED_SKILLS) {
                let description: String = one_line(&skill.description)
                    .chars()
                    .take(SKILL_DESCRIPTION_CHARS)
                    .collect();
                let _ = if description.is_empty() {
                    writeln!(text, "  - {}", skill.id)
                } else {
                    writeln!(text, "  - {}: {description}", skill.id)
                };
            }
            if self.skills.len() > LISTED_SKILLS {
                let _ = writeln!(text, "  - {} more", self.skills.len() - LISTED_SKILLS);
            }
        }
        text
    }
}

pub(crate) fn one_line(text: &str) -> String {
    text.split_whitespace().collect::<Vec<_>>().join(" ")
}

#[cfg(test)]
#[path = "state_tests.rs"]
mod tests;
