use super::*;

pub(in crate::workflow) fn agent(id: &str, label: &str) -> Agent {
    Agent::new(
        id.to_owned(),
        Hiring {
            label: label.to_owned(),
            phase: 0,
            task: format!("Do the {label} part.\nIn full."),
            access: Access::Edit,
            from: None,
            servers: Vec::new(),
        },
        mpsc::unbounded_channel().0,
    )
}

pub(in crate::workflow) fn workflow(agents: Vec<Agent>) -> Workflow {
    Workflow {
        id: "w1".to_owned(),
        name: "Split the parser".to_owned(),
        goal: "tests pass".to_owned(),
        note: None,
        phases: ["Map", "Build", "Check"].map(str::to_owned).to_vec(),
        current: 0,
        status: WorkflowStatus::Running,
        started: Instant::now(),
        in_total: 16,
        site: Arc::new(Site::InPlace(NoCopies::NoGit)),
        slots: Arc::new(Semaphore::new(3)),
        in_place: Arc::default(),
        agents,
        stop: CancellationToken::new(),
        runners: Vec::new(),
    }
}

fn started(name: &str, arguments: &str) -> Event {
    Event::ToolStarted {
        call_id: "c".to_owned(),
        name: name.to_owned(),
        arguments: arguments.to_owned(),
    }
}

#[test]
fn the_picture_says_what_an_agent_does_and_what_holds_it() {
    let mut agent = agent("a1", "Lexer");
    agent.begin(&CancellationToken::new());
    assert_eq!(agent.picture().status, AgentStatus::Queued);

    agent.run();
    agent.saw(&started("read", r#"{"path":"src/lexer.rs"}"#));
    let picture = agent.picture();
    assert_eq!(picture.status, AgentStatus::Running);
    assert_eq!(picture.activity.as_deref(), Some("Reading src/lexer.rs"));
    assert_eq!(picture.task, "Do the Lexer part. In full.");
    assert_eq!(picture.tool_calls, 1);

    for (hold, activity) in [
        (Hold::Permission, "Waiting for permission"),
        (Hold::Answer, "Waiting for the main conversation"),
    ] {
        agent.hold = Some(hold);
        let picture = agent.picture();
        assert_eq!(picture.status, AgentStatus::Waiting);
        assert_eq!(picture.activity.as_deref(), Some(activity));
    }
    assert!(!agent.is_working(), "an open question keeps nobody busy");

    agent.halt();
    agent.saw(&started("bash", r#"{"command":"ls"}"#));
    let picture = agent.picture();
    assert_eq!(picture.status, AgentStatus::Stopped);
    assert_eq!(picture.activity, None);
    assert!(agent.round.is_cancelled());
}

#[test]
fn only_the_latest_words_of_an_agent_are_kept() {
    let mut agent = agent("a1", "Lexer");
    agent.saw(&Event::TextDelta("é".repeat(WORDS_BYTES)));
    agent.saw(&Event::TextDelta("the end".to_owned()));

    assert!(agent.words.len() <= WORDS_BYTES + 1);
    assert!(agent.words.starts_with('é') && agent.words.ends_with("the end"));
    agent.saw(&Event::TurnStarted);
    assert_eq!(agent.words, "");
}

#[test]
fn phases_follow_the_plan_and_the_agents_in_them() {
    use PhaseStatus::{Completed, Failed, Pending, Running};
    let phases = |workflow: &Workflow| -> Vec<PhaseStatus> {
        workflow
            .picture()
            .phases
            .iter()
            .map(|phase| phase.status)
            .collect()
    };
    let mut workflow = workflow(vec![agent("a1", "Lexer"), agent("a2", "Cli")]);
    workflow.agents[1].phase = 1;
    workflow.current = 1;
    assert_eq!(phases(&workflow), [Running, Running, Pending]);

    workflow.agents[0].rest(AgentStatus::Failed);
    workflow.agents[1].rest(AgentStatus::Failed);
    assert_eq!(phases(&workflow), [Completed, Failed, Pending]);

    workflow.status = WorkflowStatus::Completed;
    assert_eq!(phases(&workflow), [Completed, Completed, Completed]);
    workflow.status = WorkflowStatus::Stopped;
    assert_eq!(phases(&workflow), [Completed, Failed, Pending]);
}

#[test]
fn a_digest_is_due_only_while_somebody_works() {
    let every = Duration::from_secs(180);
    let mut board = Board {
        workflow: Some(workflow(vec![agent("a1", "Lexer")])),
        ..Board::default()
    };
    let started = board.workflow.as_ref().unwrap().started;
    assert_eq!(board.digest_at(every), Some(started + every));

    let told = started + Duration::from_secs(100);
    board.told = Some(told);
    assert_eq!(board.digest_at(every), Some(told + every));

    board.agent("a1").unwrap().rest(AgentStatus::Completed);
    assert_eq!(board.digest_at(every), None);
}

#[test]
fn long_text_is_cut_on_a_letter() {
    assert_eq!(shortened("  one\n two  ", 20), "one two");
    assert_eq!(shortened("ação e reação", 4), "ação…");
    assert_eq!(cut("ab", 2), "ab");
}
