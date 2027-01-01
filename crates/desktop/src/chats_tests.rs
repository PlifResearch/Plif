use serde_json::json;

use super::{Chats, Record};

const SECRET: &str = "sk-test-very-secret";

fn record(text: &str) -> Record {
    Record {
        conversation: json!({"history": [], "tokens": 3}),
        journal: vec![json!({"type": "user_message", "text": text})],
    }
}

fn store() -> (tempfile::TempDir, Chats) {
    let dir = tempfile::tempdir().unwrap();
    let chats = Chats::new(dir.path().join("desktop-chats"));
    (dir, chats)
}

#[test]
fn writes_lists_renames_and_deletes() {
    let (_dir, chats) = store();
    let long = format!("{}\nsecond line", "palavra ".repeat(20));
    chats.write("/p", "a-1", &record(&long), "").unwrap();
    let title = chats.list()[0].1.title.clone();
    assert!(title.ends_with('…') && title.chars().count() <= 49);
    chats.rename("/p", "a-1", "  Meu nome ").unwrap();
    chats.write("/p", "a-1", &record("other"), "").unwrap();
    assert_eq!(chats.list()[0].1.title, "Meu nome");
    assert!(chats.rename("/p", "a-1", " ").is_err());
    assert!(chats.read("/other", "a-1").is_err());
    assert!(chats.read("/p", "../a-1").is_err());
    chats.delete("/p", "a-1").unwrap();
    assert!(chats.list().is_empty());
}

#[test]
fn survives_damaged_files() {
    let (_dir, chats) = store();
    chats.write("/p", "a-1", &record("one"), "").unwrap();
    chats.write("/p", "b-2", &record("two"), "").unwrap();
    std::fs::write(chats.dir().join("a-1.info"), "{not json").unwrap();
    std::fs::write(chats.dir().join("b-2.json"), "[1,").unwrap();
    let listed = chats.list();
    assert_eq!(listed.len(), 1);
    assert_eq!(listed[0].1.id, "b-2");
    assert!(chats.read("/p", "b-2").is_err());
    chats.delete_all().unwrap();
    assert!(chats.list().is_empty());
}

#[test]
fn keeps_the_key_out_of_the_disk() {
    let (_dir, chats) = store();
    chats
        .write("/p", "a-1", &record(&format!("key {SECRET}")), SECRET)
        .unwrap();
    for entry in std::fs::read_dir(chats.dir()).unwrap() {
        let text = std::fs::read_to_string(entry.unwrap().path()).unwrap();
        assert!(!text.contains(SECRET));
    }
    assert!(chats.read("/p", "a-1").is_ok());
}

#[cfg(unix)]
#[test]
fn only_the_owner_can_read() {
    use std::os::unix::fs::PermissionsExt;

    let (_dir, chats) = store();
    chats.write("/p", "a-1", &record("one"), "").unwrap();
    let mode =
        |path: &std::path::Path| std::fs::metadata(path).unwrap().permissions().mode() & 0o777;
    assert_eq!(mode(chats.dir()), 0o700);
    assert_eq!(mode(&chats.dir().join("a-1.json")), 0o600);
    assert_eq!(mode(&chats.dir().join("a-1.info")), 0o600);
}
