use super::super::testing::{Project, git, try_git, write};
use super::*;

async fn why_not(project: &Project) -> NoCopies {
    Repo::open(&project.root, &project.home, &project.home)
        .await
        .unwrap_err()
}

#[tokio::test]
async fn a_project_that_cannot_be_copied_says_why() {
    let project = Project::empty();
    assert_eq!(why_not(&project).await, NoCopies::NoRepository);
    project.git(&["init", "--quiet"]);
    assert_eq!(why_not(&project).await, NoCopies::NoCommit);
    project.git(&["commit", "--quiet", "--allow-empty", "-m", "first"]);
    assert!(
        Repo::open(&project.root, &project.home, &project.home)
            .await
            .is_ok()
    );
    let inside = Repo::open(&project.root, &project.root.join(".plif"), &project.home).await;
    assert_eq!(inside.unwrap_err(), NoCopies::HoldsPlif);
}

#[tokio::test]
async fn a_copy_starts_from_the_folder_as_it_is_and_the_project_does_not_notice() {
    let project = Project::with(&[("src/lib.rs", "saved\n"), (".gitignore", "ignored/\n")]);
    project.write("src/lib.rs", "unsaved\n");
    project.write("src/staged.rs", "staged\n");
    project.git(&["add", "src/staged.rs"]);
    project.write("new file ç.txt", "untracked\n");
    project.write("ignored/big.txt", "ignored\n");
    project.write(".env", "KEY=1\n");
    let before = (
        project.git(&["status", "--porcelain"]),
        project.git(&["rev-parse", "HEAD"]),
    );
    let repo = project.repo().await;

    let start = repo.start_of("a1").await.unwrap();
    let branch = repo.branch_for("fix", "a1-lib").await;
    let at = project.home.join("worktrees/fix/a1");
    repo.copy(&at, &branch, &start.commit).await.unwrap();

    assert_eq!(branch, "plif/fix/a1-lib");
    assert_eq!(
        std::fs::read_to_string(at.join("src/lib.rs")).unwrap(),
        "unsaved\n"
    );
    assert_eq!(
        std::fs::read_to_string(at.join("src/staged.rs")).unwrap(),
        "staged\n"
    );
    assert_eq!(
        std::fs::read_to_string(at.join("new file ç.txt")).unwrap(),
        "untracked\n"
    );
    assert!(!at.join("ignored").exists() && !at.join(".env").exists());
    assert_eq!(start.left_out, [".env (may hold secrets)"]);
    assert_eq!(git(&at, &["status", "--porcelain"]), "");
    let after = (
        project.git(&["status", "--porcelain"]),
        project.git(&["rev-parse", "HEAD"]),
    );
    assert_eq!(before, after);
    assert_eq!(project.git(&["branch", "--show-current"]), "main");
}

#[tokio::test]
async fn the_work_of_a_copy_goes_to_its_branch_and_nowhere_else() {
    let project = Project::with(&[("a.txt", "one\n"), ("b.txt", "two\n")]);
    let repo = project.repo().await;
    let start = repo.start_of("a1").await.unwrap();
    assert_eq!(start.commit, project.git(&["rev-parse", "HEAD"]));
    let at = project.home.join("a1");
    repo.copy(&at, "plif/x/a1", &start.commit).await.unwrap();
    write(&at, "a.txt", "changed\n");
    write(&at, "deep/new.txt", "new\n");
    std::fs::remove_file(at.join("b.txt")).unwrap();

    let peeked = repo.peek(&at).await.unwrap();
    assert_eq!(peeked.commit, start.commit);
    let done = repo.collect(&at, "plif/x/a1", "a1").await.unwrap();

    assert_eq!(peeked.tree, done.tree);
    assert_eq!(project.git(&["rev-parse", "plif/x/a1"]), done.commit);
    assert_eq!(
        project.git(&["diff", "--name-status", "main", "plif/x/a1"]),
        "M\ta.txt\nD\tb.txt\nA\tdeep/new.txt"
    );
    assert_eq!(project.git(&["status", "--porcelain"]), "");
    assert_eq!(git(&at, &["status", "--porcelain"]), "");
    assert_eq!(
        repo.collect(&at, "plif/x/a1", "a1").await.unwrap().commit,
        done.commit
    );

    repo.remove(&at).await.unwrap();
    assert!(!at.exists());
    assert_eq!(project.git(&["worktree", "list"]).lines().count(), 1);
    repo.drop_branch("plif/x/a1").await.unwrap();
    assert_eq!(
        project.git(&["branch", "--format=%(refname:short)"]),
        "main"
    );
}

#[tokio::test]
async fn a_repository_in_the_middle_of_a_merge_is_refused() {
    let project = Project::with(&[("a.txt", "one\n")]);
    project.git(&["checkout", "--quiet", "-b", "other"]);
    project.write("a.txt", "other\n");
    project.git(&["commit", "--quiet", "-am", "other"]);
    project.git(&["checkout", "--quiet", "main"]);
    project.write("a.txt", "main\n");
    project.git(&["commit", "--quiet", "-am", "main"]);
    let (merged, _) = try_git(&project.root, &["merge", "other"]);
    assert!(!merged);

    let refused = project.repo().await.start_of("a1").await.err().unwrap();
    assert!(refused.0.contains("unresolved conflicts"), "{refused}");
}

#[tokio::test]
async fn installed_and_built_folders_stay_out_of_a_copy() {
    let project = Project::with(&[("Cargo.toml", "[package]\n")]);
    project.write("node_modules/x/index.js", "x\n");
    project.write("target/debug/app", "x\n");
    project.write("docs/target/notes.md", "kept\n");
    let start = project.repo().await.start_of("a1").await.unwrap();
    assert_eq!(
        project.git(&["ls-tree", "-r", "--name-only", start.commit.as_str()]),
        "Cargo.toml\ndocs/target/notes.md"
    );
    assert!(start.left_out.is_empty());
}

#[tokio::test]
async fn a_project_in_a_subfolder_and_a_branch_called_plif_both_work() {
    let project = Project::with(&[("app/main.rs", "x\n")]);
    project.git(&["branch", "plif"]);
    let repo = Repo::open(&project.root.join("app"), &project.home, &project.home)
        .await
        .unwrap();
    assert_eq!(repo.inside, Path::new("app"));
    let branch = repo.branch_for("fix", "a1").await;
    assert_eq!(branch, "plif-agents/fix/a1");
    let start = repo.start_of("a1").await.unwrap();
    let at = project.home.join("a1");
    repo.copy(&at, &branch, &start.commit).await.unwrap();
    assert!(at.join("app/main.rs").is_file());
}
