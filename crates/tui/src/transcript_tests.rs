use super::*;

const WIDTH: usize = 40;

fn texts(lines: &[Line]) -> Vec<String> {
    lines
        .iter()
        .map(|line| line.text().trim_end().to_owned())
        .collect()
}

fn view(transcript: &mut Transcript, height: usize) -> Vec<String> {
    texts(&transcript.view(WIDTH, height, Style::default()))
}

fn all(transcript: &mut Transcript) -> Vec<String> {
    view(transcript, 100)
}

fn numbered(count: usize) -> Transcript {
    let mut transcript = Transcript::default();
    for index in 0..count {
        transcript.note(NoteKind::Notice, format!("note {index}"));
    }
    transcript
}

#[test]
fn text_is_shown_only_as_it_is_revealed() {
    let mut transcript = Transcript::default();
    transcript.text("\n\nHello world");
    assert_eq!(transcript.backlog(), 11);
    assert_eq!(all(&mut transcript), Vec::<String>::new());

    transcript.reveal(5);
    assert_eq!(transcript.backlog(), 6);
    assert_eq!(all(&mut transcript), ["", "• Hello"]);

    transcript.reveal(100);
    transcript.end_turn();
    assert_eq!(all(&mut transcript), ["", "• Hello world"]);
}

#[test]
fn a_streamed_answer_ends_up_like_one_rendered_at_once() {
    let source = "First paragraph with words.\n\n```rust\nfn main() {}\n```\n\n- one\n- two\n\nLast one, long enough to wrap.";
    let mut streamed = Transcript::default();
    streamed.text(source);
    while streamed.backlog() > 0 {
        streamed.reveal(3);
        all(&mut streamed);
    }
    streamed.end_turn();

    let mut whole = Transcript::default();
    whole.text(source);
    whole.reveal(usize::MAX);
    whole.end_turn();
    assert_eq!(all(&mut streamed), all(&mut whole));
    assert_eq!(
        all(&mut whole),
        [
            "",
            "• First paragraph with words.",
            "",
            "  rust",
            "  │ fn main() {}",
            "",
            "  • one",
            "  • two",
            "",
            "  Last one, long enough to wrap.",
        ]
    );
}

#[test]
fn a_tool_shows_below_the_text_that_is_still_appearing() {
    let mut transcript = Transcript::default();
    transcript.text("Let me look.");
    transcript.tool_started("1".into(), "read".into(), "src/main.rs".into());
    transcript.tool_finished("1", false, "src/main.rs · 120 lines", &[], &[]);
    transcript.reveal(3);
    assert_eq!(
        all(&mut transcript),
        ["", "• Let", "", "  · Read src/main.rs (120 lines)"]
    );
    transcript.reveal(usize::MAX);
    assert_eq!(
        all(&mut transcript),
        ["", "• Let me look.", "", "  · Read src/main.rs (120 lines)"]
    );
}

#[test]
fn consecutive_tools_stay_together_and_stop_with_the_turn() {
    let mut transcript = Transcript::default();
    transcript.user("fix it".into());
    transcript.tool_started("a".into(), "bash".into(), "cargo test".into());
    transcript.tool_running("a");
    transcript.tool_finished("a", true, "exit code 1", &[], &[]);
    transcript.tool_started("b".into(), "bash".into(), "cargo build".into());
    assert_eq!(
        all(&mut transcript),
        [
            "",
            "› fix it",
            "",
            "  × Ran cargo test",
            "    └ exit code 1",
            "  • Running cargo build"
        ]
    );
    assert!(transcript.has_running_tools());

    transcript.end_turn();
    assert!(!transcript.has_running_tools());
    assert_eq!(all(&mut transcript).last().unwrap(), "    └ stopped");
}

#[test]
fn command_output_is_short_and_annotations_stay_on_their_own_call() {
    let mut t = Transcript::default();
    t.tool_started("1".into(), "bash".into(), "cargo check".into());
    t.tool_started("2".into(), "find".into(), "src/main.rs:8".into());
    t.tool_finished(
        "2",
        false,
        "1 snippet",
        &[Part::text("code\n>    8 | let x = 1;\nnext")],
        &[],
    );
    t.tool_finished(
        "1",
        false,
        "ok",
        &[Part::text("one\ntwo\nthree\nfour\n[ok]")],
        &[],
    );
    let view = all(&mut t);
    assert_eq!(view[1], "  · Ran cargo check (ok)");
    assert_eq!(view[2], "    └ one");
    assert!(view.contains(&"      … 1 more lines".to_owned()));
    assert!(view.last().unwrap().contains("8 | let x = 1;"));
    assert!(!view.join("").contains("[ok]"));
    for width in [1, 5, 14, 40] {
        assert!(
            t.view(width, 50, Style::default())
                .iter()
                .all(|line| line.width() <= width)
        );
    }
}

#[test]
fn edit_preview_excludes_unchanged_lines() {
    let mut t = Transcript::default();
    t.tool_started("1".into(), "update".into(), "file".into());
    let change = FileChange {
        path: "file".into(),
        old: Some("a\nb\n".into()),
        new: "a\nx\nb\n".into(),
    };
    t.tool_finished("1", false, "file · 1 edit", &[], &[change]);
    assert_eq!(
        all(&mut t),
        ["", "  · Edited file (1 edit)", "    └ + 2  x"]
    );
}

#[test]
fn a_new_message_starts_a_new_reply_after_the_tools() {
    let mut transcript = Transcript::default();
    transcript.text("One.");
    transcript.tool_started("a".into(), "read".into(), "x".into());
    transcript.tool_finished("a", false, "", &[], &[]);
    transcript.text("Two.");
    transcript.reveal(usize::MAX);
    assert_eq!(
        all(&mut transcript),
        ["", "• One.", "", "  · Read x", "", "• Two."]
    );
}

#[test]
fn long_user_messages_and_notes_hang_under_their_mark() {
    let mut transcript = Transcript::default();
    transcript.user("please update the readme and the docs folder too".into());
    transcript.note(
        NoteKind::Error,
        "the API key was rejected: check it and try again",
    );
    assert_eq!(
        all(&mut transcript),
        [
            "",
            "› please update the readme and the",
            "  docs folder too",
            "",
            "  × the API key was rejected: check it",
            "    and try again",
        ]
    );
}

#[test]
fn an_answer_that_starts_over_replaces_the_partial_one() {
    let mut transcript = Transcript::default();
    transcript.user("hi".into());
    transcript.text("Done block.\n\nHalf block");
    transcript.reveal(usize::MAX);
    transcript.drop_open_reply();
    assert_eq!(transcript.backlog(), 0);
    assert_eq!(all(&mut transcript), ["", "› hi"]);

    transcript.text("Fresh answer.");
    transcript.reveal(usize::MAX);
    assert_eq!(all(&mut transcript), ["", "› hi", "", "• Fresh answer."]);
}

#[test]
fn the_view_follows_the_end_until_it_is_scrolled() {
    let mut transcript = numbered(20);
    assert_eq!(
        view(&mut transcript, 3),
        ["  · note 17", "  · note 18", "  · note 19"]
    );
    transcript.scroll(-4);
    assert!(!transcript.is_following());
    assert_eq!(
        view(&mut transcript, 3),
        ["  · note 13", "  · note 14", "  · note 15"]
    );

    transcript.note(NoteKind::Notice, "note 20");
    assert_eq!(view(&mut transcript, 3)[0], "  · note 13");

    transcript.scroll(4);
    assert!(!transcript.is_following());
    transcript.scroll(1);
    assert!(transcript.is_following());
    assert_eq!(view(&mut transcript, 3)[2], "  · note 20");
}

#[test]
fn scrolling_stops_at_both_ends() {
    let mut transcript = numbered(6);
    view(&mut transcript, 4);
    transcript.scroll(-100);
    assert_eq!(
        view(&mut transcript, 4),
        ["", "  · note 0", "  · note 1", "  · note 2"]
    );
    transcript.scroll(-3);
    assert_eq!(view(&mut transcript, 4)[1], "  · note 0");
    transcript.scroll(100);
    assert!(transcript.is_following());

    transcript.scroll_to_start();
    assert_eq!(view(&mut transcript, 4)[1], "  · note 0");
    transcript.scroll_to_end();
    assert_eq!(view(&mut transcript, 4)[3], "  · note 5");

    transcript.scroll_page(-1);
    assert_eq!(view(&mut transcript, 4)[3], "  · note 3");
}

#[test]
fn a_short_conversation_does_not_scroll() {
    let mut transcript = numbered(2);
    view(&mut transcript, 10);
    transcript.scroll(-5);
    transcript.scroll_to_start();
    assert!(transcript.is_following());
}

#[test]
fn a_new_width_wraps_again_and_keeps_the_place() {
    let mut transcript = Transcript::default();
    let words: String = (0..200).map(|index| format!("w{index} ")).collect();
    transcript.user(words);
    transcript.view(60, 8, Style::default());
    transcript.scroll(-6);
    let before = texts(&transcript.view(60, 8, Style::default()));
    let narrow = texts(&transcript.view(30, 8, Style::default()));
    assert!(narrow.iter().all(|line| width_of(line) <= 30), "{narrow:?}");
    let first_word = |lines: &[String]| {
        lines[0]
            .split_whitespace()
            .find_map(|word| word.strip_prefix('w')?.parse::<usize>().ok())
            .unwrap()
    };
    let drift = first_word(&before).abs_diff(first_word(&narrow));
    assert!(drift < 20, "the view moved {drift} words");
    assert_eq!(texts(&transcript.view(60, 8, Style::default())).len(), 8);
}

fn select(transcript: &mut Transcript, from: (usize, usize), to: (usize, usize)) -> String {
    transcript.press(from.0, from.1);
    transcript.drag(to.0, to.1);
    transcript.selected_text().unwrap()
}

#[test]
fn a_selection_joins_wrapped_lines_and_skips_the_decoration() {
    let mut transcript = Transcript::default();
    transcript.text("A sentence that is long enough to wrap here.\n\n```rust\nfn main() {\n\n    run();\n}\n```");
    transcript.reveal(usize::MAX);
    transcript.end_turn();
    assert_eq!(
        all(&mut transcript),
        [
            "",
            "• A sentence that is long enough to",
            "  wrap here.",
            "",
            "  rust",
            "  │ fn main() {",
            "  │",
            "  │     run();",
            "  │ }",
        ]
    );
    assert_eq!(
        select(&mut transcript, (0, 0), (50, 0)),
        "A sentence that is long enough to wrap here.\n\nfn main() {\n\n    run();\n}"
    );
    assert_eq!(select(&mut transcript, (7, 8), (5, 7)), "main() {\n\n    r");
}

#[test]
fn selected_columns_are_highlighted() {
    let mut transcript = Transcript::default();
    transcript.user("hello world".into());
    view(&mut transcript, 10);
    transcript.press(1, 2);
    transcript.drag(1, 6);
    let lines = transcript.view(WIDTH, 10, Style::default());
    let marked: String = lines[1]
        .spans
        .iter()
        .filter(|span| span.style.bg == theme::selection().bg)
        .map(|span| span.text.as_str())
        .collect();
    assert_eq!(marked, "hello");
    transcript.clear_selection();
    assert_eq!(transcript.selected_text(), None);
}

#[test]
fn a_click_selects_nothing_and_a_double_click_takes_the_word() {
    let mut transcript = Transcript::default();
    transcript.user("open `src/main.rs`, please".into());
    view(&mut transcript, 10);
    transcript.press(1, 12);
    assert_eq!(transcript.selected_text(), None);
    transcript.press_word(1, 12);
    assert_eq!(transcript.selected_text().as_deref(), Some("src/main.rs"));
    transcript.press_word(1, 6);
    assert_eq!(transcript.selected_text(), None);
}
