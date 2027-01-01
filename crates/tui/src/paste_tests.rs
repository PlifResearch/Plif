use super::*;

fn text(piece: &str) -> Atom {
    Atom::Text(piece.to_owned())
}

#[test]
fn only_multiline_or_huge_text_becomes_a_placeholder() {
    assert!(!needs_placeholder("cargo test"));
    assert!(!needs_placeholder("one line\n"));
    assert!(needs_placeholder("one\ntwo"));
    assert!(needs_placeholder(&"x".repeat(1_001)));
    assert_eq!(normalize("a\r\nb\rc"), "a\nb\nc");
}

#[test]
fn pasted_text_is_saved_and_injected_on_its_own_lines() {
    let root = tempfile::tempdir().unwrap();
    let mut pastes = Pastes::open(root.path().join("session"));
    let attachment = pastes
        .add_text("line 1\nline 2\nline 3".to_owned())
        .unwrap();
    assert_eq!(attachment, Attachment::Content { id: 1, lines: 3 });
    let saved = std::fs::read_to_string(root.path().join("session").join("content-1.txt")).unwrap();
    assert_eq!(saved, "line 1\nline 2\nline 3");

    let atoms = [text("look:"), Atom::Attachment(attachment), text("why?")];
    assert_eq!(
        pastes.expand(&atoms),
        [Part::Text("look:\nline 1\nline 2\nline 3\nwhy?".to_owned())]
    );

    pastes.remove();
    assert!(!root.path().join("session").exists());
}

#[test]
fn images_are_attached_after_the_text_and_keep_their_marker() {
    let root = tempfile::tempdir().unwrap();
    let mut pastes = Pastes::open(root.path().join("session"));
    let png = b"image bytes";
    let attachment = pastes.add_image(png).unwrap();
    let parts = pastes.expand(&[text("what is this? "), Atom::Attachment(attachment)]);
    assert_eq!(
        parts[0],
        Part::Text("what is this? [ Pasted Image #1 ]".to_owned())
    );
    let Part::Image(image) = &parts[1] else {
        panic!("expected an image part")
    };
    assert_eq!(image.media_type, "image/png");
    assert_eq!(STANDARD.decode(&image.data).unwrap(), png);
    assert!(root.path().join("session").join("image-1.png").exists());
}

#[test]
fn oversized_images_are_refused() {
    let root = tempfile::tempdir().unwrap();
    let mut pastes = Pastes::open(root.path().join("session"));
    let error = pastes.add_image(&vec![0; MAX_IMAGE_BYTES + 1]).unwrap_err();
    assert!(error.to_string().contains("limit is 10 MB"), "{error}");
}

#[test]
fn old_session_folders_are_cleaned() {
    let root = tempfile::tempdir().unwrap();
    for name in ["plif-pastes-old", "another-program"] {
        std::fs::create_dir_all(root.path().join(name)).unwrap();
    }
    std::thread::sleep(Duration::from_millis(20));
    remove_stale(root.path(), Duration::from_millis(5));
    assert!(!root.path().join("plif-pastes-old").exists());
    assert!(root.path().join("another-program").exists());
}

#[cfg(unix)]
#[test]
fn pasted_files_are_private_to_the_user() {
    use std::os::unix::fs::PermissionsExt;

    let root = tempfile::tempdir().unwrap();
    let folder = root.path().join("session");
    Pastes::open(folder.clone())
        .add_text("a password\nanother".to_owned())
        .unwrap();
    let mode = std::fs::metadata(folder).unwrap().permissions().mode();
    assert_eq!(mode & 0o077, 0, "{mode:o}");
}
