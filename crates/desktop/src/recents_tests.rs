use super::*;

#[test]
fn keeps_the_latest_existing_projects_first_and_stores_only_paths() {
    let dir = tempfile::tempdir().unwrap();
    let file = dir.path().join("config/recent.json");
    let recents = Recents::new(file.clone());
    let first = dir.path().join("a");
    let second = dir.path().join("b");
    std::fs::create_dir_all(&first).unwrap();
    std::fs::create_dir_all(&second).unwrap();
    let first = first.display().to_string();
    let second = second.display().to_string();
    recents.remember(&first);
    recents.remember(&second);
    recents.remember(&first);
    assert_eq!(recents.list(), [first.clone(), second.clone()]);
    let stored: Vec<String> = serde_json::from_slice(&std::fs::read(file).unwrap()).unwrap();
    assert_eq!(stored, [first.clone(), second.clone()]);
    std::fs::remove_dir(&second).unwrap();
    assert_eq!(recents.list(), [first]);
}
