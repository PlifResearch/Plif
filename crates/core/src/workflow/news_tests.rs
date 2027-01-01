use super::super::board::tests::{agent, workflow};
use super::*;

fn working(id: &str, label: &str) -> Agent {
    let mut agent = agent(id, label);
    agent.run();
    agent
}

fn finished(report: &str) -> (Agent, News) {
    let mut agent = working("a1", "Lexer");
    let folder = tempfile::tempdir().unwrap();
    let news = ended(
        &mut agent,
        End::Completed(report.to_owned()),
        None,
        folder.path(),
    );
    (agent, news)
}

#[test]
fn durations_read_like_a_clock() {
    for (seconds, shown) in [(9, "9s"), (61, "1m 01s"), (3_720, "1h 02m")] {
        assert_eq!(duration(Duration::from_secs(seconds)), shown);
    }
}

#[test]
fn only_a_last_line_that_asks_makes_an_agent_wait() {
    for (report, question) in [
        (
            "Half done.\n\nNeeds: A or B? I would take A.",
            Some("A or B? I would take A."),
        ),
        ("Half done.\n**needs:** A or B?\n\n", Some("A or B?")),
        ("Needs: A or B?\nI took A.", None),
        ("The parser needs: care.", None),
        ("Needs:", None),
        ("é", None),
        ("", None),
    ] {
        assert_eq!(needs(report).as_deref(), question, "{report}");
    }
}

#[test]
fn a_report_reaches_the_main_as_a_claim_and_a_question_as_a_question() {
    let (agent, news) = finished("Changed src/lexer.rs.");
    assert_eq!(agent.status, AgentStatus::Completed);
    assert!(news.wakes);
    assert!(
        news.headline.starts_with("a1 (Lexer) finished · "),
        "{}",
        news.headline
    );
    assert!(
        news.text.contains("Take it as a claim to check"),
        "{}",
        news.text
    );

    let (agent, news) = finished("Stuck.\nNeeds: A or B?");
    assert_eq!(agent.status, AgentStatus::Waiting);
    assert_eq!(agent.hold, Some(Hold::Answer));
    assert_eq!(news.headline, "a1 (Lexer) needs an answer: A or B?");
}

#[test]
fn a_long_report_is_cut_and_the_whole_of_it_is_in_a_file() {
    let mut agent = working("a1", "Lexer");
    let folder = tempfile::tempdir().unwrap();
    let report = format!("{}THE END", "word ".repeat(4_000));

    let news = ended(
        &mut agent,
        End::Completed(report.clone()),
        None,
        folder.path(),
    );

    assert!(news.text.chars().count() < REPORT_CHARS + 600);
    // (HotFix) | fixing the path separator on Windows.
    let path = folder.path().join("agents").join("a1-0.md");
    assert!(
        news.text.contains(&path.display().to_string()),
        "{}",
        news.text
    );
    assert_eq!(std::fs::read_to_string(path).unwrap(), report);
}

#[test]
fn news_name_who_is_still_at_work_and_a_quiet_moment_brings_a_digest() {
    let mut workflow = workflow(vec![working("a1", "Lexer"), working("a2", "Cli")]);
    let folder = tempfile::tempdir().unwrap();
    let news = ended(
        &mut workflow.agents[0],
        End::Failed("HTTP 500".to_owned()),
        None,
        folder.path(),
    );

    let told = deliver(vec![news], Some(&mut workflow));
    assert!(told.wakes);
    assert_eq!(told.headline, "a1 (Lexer) failed: HTTP 500");
    assert!(
        told.text.contains("Still at work:\n- a2 (Cli) · working"),
        "{}",
        told.text
    );

    workflow.agents[1].calls = 4;
    let digest = deliver(Vec::new(), Some(&mut workflow));
    assert!(!digest.wakes);
    assert_eq!(digest.headline, "Looking in on the agents");
    assert!(
        digest.text.contains("(4 since you last heard)"),
        "{}",
        digest.text
    );
    assert!(!digest.text.contains("a1 (Lexer)"), "{}", digest.text);

    workflow.agents[1].rest(AgentStatus::Completed);
    let last = deliver(
        vec![News {
            headline: String::new(),
            text: "The user interrupted.".to_owned(),
            wakes: false,
        }],
        Some(&mut workflow),
    );
    assert!(!last.wakes);
    assert_eq!(
        last.text,
        "The user interrupted.\n\nNo other agent is at work."
    );
}

#[test]
fn the_whole_picture_lists_every_phase_with_its_agents() {
    let mut workflow = workflow(vec![working("a1", "Lexer"), agent("a2", "Cli")]);
    workflow.agents[1].phase = 1;
    workflow.agents[0].rest(AgentStatus::Completed);
    workflow.agents[0].merged = true;
    workflow.current = 1;

    let text = whole(&mut workflow);

    assert!(
        text.starts_with("Workflow w1 · Split the parser · goal: tests pass\n1. Map (completed)\n   - a1 (Lexer) · finished and merged"),
        "{text}"
    );
    assert!(
        text.contains("2. Build (running)\n   - a2 (Cli) · waits for a free slot"),
        "{text}"
    );
    assert!(text.ends_with("3. Check (pending)"), "{text}");
}
