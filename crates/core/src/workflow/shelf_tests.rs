use super::super::testing::{Project, write};
use super::*;

async fn copied(project: &Project, repo: &Repo, shelf: &Shelf, agent: &str) -> (PathBuf, Copy) {
    let start = repo.start_of(agent).await.unwrap();
    let branch = repo.branch_for(&shelf.name(), agent).await;
    let at = shelf.place(agent);
    repo.copy(&at, &branch, &start.commit).await.unwrap();
    let copy = Copy {
        agent: agent.to_owned(),
        label: "Parser".to_owned(),
        branch,
        base: start.commit,
        settled: start.tree,
    };
    shelf.record(&copy).unwrap();
    assert!(at.starts_with(&project.home));
    (at, copy)
}

fn branches(project: &Project) -> String {
    project.git(&["branch", "--format=%(refname:short)"])
}

#[tokio::test]
async fn only_unmerged_work_leaves_a_branch_behind() {
    let project = Project::with(&[("a.txt", "a\n")]);
    let repo = project.repo().await;
    let shelf = Shelf::open(&project.home, &repo, "fix").unwrap();
    let (worked, first) = copied(&project, &repo, &shelf, "a1").await;
    let (_, second) = copied(&project, &repo, &shelf, "a2").await;
    write(&worked, "a.txt", "work\n");

    let mut known = settled(&[first.clone(), second.clone()]);
    let kept = repo
        .put_away(shelf.folder(), &first, &mut known)
        .await
        .unwrap();
    assert_eq!(kept.as_deref(), Some("a1 (Parser): branch plif/fix/a1"));
    let kept = repo.put_away(shelf.folder(), &second, &mut known).await;
    assert_eq!(kept.unwrap(), None);
    let folder = shelf.folder().to_owned();
    shelf.close();

    assert!(!folder.exists());
    assert_eq!(branches(&project), "main\nplif/fix/a1");
    assert_eq!(project.git(&["show", "plif/fix/a1:a.txt"]), "work");
    assert_eq!(project.git(&["worktree", "list"]).lines().count(), 1);
}

#[tokio::test]
async fn what_a_dead_process_left_is_saved_and_told_once() {
    let project = Project::with(&[("a.txt", "a\n")]);
    let repo = project.repo().await;
    let shelf = Shelf::open(&project.home, &repo, "fix").unwrap();
    let (at, _) = copied(&project, &repo, &shelf, "a1").await;
    write(&at, "a.txt", "half done\n");

    assert!(may_have_leftovers(&project.home));
    assert!(recover(&project.home, &repo).await.is_empty());
    assert!(at.exists());

    drop(shelf);
    let kept = recover(&project.home, &repo).await;
    assert_eq!(kept, ["a1 (Parser): branch plif/fix/a1"]);
    assert!(!at.exists());
    assert_eq!(project.git(&["show", "plif/fix/a1:a.txt"]), "half done");
    assert!(recover(&project.home, &repo).await.is_empty());
    assert!(!may_have_leftovers(&project.home));
}

#[tokio::test]
async fn files_that_are_not_committed_keep_their_folder() {
    let project = Project::with(&[("a.txt", "a\n")]);
    let repo = project.repo().await;
    let shelf = Shelf::open(&project.home, &repo, "fix").unwrap();
    let (at, copy) = copied(&project, &repo, &shelf, "a1").await;
    write(&at, ".env", "TOKEN=1\n");

    let kept = repo
        .put_away(
            shelf.folder(),
            &copy,
            &mut settled(std::slice::from_ref(&copy)),
        )
        .await
        .unwrap()
        .unwrap();
    shelf.close();

    assert!(kept.contains(".env (may hold secrets)"), "{kept}");
    assert!(at.join(".env").is_file());
    assert!(recover(&project.home, &repo).await.is_empty());
    assert!(at.join(".env").is_file());
}

#[tokio::test]
async fn kept_work_is_told_to_the_next_session() {
    let project = Project::with(&[]);
    let repo = project.repo().await;
    remember_kept(&project.home, &repo, &["a1 (Parser): branch x".to_owned()]);
    assert_eq!(
        recover(&project.home, &repo).await,
        ["a1 (Parser): branch x"]
    );
    assert!(recover(&project.home, &repo).await.is_empty());
}

#[test]
fn names_become_short_and_safe() {
    for (text, expected) in [
        ("Fix the Parser!", "fix-the-parser"),
        ("../../etc/passwd", "etc-passwd"),
        ("ação", "a-o"),
        ("日本", "work"),
        ("a very long name for a workflow", "a-very-long-name"),
    ] {
        assert_eq!(slug(text, 16), expected, "{text}");
    }
}
