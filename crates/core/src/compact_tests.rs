use super::*;
use plif_protocol::{AssistantMessage, Image, ToolCall, ToolResult};

#[test]
fn chooses_an_early_threshold_for_flash_and_honors_overrides() {
    for model in [
        "deepseek-flash",
        "DeepSeek-V4.1-Flash",
        "deepseek/deepseek-v4-flash",
    ] {
        assert_eq!(threshold(model, None), 600_000);
        assert_eq!(threshold(model, Some(37)), 37);
    }
    assert_eq!(threshold("custom", Some(0)), 0);
}

#[test]
fn handoff_avoids_hidden_reasoning_images_and_bulk_logs() {
    let history = [
        Message::User(vec![
            Part::text("revisar"),
            Part::Image(Image {
                media_type: "image/png".into(),
                data: "imagebytes".into(),
            }),
        ]),
        Message::Assistant(AssistantMessage {
            reasoning: "hidden".into(),
            text: String::new(),
            tool_calls: vec![ToolCall {
                id: "r1".into(),
                name: "read".into(),
                arguments: "src/main.rs".into(),
            }],
        }),
        Message::Tool(ToolResult {
            call_id: "r1".into(),
            content: vec![Part::text(format!("start{}end", "漢".repeat(10000)))],
        }),
    ];
    let text = transcript(&history);
    assert!(text.contains("revisar") && text.contains("src/main.rs"));
    assert!(text.contains("start") && text.contains("end") && text.len() < 9000);
    assert!(!text.contains("imagebytes") && !text.contains("hidden"));
}

fn user(text: &str) -> Message {
    Message::User(vec![Part::text(text)])
}

fn texts(messages: &[Message]) -> Vec<&str> {
    messages
        .iter()
        .map(|message| match message {
            Message::User(parts) => match &parts[..] {
                [Part::Text(text)] => text.as_str(),
                other => panic!("{other:?}"),
            },
            other => panic!("{other:?}"),
        })
        .collect()
}

#[test]
fn the_users_words_are_kept_without_attachments_images_or_notices() {
    let history = [
        Message::Notice("<session_state>\nold\n</session_state>".into()),
        Message::User(vec![
            Part::text("Corrija o parser"),
            Part::text("\n[Attachment \"src/parse.rs\": a preview.]\nfn parse() {}\n"),
            Part::Image(Image {
                media_type: "image/png".into(),
                data: "imagebytes".into(),
            }),
        ]),
        Message::Assistant(AssistantMessage::default()),
        user("agora os testes"),
    ];
    assert_eq!(
        texts(&own_words(&history)),
        ["Corrija o parser", "agora os testes"]
    );
}

#[test]
fn a_long_conversation_keeps_its_first_request_and_the_latest_ones() {
    let mut history = vec![user("first request")];
    history.extend((0..20).map(|index| user(&format!("{index} {}", "x".repeat(5_000)))));
    let kept = own_words(&history);
    let kept = texts(&kept);
    assert_eq!(kept[0], "first request");
    assert!(kept.last().unwrap().starts_with("19 "));
    assert!(kept.len() < 10, "{}", kept.len());
    assert!(kept.iter().map(|text| text.len()).sum::<usize>() <= KEPT_BYTES);

    let huge = own_words(&[user(&"y".repeat(50_000))]);
    assert!(texts(&huge)[0].len() < KEPT_MESSAGE_BYTES + 100);
    let plan = own_words(&[user(&format!("{APPROVED_PLAN}\n{}", "z".repeat(20_000)))]);
    assert!(texts(&plan)[0].len() > 20_000);
}

#[test]
fn the_summarizer_does_not_read_old_states_or_whole_skills() {
    let text = transcript(&[
        Message::Notice("<session_state>\n# Mode: Read Only\n</session_state>".into()),
        Message::Notice(
            "<skill name=\"Review\" version=\"1.0.0\">\nlong instructions\n</skill>".into(),
        ),
        Message::Notice("<notice>\nBackground task t1 finished\n</notice>".into()),
    ]);
    assert!(!text.contains("Read Only") && !text.contains("long instructions"));
    assert!(text.contains("the user attached <skill name=\"Review\" version=\"1.0.0\">"));
    assert!(text.contains("Background task t1 finished"));
}
