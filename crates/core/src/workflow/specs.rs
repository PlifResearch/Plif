use plif_protocol::ToolSpec;
use serde_json::{Value, json};

pub(crate) const NAMES: [&str; 8] = [
    "workflow_plan",
    "agent_start",
    "agent_message",
    "agent_status",
    "agent_diff",
    "agent_merge",
    "agent_stop",
    "workflow_finish",
];
const ONLY_WHEN_EDITING: [&str; 2] = ["agent_diff", "agent_merge"];

pub(crate) fn is_tool(name: &str) -> bool {
    NAMES.contains(&name)
}

pub(crate) fn specs(edits: bool) -> Vec<ToolSpec> {
    all()
        .into_iter()
        .filter(|spec| edits || !ONLY_WHEN_EDITING.contains(&spec.name.as_str()))
        .collect()
}

fn tool(name: &str, description: &str, properties: Value, required: &[&str]) -> ToolSpec {
    ToolSpec {
        name: name.to_owned(),
        description: description.to_owned(),
        parameters: json!({
            "type": "object",
            "properties": properties,
            "required": required,
            "additionalProperties": false
        }),
    }
}

fn agent() -> Value {
    json!({"type":"string","description":"The id of the agent, such as a1."})
}

pub(super) fn all() -> Vec<ToolSpec> {
    vec![
        tool(
            "workflow_plan",
            r#"Open a workflow, or keep its picture up to date. The user watches this picture, so it says what is true now. The first call sends name, goal and phases. A later call sends only what changed: current when the work moves to another phase, which marks the ones before it as done, note for one line about where things stand, phases when the plan itself changed. Example {"name":"Split the parser","goal":"cargo test passes with the parser in three modules","phases":["Map","Build","Review","Merge and test"]}."#,
            json!({
                "name":{"type":"string","description":"Two to five words that name the work."},
                "goal":{"type":"string","description":"What is true at the end and how it is checked."},
                "phases":{"type":"array","minItems":1,"maxItems":10,"items":{"type":"string"},"description":"The phases in order, each in one to four words."},
                "current":{"type":"integer","minimum":1,"description":"The phase the work is in now, counted from 1."},
                "note":{"type":"string","description":"One line for the user about where things stand."}
            }),
            &[],
        ),
        tool(
            "agent_start",
            r#"Start an agent on one part of the workflow. It runs at the same time as you, with its own context, and knows only what task says. access edit gives it its own copy of the project on its own branch, where it edits and runs commands. access read lets it only read. The call returns at once, and a notice arrives when the agent ends, fails or needs an answer. Example {"label":"Lexer","phase":2,"access":"edit","task":"In src/lexer.rs, make Token carry a byte span. Done when cargo test -p parser lexer passes. Only touch src/lexer.rs and tests/lexer.rs."}."#,
            json!({
                "label":{"type":"string","description":"One to four words the user sees next to the agent."},
                "phase":{"type":"integer","minimum":1,"description":"The phase it belongs to, counted from 1."},
                "task":{"type":"string","description":"Everything the agent needs: goal, context, files it owns, limits, how to check, what to report. It has not seen this conversation."},
                "access":{"type":"string","enum":["read","edit"]},
                "from":{"type":"string","description":"Start from the work of another agent, such as a1, instead of the project folder. With access read, it reads that agent's copy and gets the diff."},
                "servers":{"type":"array","items":{"type":"string"},"description":"MCP servers the agent may use, by the name they have in session_state. Only with access edit. Leave it out when the task needs none."}
            }),
            &["label", "phase", "task", "access"],
        ),
        tool(
            "agent_message",
            r#"Write to an agent. One at work reads it before its next step. One that finished, failed, stopped or asked goes on from where it was, with everything it learned. When all of its work is merged, its copy is first brought up to the project as it is now. Set update to do that while it still has unmerged work: the project is merged into its copy, and conflicts stay marked in the files for it to solve. Example {"agent":"a2","text":"Keep the old name exported too: src/cli.rs still uses it."}."#,
            json!({
                "agent":agent(),
                "text":{"type":"string","description":"What it has to know or do, complete in itself."},
                "update":{"type":"boolean","description":"Bring the project as it is now into the agent's copy first."}
            }),
            &["agent", "text"],
        ),
        tool(
            "agent_status",
            r#"See where the workflow stands, or with agent the last report of one agent in full. News reaches you without this call, so use it when you lost the picture and not to wait. Example {"agent":"a1"}."#,
            json!({"agent":agent()}),
            &[],
        ),
        tool(
            "agent_diff",
            r#"Read what an agent changed since its copy was made or last merged. A large change comes in pages: call it again for the next one, and after new work only the files that changed since come back. path reads one file or folder, also a second time. agent_merge asks for all of it to have been read here. Example {"agent":"a1","path":"src/lexer.rs"}."#,
            json!({
                "agent":agent(),
                "path":{"type":"string","description":"One changed file or folder, as the list names it."}
            }),
            &["agent"],
        ),
        tool(
            "agent_merge",
            r#"Bring the change of an agent into the project folder, on top of what is there now, unsaved edits included. Nothing is staged or committed. When both sides changed the same lines, nothing is written and the conflict comes back. With conflicts set to mark, everything is written with conflict markers in those files, and you solve them right away. Example {"agent":"a1"}."#,
            json!({
                "agent":agent(),
                "conflicts":{"type":"string","enum":["stop","mark"],"description":"What to do when both sides changed the same lines. Default stop."}
            }),
            &["agent"],
        ),
        tool(
            "agent_stop",
            r#"Stop an agent at once. Its copy stays, and agent_message makes it go on. With discard, the copy and its branch are deleted, so use that only for work you decided against. Example {"agent":"a3","discard":true}."#,
            json!({
                "agent":agent(),
                "discard":{"type":"boolean","description":"Delete its copy and its branch for good."}
            }),
            &["agent"],
        ),
        tool(
            "workflow_finish",
            r#"Close the workflow once no agent is at work. The copies are removed. Work that was not merged stays on its branch, and the answer names it so that you can tell the user. Example {"outcome":"completed","summary":"The parser is in three modules and cargo test passes."}."#,
            json!({
                "outcome":{"type":"string","enum":["completed","failed"],"description":"completed when the goal was reached and checked, failed when it was not."},
                "summary":{"type":"string","description":"One or two lines for the user: what is true now."}
            }),
            &["outcome", "summary"],
        ),
    ]
}
