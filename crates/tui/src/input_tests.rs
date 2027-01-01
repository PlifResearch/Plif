use super::*;

fn key(code: KeyCode, modifiers: KeyModifiers) -> Event {
    Event::Key(KeyEvent::new(code, modifiers))
}

fn release(code: KeyCode) -> Event {
    Event::Key(KeyEvent::new_with_kind(
        code,
        KeyModifiers::NONE,
        KeyEventKind::Release,
    ))
}

fn chars(text: &str) -> Vec<Event> {
    text.chars()
        .flat_map(|character| {
            let code = if character == '\n' {
                KeyCode::Enter
            } else {
                KeyCode::Char(character)
            };
            [key(code, KeyModifiers::NONE), release(code)]
        })
        .collect()
}

#[test]
fn a_single_key_stays_a_key() {
    let inputs = group(vec![
        key(KeyCode::Enter, KeyModifiers::NONE),
        release(KeyCode::Enter),
    ]);
    assert_eq!(
        inputs,
        [Input::Key(KeyEvent::new(
            KeyCode::Enter,
            KeyModifiers::NONE
        ))]
    );
}

#[test]
fn a_burst_of_keys_becomes_one_paste_with_its_newlines() {
    let inputs = group(chars("fn main() {\n    run();\n}"));
    assert_eq!(
        inputs,
        [Input::Paste("fn main() {\n    run();\n}".to_owned())]
    );
}

#[test]
fn control_keys_split_a_burst() {
    let mut events = chars("ab");
    events.push(key(KeyCode::Char('c'), KeyModifiers::CONTROL));
    events.extend(chars("de"));
    let inputs = group(events);
    assert_eq!(
        inputs,
        [
            Input::Paste("ab".to_owned()),
            Input::Key(KeyEvent::new(KeyCode::Char('c'), KeyModifiers::CONTROL)),
            Input::Paste("de".to_owned()),
        ]
    );
}

#[test]
fn altgr_characters_are_text() {
    let altgr = KeyEvent::new(
        KeyCode::Char('@'),
        KeyModifiers::CONTROL | KeyModifiers::ALT,
    );
    assert_eq!(typed(&altgr), Some('@'));
    let control = KeyEvent::new(KeyCode::Char('a'), KeyModifiers::CONTROL);
    assert_eq!(typed(&control), None);
    let alt = KeyEvent::new(KeyCode::Char('v'), KeyModifiers::ALT);
    assert_eq!(typed(&alt), None);
}

#[test]
fn bracketed_pastes_and_resizes_pass_through() {
    let inputs = group(vec![
        Event::Paste("hello".to_owned()),
        Event::Resize(80, 24),
        Event::FocusGained,
    ]);
    assert_eq!(
        inputs,
        [
            Input::Paste("hello".to_owned()),
            Input::Resize(80, 24),
            Input::Focused
        ]
    );
}

#[test]
fn a_short_answer_typed_under_load_still_submits() {
    let inputs = group(chars("yes\n"));
    assert_eq!(
        inputs,
        "yes\n"
            .chars()
            .map(|character| {
                let code = if character == '\n' {
                    KeyCode::Enter
                } else {
                    KeyCode::Char(character)
                };
                Input::Key(KeyEvent::new(code, KeyModifiers::NONE))
            })
            .collect::<Vec<_>>()
    );
    assert_eq!(
        group(chars("x=1\ny=2")),
        [Input::Paste("x=1\ny=2".to_owned())]
    );
    assert_eq!(
        group(chars("cargo test --workspace\n")),
        [Input::Paste("cargo test --workspace\n".to_owned())]
    );
}

fn mouse(kind: MouseEventKind, modifiers: KeyModifiers) -> MouseEvent {
    MouseEvent {
        kind,
        column: 4,
        row: 2,
        modifiers,
    }
}

#[test]
fn wheel_notches_add_up_and_the_zoom_gesture_is_ignored() {
    let up = Event::Mouse(mouse(MouseEventKind::ScrollUp, KeyModifiers::NONE));
    let down = Event::Mouse(mouse(MouseEventKind::ScrollDown, KeyModifiers::NONE));
    let zoom = Event::Mouse(mouse(MouseEventKind::ScrollUp, KeyModifiers::CONTROL));
    assert_eq!(group(vec![up.clone(), up]), [Input::Scroll(-6)]);
    assert_eq!(group(vec![down]), [Input::Scroll(3)]);
    assert_eq!(group(vec![zoom]), []);
}

#[test]
fn a_wheel_that_arrives_as_arrow_keys_still_scrolls() {
    let arrow = |code| key(code, KeyModifiers::NONE);
    let notch: Vec<Event> = (0..4)
        .flat_map(|_| [arrow(KeyCode::Up), release(KeyCode::Up)])
        .collect();
    assert_eq!(group(notch), [Input::Scroll(-4)]);
    assert_eq!(group(vec![arrow(KeyCode::Down); 3]), [Input::Scroll(3)]);
    assert_eq!(group(vec![arrow(KeyCode::Up); 2]).len(), 2);
}

#[test]
fn only_the_buttons_plif_uses_reach_the_interface() {
    let press = mouse(MouseEventKind::Down(MouseButton::Left), KeyModifiers::NONE);
    let moved = mouse(MouseEventKind::Moved, KeyModifiers::NONE);
    let middle = mouse(
        MouseEventKind::Down(MouseButton::Middle),
        KeyModifiers::NONE,
    );
    assert_eq!(group(vec![Event::Mouse(press)]), [Input::Mouse(press)]);
    assert_eq!(group(vec![Event::Mouse(moved), Event::Mouse(middle)]), []);
}

#[test]
fn a_burst_of_resizes_keeps_only_the_last_size() {
    let inputs = group(vec![
        Event::Resize(80, 24),
        Event::Resize(90, 30),
        Event::Resize(100, 40),
    ]);
    assert_eq!(inputs, [Input::Resize(100, 40)]);
}
