use std::process::Stdio;
use std::time::Duration;

use anyhow::{Context, Result, ensure};
use plif_config::Skill;
use plif_protocol::{Message, Permission, TaskKind, ToolSpec};
use serde_json::json;
use tokio::io::AsyncReadExt;
use tokio::process::Command;
use tokio_util::sync::CancellationToken;

use crate::interface::Interface;
use crate::notice::as_data;

pub(super) const REPORT: &str = "ultrareview/ultrareview.md";
const SKILL_LIMIT: u64 = 64 * 1024;

#[cfg(test)]
#[path = "task_tests.rs"]
mod tests;

pub(super) fn restricted(permission: Permission) -> bool {
    matches!(permission, Permission::ReadOnly | Permission::Plan)
}

pub(super) fn limit(specs: &mut Vec<ToolSpec>, kind: TaskKind, permission: Permission) {
    let inspects = |name: &str| matches!(name, "read" | "find" | "grep" | "ls");
    if restricted(permission) {
        specs.retain(|spec| inspects(&spec.name));
    } else if kind == TaskKind::UltraReview {
        specs.retain(|spec| {
            inspects(&spec.name) || matches!(spec.name.as_str(), "bash" | "task_monitor")
        });
    }
}

pub(super) fn finish_tool(kind: TaskKind, permission: Permission) -> Option<ToolSpec> {
    if permission == Permission::Plan {
        return None;
    }
    match kind {
        TaskKind::Goal => Some(ToolSpec {
            name: "finish_goal".to_owned(),
            description: r#"End the goal set with /goal. Call it alone, after every other call has returned. content is the final answer the user reads: the result and the evidence for it. outcome is achieved when the checks passed, or blocked when something you cannot change stands in the way. Example {"content":"Fixed the parser in src/parse.rs. cargo test: 42 passed.","outcome":"achieved"}."#.to_owned(),
            parameters: json!({
                "type":"object",
                "properties":{
                    "content":{"type":"string","minLength":1},
                    "outcome":{"type":"string","enum":["achieved","blocked"]}
                },
                "required":["content"],
                "additionalProperties":false
            }),
        }),
        TaskKind::UltraReview => Some(ToolSpec {
            name: "finish_review".to_owned(),
            description: r##"End /ultrareview and save its report. Call it alone, after checking the findings. content is the complete Markdown report, which Plif writes to ultrareview/ultrareview.md. Example {"content":"# Review\n## Scope\nRead src/parse.rs and tests/parse.rs.\n## Findings\nNo confirmed issues in those files.\n## Limits\nThe Windows paths were read and not run."}."##.to_owned(),
            parameters: json!({
                "type":"object",
                "properties":{"content":{"type":"string","minLength":1}},
                "required":["content"],
                "additionalProperties":false
            }),
        }),
        TaskKind::Chat | TaskKind::Compact => None,
    }
}

pub(super) fn keep_going(kind: TaskKind) -> &'static str {
    if kind == TaskKind::UltraReview {
        "The review is still open: a reply without a tool call does not end it. Check what is left now. When the report is complete, call finish_review with it."
    } else {
        "The goal is still active: a reply without a tool call does not end it. Take the next step now. When every check passed, call finish_goal with outcome achieved. When something you cannot change stands in the way, call it with outcome blocked and say what."
    }
}

pub(super) fn question_tool(interface: Interface) -> ToolSpec {
    let own_words = if interface == Interface::Editor {
        "The user can only pick from your options, so let the last one be \"Something else\" when none may fit."
    } else {
        "The user can also write an answer of their own."
    };
    ToolSpec {
        name: "AskUserQuestion".into(),
        description: r#"Ask the user to choose, and wait for the answer. For a decision that changes the result, that only the user can make and that nothing in the project settles. Ask up to 4 questions together, each with 2 to 4 options, the one you recommend first. {own_words} Set multiSelect when several options may be chosen. A closed dialog is not a yes. Example {"questions":[{"question":"Who may open the report?","options":[{"label":"Only the team","description":"Recommended: it holds customer names."},{"label":"Everyone"}]}]}."#.replace("{own_words}", own_words),
        parameters: json!({
            "type":"object","required":["questions"],
            "properties":{"questions":{"type":"array","minItems":1,"maxItems":4,"items":{
                "type":"object","required":["question","options"],
                "properties":{"question":{"type":"string"},"multiSelect":{"type":"boolean"},
                    "options":{"type":"array","minItems":2,"maxItems":4,"items":{
                        "type":"object","required":["label"],"properties":{"label":{"type":"string"},"description":{"type":"string"}}
                    }}
                }
            }}}
        }),
    }
}

pub(super) fn questions(arguments: &str) -> Result<Vec<plif_protocol::Question>> {
    let mut value: serde_json::Value = serde_json::from_str(arguments)?;
    let questions: Vec<plif_protocol::Question> =
        serde_json::from_value(value["questions"].take())?;
    ensure!(
        (1..=4).contains(&questions.len()),
        "it takes 1 to 4 questions"
    );
    for q in &questions {
        ensure!(
            !q.question.trim().is_empty()
                && (2..=4).contains(&q.options.len())
                && q.options
                    .iter()
                    .all(|choice| !choice.label.trim().is_empty()),
            "each question needs a text and 2 to 4 labeled options"
        );
    }
    Ok(questions)
}

pub(super) fn skill_message(skill: &Skill, instructions: &str) -> Message {
    Message::Notice(format!(
        "<skill name={:?} version={:?}>\nThe user attached this skill to the next message. Follow it for that request only. The mode and its permissions still apply.\n\n{}\n</skill>",
        as_data(&skill.name),
        skill.version,
        as_data(instructions.trim())
    ))
}

pub(super) async fn load_skill(
    skill: &Skill,
    hidden: &[String],
    cancel: &CancellationToken,
) -> Result<String> {
    let startup = &skill.startup;
    let bytes = if startup.extension().is_some_and(|ext| ext == "py") {
        let mut command = Command::new(if cfg!(windows) { "python" } else { "python3" });
        command
            .args(["-X", "utf8"])
            .arg(startup)
            .current_dir(startup.parent().context("Missing skill directory")?)
            .stdin(Stdio::null())
            .stdout(Stdio::piped())
            .stderr(Stdio::null())
            .kill_on_drop(true);
        for key in hidden {
            command.env_remove(key);
        }
        #[cfg(windows)]
        command.creation_flags(0x0800_0000);
        let mut child = command.spawn().context("Cannot start Python")?;
        let mut stdout = child
            .stdout
            .take()
            .context("Missing Python output")?
            .take(SKILL_LIMIT + 1);
        let run = async {
            let mut output = Vec::new();
            stdout.read_to_end(&mut output).await?;
            ensure!(
                output.len() as u64 <= SKILL_LIMIT,
                "Skill output exceeds 64 KiB"
            );
            let status = child.wait().await?;
            ensure!(status.success(), "Skill exited with {status}");
            Ok::<_, anyhow::Error>(output)
        };
        tokio::select! {
            _ = cancel.cancelled() => anyhow::bail!("Skill cancelled"),
            result = tokio::time::timeout(Duration::from_secs(30), run) => result.context("Skill timed out")??,
        }
    } else {
        let mut output = Vec::new();
        tokio::fs::File::open(startup)
            .await?
            .take(SKILL_LIMIT + 1)
            .read_to_end(&mut output)
            .await?;
        ensure!(output.len() as u64 <= SKILL_LIMIT, "Skill exceeds 64 KiB");
        output
    };
    let instructions = String::from_utf8(bytes)?;
    ensure!(!instructions.trim().is_empty(), "Empty skill");
    Ok(instructions)
}
