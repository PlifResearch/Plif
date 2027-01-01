use super::*;

#[test]
fn small_output_is_kept_whole() {
    let dir = tempfile::tempdir().unwrap();
    let mut capture = Capture::new(dir.path().join("out.log"));
    capture.push(0, b"hello\n");
    capture.push(1, b"warning\n");
    capture.finish();

    assert_eq!(capture.render(), "hello\nwarning");
    assert!(!dir.path().join("out.log").exists());
}

#[test]
fn multibyte_characters_split_across_reads_survive() {
    let dir = tempfile::tempdir().unwrap();
    let mut capture = Capture::new(dir.path().join("out.log"));
    let text = "ação ✓".as_bytes();
    capture.push(0, &text[..2]);
    capture.push(1, b"|");
    capture.push(0, &text[2..]);
    capture.finish();

    assert_eq!(capture.render(), "a|ção ✓");
}

#[test]
fn large_output_keeps_head_and_tail_and_spills_everything() {
    let dir = tempfile::tempdir().unwrap();
    let spill = dir.path().join("nested").join("out.log");
    let mut capture = Capture::new(spill.clone());
    let mut expected = Vec::new();
    for index in 0..5000 {
        let line = format!("line {index}\n");
        expected.extend_from_slice(line.as_bytes());
        capture.push(0, line.as_bytes());
    }
    capture.finish();

    let rendered = capture.render();
    assert!(rendered.starts_with("line 0\nline 1\n"));
    assert!(rendered.ends_with("line 4999"));
    assert!(rendered.contains("bytes omitted. Full output:"));
    assert_eq!(std::fs::read(&spill).unwrap(), expected);
}

#[test]
fn a_character_across_the_head_limit_keeps_the_order() {
    let dir = tempfile::tempdir().unwrap();
    let mut capture = Capture::new(dir.path().join("out.log"));
    let first = format!("{}\u{e7}", "a".repeat(HEAD_BYTES - 1));
    capture.push(0, first.as_bytes());
    capture.push(0, b"b");
    capture.finish();

    assert_eq!(capture.render(), format!("{first}b"));
}
