use crossterm::event::KeyModifiers;

use super::*;

fn press(code: KeyCode) -> KeyEvent {
    KeyEvent::new(code, KeyModifiers::NONE)
}

fn items(count: usize) -> Vec<(String, String)> {
    (0..count)
        .map(|index| (format!("model-{index}"), String::new()))
        .collect()
}

fn texts(lines: &[Line]) -> Vec<String> {
    lines
        .iter()
        .map(|line| line.text().trim_end().to_owned())
        .collect()
}

#[test]
fn keys_are_masked_except_for_their_last_characters() {
    let mut field = Field::masked();
    field.insert("sk-0123456789abcd\n");
    let (line, column) = field.view(40);
    assert_eq!(line.text(), format!("{}abcd", "•".repeat(13)));
    assert_eq!(column, 17);
    assert_eq!(field.value(), "sk-0123456789abcd");

    let mut short = Field::masked();
    short.insert("secret");
    assert_eq!(short.view(40).0.text(), "••••••");
}

#[test]
fn long_values_scroll_to_keep_the_cursor_visible() {
    let field = Field::plain("https://api.example.com/v1/some/long/path");
    let (line, column) = field.view(10);
    assert_eq!(line.text(), "long/path");
    assert_eq!(column, 9);
}

#[test]
fn a_short_list_is_picked_with_the_arrows() {
    let mut picker = Picker::new(
        vec![("a".into(), "first".into()), ("b".into(), "second".into())],
        Some("b"),
    );
    assert!(picker.filter().is_none());
    assert_eq!(picker.choice().as_deref(), Some("b"));
    picker.key(&press(KeyCode::Down));
    assert_eq!(picker.choice().as_deref(), Some("a"));
    assert_eq!(texts(&picker.lines(40)), ["› a   first", "  b   second"]);
}

#[test]
fn a_long_list_filters_as_you_type() {
    let mut picker = Picker::new(items(20), None);
    assert_eq!(picker.lines(40).len(), VISIBLE_ITEMS + 1);
    for character in "MODEL-1".chars() {
        picker.key(&press(KeyCode::Char(character)));
    }
    assert_eq!(picker.choice().as_deref(), Some("model-1"));
    picker.key(&press(KeyCode::Down));
    assert_eq!(picker.choice().as_deref(), Some("model-10"));
    picker.insert("zzz");
    assert_eq!(picker.choice().as_deref(), Some("MODEL-1zzz"));
    assert_eq!(
        texts(&picker.lines(40)),
        ["no match, enter uses what you typed"]
    );
}

#[test]
fn without_a_list_the_model_is_typed() {
    let mut picker = Picker::new(Vec::new(), None);
    assert_eq!(picker.choice(), None);
    picker.insert("my/model");
    assert_eq!(picker.choice().as_deref(), Some("my/model"));
    assert!(picker.lines(40).is_empty());
}
