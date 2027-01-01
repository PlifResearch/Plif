use plif_protocol::{WorkflowAgent, WorkflowPhase};

use super::*;

fn agent(id: &str, phase: usize, status: AgentStatus) -> WorkflowAgent {
    WorkflowAgent {
        id: id.to_owned(),
        label: "Maker".to_owned(),
        phase,
        task: "Make it.".to_owned(),
        status,
        branch: None,
        activity: Some("Thinking".to_owned()),
        tool_calls: 0,
        input_tokens: 0,
        output_tokens: 0,
        changed_files: 0,
        elapsed_ms: 0,
        summary: None,
    }
}

fn state(agents: Vec<WorkflowAgent>) -> WorkflowState {
    let phase = |title: &str, status| WorkflowPhase {
        title: title.to_owned(),
        status,
    };
    WorkflowState {
        id: "w1".to_owned(),
        name: "Limits".to_owned(),
        goal: "One limiter".to_owned(),
        status: WorkflowStatus::Running,
        phases: vec![
            phase("Build", PhaseStatus::Running),
            phase("Review", PhaseStatus::Pending),
        ],
        agents,
        note: None,
        elapsed_ms: 0,
    }
}

fn texts(shown: &Shown) -> Vec<(&str, Entry)> {
    let entries = &shown.plan.entries;
    entries
        .iter()
        .map(|entry| (entry.content.as_str(), entry.status.clone()))
        .collect()
}

#[test]
fn a_workflow_is_a_plan_with_its_phases_and_agents() {
    let mut board = Board::default();
    let agents = vec![
        agent("a1", 0, AgentStatus::Failed),
        agent("a2", 0, AgentStatus::Waiting),
        agent("a3", 1, AgentStatus::Queued),
    ];
    let shown = board.update(&state(agents)).unwrap();
    assert_eq!(
        texts(&shown),
        [
            ("Build", Entry::InProgress),
            ("Build · Maker (a1) · failed", Entry::Completed),
            ("Build · Maker (a2)", Entry::InProgress),
            ("Review", Entry::Pending),
            ("Review · Maker (a3)", Entry::Pending),
        ]
    );
    assert!(!shown.is_final);
    assert!(board.has_agents_at_work());
}

#[test]
fn the_plan_is_sent_again_only_when_its_text_changes() {
    let mut board = Board::default();
    let mut working = state(vec![agent("a1", 0, AgentStatus::Running)]);
    assert!(board.update(&working).is_some());
    working.agents[0].activity = Some("Reading a.rs".to_owned());
    working.elapsed_ms = 4_000;
    assert!(board.update(&working).is_none());

    working.agents[0].status = AgentStatus::Completed;
    working.status = WorkflowStatus::Completed;
    assert!(board.update(&working).unwrap().is_final);
    assert!(!board.has_agents_at_work());
}
