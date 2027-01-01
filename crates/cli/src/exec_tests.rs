use plif_protocol::{PhaseStatus, WorkflowAgent, WorkflowPhase, WorkflowStatus};

use super::*;

#[test]
fn terminal_commands_from_the_model_are_not_printed() {
    let text = "done\x1b]52;c;c3RvbGVu\x07\u{9b}31m\r\n\tindented";
    assert_eq!(printable(text), "done]52;c;c3RvbGVu31m\n\tindented");
    assert!(matches!(printable("plain ✓\n"), Cow::Borrowed(_)));
}

#[test]
fn only_a_goal_that_ended_as_blocked_counts_as_a_failure() {
    let finished = |name: &str, text: &str| Event::ToolFinished {
        call_id: "a".to_owned(),
        name: name.to_owned(),
        is_error: false,
        summary: "done".to_owned(),
        content: vec![Part::text(text)],
        changes: Vec::new(),
    };
    let mut printer = Printer::default();
    printer.show(finished("finish_goal", "Goal finished."));
    assert!(!printer.goal_blocked);
    printer.show(finished("finish_goal", plif_core::GOAL_BLOCKED));
    assert!(printer.goal_blocked);
    printer.show(finished("bash", plif_core::GOAL_BLOCKED));
    assert!(!printer.goal_blocked);
}

fn workflow(agents: &[(&str, AgentStatus, Option<&str>)]) -> WorkflowState {
    WorkflowState {
        id: "w1".to_owned(),
        name: "Limits".to_owned(),
        goal: "One limiter".to_owned(),
        status: WorkflowStatus::Running,
        phases: vec![WorkflowPhase {
            title: "Build".to_owned(),
            status: PhaseStatus::Running,
        }],
        agents: agents
            .iter()
            .map(|(id, status, activity)| WorkflowAgent {
                id: (*id).to_owned(),
                label: "Maker".to_owned(),
                phase: 0,
                task: "Make it.".to_owned(),
                status: *status,
                branch: None,
                activity: activity.map(str::to_owned),
                tool_calls: 0,
                input_tokens: 0,
                output_tokens: 0,
                changed_files: 0,
                elapsed_ms: 0,
                summary: None,
            })
            .collect(),
        note: None,
        elapsed_ms: 0,
    }
}

#[test]
fn each_stage_of_an_agent_is_printed_once() {
    let mut printer = Printer::default();
    let limit = Some("Waiting for the provider's request limit");
    let queued = workflow(&[("a1", AgentStatus::Queued, None)]);
    assert!(printer.news_of(&queued).is_empty());
    let working = workflow(&[
        ("a1", AgentStatus::Running, Some("Reading a.rs")),
        ("a2", AgentStatus::Queued, None),
    ]);
    assert_eq!(printer.news_of(&working), ["a1 (Maker) · at work"]);
    let held = workflow(&[("a1", AgentStatus::Waiting, limit)]);
    assert_eq!(
        printer.news_of(&held),
        ["a1 (Maker) · Waiting for the provider's request limit"]
    );
    assert!(printer.news_of(&working).is_empty());
    assert!(printer.news_of(&held).is_empty());
    let mut next = working;
    next.id = "w2".to_owned();
    assert_eq!(printer.news_of(&next).len(), 1);
}

#[test]
fn the_wait_names_agents_apart_from_background_tasks() {
    let mut printer = Printer::default();
    assert_eq!(
        printer.waits_for(1),
        "waiting for 1 background task monitor(s)"
    );
    printer.news_of(&workflow(&[
        ("a1", AgentStatus::Running, None),
        ("a2", AgentStatus::Queued, None),
        ("a3", AgentStatus::Completed, None),
    ]));
    assert_eq!(printer.waits_for(2), "waiting for 2 agent(s)");
    assert_eq!(
        printer.waits_for(3),
        "waiting for 2 agent(s) and 1 background task monitor(s)"
    );
}
