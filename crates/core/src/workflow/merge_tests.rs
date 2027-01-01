use super::super::testing::{Project, write};
use super::*;

struct Case {
    project: Project,
    repo: Repo,
    base: String,
    theirs: String,
}

async fn case(files: &[(&str, &str)], agent: impl FnOnce(&Path)) -> Case {
    let project = Project::with(files);
    let repo = project.repo().await;
    let start = repo.start_of("a1").await.unwrap();
    let at = project.home.join("a1");
    repo.copy(&at, "plif/x/a1", &start.commit).await.unwrap();
    agent(&at);
    let theirs = repo.peek(&at).await.unwrap().tree;
    Case {
        project,
        repo,
        base: start.commit,
        theirs,
    }
}

impl Case {
    async fn combined(&self) -> (Snapshot, Combined) {
        let ours = self.repo.snapshot(&self.project.root).await.unwrap();
        let combined = self
            .repo
            .combine(
                &self.base,
                (&ours.tree, "the project folder"),
                (&self.theirs, "the agent's copy"),
            )
            .await
            .unwrap();
        (ours, combined)
    }
}

fn names(changes: &[Written]) -> Vec<String> {
    changes
        .iter()
        .map(|change| format!("{} {}", change.status, change.name.shown()))
        .collect()
}

#[tokio::test]
async fn both_sides_end_up_in_the_folder_and_nothing_is_staged() {
    let lines = "1\n2\n3\n4\n5\n6\n7\n8\n9\n";
    let case = case(&[("a.txt", lines), ("gone/old.txt", "x\n")], |at| {
        write(at, "a.txt", &lines.replace('9', "nine"));
        write(at, "sub/new.txt", "new\n");
        std::fs::remove_file(at.join("gone/old.txt")).unwrap();
    })
    .await;
    case.project.write("a.txt", &lines.replace('1', "one"));
    case.project.write("mine.txt", "untracked\n");

    let (ours, combined) = case.combined().await;
    assert!(combined.conflicts.is_empty() && combined.notes.is_empty());
    let changes = case.repo.write_over(&ours, &combined.tree).await.unwrap();

    assert_eq!(
        names(&changes),
        ["M a.txt", "D gone/old.txt", "A sub/new.txt"]
    );
    assert_eq!(
        case.project.read("a.txt"),
        "one\n2\n3\n4\n5\n6\n7\n8\nnine\n"
    );
    assert_eq!(case.project.read("mine.txt"), "untracked\n");
    assert!(!case.project.root.join("gone").exists());
    assert_eq!(case.project.git(&["diff", "--cached", "--name-only"]), "");
    assert_eq!(case.project.git(&["rev-list", "--count", "HEAD"]), "1");
}

#[tokio::test]
async fn a_conflict_is_described_before_anything_is_written() {
    let case = case(&[("a.txt", "one\ntwo\nthree\n"), ("b.txt", "b\n")], |at| {
        write(at, "a.txt", "one\nTHEIRS\nthree\n");
        std::fs::remove_file(at.join("b.txt")).unwrap();
    })
    .await;
    case.project.write("a.txt", "one\nOURS\nthree\n");
    case.project.write("b.txt", "still needed\n");

    let (ours, combined) = case.combined().await;

    let conflicts: Vec<String> = combined.conflicts.iter().map(Name::shown).collect();
    assert_eq!(conflicts, ["a.txt", "b.txt"]);
    let notes = combined.notes.join("\n");
    assert!(
        notes.contains("deleted in the agent's copy and modified in the project folder"),
        "{notes}"
    );
    let excerpts = case
        .repo
        .excerpts(&combined.tree, &combined.conflicts)
        .await;
    assert!(
        excerpts.contains("OURS") && excerpts.contains("THEIRS"),
        "{excerpts}"
    );
    assert_eq!(case.project.read("a.txt"), "one\nOURS\nthree\n");

    case.repo.write_over(&ours, &combined.tree).await.unwrap();
    let marked = case.project.read("a.txt");
    assert!(marked.contains("<<<<<<<") && marked.contains("OURS") && marked.contains("THEIRS"));
    assert_eq!(case.project.read("b.txt"), "still needed\n");
}

#[tokio::test]
async fn an_ignored_file_in_the_way_is_never_overwritten() {
    let case = case(
        &[("a.txt", "a\n"), (".gitignore", "notes.txt\nlogs\n")],
        |at| {
            write(at, ".gitignore", "");
            write(at, "notes.txt", "from the agent\n");
            write(at, "logs", "a file where the project has a folder\n");
        },
    )
    .await;
    case.project.write("notes.txt", "private notes\n");
    case.project.write("logs/today.txt", "log\n");

    let (ours, combined) = case.combined().await;
    let refused = case.repo.write_over(&ours, &combined.tree).await;

    assert_eq!(
        refused.unwrap_err(),
        Blocked::InTheWay(vec!["logs/today.txt".to_owned(), "notes.txt".to_owned()])
    );
    assert_eq!(case.project.read("notes.txt"), "private notes\n");
    assert_eq!(case.project.read("logs/today.txt"), "log\n");
    assert_eq!(case.project.read(".gitignore"), "notes.txt\nlogs\n");
}

#[tokio::test]
async fn a_file_saved_while_merging_stops_the_merge() {
    let case = case(&[("a.txt", "a\n"), ("b.txt", "b\n")], |at| {
        write(at, "a.txt", "agent\n");
        write(at, "b.txt", "agent\n");
    })
    .await;
    let (ours, combined) = case.combined().await;
    case.project
        .write("a.txt", "saved by the person just now\n");

    let refused = case.repo.write_over(&ours, &combined.tree).await;

    assert_eq!(
        refused.unwrap_err(),
        Blocked::Moved(vec!["a.txt".to_owned()])
    );
    assert_eq!(case.project.read("a.txt"), "saved by the person just now\n");
    assert_eq!(case.project.read("b.txt"), "b\n");
}

#[test]
fn an_excerpt_shows_the_conflict_with_the_lines_around_it() {
    let mut lines: Vec<String> = (1..=20).map(|number| format!("line {number}")).collect();
    lines.splice(
        9..10,
        ["<<<<<<< x", "ours", "=======", "theirs", ">>>>>>> y"].map(str::to_owned),
    );
    let text = excerpt(&lines.join("\n")).unwrap();
    assert!(
        text.starts_with("7: line 7\n") && text.ends_with("17: line 13\n"),
        "{text}"
    );
    assert_eq!(excerpt("no conflict\n"), None);
}
