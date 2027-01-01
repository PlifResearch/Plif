use plif_protocol::{
    AgentStatus, PhaseStatus, TurnOutcome, WorkflowAgent, WorkflowPhase, WorkflowState,
    WorkflowStatus,
};
use serde_json::{Value, json};
use wiremock::{Request, Respond};

use super::*;

#[derive(Default)]
struct Script {
    main: Mutex<VecDeque<ResponseTemplate>>,
    agent: Mutex<VecDeque<ResponseTemplate>>,
}

impl Respond for Script {
    fn respond(&self, request: &Request) -> ResponseTemplate {
        let body = String::from_utf8_lossy(&request.body);
        let lines = if body.contains("# You are agent a1") {
            &self.agent
        } else {
            &self.main
        };
        let next = lines.lock().unwrap().pop_front();
        next.unwrap_or_else(|| answer("Nothing else to say."))
    }
}

fn picture(status: AgentStatus) -> WorkflowState {
    WorkflowState {
        id: "w1".to_owned(),
        name: "Limits".to_owned(),
        goal: "One limiter".to_owned(),
        status: WorkflowStatus::Running,
        phases: vec![WorkflowPhase {
            title: "Build".to_owned(),
            status: PhaseStatus::Running,
        }],
        agents: vec![WorkflowAgent {
            id: "a1".to_owned(),
            label: "Maker".to_owned(),
            phase: 0,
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
        }],
        note: None,
        elapsed_ms: 1_000,
    }
}

fn ended(outcome: TurnOutcome, armed_monitors: usize) -> Event {
    Event::TurnEnded {
        outcome,
        armed_monitors,
    }
}

fn asks(id: u64, call_id: &str) -> Event {
    Event::ApprovalRequested {
        id,
        call_id: Some(call_id.to_owned()),
        name: "bash".to_owned(),
        arguments: "rm -r build".to_owned(),
        reason: Some("Agent a1 (Maker): deletes files".to_owned()),
    }
}

fn quiet_app(folder: &Path, output: Shared) -> App<Shared> {
    let (_, inputs) = unbounded_channel();
    let mut app = App::new(Parts {
        renderer: Renderer::new(output, COLUMNS, ROWS),
        inputs,
        home: PlifHome::at(folder.join("home")),
        store: Arc::new(MemoryStore::default()),
        clipboard: Arc::new(FakeClipboard::default()),
        pastes: Pastes::open(folder.join("pastes")),
        cwd: folder.to_owned(),
        model: None,
        startup: Startup::Setup {
            existing: None,
            note: None,
        },
    })
    .unwrap();
    app.show_chat();
    app
}

fn seen(app: &mut App<Shared>) -> String {
    let lines = app.frame().lines;
    lines
        .iter()
        .map(|line| line.text().trim_end().to_owned())
        .collect::<Vec<_>>()
        .join("\n")
}

#[tokio::test]
async fn the_question_of_an_agent_outlives_the_turn_but_not_its_agent() {
    let folder = tempfile::tempdir().unwrap();
    let mut app = quiet_app(folder.path(), Shared::default());
    let mut asked = |app: &mut App<Shared>, call_id: &str| {
        app.on_event(Some(Event::TurnStarted));
        app.on_event(Some(Event::Workflow(picture(AgentStatus::Running))));
        app.on_event(Some(asks(7, call_id)));
        app.on_event(Some(Event::Workflow(picture(AgentStatus::Running))));
        app.on_event(Some(Event::Workflow(picture(AgentStatus::Waiting))));
        app.on_event(Some(ended(TurnOutcome::Completed, 1)));
        app.approval.is_some()
    };

    assert!(!asked(&mut app, "call_0"), "the main has nothing left to ask");
    assert!(asked(&mut app, "a1/call_0"));
    let view = seen(&mut app);
    assert!(view.contains("Allow once?") && view.contains("Agent a1 (Maker)"), "{view}");

    app.on_event(Some(Event::Workflow(picture(AgentStatus::Stopped))));
    assert!(app.approval.is_none());

    assert!(asked(&mut app, "a1/call_1"));
    app.on_event(Some(ended(TurnOutcome::Interrupted, 0)));
    assert!(app.approval.is_none());
}

#[tokio::test]
async fn agents_at_work_are_shown_above_the_prompt_until_the_workflow_ends() {
    let folder = tempfile::tempdir().unwrap();
    let mut app = quiet_app(folder.path(), Shared::default());
    app.on_event(Some(Event::Workflow(picture(AgentStatus::Running))));
    app.on_event(Some(ended(TurnOutcome::Completed, 2)));

    let view = seen(&mut app);
    assert!(view.contains("  Workflow  Limits · phase 1 of 1, Build · 1s"), "{view}");
    assert!(view.contains("  a1 Maker  Thinking"), "{view}");
    assert!(
        view.contains("Waiting for 1 agent and 1 background task · esc to interrupt the agents"),
        "{view}"
    );
    assert!(app.next_wake().is_some(), "the clock of the workflow goes on");

    let mut closed = picture(AgentStatus::Completed);
    closed.status = WorkflowStatus::Completed;
    app.on_event(Some(Event::Workflow(closed)));
    app.on_event(Some(ended(TurnOutcome::Completed, 1)));

    let view = seen(&mut app);
    assert!(!view.contains("Limits"), "{view}");
    assert!(view.contains("Watching 1 background task"), "{view}");
}

#[tokio::test]
async fn the_effort_plif_opens_agents_and_escape_stops_them_between_turns() {
    let server = MockServer::start().await;
    let command = "rm -f old.txt; echo yes > marker.txt; sleep 300";
    let script = Script {
        main: Mutex::new(VecDeque::from([
            tool_call(
                "workflow_plan",
                &json!({"name":"Limits","goal":"One limiter","phases":["Build"]}),
            ),
            tool_call(
                "agent_start",
                &json!({"label":"Maker","phase":1,"access":"edit","task":"Make it."}),
            ),
            answer("The agent has it."),
        ])),
        agent: Mutex::new(VecDeque::from([tool_call(
            "bash",
            &json!({"command":command,"timeout_ms":300_000}),
        )
        .set_delay(Duration::from_millis(400))])),
    };
    Mock::given(method("POST"))
        .and(path("/chat/completions"))
        .respond_with(script)
        .mount(&server)
        .await;
    let mut rig = Rig::ready(&server);
    rig.type_line("/effort");
    rig.wait_for("› default").await;
    rig.press(KeyCode::Up, KeyModifiers::NONE);
    rig.press(KeyCode::Enter, KeyModifiers::NONE);
    rig.wait_for("Selected plif").await;
    rig.type_line("make the limiter");

    let asked = rig.wait_for("Allow once?").await;
    assert!(asked.contains("Agent a1 (Maker)"), "{asked}");
    tokio::time::sleep(Duration::from_millis(700)).await;
    rig.press(KeyCode::Char('y'), KeyModifiers::NONE);
    let view = rig.wait_for("Waiting for 1 agent · esc to interrupt").await;
    assert!(view.contains("The agent has it."), "{view}");
    let marker = rig.folder.path().join("marker.txt");
    for _ in 0..100 {
        if marker.exists() {
            break;
        }
        tokio::time::sleep(Duration::from_millis(50)).await;
    }
    assert!(marker.exists());
    rig.wait_for("a1 Maker  Running").await;

    rig.press(KeyCode::Esc, KeyModifiers::NONE);

    let view = rig.wait_for("Interrupted.").await;
    assert!(!view.contains("a1 Maker") && !view.contains("Waiting for"), "{view}");
    let requests = server.received_requests().await.unwrap();
    let first: Value = requests[0].body_json().unwrap();
    assert_eq!(first["reasoning_effort"], "max");
    assert!(!String::from_utf8_lossy(&requests[0].body).contains("\"plif\""));
    rig.press(KeyCode::Char('c'), KeyModifiers::CONTROL);
    rig.wait_for("Press Ctrl+C again to quit.").await;
    rig.press(KeyCode::Char('c'), KeyModifiers::CONTROL);
    rig.finish().await;
}
