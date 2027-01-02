use super::super::shelf::{Copy, Shelf, settled};
use super::super::testing::{Project, git, write};
use super::*;

async fn hired(
    project: &Project,
    repo: &Repo,
    shelf: &Shelf,
    id: &str,
) -> (std::path::PathBuf, Copy) {
    let start = repo.start_of(id).await.unwrap();
    let branch = repo.branch_for(&shelf.name(), id).await;
    let at = shelf.place(id);
    repo.copy(&at, &branch, &start.commit).await.unwrap();
    let copy = Copy {
        agent: id.to_owned(),
        label: "Parser".to_owned(),
        branch,
        base: start.commit,
        settled: start.tree,
    };
    shelf.record(&copy).unwrap();
    assert!(at.starts_with(&project.home));
    (at, copy)
}

fn home(project: &Project) -> PlifHome {
    PlifHome::at(project.home.clone())
}

fn change(project: &Project, name: &str, old: Option<&str>, new: &str) -> FileChange {
    FileChange {
        path: project.root.join(name),
        old: old.map(str::to_owned),
        new: new.to_owned(),
    }
}

#[tokio::test]
async fn an_open_copy_and_the_branch_it_leaves_show_only_the_work_of_the_agent() {
    let project = Project::with(&[
        ("a.txt", "one\ntwo\n"),
        ("gone.txt", "old\n"),
        ("mine.txt", "saved\n"),
    ]);
    project.write("mine.txt", "not saved yet\n");
    project.git(&["branch", "mine"]);
    let repo = project.repo().await;
    let shelf = Shelf::open(&project.home, &repo, "fix").unwrap();
    let (at, copy) = hired(&project, &repo, &shelf, "a1").await;
    write(&at, "a.txt", "one\n2\n");
    write(&at, "deep/ç.txt", "new\n");
    write(&at, "logo.bin", "\0\u{1}");
    write(&at, "large.txt", &"x".repeat(LARGEST_TEXT + 1));
    std::fs::remove_file(at.join("gone.txt")).unwrap();
    let before = (
        project.git(&["status", "--porcelain"]),
        project.git(&["for-each-ref"]),
        git(&at, &["status", "--porcelain"]),
    );

    let listed = agent_branches(&project.root, &home(&project)).await;
    assert_eq!(
        listed,
        [AgentBranch {
            name: "plif/fix/a1".to_owned(),
            label: Some("Parser".to_owned()),
            worktree: true,
        }]
    );
    let work = [
        change(&project, "a.txt", Some("one\ntwo\n"), "one\n2\n"),
        change(&project, "deep/ç.txt", None, "new\n"),
        change(&project, "gone.txt", Some("old\n"), ""),
        change(&project, "large.txt", None, ""),
        change(&project, "logo.bin", None, ""),
    ];
    let open = branch_changes(&project.root, &home(&project), "plif/fix/a1").await;
    assert_eq!(open.unwrap(), work);
    let after = (
        project.git(&["status", "--porcelain"]),
        project.git(&["for-each-ref"]),
        git(&at, &["status", "--porcelain"]),
    );
    assert_eq!(before, after);

    let mut known = settled(std::slice::from_ref(&copy));
    repo.put_away(shelf.folder(), &copy, &mut known)
        .await
        .unwrap();
    shelf.close();
    project.git(&["commit", "--quiet", "--all", "-m", "the person goes on"]);
    let listed = agent_branches(&project.root, &home(&project)).await;
    assert_eq!(
        listed,
        [AgentBranch {
            name: "plif/fix/a1".to_owned(),
            label: None,
            worktree: false,
        }]
    );
    let kept = branch_changes(&project.root, &home(&project), "plif/fix/a1").await;
    assert_eq!(kept.unwrap(), work);
}

#[tokio::test]
async fn a_branch_that_started_from_a_clean_folder_is_compared_with_where_it_left() {
    let project = Project::with(&[("a.txt", "one\n")]);
    project.git(&["checkout", "--quiet", "-b", "plif-agents/fix/a1"]);
    project.write("a.txt", "two\n");
    project.git(&["commit", "--quiet", "--all", "-m", "Plif: work of a1"]);
    project.git(&["checkout", "--quiet", "main"]);
    project.write("b.txt", "later\n");
    project.git(&["add", "--all"]);
    project.git(&["commit", "--quiet", "-m", "later"]);

    let changes = branch_changes(&project.root, &home(&project), "plif-agents/fix/a1").await;
    assert_eq!(
        changes.unwrap(),
        [change(&project, "a.txt", Some("one\n"), "two\n")]
    );
}

#[tokio::test]
async fn only_the_branches_of_agents_can_be_read() {
    let project = Project::with(&[("a.txt", "one\n")]);
    project.git(&["branch", "plif"]);
    assert!(
        agent_branches(&project.root, &home(&project))
            .await
            .is_empty()
    );
    for name in ["main", "plif", "plif/none", "--output=x", ""] {
        let refused = branch_changes(&project.root, &home(&project), name).await;
        assert!(refused.unwrap_err().contains("is not a branch"), "{name}");
    }

    let plain = Project::empty();
    assert!(agent_branches(&plain.root, &home(&plain)).await.is_empty());
    assert!(
        branch_changes(&plain.root, &home(&plain), "plif/fix/a1")
            .await
            .is_err()
    );
}

#[test]
fn only_text_is_taken_from_what_git_prints() {
    let batch = b"aa blob 3\none\nbb blob 2\n\xff\xfe\ncc blob 0\n\n";
    let texts = contents(batch);
    assert_eq!(texts.get("aa").map(String::as_str), Some("one"));
    assert_eq!(texts.get("bb"), None);
    assert_eq!(texts.get("cc").map(String::as_str), Some(""));
    assert_eq!(header("aa missing"), None);
    assert_eq!(header("aa commit 200"), None);
}
