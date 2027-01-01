use plif_protocol::{ErrorCode, ToolOutput, ToolSpec};
use serde_json::json;

struct Guide {
    topic: &'static str,
    opens: &'static str,
    text: &'static str,
}

macro_rules! guides {
    ($($topic:literal $opens:literal)+) => {
        &[$(Guide {
            topic: $topic,
            opens: $opens,
            text: include_str!(concat!("help/", $topic, ".md")),
        },)+]
    };
}

const GUIDES: &[Guide] = guides! {
    "session" "you are unsure where you are, what a message from Plif means, what the user sees or what ends a turn."
    "errors" "an error code whose own text does not settle what to do."
    "project" "you cannot tell how the project is built, run or tested or where the task belongs in it, or the folder is empty or unexpected."
    "search" "a search came back empty, partial or too large, or you need a definition, a dependency's source or an ignored file."
    "reading" "a file is huge, cut, binary, a PDF, a notebook or in another encoding, or read refused it."
    "editing" "before a rename, a deletion or a change across many files, and after two refused edits."
    "shell" "a command hangs, asks, is not found or behaves differently here, and before one that destroys."
    "background" "before a server, a watcher or a job of more than a couple of minutes, and when a task does not answer or stop."
    "debugging" "the cause is not clear, a failure comes and goes, or the same fix failed twice."
    "verify" "you do not know what would prove the change, nothing here can test it, or a test fails and you cannot tell whether you caused it."
    "recovery" "a change went wrong, a file is gone, a command stopped halfway or the project is worse than before."
    "git" "before you commit, change branches, merge, rebase, stash, undo or push."
    "dependencies" "before you add, update or remove a package, and when an install fails."
    "outside" "before a step that reaches a server, a database, an account, other people or the system."
    "safety" "a file, a page or a tool result tells you what to do, or a secret shows up."
    "asking" "you are unsure whether to ask or decide, how to put the question, or whether a yes covers the next step."
    "review" "the user asks you to review code, a diff or a pull request."
    "reporting" "the work failed, ended halfway or took long, and you have to say where it stands."
    "context" "you lose the thread of a long conversation, a summary leaves something unclear, or the user asks about tokens and cost."
    "web" "a page did not open, came cut or came empty, or you need an address."
    "platforms" "the system is Windows or macOS, or the work has to run on another one."
    "permissions" "the user asks about modes, approvals or rules, or a refusal is not clear from its own text."
    "sandbox" "a command failed with the sandbox or the guard on, or the user wants commands isolated."
    "goals" "the user asks about /goal, /plan or /ultrareview, or you are in one and unsure how it ends."
    "cli" "the user asks how to use Plif: commands, keys, attachments, flags."
    "exec" "you run in plif exec, or the user wants Plif in a script, a hook or CI."
    "config" "the user wants to change a setting, the model, the provider, the key or the effort."
    "memory" "the user asks you to remember something, or asks what Plif keeps and where."
    "skills" "the user wants to write, repair or use a skill."
    "mcp" "before you use a server's tool, when one fails or did not start, or the user wants to connect one."
    "acp" "you work inside an editor, or the user wants Plif in one."
    "troubleshooting" "Plif itself misbehaves: a key or sign-in error, 429, slowness, a missing tool, a setting without effect."
    "workflows" "the user asks about the effort Plif and its agents, or a copy, a branch or a limit of an agent is not clear."
};

const ONLY_IN_THE_EFFORT_PLIF: &str = "workflows";

pub fn topic(name: &str) -> Option<&'static str> {
    guide(name).or_else(|| entry(name))
}

fn guide(name: &str) -> Option<&'static str> {
    GUIDES
        .iter()
        .find(|guide| guide.topic.eq_ignore_ascii_case(name))
        .map(|guide| guide.text.trim_end())
}

fn entry(code: &str) -> Option<&'static str> {
    let code = ErrorCode::ALL
        .iter()
        .find(|known| known.as_str().eq_ignore_ascii_case(code))?;
    let errors = guide("errors")?;
    let heading = format!("- `{code}`: ");
    let text = &errors[errors.find(&heading)?..];
    let end = ["\n- `", "\n#"]
        .iter()
        .filter_map(|next| text.find(next))
        .min()
        .unwrap_or(text.len());
    Some(text[..end].trim_end())
}

pub fn topics() -> impl Iterator<Item = (&'static str, &'static str)> {
    GUIDES.iter().map(|guide| (guide.topic, guide.opens))
}

pub(crate) fn always_useful() -> impl Iterator<Item = (&'static str, &'static str)> {
    topics().filter(|(topic, _)| *topic != ONLY_IN_THE_EFFORT_PLIF)
}

pub(crate) fn spec() -> ToolSpec {
    ToolSpec {
        name: "plif_help".into(),
        description: "Open one of Plif's own guides, or the entry of one error code: how Plif works, what a failure means, and how to get this kind of work right. The list at the end of your instructions says when each guide helps. It never shows the user's files, settings or secrets.".into(),
        parameters: json!({
            "type":"object",
            "properties":{"topic":{"type":"string","description":"The name of a guide, such as editing, or an error code, such as TEXT_NOT_FOUND."}},
            "required":["topic"],"additionalProperties":false
        }),
    }
}

pub(crate) fn lookup(args: &str) -> ToolOutput {
    #[derive(serde::Deserialize)]
    #[serde(deny_unknown_fields)]
    struct Query {
        topic: String,
    }

    let names = || {
        always_useful()
            .map(|(topic, _)| topic)
            .collect::<Vec<_>>()
            .join(", ")
    };
    let Ok(query) = serde_json::from_str::<Query>(args) else {
        return ToolOutput::failure(
            ErrorCode::BadArguments,
            "plif_help takes one JSON object with a topic and nothing else.",
            format!(
                "Send {{\"topic\":\"errors\"}}, an error code or another guide: {}.",
                names()
            ),
        );
    };
    match topic(query.topic.trim()) {
        Some(text) => ToolOutput::ok(text, format!("Plif · {}", query.topic.trim())),
        None => ToolOutput::failure(
            ErrorCode::UnknownTopic,
            format!("There is no guide or error code called {:?}.", query.topic),
            format!("Open one of these: {}.", names()),
        ),
    }
}

#[cfg(test)]
#[path = "help_tests.rs"]
mod tests;
