use super::*;

fn call(arguments: &str) -> ToolCall {
    ToolCall {
        id: "c".to_owned(),
        name: "bash".to_owned(),
        arguments: arguments.to_owned(),
    }
}

fn fail(breaker: &mut Breaker, arguments: &str) -> ToolOutput {
    breaker.record(&call(arguments), ToolOutput::error("boom"))
}

#[test]
fn trips_on_the_fourth_identical_failure_and_stops_on_the_sixth() {
    let mut breaker = Breaker::default();
    for _ in 0..3 {
        assert_eq!(fail(&mut breaker, r#"{"command":"make"}"#).content.len(), 1);
    }
    let fourth = fail(&mut breaker, r#"{ "command" : "make" }"#);

    assert_eq!(fourth.content.len(), 2);
    assert!(breaker.blocks(&call(r#"{"command":"make"}"#)));
    assert!(!breaker.blocks(&call(r#"{"command":"make test"}"#)));
    assert!(breaker.stuck_on().is_none());

    fail(&mut breaker, r#"{"command":"make"}"#);
    fail(&mut breaker, r#"{"command":"make"}"#);
    assert_eq!(breaker.stuck_on(), Some("bash"));
}

#[test]
fn a_success_or_a_different_failure_resets_the_streak() {
    let mut breaker = Breaker::default();
    for _ in 0..3 {
        fail(&mut breaker, r#"{"command":"make"}"#);
    }
    breaker.record(&call(r#"{"command":"ls"}"#), ToolOutput::ok("ok", "ok"));
    for _ in 0..3 {
        fail(&mut breaker, r#"{"command":"make"}"#);
    }
    assert!(!breaker.blocks(&call(r#"{"command":"make"}"#)));

    fail(&mut breaker, r#"{"command":"other"}"#);
    fail(&mut breaker, r#"{"command":"make"}"#);
    assert!(!breaker.blocks(&call(r#"{"command":"make"}"#)));
}
