use super::*;

#[test]
fn refuses_relative_projects_and_paths_that_leave_the_project() {
    let dir = tempfile::tempdir().unwrap();
    let root = dunce::canonicalize(dir.path()).unwrap();
    let project = root.join("app");
    std::fs::create_dir_all(project.join(".git")).unwrap();
    std::fs::write(project.join(".git/HEAD"), "ref: refs/heads/feature/x\n").unwrap();
    std::fs::write(project.join("main.rs"), "").unwrap();
    std::fs::write(root.join("secret"), "").unwrap();
    assert!(open("app").is_err());
    assert!(open(&project.join("main.rs").display().to_string()).is_err());
    assert_eq!(open(&project.display().to_string()).unwrap(), project);
    assert!(contains(&project, "main.rs"));
    assert!(!contains(&project, "../secret"));
    assert!(!contains(&project, "missing"));
    #[cfg(unix)]
    {
        std::os::unix::fs::symlink(root.join("secret"), project.join("link")).unwrap();
        assert!(!contains(&project, "link"));
    }
    assert_eq!(branch(&project).as_deref(), Some("feature/x"));
}
