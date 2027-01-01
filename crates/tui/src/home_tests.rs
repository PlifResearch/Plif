use super::*;

fn texts(lines: &[Line]) -> Vec<String> {
    lines
        .iter()
        .map(|line| line.text().trim().to_owned())
        .collect()
}

#[test]
fn a_roomy_screen_shows_the_wordmark_and_the_shortcuts() {
    let lines = body(80, 20, Vec::new(), "~/project");
    assert_eq!(lines.len(), 20);
    let texts = texts(&lines);
    let top = texts.iter().position(|line| !line.is_empty()).unwrap();
    assert_eq!(top, 5);
    assert!(texts[top].starts_with('╭') && texts[top].ends_with('╮'));
    assert!(texts[top + 2].contains(&format!("Plif  {VERSION}")));
    assert!(texts[top + 3].contains("~/project"));
    assert!(texts.iter().any(|line| line.contains(WORDMARK[0].trim())));
    assert!(texts.iter().any(|line| line.contains("/plan")));
}

#[test]
fn smaller_screens_drop_the_details_first() {
    let compact = texts(&body(80, 7, Vec::new(), "~/project"));
    assert!(compact.iter().any(|line| line.contains(VERSION)));
    assert!(!compact.iter().any(|line| line.contains('█')));
    let single = texts(&body(80, 2, Vec::new(), "~/project"));
    assert!(single.iter().any(|line| line.contains(VERSION)));
    assert!(!single.iter().any(|line| line.contains("~/project")));
    assert_eq!(body(80, 0, Vec::new(), "~/project"), Vec::new());
    assert!(
        texts(&body(10, 20, Vec::new(), "~/project"))
            .iter()
            .any(|l| l.contains("Plif"))
    );
}

#[test]
fn notes_sit_right_above_the_prompt() {
    let notes = vec![Line::raw("  ! the key was not saved")];
    let lines = body(80, 20, notes, "~/project");
    assert_eq!(lines.len(), 20);
    assert!(lines[19].text().contains("not saved"));
}

#[test]
fn a_page_taller_than_the_screen_keeps_its_end_and_the_cursor() {
    let lines: Vec<Line> = (0..10)
        .map(|row| Line::raw(&format!("row {row}")))
        .collect();
    let frame = page(lines, Some((8, 3)), 4);
    assert_eq!(texts(&frame.lines), ["row 6", "row 7", "row 8", "row 9"]);
    assert_eq!(frame.cursor, Some((2, 3)));
}

#[test]
fn nothing_passes_the_edge_of_a_narrow_screen() {
    for width in 10..=120 {
        let lines = body(width, 20, Vec::new(), "~/project");
        assert!(lines.iter().all(|line| line.width() <= width), "{width}");
    }
    let lists_commands = |width| {
        texts(&body(width, 20, Vec::new(), "~/project"))
            .iter()
            .any(|line| line.contains("Attach files"))
    };
    assert!(lists_commands(44));
    assert!(!lists_commands(30));
}
