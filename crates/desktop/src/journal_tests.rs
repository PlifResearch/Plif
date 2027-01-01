use std::sync::Arc;

use serde_json::json;

use super::Journal;
use crate::chats::{Chats, Record};
use crate::contract::{Outcome, PlifEvent};

#[test]
fn saves_what_the_screen_needs_to_show_the_chat_again() {
    let dir = tempfile::tempdir().unwrap();
    let chats = Arc::new(Chats::new(dir.path().to_path_buf()));
    let mut journal = Journal::new(
        Arc::clone(&chats),
        "/p".into(),
        "a-1".into(),
        Record::default(),
    );
    journal.saw(&PlifEvent::Warning { text: "w".into() });
    journal.save("").unwrap();
    assert!(chats.list().is_empty());
    journal.said("oi", &[], &[], &[]);
    journal.saw(&PlifEvent::TurnStarted);
    journal.saw(&PlifEvent::TextDelta { text: "ol".into() });
    journal.saw(&PlifEvent::TextDelta { text: "á".into() });
    journal.saw(&PlifEvent::TurnEnded {
        outcome: Outcome::Completed,
        armed_monitors: 2,
    });
    journal.save("").unwrap();
    let saved = chats.read("/p", "a-1").unwrap().journal;
    assert_eq!(
        saved,
        vec![
            json!({"type":"warning","text":"w"}),
            json!({"type":"user_message","text":"oi","paths":[],"skills":[],"images":[]}),
            json!({"type":"text_delta","text":"olá"}),
            json!({"type":"turn_ended","outcome":{"type":"completed"},"armed_monitors":0}),
        ]
    );
}
