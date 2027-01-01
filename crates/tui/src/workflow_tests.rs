use plif_protocol::{WorkflowPhase, WorkflowStatus};

use super::*;

fn agent(id: &str, label: &str, status: AgentStatus, activity: Option<&str>) -> WorkflowAgent {
    WorkflowAgent {
        id: id.to_owned(),
        label: label.to_owned(),
        phase: 0,
        task: "Work.".to_owned(),
        status,
        branch: None,
        activity: activity.map(str::to_owned),
        tool_calls: 0,
        input_tokens: 0,
        output_tokens: 0,
        changed_files: 0,
        elapsed_ms: 0,
        summary: None,
    }
}

fn phase(title: &str, status: PhaseStatus) -> WorkflowPhase {
    WorkflowPhase {
        title: title.to_owned(),
        status,
    }
}

fn state(agents: Vec<WorkflowAgent>) -> WorkflowState {
    WorkflowState {
        id: "w1".to_owned(),
        name: "Rate limits".to_owned(),
        goal: "One limiter".to_owned(),
        status: WorkflowStatus::Running,
        phases: vec![
            phase("Look", PhaseStatus::Completed),
            phase("Build", PhaseStatus::Running),
            phase("Review", PhaseStatus::Pending),
        ],
        agents,
        note: None,
        elapsed_ms: 61_000,
    }
}

fn shown(state: WorkflowState, width: usize, rows: usize) -> Vec<String> {
    let workflow = Workflow::open(state).unwrap();
    let lines = workflow.lines("1m 01s", width, rows);
    lines.iter().map(Line::text).collect()
}

#[test]
fn the_block_names_the_phase_and_what_each_agent_does() {
    let agents = vec![
        agent("a1", "Map", AgentStatus::Completed, None),
        agent("a2", "Notes", AgentStatus::Failed, None),
        agent("a3", "Limiter", AgentStatus::Running, Some("Running cargo test")),
        agent("a4", "Guide", AgentStatus::Waiting, Some("Waiting for permission")),
        agent("a5", "Docs", AgentStatus::Queued, None),
    ];
    assert_eq!(
        shown(state(agents), 100, 6),
        [
            "Workflow  Rate limits · phase 2 of 3, Build · 1 done · 1 failed · 1m 01s",
            "a3 Limiter  Running cargo test",
            "a4 Guide    Waiting for permission",
            "a5 Docs     Starting",
        ]
    );
}

#[test]
fn the_block_stays_small_whatever_the_workflow_holds() {
    let long = "A label that somebody made far too long";
    let agents: Vec<WorkflowAgent> = (1..=9)
        .map(|number| {
            agent(
                &format!("a{number}"),
                long,
                AgentStatus::Running,
                Some("Reading a file with a very long name that does not fit"),
            )
        })
        .collect();
    let lines = shown(state(agents.clone()), 50, 6);
    assert_eq!(lines.len(), 6);
    assert_eq!(lines[5], "5 more");
    assert!(lines.iter().all(|line| line.chars().count() <= 50), "{lines:#?}");
    assert_eq!(shown(state(agents), 50, 1).len(), 1);
}

#[test]
fn only_a_running_workflow_is_shown() {
    for status in [
        WorkflowStatus::Completed,
        WorkflowStatus::Failed,
        WorkflowStatus::Stopped,
    ] {
        let mut ended = state(Vec::new());
        ended.status = status;
        assert!(Workflow::open(ended).is_none());
    }
}
