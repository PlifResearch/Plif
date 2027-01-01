use super::super::testing::{Project, write};
use super::*;

async fn worked() -> (Project, Repo, Vec<FilePatch>) {
    let project = Project::with(&[
        ("a.txt", "one\ntwo\n"),
        ("long.txt", ""),
        ("old name.txt", "same\ncontent\nhere\n"),
    ]);
    let repo = project.repo().await;
    let start = repo.start_of("a1").await.unwrap();
    let at = project.home.join("a1");
    repo.copy(&at, "plif/x/a1", &start.commit).await.unwrap();
    write(&at, "a.txt", "one\n-- 2\n++ 3\n");
    write(&at, "long.txt", &"a line of text\n".repeat(4_000));
    std::fs::rename(at.join("old name.txt"), at.join("new name.txt")).unwrap();
    let work = repo.peek(&at).await.unwrap();
    let files = repo.patch(&start.commit, &work.tree).await.unwrap();
    (project, repo, files)
}

#[tokio::test]
async fn a_patch_is_listed_by_file() {
    let (_project, _repo, files) = worked().await;
    assert_eq!(
        list(&files),
        "M a.txt +2 -1\nM long.txt +4000 -0\nR new name.txt (was old name.txt) +0 -0"
    );
}

#[tokio::test]
async fn pages_go_on_where_the_last_one_stopped() {
    let (_project, _repo, files) = worked().await;
    let mut seen = Seen::default();
    assert_eq!(seen.missing(&files).len(), 3);

    let first = seen.show(&files, None).unwrap();
    assert!(first.contains("+++ b/a.txt") && first.contains("rename from old name.txt"));
    assert!(first.contains("[long.txt goes on for"), "{}", first.len());
    assert_eq!(seen.missing(&files), ["long.txt"]);

    let mut lines = first.matches("+a line of text").count();
    while let Some(page) = seen.show(&files, None) {
        assert!(!page.contains("+++ b/a.txt"));
        lines += page.matches("+a line of text").count();
    }
    assert_eq!(lines, 4_000);
    assert!(seen.missing(&files).is_empty());

    assert!(seen.show(&files, Some("a.txt")).unwrap().contains("+-- 2"));
    assert_eq!(seen.show(&files, Some("nowhere")), None);
    assert!(seen.missing(&files).is_empty());
    let mut paths: Vec<&str> = seen.paths().collect();
    paths.sort_unstable();
    assert_eq!(paths, ["a.txt", "long.txt", "new name.txt", "old name.txt"]);
}

#[tokio::test]
async fn only_what_changed_after_a_reading_has_to_be_read_again() {
    let (_project, _repo, files) = worked().await;
    let mut seen = Seen::default();
    while seen.show(&files, None).is_some() {}

    let mut later = files.clone();
    later[0].text.push_str("+one more line\n");

    assert_eq!(seen.missing(&later), ["a.txt"]);
    let page = seen.show(&later, None).unwrap();
    assert!(page.contains("one more line") && !page.contains("long.txt"));
}

#[test]
fn the_bulk_of_a_lock_file_is_left_out() {
    let long = "+a dependency\n".repeat(1_000);
    let cut = without_the_bulk_of_a_lock_file("web/package-lock.json", &long);
    assert!(cut.len() < 2_200 && cut.contains("bytes of this lock file are left out"));
    assert_eq!(without_the_bulk_of_a_lock_file("web/a.json", &long), long);
    assert_eq!(without_the_bulk_of_a_lock_file("go.sum", "+x\n"), "+x\n");
}

#[test]
fn a_folder_covers_its_files_and_not_its_neighbours() {
    for (name, path, expected) in [
        ("src/lib.rs", "src", true),
        ("src/lib.rs", "./src/", true),
        ("src/lib.rs", ".", true),
        ("src/lib.rs", "src/lib.rs", true),
        ("srcs/lib.rs", "src", false),
    ] {
        assert_eq!(under(name, path), expected, "{name} {path}");
    }
}
