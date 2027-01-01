use serde_json::json;

use super::*;

fn example() -> WorkflowState {
    WorkflowState {
        id: "w1".to_owned(),
        name: "Split the parser".to_owned(),
        goal: "One module per grammar, same tests".to_owned(),
        status: WorkflowStatus::Running,
        phases: vec![
            WorkflowPhase {
                title: "Build".to_owned(),
                status: PhaseStatus::Running,
            },
            WorkflowPhase {
                title: "Review".to_owned(),
                status: PhaseStatus::Pending,
            },
        ],
        agents: vec![
            WorkflowAgent {
                id: "a1".to_owned(),
                label: "lexer".to_owned(),
                phase: 0,
                task: "Move the lexer to its own module".to_owned(),
                status: AgentStatus::Waiting,
                branch: Some("plif/split-the-parser-3f2a/a1-lexer".to_owned()),
                activity: Some("Waiting for the provider's limit".to_owned()),
                tool_calls: 14,
                input_tokens: 52_000,
                output_tokens: 1_800,
                changed_files: 3,
                elapsed_ms: 61_000,
                summary: None,
            },
            WorkflowAgent {
                id: "a2".to_owned(),
                label: "map".to_owned(),
                phase: 0,
                task: "List the callers".to_owned(),
                status: AgentStatus::Completed,
                branch: None,
                activity: None,
                tool_calls: 6,
                input_tokens: 9_000,
                output_tokens: 400,
                changed_files: 0,
                elapsed_ms: 20_500,
                summary: Some("12 callers in 4 files".to_owned()),
            },
        ],
        note: None,
        elapsed_ms: 62_300,
    }
}

#[test]
fn a_workflow_has_the_json_the_interfaces_agreed_on() {
    let state = example();
    let value = json!({
        "id": "w1",
        "name": "Split the parser",
        "goal": "One module per grammar, same tests",
        "status": "running",
        "phases": [
            { "title": "Build", "status": "running" },
            { "title": "Review", "status": "pending" }
        ],
        "agents": [
            {
                "id": "a1",
                "label": "lexer",
                "phase": 0,
                "task": "Move the lexer to its own module",
                "status": "waiting",
                "branch": "plif/split-the-parser-3f2a/a1-lexer",
                "activity": "Waiting for the provider's limit",
                "tool_calls": 14,
                "input_tokens": 52_000,
                "output_tokens": 1_800,
                "changed_files": 3,
                "elapsed_ms": 61_000,
                "summary": null
            },
            {
                "id": "a2",
                "label": "map",
                "phase": 0,
                "task": "List the callers",
                "status": "completed",
                "branch": null,
                "activity": null,
                "tool_calls": 6,
                "input_tokens": 9_000,
                "output_tokens": 400,
                "changed_files": 0,
                "elapsed_ms": 20_500,
                "summary": "12 callers in 4 files"
            }
        ],
        "note": null,
        "elapsed_ms": 62_300
    });
    assert_eq!(serde_json::to_value(&state).unwrap(), value);
    assert_eq!(
        serde_json::from_value::<WorkflowState>(value).unwrap(),
        state
    );
}

#[test]
fn every_status_has_the_agreed_name() {
    let agents = [
        (AgentStatus::Queued, "queued", true),
        (AgentStatus::Running, "running", true),
        (AgentStatus::Waiting, "waiting", true),
        (AgentStatus::Completed, "completed", false),
        (AgentStatus::Failed, "failed", false),
        (AgentStatus::Stopped, "stopped", false),
    ];
    for (status, name, active) in agents {
        assert_eq!(serde_json::to_value(status).unwrap(), name);
        assert_eq!(status.is_active(), active, "{name}");
    }
    let phases = [
        (PhaseStatus::Pending, "pending"),
        (PhaseStatus::Running, "running"),
        (PhaseStatus::Completed, "completed"),
        (PhaseStatus::Failed, "failed"),
    ];
    for (status, name) in phases {
        assert_eq!(serde_json::to_value(status).unwrap(), name);
    }
    let workflows = [
        (WorkflowStatus::Running, "running"),
        (WorkflowStatus::Completed, "completed"),
        (WorkflowStatus::Failed, "failed"),
        (WorkflowStatus::Stopped, "stopped"),
    ];
    for (status, name) in workflows {
        assert_eq!(serde_json::to_value(status).unwrap(), name);
    }
}

#[test]
fn a_call_id_says_which_agent_asks() {
    let id = AgentRequest::call_id("a12", "call_0_7f");
    assert_eq!(id, "a12/call_0_7f");
    assert_eq!(AgentRequest::of(Some(&id)).unwrap().agent, "a12");
    for of_the_main in ["call_0_7f", "a/x", "ab1/x", "call/1", ""] {
        assert_eq!(AgentRequest::of(Some(of_the_main)), None, "{of_the_main:?}");
    }
    assert_eq!(AgentRequest::of(None), None);
}

#[test]
fn a_request_is_over_when_its_agent_no_longer_waits() {
    let with = |status: AgentStatus| {
        let mut workflow = example();
        workflow.agents[0].status = status;
        workflow
    };
    let request = || AgentRequest::of(Some("a1/x")).unwrap();

    let mut answered = request();
    assert!(!answered.is_over(&with(AgentStatus::Running)));
    assert!(!answered.is_over(&with(AgentStatus::Waiting)));
    assert!(!answered.is_over(&with(AgentStatus::Waiting)));
    assert!(answered.is_over(&with(AgentStatus::Running)));

    assert!(request().is_over(&with(AgentStatus::Stopped)));
    let mut unknown = AgentRequest::of(Some("a9/x")).unwrap();
    assert!(!unknown.is_over(&example()));
}
