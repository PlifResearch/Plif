use super::*;

#[test]
fn the_composer_fills_each_row_and_marks_the_first_row() {
    let lines = boxed(vec![Line::raw("hello"), Line::raw("world")], 20);
    let texts: Vec<String> = lines.iter().map(Line::text).collect();
    assert_eq!(
        texts,
        [
            "╭──────────────────╮",
            "│ › hello          │",
            "│   world          │",
            "╰──────────────────╯",
        ]
    );
    assert!(lines.iter().all(|line| line.width() == 20));
    assert!(
        lines[1..3]
            .iter()
            .flat_map(|line| &line.spans)
            .all(|span| span.style.bg == theme::panel().bg)
    );
}

#[test]
fn long_rows_are_cut_inside_the_box() {
    let lines = boxed(vec![Line::raw(&"x".repeat(50))], 20);
    assert_eq!(lines[1].width(), 20);
    assert!(lines[1].text().ends_with("… │"));
}

#[test]
fn centering_pads_the_left_side() {
    assert_eq!(centered(Line::raw("abcd"), 10).text(), "   abcd");
    assert_eq!(indented(Line::default(), 4).text(), "");
}

#[test]
fn the_right_side_is_dropped_when_it_does_not_fit() {
    let line = |width| justified(Line::raw("model · folder"), Line::raw("2k tokens"), width).text();
    assert_eq!(line(30), "model · folder       2k tokens");
    assert_eq!(line(20), "model · folder");
}

#[test]
fn a_summary_is_cut_and_then_dropped_as_the_width_shrinks() {
    let row = |width| choice("name", "a long explanation", true, 8, width).text();
    assert_eq!(row(40), "› name       a long explanation");
    assert_eq!(row(27), "› name       a long explan…");
    assert_eq!(row(20), "› name");
    assert_eq!(row(5), "› na…");
    assert_eq!(
        choice("name", "short", false, 4, 14).text(),
        "  name   short"
    );
    let path = "@crates/tui/src/app/view.rs";
    assert_eq!(
        choice(path, "file", true, 20, 80).text(),
        format!("› {path}   file")
    );
    assert_eq!(
        choice(path, "file", true, 20, 32).text(),
        format!("› {path}")
    );
}
