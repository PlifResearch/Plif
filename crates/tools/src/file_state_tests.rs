use super::*;

fn unseen(files: &FileState, key: &Path, bytes: &[u8]) -> Failure {
    files.verify_whole(key, bytes).unwrap_err().explain("a.txt")
}

#[test]
fn pages_of_the_same_content_add_up_to_the_whole_file() {
    let files = FileState::default();
    let key = PathBuf::from("a.txt");
    let bytes = b"1\n2\n3\n4\n5\n";
    files.record_lines(key.clone(), bytes, Coverage::lines(1, 2, 5, vec![]));
    files.record_lines(key.clone(), bytes, Coverage::lines(5, 5, 5, vec![]));

    assert!(files.verify(&key, bytes).is_ok());
    let missing = unseen(&files, &key, bytes);
    assert_eq!(missing.code, ErrorCode::FilePartlyRead);
    assert!(missing.what.contains("lines 1-2, 5 of 5"), "{missing:?}");
    assert!(missing.next.contains(r#""offset":3"#), "{missing:?}");

    files.record_lines(key.clone(), bytes, Coverage::lines(3, 4, 5, vec![]));
    assert!(files.verify_whole(&key, bytes).is_ok());
}

#[test]
fn pages_of_different_versions_do_not_add_up() {
    let files = FileState::default();
    let key = PathBuf::from("a.txt");
    files.record_lines(key.clone(), b"1\n2\n", Coverage::lines(1, 1, 2, vec![]));
    files.record_lines(key.clone(), b"1\n9\n", Coverage::lines(2, 2, 2, vec![]));

    assert!(
        unseen(&files, &key, b"1\n9\n")
            .next
            .contains(r#""offset":1"#)
    );
}

#[test]
fn a_line_too_long_to_show_keeps_the_file_partly_seen_without_asking_for_another_read() {
    let files = FileState::default();
    let key = PathBuf::from("a.txt");
    files.record_lines(key.clone(), b"long", Coverage::lines(1, 1, 1, vec![1]));

    let failure = unseen(&files, &key, b"long");
    assert!(failure.what.contains("line 1 is too long"), "{failure:?}");
    assert!(!failure.next.contains("read {"), "{failure:?}");
}

#[test]
fn editing_a_partly_read_file_does_not_make_it_fully_read() {
    let files = FileState::default();
    let key = PathBuf::from("a.txt");
    files.record_lines(key.clone(), b"1\n2\n", Coverage::lines(1, 1, 2, vec![]));
    files.record_edit(key.clone(), b"one\n2\n");

    assert!(files.verify(&key, b"one\n2\n").is_ok());
    assert!(files.verify_whole(&key, b"one\n2\n").is_err());

    files.record(key.clone(), b"one\n2\n");
    files.record_edit(key.clone(), b"one\ntwo\n");
    assert!(files.verify_whole(&key, b"one\ntwo\n").is_ok());
}

#[test]
fn reports_each_outside_change_once() {
    let dir = tempfile::tempdir().unwrap();
    let kept = dir.path().join("kept.txt");
    let edited = dir.path().join("edited.txt");
    let gone = dir.path().join("gone.txt");
    let files = FileState::default();
    for path in [&kept, &edited, &gone] {
        fs::write(path, "before").unwrap();
        files.record(path.clone(), b"before");
    }
    fs::write(&edited, "after, with another size").unwrap();
    fs::remove_file(&gone).unwrap();

    assert_eq!(files.changed_by_others(), [edited.clone(), gone]);
    assert!(files.changed_by_others().is_empty());
    assert_eq!(
        files.verify(&edited, b"after, with another size"),
        Err(Staleness::Changed)
    );
}

#[test]
fn forgetting_everything_asks_for_a_new_read() {
    let files = FileState::default();
    files.record(PathBuf::from("a.txt"), b"x");
    files.forget_all();
    assert_eq!(
        files.verify(Path::new("a.txt"), b"x"),
        Err(Staleness::NeverRead)
    );
}
