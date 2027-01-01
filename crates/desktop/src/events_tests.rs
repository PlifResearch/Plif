use std::path::Path;
use std::time::Duration;

use plif_protocol as core;
use serde_json::{Value, json};

use super::*;
use crate::contract::{
    AgentStatus, ChatInfo, PhaseStatus, ProjectInfo, WorkflowAgent, WorkflowPhase, WorkflowState,
    WorkflowStatus,
};

fn encoded(event: core::Event) -> Value {
    serde_json::to_value(convert(event, Path::new("/work"), "sk-secret")).unwrap()
}

fn usage_value() -> core::Usage {
    core::Usage {
        input_tokens: 1,
        cached_input_tokens: 2,
        output_tokens: 3,
        reasoning_tokens: 4,
    }
}

#[test]
fn every_core_event_matches_the_contract_json() {
    let usage =
        json!({"input_tokens":1,"cached_input_tokens":2,"output_tokens":3,"reasoning_tokens":4});
    let cases = [
        (core::Event::TurnStarted, json!({"type":"turn_started"})),
        (
            core::Event::Interaction {
                id: 7,
                request: core::Interaction::Questions(vec![core::Question {
                    question: "q".into(),
                    options: vec![core::Choice {
                        label: "l".into(),
                        description: "d".into(),
                    }],
                    multi_select: true,
                }]),
            },
            json!({"type":"interaction","id":7,"request":{"type":"questions","questions":[
                {"question":"q","options":[{"label":"l","description":"d"}],"multi_select":true}
            ]}}),
        ),
        (
            core::Event::Interaction {
                id: 8,
                request: core::Interaction::Plan {
                    path: "p".into(),
                    markdown: "m".into(),
                },
            },
            json!({"type":"interaction","id":8,"request":{"type":"plan","path":"p","markdown":"m"}}),
        ),
        (
            core::Event::ModeChanged(core::Permission::ReadOnly),
            json!({"type":"mode_changed","permission":"read_only"}),
        ),
        (
            core::Event::SideUsage(usage_value()),
            json!({"type":"side_usage","usage":usage}),
        ),
        (
            core::Event::ApprovalRequested {
                id: 1,
                call_id: None,
                name: "python".into(),
                arguments: "a".into(),
                reason: None,
            },
            json!({"type":"approval_requested","id":1,"call_id":null,"name":"python","arguments":"a","reason":null}),
        ),
        (
            core::Event::TextDelta("t".into()),
            json!({"type":"text_delta","text":"t"}),
        ),
        (
            core::Event::Notice("n".into()),
            json!({"type":"notice","text":"n"}),
        ),
        (
            core::Event::Retrying {
                attempt: 2,
                max_attempts: 6,
                delay: Duration::from_millis(1500),
                reason: "bad sk-secret".into(),
            },
            json!({"type":"retrying","attempt":2,"max_attempts":6,"delay_ms":1500,"reason":"bad ***"}),
        ),
        (
            core::Event::ToolStarted {
                call_id: "c".into(),
                name: "read".into(),
                arguments: "{}".into(),
            },
            json!({"type":"tool_started","call_id":"c","name":"read","arguments":"{}"}),
        ),
        (
            core::Event::ToolRunning {
                call_id: "c".into(),
            },
            json!({"type":"tool_running","call_id":"c"}),
        ),
        (
            core::Event::ToolFinished {
                call_id: "c".into(),
                name: "write".into(),
                is_error: false,
                summary: "s".into(),
                content: vec![
                    core::Part::text("t"),
                    core::Part::Image(core::Image {
                        media_type: "image/png".into(),
                        data: "AA==".into(),
                    }),
                ],
                changes: vec![core::FileChange {
                    path: "/work/src/a.rs".into(),
                    old: None,
                    new: "n".into(),
                }],
            },
            json!({"type":"tool_finished","call_id":"c","name":"write","is_error":false,"summary":"s",
                "content":[{"type":"text","text":"t"},{"type":"image","media_type":"image/png","data":"AA=="}],
                "changes":[{"path":"src/a.rs","old":null,"new":"n"}]}),
        ),
        (
            core::Event::Usage(usage_value()),
            json!({"type":"usage","usage":usage}),
        ),
        (
            core::Event::Compacted {
                usage: usage_value(),
                estimated_tokens: 9,
            },
            json!({"type":"compacted","usage":usage,"estimated_tokens":9}),
        ),
        (
            core::Event::Warning("w".into()),
            json!({"type":"warning","text":"w"}),
        ),
        (
            core::Event::TurnEnded {
                outcome: core::TurnOutcome::Completed,
                armed_monitors: 1,
            },
            json!({"type":"turn_ended","outcome":{"type":"completed"},"armed_monitors":1}),
        ),
        (
            core::Event::TurnEnded {
                outcome: core::TurnOutcome::Interrupted,
                armed_monitors: 0,
            },
            json!({"type":"turn_ended","outcome":{"type":"interrupted"},"armed_monitors":0}),
        ),
        (
            core::Event::TurnEnded {
                outcome: core::TurnOutcome::Failed("key sk-secret".into()),
                armed_monitors: 0,
            },
            json!({"type":"turn_ended","outcome":{"type":"failed","message":"key ***"},"armed_monitors":0}),
        ),
    ];
    for (event, expected) in cases {
        assert_eq!(encoded(event), expected);
    }
}

#[test]
fn command_arguments_decode_from_the_contract_json() {
    use crate::contract::{Reply, TaskKind};

    let replies: Vec<Reply> = serde_json::from_value(json!([
        {"type":"cancel"},
        {"type":"answers","answers":[["a"]]},
        {"type":"approve","markdown":"m","clear":true},
        {"type":"revise","text":"t"}
    ]))
    .unwrap();
    assert_eq!(
        replies,
        [
            Reply::Cancel,
            Reply::Answers {
                answers: vec![vec!["a".into()]]
            },
            Reply::Approve {
                markdown: "m".into(),
                clear: true
            },
            Reply::Revise { text: "t".into() },
        ]
    );
    let kinds: Vec<TaskKind> =
        serde_json::from_value(json!(["chat", "goal", "ultra_review", "compact"])).unwrap();
    assert_eq!(
        kinds,
        [
            TaskKind::Chat,
            TaskKind::Goal,
            TaskKind::UltraReview,
            TaskKind::Compact
        ]
    );
    let modes: Vec<Permission> =
        serde_json::from_value(json!(["read_only", "plan", "auto", "bypass"])).unwrap();
    assert_eq!(
        modes,
        [
            Permission::ReadOnly,
            Permission::Plan,
            Permission::Auto,
            Permission::Bypass
        ]
    );
}

#[test]
fn projects_and_workflows_match_the_interface_contract() {
    let project = ProjectInfo {
        path: "/work/app".into(),
        name: "app".into(),
        chats: vec![ChatInfo {
            id: "a-1".into(),
            title: "Oi".into(),
            updated_ms: 7,
        }],
    };
    assert_eq!(
        serde_json::to_value(project).unwrap(),
        json!({"path":"/work/app","name":"app","chats":[{"id":"a-1","title":"Oi","updated_ms":7}]})
    );
    let event = PlifEvent::Workflow {
        workflow: WorkflowState {
            id: "w".into(),
            name: "n".into(),
            goal: "g".into(),
            status: WorkflowStatus::Running,
            phases: vec![WorkflowPhase {
                title: "t".into(),
                status: PhaseStatus::Pending,
            }],
            agents: vec![WorkflowAgent {
                id: "a".into(),
                label: "l".into(),
                phase: 0,
                task: "k".into(),
                status: AgentStatus::Waiting,
                branch: None,
                activity: None,
                tool_calls: 1,
                input_tokens: 2,
                output_tokens: 3,
                changed_files: 4,
                elapsed_ms: 5,
                summary: None,
            }],
            note: None,
            elapsed_ms: 6,
        },
    };
    assert_eq!(
        serde_json::to_value(event).unwrap(),
        json!({"type":"workflow","workflow":{
            "id":"w","name":"n","goal":"g","status":"running",
            "phases":[{"title":"t","status":"pending"}],
            "agents":[{"id":"a","label":"l","phase":0,"task":"k","status":"waiting",
                "branch":null,"activity":null,"tool_calls":1,"input_tokens":2,
                "output_tokens":3,"changed_files":4,"elapsed_ms":5,"summary":null}],
            "note":null,"elapsed_ms":6}})
    );
}
