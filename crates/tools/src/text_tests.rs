use super::*;

#[test]
fn crlf_files_are_normalized_and_restored() {
    let Decoded::Text(file) = decode(b"\xEF\xBB\xBFa\r\nb\r\n") else {
        panic!("expected text");
    };
    assert_eq!(file.text, "a\nb\n");
    assert!(file.bom);
    assert!(file.crlf);
    assert_eq!(
        encode(&file.text, file.bom, file.crlf),
        b"\xEF\xBB\xBFa\r\nb\r\n"
    );
}

#[test]
fn lf_files_stay_lf() {
    let Decoded::Text(file) = decode(b"a\nb\n") else {
        panic!("expected text");
    };
    assert!(!file.crlf);
    assert_eq!(encode("x\r\ny\n", false, false), b"x\ny\n");
}

#[test]
fn binary_and_foreign_encodings_are_detected() {
    assert_eq!(decode(b"\x00\x01\x02"), Decoded::Binary);
    assert_eq!(decode(b"\xFF\xFEa\x00"), Decoded::Utf16);
    assert_eq!(decode(b"caf\xE9"), Decoded::NotUtf8);
}

#[test]
fn line_numbers_are_one_based() {
    let text = "one\ntwo\nthree";
    assert_eq!(line_of(text, 0), 1);
    assert_eq!(line_of(text, text.find("three").unwrap()), 3);
}

#[test]
fn terminal_output_drops_colors_and_overwritten_progress() {
    let raw = b"\x1b[32mok\x1b[0m\r\n10%\r50%\r100%\ndone";
    assert_eq!(clean_terminal_output(raw), "ok\n100%\ndone");
}

#[test]
fn terminal_output_keeps_tabs() {
    assert_eq!(
        clean_terminal_output(b"all:\n\tcargo build\n\x1b[1ma\tb\x1b[0m"),
        "all:\n\tcargo build\na\tb"
    );
    assert_eq!(clean_terminal_output(b"\x1b]0;a\tb\x07done"), "done");
}
