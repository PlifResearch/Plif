use super::*;

fn texts(lines: &[Line]) -> Vec<String> {
    lines.iter().map(Line::text).collect()
}

#[test]
fn words_wrap_at_spaces_and_drop_the_break_space() {
    let lines = wrap(&Line::raw("the quick brown fox jumps over"), 10);
    assert_eq!(texts(&lines), ["the quick", "brown fox", "jumps over"]);
}

#[test]
fn long_words_are_split() {
    let lines = wrap(&Line::raw("supercalifragilistic word"), 8);
    assert_eq!(texts(&lines), ["supercal", "ifragili", "stic", "word"]);
}

#[test]
fn leading_indentation_survives_and_styles_are_kept() {
    let bold = Style::default().bold();
    let line = Line::raw("  hello ").with("bold world", bold);
    let lines = wrap(&line, 12);
    assert_eq!(texts(&lines), ["  hello bold", "world"]);
    assert_eq!(lines[1].spans[0].style, bold);
}

#[test]
fn wide_characters_count_double() {
    let lines = wrap(&Line::raw("日本語のテキスト"), 6);
    assert_eq!(texts(&lines), ["日本語", "のテキ", "スト"]);
    assert!(lines.iter().all(|line| line.width() <= 6));
}

#[test]
fn hard_wrap_keeps_every_space() {
    let lines = wrap_hard(&Line::raw("    let x = 1;"), 6);
    assert_eq!(texts(&lines), ["    le", "t x = ", "1;"]);
}

#[test]
fn control_characters_never_reach_the_terminal() {
    let line = Line::raw("ok\u{1b}[2Jdone\ttab\r");
    assert_eq!(line.text(), "ok[2Jdone    tab");
}

#[test]
fn truncation_adds_an_ellipsis() {
    let line = Line::raw("abcdefghij");
    assert_eq!(line.truncate(5).text(), "abcd…");
    assert_eq!(line.truncate(20).text(), "abcdefghij");
}

#[test]
fn wrapped_rows_remember_how_they_were_joined() {
    let joins = |lines: Vec<Line>| lines.iter().map(|line| line.join).collect::<Vec<_>>();
    assert_eq!(
        joins(wrap(&Line::raw("two words"), 5)),
        [Join::Break, Join::Space]
    );
    assert_eq!(
        joins(wrap(&Line::raw("supercalifragilistic word"), 8)),
        [Join::Break, Join::Glue, Join::Glue, Join::Space]
    );
    assert_eq!(
        joins(wrap_hard(&Line::raw("let x = 1;"), 6)),
        [Join::Break, Join::Glue]
    );
}

#[test]
fn the_gutter_is_neither_copied_nor_highlighted() {
    let line = Line::raw("let 日本 = 1;").behind(Line::raw("│ "));
    assert_eq!(line.slice(&(0..usize::MAX)), "let 日本 = 1;");
    assert_eq!(line.slice(&(7..9)), "日本");
    let marked = line.highlight(&(0..5), Style::default().bold());
    assert_eq!(marked.text(), line.text());
    assert_eq!(marked.spans[1].text, "let");
    assert!(marked.spans[1].style.bold);
}

#[test]
fn words_end_at_spaces_and_brackets() {
    let line = Line::raw("see (src/main.rs:12) now");
    assert_eq!(line.word_at(8), Some(5..19));
    assert_eq!(line.word_at(4), None);
    assert_eq!(line.word_at(3), None);
    assert_eq!(line.word_at(23), Some(21..24));
    assert_eq!(line.word_at(90), None);
}

#[test]
fn invisible_characters_are_spelled_out_where_they_could_mislead() {
    assert_eq!(
        expose_invisible("rm \u{202e}gpj.a\u{200b} ✓ ação"),
        "rm \\u{202e}gpj.a\\u{200b} ✓ ação"
    );
}
