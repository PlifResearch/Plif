use super::*;

fn spec(name: &str) -> ToolSpec {
    ToolSpec {
        name: name.to_owned(),
        description: String::new(),
        parameters: serde_json::json!({}),
    }
}

fn place(permission: Permission) -> Place {
    Place {
        permission,
        interface: Interface::Terminal,
        interactive: true,
        kind: TaskKind::Chat,
    }
}

fn inspection() -> Vec<ToolSpec> {
    ["read", "find", "grep", "ls", "plif_help"]
        .map(spec)
        .to_vec()
}

#[test]
fn a_tool_that_the_mode_hides_is_not_reported_as_unknown() {
    let read_only = unavailable(place(Permission::ReadOnly), "write", &inspection(), true).text();
    assert!(
        read_only.starts_with("error[TOOL_NOT_IN_MODE]: write is not offered in Read Only mode"),
        "{read_only}"
    );
    assert!(read_only.contains("read, find, grep, ls, plif_help"));
    assert!(read_only.contains("Shift+Tab or /permissions"));

    assert!(read_only.contains("ready to apply"), "{read_only}");
    let command = unavailable(place(Permission::ReadOnly), "bash", &inspection(), true).text();
    assert!(command.contains("Name the command"), "{command}");
    assert!(!command.contains("ready to apply"), "{command}");
    let page = unavailable(place(Permission::ReadOnly), "webfetch", &inspection(), true).text();
    assert!(page.contains("Name the page"), "{page}");

    let plan = unavailable(place(Permission::Plan), "bash", &inspection(), true).text();
    assert!(plan.contains("after the user approves the plan"), "{plan}");
    let mut alone = place(Permission::Plan);
    alone.interactive = false;
    let plan = unavailable(alone, "bash", &inspection(), true).text();
    assert!(plan.contains("Write this step into the plan"), "{plan}");
    assert!(!plan.contains("approves"), "{plan}");

    let server = unavailable(
        place(Permission::ReadOnly),
        "mcp__docs__search",
        &inspection(),
        false,
    );
    assert!(server.text().starts_with("error[TOOL_NOT_IN_MODE]"));
}

#[test]
fn a_tool_that_does_not_exist_comes_with_the_ones_that_do() {
    let text = unavailable(place(Permission::Auto), "shell", &inspection(), false).text();
    assert_eq!(
        text,
        "error[UNKNOWN_TOOL]: There is no tool called shell.\nnext: Use one of these: read, find, grep, ls, plif_help."
    );
    let server = unavailable(
        place(Permission::Auto),
        "mcp__docs__x",
        &inspection(),
        false,
    )
    .text();
    assert!(server.starts_with("error[MCP_DISCONNECTED]"), "{server}");
}

#[test]
fn finishing_without_a_goal_or_a_review_says_why_the_tool_is_missing() {
    for (name, command) in [("finish_goal", "/goal"), ("finish_review", "/ultrareview")] {
        let text = unavailable(place(Permission::Auto), name, &inspection(), false).text();
        assert!(text.starts_with("error[TOOL_NOT_IN_MODE]"), "{text}");
        assert!(text.contains(command), "{text}");
    }
}

#[test]
fn a_run_without_a_user_is_not_told_to_ask_one() {
    let mut here = place(Permission::ReadOnly);
    here.interactive = false;
    here.interface = Interface::Exec;
    let text = out_of_project(here, &["/etc/hosts".to_owned()]).text();
    assert!(!text.contains("ask the user"), "{text}");
    assert!(text.contains("it takes Auto mode"), "{text}");
    assert!(nobody_approves_here().text().contains("In your answer"));
}

#[test]
fn an_editor_without_forms_gets_the_question_in_the_reply() {
    let mut here = place(Permission::Auto);
    here.interface = Interface::EditorWithoutForms;
    assert!(here.interactive && !here.takes_questions());
    let text = unavailable(here, "AskUserQuestion", &inspection(), false).text();
    assert!(text.starts_with("error[NO_ONE_TO_ASK]"), "{text}");
    assert!(text.contains("into your reply"), "{text}");
    here.interface = Interface::Editor;
    assert!(here.takes_questions());
}

#[test]
fn a_call_without_a_path_is_a_mistake_and_not_an_escape() {
    let read = without_a_path("read", "path (string, required)").text();
    assert!(read.starts_with("error[BAD_ARGUMENTS]: read got no path."));
    assert!(read.contains("path (string, required)"));
    let patch = without_a_path("apply_patch", "").text();
    assert!(patch.starts_with("error[PATCH_INVALID]"));
    assert!(patch.contains("*** Begin Patch"));
}

#[test]
fn every_block_names_who_decided() {
    let hook = || "guard.sh".to_owned();
    for (block, start) in [
        (
            Block::Rule("Bash(git push*)".to_owned()),
            "error[DENIED_BY_RULE]: The user's deny rule Bash(git push*)",
        ),
        (Block::SecretExport, "error[SECRET_EXPORT]"),
        (
            Block::Hook {
                program: hook(),
                reason: "use make deploy".to_owned(),
            },
            "error[DENIED_BY_HOOK]: The user's PreToolUse hook guard.sh refused this call: use make deploy",
        ),
        (
            Block::HookFailed { program: hook() },
            "error[HOOK_FAILED]: The user's PreToolUse hook guard.sh",
        ),
    ] {
        let text = block.explain().text();
        assert!(text.starts_with(start), "{text}");
        assert!(text.contains("\nnext: "), "{text}");
    }
}

#[test]
fn an_agent_is_told_how_to_reach_the_main_conversation() {
    let mut agent = place(Permission::Auto);
    agent.interface = Interface::Agent;
    let question = unavailable(agent, "AskUserQuestion", &inspection(), true).text();
    assert!(
        question.starts_with("error[NO_ONE_TO_ASK]") && question.contains("\"Needs:\""),
        "{question}"
    );
    let edit = unavailable(agent, "write", &inspection(), true).text();
    assert!(
        edit.starts_with("error[TOOL_NOT_IN_MODE]: write is not offered to this agent"),
        "{edit}"
    );
    assert!(!edit.contains("Shift+Tab"), "{edit}");
    let outside = outside_the_copy(&["/work/app/a.rs".to_owned()]).text();
    assert!(outside.starts_with("error[AGENT_BOUNDS]: /work/app/a.rs is outside"));
    let command = out_of_bounds("leaves the branch of this copy").text();
    assert!(command.contains("because it leaves the branch of this copy"));
}

#[test]
fn a_merge_in_a_mode_that_only_reads_says_what_becomes_of_the_work() {
    let refused = unavailable(
        place(Permission::ReadOnly),
        "agent_merge",
        &inspection(),
        true,
    )
    .text();
    assert!(
        refused.contains("Nothing is merged in this mode"),
        "{refused}"
    );
}
