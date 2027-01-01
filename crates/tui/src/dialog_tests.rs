use super::*;
use plif_protocol::{Choice, Question};

fn key(d: &mut Dialog, code: KeyCode) -> Option<Reply> {
    d.key(&KeyEvent::new(code, KeyModifiers::NONE))
}

#[test]
fn multi_select_and_custom_response_preserve_question_order() {
    let q = Question {
        question: "Choose".into(),
        multi_select: true,
        options: ["A", "B"]
            .into_iter()
            .map(|label| Choice {
                label: label.to_owned(),
                description: String::new(),
            })
            .collect(),
    };
    let mut d = Dialog::new(2, Interaction::Questions(vec![q.clone(), q]));
    key(&mut d, KeyCode::Char(' '));
    key(&mut d, KeyCode::Down);
    key(&mut d, KeyCode::Char(' '));
    assert_eq!(key(&mut d, KeyCode::Enter), None);
    d.paste("my choice");
    assert_eq!(
        key(&mut d, KeyCode::Enter),
        Some(Reply::Answers(vec![
            vec!["A".into(), "B".into()],
            vec!["my choice".into()]
        ]))
    );
}

#[test]
fn edits_a_plan_before_explicit_approval() {
    let mut d = Dialog::new(
        1,
        Interaction::Plan {
            path: "plan.md".into(),
            markdown: "Initial".into(),
        },
    );
    let ctrl_g = KeyEvent::new(KeyCode::Char('g'), KeyModifiers::CONTROL);
    d.key(&ctrl_g);
    d.paste(" revised");
    d.key(&ctrl_g);
    key(&mut d, KeyCode::Down);
    assert_eq!(
        key(&mut d, KeyCode::Enter),
        Some(Reply::Approve {
            markdown: "Initial revised".into(),
            clear: true
        })
    );
}
