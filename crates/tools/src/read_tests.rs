use std::io::Write;

use plif_protocol::Part;

use super::*;

fn context(dir: &tempfile::TempDir, vision: bool) -> FileContext {
    FileContext::new(dir.path().to_path_buf(), vision)
}

fn run(ctx: &FileContext, input: Input) -> ToolOutput {
    super::run(ctx, input, &CancellationToken::new())
}

fn input(path: &str, offset: Option<usize>, limit: Option<usize>) -> Input {
    Input {
        path: path.to_owned(),
        offset,
        limit,
    }
}

#[test]
fn numbers_lines_and_records_the_file_state() {
    let dir = tempfile::tempdir().unwrap();
    std::fs::write(dir.path().join("a.txt"), "first\r\nsecond\r\n").unwrap();
    let ctx = context(&dir, false);

    let output = run(&ctx, input("a.txt", None, None));

    assert!(!output.is_error);
    assert_eq!(output.text(), "1\tfirst\n2\tsecond");
    let key = paths::state_key(&dir.path().join("a.txt"));
    assert!(ctx.files.verify(&key, b"first\r\nsecond\r\n").is_ok());
}

#[test]
fn pages_with_offset_and_limit() {
    let dir = tempfile::tempdir().unwrap();
    std::fs::write(dir.path().join("a.txt"), "1\n2\n3\n4\n5\n").unwrap();

    let output = run(&context(&dir, false), input("a.txt", Some(2), Some(2)));

    assert_eq!(
        output.text(),
        "2\t2\n3\t3\n\n[Lines 2-3 of 5. Use offset=4 to read more.]"
    );
}

#[test]
fn offset_past_the_end_is_an_error() {
    let dir = tempfile::tempdir().unwrap();
    std::fs::write(dir.path().join("a.txt"), "one\n").unwrap();

    let output = run(&context(&dir, false), input("a.txt", Some(5), None));

    assert!(output.is_error);
    assert!(output.text().starts_with("error[PAST_END]"));
    assert!(output.text().contains("offset from 1 to 1"));
}

#[test]
fn lists_directories_first() {
    let dir = tempfile::tempdir().unwrap();
    std::fs::create_dir(dir.path().join("src")).unwrap();
    std::fs::write(dir.path().join("Cargo.toml"), "").unwrap();

    let output = run(&context(&dir, false), input(".", None, None));

    assert_eq!(output.text(), "Directory . (2 entries)\nsrc/\nCargo.toml");
}

#[test]
fn images_need_a_vision_model() {
    let dir = tempfile::tempdir().unwrap();
    std::fs::write(dir.path().join("shot.png"), b"\x89PNG\r\n\x1a\nrest").unwrap();

    let blind = run(&context(&dir, false), input("shot.png", None, None));
    let seeing = run(&context(&dir, true), input("shot.png", None, None));

    assert!(blind.text().starts_with("error[IMAGE_UNSUPPORTED]"));
    assert!(matches!(&seeing.content[1], Part::Image(image) if image.media_type == "image/png"));
}

#[test]
fn binary_files_are_refused() {
    let dir = tempfile::tempdir().unwrap();
    std::fs::write(dir.path().join("a.bin"), [0u8, 1, 2, 3]).unwrap();

    let mut ctx = context(&dir, false);

    let output = run(&ctx, input("a.bin", None, None));
    assert!(
        output
            .text()
            .starts_with("error[FILE_NOT_TEXT]: a.bin is a binary file.")
    );
    assert!(output.text().contains("through bash"));

    ctx.commands = false;
    let output = run(&ctx, input("a.bin", None, None));
    assert!(output.text().starts_with("error[FILE_NOT_TEXT]"));
    assert!(!output.text().contains("bash"), "{}", output.text());
}

#[test]
fn missing_files_report_clearly() {
    let dir = tempfile::tempdir().unwrap();

    let output = run(&context(&dir, false), input("nope.rs", None, None));

    assert_eq!(output.summary, "nope.rs does not exist.");
    assert_eq!(
        output.text(),
        "error[FILE_NOT_FOUND]: nope.rs does not exist.\nnext: Look for the right path with find {\"name\":\"nope.rs\"} or list the folder with ls."
    );
}

#[test]
fn a_page_counts_only_as_the_lines_it_showed() {
    let dir = tempfile::tempdir().unwrap();
    let content = "1\n2\n3\n4\n5\n";
    std::fs::write(dir.path().join("a.txt"), content).unwrap();
    let ctx = context(&dir, false);
    let key = paths::state_key(&dir.path().join("a.txt"));

    run(&ctx, input("a.txt", Some(2), Some(2)));
    assert!(ctx.files.verify(&key, content.as_bytes()).is_ok());
    assert!(ctx.files.verify_whole(&key, content.as_bytes()).is_err());

    run(&ctx, input("a.txt", None, Some(1)));
    run(&ctx, input("a.txt", Some(4), None));
    assert!(ctx.files.verify_whole(&key, content.as_bytes()).is_ok());
}

#[test]
fn a_cut_line_is_not_a_seen_line() {
    let dir = tempfile::tempdir().unwrap();
    let content = format!("{}\nend\n", "é".repeat(MAX_LINE_CHARS + 1));
    std::fs::write(dir.path().join("a.txt"), &content).unwrap();
    let ctx = context(&dir, false);

    let output = run(&ctx, input("a.txt", None, None));

    assert!(
        output
            .text()
            .contains("… [line cut here, 4002 bytes in all]")
    );
    let key = paths::state_key(&dir.path().join("a.txt"));
    assert!(ctx.files.verify_whole(&key, content.as_bytes()).is_err());
}

#[test]
fn files_too_large_to_load_are_read_in_parts() {
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("big.log");
    let mut file = std::io::BufWriter::new(std::fs::File::create(&path).unwrap());
    let filler = "x".repeat(100);
    let total = MAX_WHOLE_FILE as usize / 100;
    for number in 1..=total {
        writeln!(file, "{number} {filler}").unwrap();
    }
    file.into_inner().unwrap();
    let mut ctx = context(&dir, false);
    ctx.commands = false;

    let first = run(&ctx, input("big.log", None, Some(2)));
    assert!(!first.is_error, "{}", first.text());
    assert!(first.text().starts_with("1\t1 xxx"));
    assert!(first.text().contains(&format!(
        "[Lines 1-2 of {total}. Use offset=3 to read more."
    )));
    let last = run(&ctx, input("big.log", Some(total), None));
    assert!(last.text().starts_with(&format!("{total}\t{total} xxx")));
    assert!(last.text().contains("not edit it"));
    let past = run(&ctx, input("big.log", Some(total + 1), None));
    assert!(past.text().starts_with("error[PAST_END]"));

    let cancel = CancellationToken::new();
    cancel.cancel();
    let stopped = super::run(&ctx, input("big.log", None, None), &cancel);
    assert!(stopped.text().starts_with("error[TURN_INTERRUPTED]"));
}
