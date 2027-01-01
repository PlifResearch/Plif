use std::fmt::Display;

use plif_protocol::{ErrorCode, Permission, TaskKind, ToolOutput, ToolSpec};

use crate::interface::Interface;

#[derive(Debug, Clone, Copy)]
pub(crate) struct Place {
    pub(crate) permission: Permission,
    pub(crate) interface: Interface,
    pub(crate) interactive: bool,
    pub(crate) kind: TaskKind,
}

impl Place {
    pub(crate) fn takes_questions(self) -> bool {
        self.interactive && self.interface.shows_questions()
    }
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) enum Block {
    Rule(String),
    SecretExport,
    Hook { program: String, reason: String },
    HookFailed { program: String },
}

impl Block {
    pub(crate) fn explain(&self) -> ToolOutput {
        match self {
            Self::Rule(rule) => ToolOutput::failure(
                ErrorCode::DeniedByRule,
                format!("The user's deny rule {rule} covers this call."),
                "Get to the goal without that effect, or tell the user that this rule stands in the way. Only they change it, under [permissions] in ~/.plif/config.toml.",
            ),
            Self::SecretExport => ToolOutput::failure(
                ErrorCode::SecretExport,
                "This call would take a secret to the network: an .env file, a private key or a file of saved keys.",
                "Leave it out of the call. If nothing in it is secret, show the user what was stopped and let them run it.",
            ),
            Self::Hook { program, reason } => ToolOutput::failure(
                ErrorCode::DeniedByHook,
                if reason.is_empty() {
                    format!("The user's PreToolUse hook {program} refused this call.")
                } else {
                    format!("The user's PreToolUse hook {program} refused this call: {reason}")
                },
                "A hook is a rule the user wrote. Work within it, or tell them what was refused and why you needed it.",
            ),
            Self::HookFailed { program } => ToolOutput::failure(
                ErrorCode::HookFailed,
                format!(
                    "The user's PreToolUse hook {program} did not start or gave no answer within 10 seconds, so the call was not allowed."
                ),
                "The call itself was not judged. Tell the user that the hook needs attention: it is set in pre_tool_use, under [permissions] in ~/.plif/config.toml.",
            ),
        }
    }
}

pub(crate) fn mode_name(permission: Permission) -> &'static str {
    match permission {
        Permission::ReadOnly => "Read Only",
        Permission::Plan => "Plan",
        Permission::Auto => "Auto",
        Permission::Bypass => "Bypass",
    }
}

fn restricted(permission: Permission) -> bool {
    matches!(permission, Permission::ReadOnly | Permission::Plan)
}

fn instead_of(name: &str) -> &'static str {
    match name {
        "update" | "write" | "apply_patch" => {
            "Write the change out in your reply, ready to apply, and say that it was not applied."
        }
        "bash" | "task_monitor" => {
            "Name the command in your reply, with what its output would settle."
        }
        "webfetch" => "Name the page in your reply, with what you expected to find there.",
        "agent_diff" | "agent_merge" => {
            "Nothing is merged in this mode. The copies and their branches stay as they are."
        }
        _ => "Say in your reply what you needed it for.",
    }
}

pub(crate) fn unavailable(
    place: Place,
    name: &str,
    offered: &[ToolSpec],
    exists: bool,
) -> ToolOutput {
    let names: Vec<&str> = offered.iter().map(|spec| spec.name.as_str()).collect();
    let offered = names.join(", ");
    let mode = mode_name(place.permission);
    let from_a_server = name.starts_with("mcp__");
    match name {
        "finish_goal" => {
            return ToolOutput::failure(
                ErrorCode::ToolNotInMode,
                "finish_goal only exists while a goal set with /goal is active.",
                "Give the result in your reply.",
            );
        }
        "finish_review" => {
            return ToolOutput::failure(
                ErrorCode::ToolNotInMode,
                "finish_review only exists during /ultrareview.",
                "Give the findings in your reply.",
            );
        }
        "AskUserQuestion" if place.interface == Interface::Agent => {
            return ToolOutput::failure(
                ErrorCode::NoOneToAsk,
                "An agent does not ask the user questions.",
                "Do what does not need the answer. Then end your reply with one line that starts with \"Needs:\" and holds the question, the options and the one you recommend.",
            );
        }
        "AskUserQuestion" if place.interactive && !place.takes_questions() => {
            return ToolOutput::failure(
                ErrorCode::NoOneToAsk,
                "This editor cannot show a form with questions.",
                "Do what does not need the answer. Then put the question into your reply, with the options and the one you recommend.",
            );
        }
        "AskUserQuestion" => return nobody_answers_here(),
        _ => {}
    }
    if (exists || from_a_server) && place.permission == Permission::Plan {
        return ToolOutput::failure(
            ErrorCode::ToolNotInMode,
            format!("{name} is not offered in Plan mode, which only reads the project."),
            if place.interactive {
                "Write this step into the plan. It can run after the user approves the plan."
            } else {
                "Write this step into the plan. Nothing is carried out in this run."
            },
        );
    }
    if (exists || from_a_server) && place.interface == Interface::Agent {
        return ToolOutput::failure(
            ErrorCode::ToolNotInMode,
            format!("{name} is not offered to this agent."),
            format!("Do what {offered} allow. {}", instead_of(name)),
        );
    }
    if (exists || from_a_server) && restricted(place.permission) {
        return ToolOutput::failure(
            ErrorCode::ToolNotInMode,
            format!("{name} is not offered in {mode} mode, which only reads the project."),
            format!(
                "Do what {offered} allow. {} The user can switch to Auto {}.",
                instead_of(name),
                place.interface.switch_mode()
            ),
        );
    }
    if (exists || from_a_server) && place.kind == TaskKind::UltraReview {
        return ToolOutput::failure(
            ErrorCode::ToolNotInMode,
            format!("{name} is not offered during /ultrareview, which inspects and tests."),
            "Describe the change in the report. Only finish_review writes, and only the report.",
        );
    }
    if from_a_server {
        return ToolOutput::failure(
            ErrorCode::McpDisconnected,
            format!("No connected MCP server offers {name}."),
            "Use a tool from this turn's list. If the task needs that server, tell the user: session_state says which servers are connected and why one did not start.",
        );
    }
    ToolOutput::failure(
        ErrorCode::UnknownTool,
        format!("There is no tool called {name}."),
        format!("Use one of these: {offered}."),
    )
}

pub(crate) fn out_of_project(place: Place, paths: &[String]) -> ToolOutput {
    let mode = mode_name(place.permission);
    ToolOutput::failure(
        ErrorCode::OutOfProject,
        format!(
            "{} is outside the project, and in {mode} mode file tools stay inside it.",
            paths.join(", ")
        ),
        if place.interactive {
            format!(
                "Use a path inside the project. If the task needs that file, ask the user to paste it or to switch to Auto {}. There, file tools reach the rest of the computer.",
                place.interface.switch_mode()
            )
        } else {
            "Use a path inside the project. If the task needs that file, say in your answer that it takes Auto mode, where file tools reach the rest of the computer.".to_owned()
        },
    )
}

pub(crate) fn out_of_bounds(reason: &str) -> ToolOutput {
    ToolOutput::failure(
        ErrorCode::AgentBounds,
        format!("An agent does not run this command, because it {reason}."),
        "Get to the goal inside your own folder, with relative paths and without leaving its branch. When the task needs this step, name it in your last reply: the main conversation can take it.",
    )
}

pub(crate) fn outside_the_copy(paths: &[String]) -> ToolOutput {
    ToolOutput::failure(
        ErrorCode::AgentBounds,
        format!(
            "{} is outside the folder of this agent, and its file tools stay inside it.",
            paths.join(", ")
        ),
        "Use a path relative to your working directory. When the task needs something from elsewhere, stop there and end your reply with a line that starts with \"Needs:\".",
    )
}

pub(crate) fn without_a_path(name: &str, shape: &str) -> ToolOutput {
    if name == "apply_patch" {
        return ToolOutput::failure(
            ErrorCode::PatchInvalid,
            "The patch names no file.",
            "Send one text that starts with *** Begin Patch, gives each file a line such as *** Update File: src/app.rs, and ends with *** End Patch. Unified diffs with --- and +++ are not accepted.",
        );
    }
    bad_arguments(
        &format!("{name} got no path."),
        &format!("Send one JSON object. {name} takes {shape}."),
    )
}

pub(crate) fn bad_arguments(what: &str, next: &str) -> ToolOutput {
    ToolOutput::failure(ErrorCode::BadArguments, what, next)
}

pub(crate) fn denied_by_user() -> ToolOutput {
    ToolOutput::failure(
        ErrorCode::DeniedByUser,
        "The user said no to this call.",
        "Do not repeat it or get the same effect another way. Do the parts that do not need it, or ask what they would rather have.",
    )
}

pub(crate) fn nobody_approves_here() -> ToolOutput {
    ToolOutput::failure(
        ErrorCode::NoOneToAsk,
        "This call needs the user's approval, and nobody can answer in this run.",
        "Finish what needs no approval. In your answer, name the exact command or edit that was left out. It can run in the interactive Plif, or here when an allow rule in ~/.plif/config.toml covers it.",
    )
}

pub(crate) fn nobody_answers_here() -> ToolOutput {
    ToolOutput::failure(
        ErrorCode::NoOneToAsk,
        "Nobody can answer questions in this turn.",
        "Take the most careful reading of the request, state it in your reply, and leave undone what only the user can decide.",
    )
}

pub(crate) fn questions_cancelled() -> ToolOutput {
    ToolOutput::failure(
        ErrorCode::QuestionsCancelled,
        "The user closed the questions without answering.",
        "That is not a yes to any option. Go on only with what does not depend on the answer, or stop and ask in your reply.",
    )
}

pub(crate) fn interrupted() -> ToolOutput {
    ToolOutput::failure(
        ErrorCode::TurnInterrupted,
        "Not run: the user interrupted the turn.",
        "Follow the user's next message.",
    )
}

pub(crate) fn auto_paused() -> ToolOutput {
    ToolOutput::failure(
        ErrorCode::AutoPaused,
        "Not run: Auto paused the turn after 3 refusals in a row or 20 in total.",
        "When the user writes again, say what was refused and what you needed it for. Do not start by repeating it.",
    )
}

pub(crate) fn turn_stopped() -> ToolOutput {
    ToolOutput::failure(
        ErrorCode::TurnStopped,
        "Not run: Plif ended the turn because the same call kept failing.",
        "When the user writes again, take another approach.",
    )
}

pub(crate) fn finish_rejected(what: impl Display, next: impl Display) -> ToolOutput {
    ToolOutput::failure(ErrorCode::FinishRejected, what, next)
}

#[cfg(test)]
#[path = "refusal_tests.rs"]
mod tests;
