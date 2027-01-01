use super::*;

fn plain(source: &str, width: usize) -> Vec<String> {
    render(source, width).lines.iter().map(Line::text).collect()
}

#[test]
fn paragraphs_wrap_and_are_separated_by_one_blank_line() {
    let lines = plain("First paragraph with several words.\n\nSecond one.", 20);
    assert_eq!(
        lines,
        ["First paragraph with", "several words.", "", "Second one."]
    );
}

#[test]
fn headings_lose_their_hashes_and_get_style() {
    let lines = render("# Title\n\nBody", 40).lines;
    assert_eq!(lines[0].text(), "Title");
    assert!(lines[0].spans[0].style.bold);
    assert_eq!(lines[2].text(), "Body");
}

#[test]
fn lists_hang_their_wrapped_lines_under_the_text() {
    let lines = plain(
        "- one item that is long enough to wrap\n- two\n  - nested\n\n1. first\n2. second",
        20,
    );
    assert_eq!(
        lines,
        [
            "• one item that is",
            "  long enough to",
            "  wrap",
            "• two",
            "  • nested",
            "",
            "1. first",
            "2. second"
        ]
    );
}

#[test]
fn code_blocks_keep_their_indentation_and_show_the_language() {
    let lines = plain("```rust\nfn main() {\n    run();\n}\n```", 40);
    assert_eq!(lines, ["rust", "│ fn main() {", "│     run();", "│ }"]);
}

#[test]
fn inline_styles_and_links_render_without_markup() {
    let lines = render(
        "Use **bold**, *it*, `code` and [docs](https://docs.rs).",
        80,
    )
    .lines;
    let line = &lines[0];
    assert_eq!(
        line.text(),
        "Use bold, it, code and docs (https://docs.rs)."
    );
    let bold = line.spans.iter().find(|span| span.text == "bold").unwrap();
    assert!(bold.style.bold);
    let code = line.spans.iter().find(|span| span.text == "code").unwrap();
    assert_eq!(code.style.fg, theme::code().fg);
}

#[test]
fn links_that_show_their_own_url_are_not_repeated() {
    assert_eq!(plain("<https://docs.rs>", 80), ["https://docs.rs"]);
}

#[test]
fn tables_align_columns_and_underline_the_header() {
    let lines = plain(
        "| Code | Meaning |\n|---|---|\n| 429 | Rate limited |\n| 503 | Overloaded |",
        40,
    );
    assert_eq!(
        lines,
        [
            "Code  Meaning",
            "────  ────────────",
            "429   Rate limited",
            "503   Overloaded"
        ]
    );
}

#[test]
fn wide_tables_shrink_and_wrap_inside_their_columns() {
    let source = "| a | b |\n|---|---|\n| short | a very long cell that cannot fit on one line |";
    let lines = render(source, 30).lines;
    assert!(lines.iter().all(|line| line.width() <= 30), "{lines:?}");
    assert!(lines.len() > 3);
}

#[test]
fn quotes_and_rules_are_marked() {
    let lines = plain("> quoted\n\n---\n\nafter", 30);
    assert_eq!(lines[0], "▌ quoted");
    assert!(lines[2].starts_with('─'));
    assert_eq!(lines[4], "after");
}

#[test]
fn the_last_block_is_the_one_still_growing() {
    let source = "First paragraph.\n\n```rust\nfn main() {}\n```\n\nStill typ";
    let rendered = render(source, 40);
    assert_eq!(&source[rendered.last_block..], "Still typ");
    assert_eq!(rendered.lines[rendered.last_line + 1].text(), "Still typ");

    let open_fence = "Intro\n\n```rust\nlet a = 1;\n";
    assert_eq!(
        &open_fence[render(open_fence, 40).last_block..],
        "```rust\nlet a = 1;\n"
    );

    assert_eq!(render("Only one block", 40).last_block, 0);
}

#[test]
fn every_guide_fits_the_terminal() {
    for (topic, _) in plif_core::help::topics() {
        let guide = plif_core::help::topic(topic).unwrap();
        for width in [100, 80, 50] {
            let lines = render(guide, width).lines;
            assert!(
                lines.iter().all(|line| line.width() <= width),
                "{topic} at {width}"
            );
        }
    }
}
