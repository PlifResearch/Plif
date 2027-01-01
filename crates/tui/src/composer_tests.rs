use super::*;

fn typed(text: &str) -> Composer {
    let mut composer = Composer::default();
    composer.insert_str(text);
    composer
}

fn rows(composer: &mut Composer, width: usize) -> (Vec<String>, (usize, usize)) {
    let (lines, cursor) = composer.view(width, 10, "");
    (lines.iter().map(Line::text).collect(), cursor)
}

#[test]
fn attachments_are_deleted_as_one_piece() {
    let mut composer = typed("see ");
    composer.insert_attachment(Attachment::Content { id: 1, lines: 42 });
    composer.insert_str(" now");
    assert_eq!(composer.text(), "see [ Pasted Content #1 | 42 Lines ] now");
    for _ in 0..4 {
        composer.backspace();
    }
    assert_eq!(composer.text(), "see [ Pasted Content #1 | 42 Lines ]");
    composer.backspace();
    assert_eq!(composer.text(), "see ");
}

#[test]
fn labels_follow_the_spec() {
    assert_eq!(
        Attachment::Content { id: 2, lines: 1 }.label(),
        "[ Pasted Content #2 | 1 Line ]"
    );
    assert_eq!(Attachment::Image { id: 3 }.label(), "[ Pasted Image #3 ]");
}

#[test]
fn words_and_lines_can_be_jumped_and_deleted() {
    let mut composer = typed("cargo test --workspace");
    composer.word_left();
    composer.word_left();
    composer.delete_word_back();
    assert_eq!(composer.text(), "test --workspace");
    composer.end();
    composer.delete_word_back();
    assert_eq!(composer.text(), "test ");
    composer.insert_str("one\ntwo");
    composer.home();
    composer.delete_to_line_end();
    assert_eq!(composer.text(), "test one\n");
    composer.delete_to_line_start();
    assert_eq!(composer.text(), "test one\n");
    composer.up();
    composer.end();
    composer.delete_to_line_start();
    assert_eq!(composer.text(), "\n");
}

#[test]
fn text_wraps_and_the_cursor_follows() {
    let mut composer = typed("abcdefghij");
    assert_eq!(
        rows(&mut composer, 4),
        (
            vec!["abcd".to_owned(), "efgh".to_owned(), "ij".to_owned()],
            (2, 2)
        )
    );
    let mut full = typed("abcd");
    assert_eq!(
        rows(&mut full, 4),
        (vec!["abcd".to_owned(), String::new()], (1, 0))
    );
    let mut lines = typed("one\ntwo");
    assert_eq!(
        rows(&mut lines, 10),
        (vec!["one".to_owned(), "two".to_owned()], (1, 3))
    );
}

#[test]
fn up_and_down_move_between_rows_then_through_history() {
    let mut composer = typed("first");
    composer.take();
    composer.insert_str("second");
    composer.take();
    composer.insert_str("line one\nline two");
    composer.view(20, 10, "");
    composer.up();
    composer.insert_char('!');
    assert_eq!(composer.text(), "line one!\nline two");
    composer.up();
    assert_eq!(composer.text(), "second");
    composer.up();
    assert_eq!(composer.text(), "first");
    composer.down();
    composer.down();
    assert_eq!(composer.text(), "line one!\nline two");
}

#[test]
fn slash_commands_are_recognised_only_as_a_single_word() {
    assert_eq!(typed("/mo").slash_query(), Some("/mo".to_owned()));
    assert_eq!(typed("/model x").slash_query(), None);
    assert_eq!(typed("a/b").slash_query(), None);
}

#[test]
fn tall_input_scrolls_to_keep_the_cursor_visible() {
    let mut composer = typed("1\n2\n3\n4\n5\n6");
    let (lines, cursor) = composer.view(10, 3, "");
    let texts: Vec<String> = lines.iter().map(Line::text).collect();
    assert_eq!(texts, ["4", "5", "6"]);
    assert_eq!(cursor, (2, 1));
}

#[test]
fn an_empty_composer_shows_the_placeholder() {
    let mut composer = Composer::default();
    let (lines, cursor) = composer.view(30, 5, "Ask anything");
    assert_eq!(lines[0].text(), "Ask anything");
    assert_eq!(cursor, (0, 0));
    assert!(composer.is_empty());
    assert!(typed("  \n ").is_blank());
}

#[test]
fn a_click_moves_the_cursor_to_the_nearest_character() {
    let mut composer = typed("hello\nhi");
    composer.view(20, 5, "");
    composer.place(0, 2);
    composer.insert_str("X");
    assert_eq!(composer.text(), "heXllo\nhi");
    composer.view(20, 5, "");
    composer.place(1, 50);
    composer.insert_str("!");
    assert_eq!(composer.text(), "heXllo\nhi!");
}
