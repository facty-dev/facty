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

/// Branch names and worktree directory names are not the same vocabulary. The
/// shared validator forbade every prefixed branch name — `facty/EXP-1` has a
/// slash — so a run could not create the branch it needed.
#[test]
fn a_prefixed_branch_name_is_legal_and_a_malformed_one_is_not() {
    let dir = std::env::temp_dir().join(format!("facty-branch-{}", std::process::id()));
    let _ = fs::remove_dir_all(&dir);
    fs::create_dir_all(&dir).unwrap();
    init(&dir).unwrap();
    fs::write(dir.join("app.txt"), "v1\n").unwrap();
    commit_all(&dir, "app: v1").unwrap();
    let repo = TargetRepo::open(&dir).unwrap();

    repo.branch_from("facty/EXP-1", "main").unwrap();
    assert_eq!(repo.resolve("facty/EXP-1").unwrap().len(), 40);

    for bad in ["", "-x", "a b", "x..y", "x~1", "x.lock", "/lead", "trail/"] {
        assert!(
            repo.branch_from(bad, "main").is_err(),
            "{bad:?} should be refused"
        );
    }
}

/// Pushing is a real git operation and is tested against a real remote: a bare
/// repository on disk, which is exactly what a remote is.
#[test]
fn a_branch_pushes_to_a_remote_and_sets_its_upstream() {
    let dir = std::env::temp_dir().join(format!("facty-push-{}", std::process::id()));
    let _ = fs::remove_dir_all(&dir);
    fs::create_dir_all(dir.join("work")).unwrap();
    fs::create_dir_all(dir.join("remote.git")).unwrap();
    let bare = dir.join("remote.git");
    assert!(
        std::process::Command::new("git")
            .args(["init", "--bare", "--initial-branch=main"])
            .arg(&bare)
            .status()
            .unwrap()
            .success()
    );

    let work = dir.join("work");
    init(&work).unwrap();
    fs::write(work.join("app.txt"), "v1\n").unwrap();
    commit_all(&work, "app: v1").unwrap();
    let repo = TargetRepo::open(&work).unwrap();
    assert!(
        std::process::Command::new("git")
            .args(["remote", "add", "origin"])
            .arg(&bare)
            .current_dir(&work)
            .status()
            .unwrap()
            .success()
    );

    repo.branch_from("facty/EXP-1", "main").unwrap();
    let arm = repo.worktree_branch("arm", "facty/EXP-1").unwrap();
    fs::write(arm.join("app.txt"), "v2\n").unwrap();
    commit_all(&arm, "feat(EXP-1): v2").unwrap();

    repo.push("origin", "facty/EXP-1").unwrap();

    let remote_log = std::process::Command::new("git")
        .args(["log", "--oneline", "facty/EXP-1"])
        .current_dir(&bare)
        .output()
        .unwrap();
    let log = String::from_utf8_lossy(&remote_log.stdout);
    assert!(
        log.contains("feat(EXP-1): v2"),
        "the branch reached the remote: {log}"
    );
}

/// A green run must not fail at its last step because somebody else wrote the
/// commit it was going to write. A run whose agent committed already leaves a
/// clean tree, and `commit_all` is a no-op rather than an error.
#[test]
fn committing_a_clean_tree_is_not_a_failure() {
    let dir = std::env::temp_dir().join(format!("facty-git-clean-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&dir);
    std::fs::create_dir_all(&dir).expect("scratch");
    facty_git::run(&dir, &["init", "-q"]).expect("init");
    std::fs::write(dir.join("a.txt"), "one\n").expect("write");
    facty_git::commit_all(&dir, "first").expect("the first commit");
    let head = facty_git::run(&dir, &["rev-parse", "HEAD"]).expect("head");

    facty_git::commit_all(&dir, "nothing to do").expect("a clean tree is not an error");

    assert_eq!(
        facty_git::run(&dir, &["rev-parse", "HEAD"]).expect("head"),
        head,
        "a no-op commit leaves HEAD where it was"
    );
    let _ = std::fs::remove_dir_all(&dir);
}
