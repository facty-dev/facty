//! Target-repo operations: detached analysis worktrees, branch arms,
//! changesets, and local merge simulation — on a repo the factory does not
//! own. Asserts the safety boundary: the target's working tree stays clean.

use std::fs;

use facty_git::{TargetRepo, commit_all, init, status_porcelain};

#[test]
fn target_repo_worktrees_branches_and_local_merge() {
    let dir = std::env::temp_dir().join(format!("facty-target-{}", std::process::id()));
    let _ = fs::remove_dir_all(&dir);
    fs::create_dir_all(&dir).unwrap();
    init(&dir).unwrap();
    fs::write(dir.join("app.txt"), "v1\n").unwrap();
    commit_all(&dir, "app: v1").unwrap();

    let repo = TargetRepo::open(&dir).unwrap();
    assert_eq!(repo.resolve("main").unwrap().len(), 40);

    // Analysis worktree: detached at main, read-only in practice.
    let analysis = repo.worktree_detached("analysis", "main").unwrap();
    assert!(analysis.join("app.txt").exists());

    // Arm: a branch with its own worktree; commits there advance the branch.
    repo.branch_from("arm-a", "main").unwrap();
    let arm = repo.worktree_branch("arm-a", "arm-a").unwrap();
    fs::write(arm.join("app.txt"), "v2\n").unwrap();
    commit_all(&arm, "arm: v2").unwrap();

    // The target's own working tree stays clean despite factory state.
    assert!(
        status_porcelain(&dir).unwrap().trim().is_empty(),
        "factory state must not dirty the target"
    );

    // The changeset a gate judges: the merge-base diff.
    let changes = repo.changed("main", "arm-a").unwrap();
    assert_eq!(changes.len(), 1);
    assert_eq!(changes[0].path, "app.txt");
    assert_eq!(changes[0].status, "M");

    // Local auto-merge simulation: fast-forward main to the arm.
    repo.merge("arm-a", false).unwrap();
    assert_eq!(fs::read_to_string(dir.join("app.txt")).unwrap(), "v2\n");

    // A no-ff merge produces a merge commit.
    repo.branch_from("arm-b", "main").unwrap();
    let arm_b = repo.worktree_branch("arm-b", "arm-b").unwrap();
    fs::write(arm_b.join("app.txt"), "v3\n").unwrap();
    commit_all(&arm_b, "arm: v3").unwrap();
    repo.remove_worktree("arm-b").unwrap();
    repo.merge("arm-b", true).unwrap();
    let log = repo.log("main", 5).unwrap();
    assert!(
        log.iter().any(|line| line.contains("Merge branch 'arm-b'")),
        "{log:?}"
    );

    let _ = fs::remove_dir_all(&dir);
}
