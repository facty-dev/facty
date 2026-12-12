//! Git plumbing for repos the factory does not own.
//!
//! Two layers: free functions that run a git subcommand in a directory and
//! fail with the captured stderr, and `TargetRepo` — the operations the
//! factory needs on a target repository: resolve a ref, open a detached
//! worktree per analysis, create a branch for an arm, list a changeset, and
//! simulate a merge locally.
//!
//! Safety boundary: nothing here pushes, fetches, or writes tracked files in
//! the target. Factory state lives under `<repo>/.facty/` and is excluded via
//! `.git/info/exclude` (local to the clone, untracked), so the target's own
//! `git status` stays clean. Merges only move local refs, on a clean tree.

use std::path::{Path, PathBuf};
use std::process::Command;

use thiserror::Error;

const IDENTITY: [&str; 4] = ["-c", "user.name=facty", "-c", "user.email=facty@localhost"];

#[derive(Debug, Error)]
pub enum GitError {
    #[error("{0}: {1}")]
    Io(PathBuf, #[source] std::io::Error),
    #[error("not a git repository: {0}")]
    NotARepo(PathBuf),
    #[error("{dir}: `{cmd}` failed: {stderr}")]
    Failed {
        dir: PathBuf,
        cmd: String,
        stderr: String,
    },
    #[error("invalid name: {0}")]
    InvalidName(String),
    #[error("worktree already exists: {0}")]
    WorktreeExists(PathBuf),
}

fn output(dir: &Path, extra: &[&str], args: &[&str]) -> Result<String, GitError> {
    let mut command = Command::new("git");
    command.arg("-C").arg(dir);
    command.args(extra);
    command.args(args);
    let out = command
        .output()
        .map_err(|e| GitError::Io(dir.to_path_buf(), e))?;
    if !out.status.success() {
        return Err(GitError::Failed {
            dir: dir.to_path_buf(),
            cmd: format!("git {}", args.join(" ")),
            stderr: String::from_utf8_lossy(&out.stderr).trim().to_string(),
        });
    }
    Ok(String::from_utf8_lossy(&out.stdout).into_owned())
}

/// Run a git subcommand in `dir`.
pub fn run(dir: &Path, args: &[&str]) -> Result<String, GitError> {
    output(dir, &[], args)
}

/// Run a git subcommand with the factory identity (commits need an author).
pub fn run_as_author(dir: &Path, args: &[&str]) -> Result<String, GitError> {
    output(dir, &IDENTITY, args)
}

pub fn is_repo(dir: &Path) -> bool {
    run(dir, &["rev-parse", "--git-dir"]).is_ok()
}

pub fn init(dir: &Path) -> Result<(), GitError> {
    run(dir, &["init", "-b", "main"]).map(|_| ())
}

/// Stage everything and commit with the factory identity.
pub fn commit_all(dir: &Path, message: &str) -> Result<(), GitError> {
    run(dir, &["add", "-A"])?;
    // A tree with nothing to stage is not a failure. An agent working inside the
    // run may have committed already, and a green run must not fail at the last
    // step because somebody else wrote the commit it was going to write.
    if status_porcelain(dir)?.trim().is_empty() {
        return Ok(());
    }
    run_as_author(dir, &["commit", "-m", message]).map(|_| ())
}

pub fn status_porcelain(dir: &Path) -> Result<String, GitError> {
    run(dir, &["status", "--porcelain"])
}

/// One entry of a changeset (`git diff --name-status base...head`).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Change {
    pub status: String,
    pub path: String,
}

/// A repository the factory runs on (not facty's own case store).
#[derive(Debug, Clone)]
pub struct TargetRepo {
    root: PathBuf,
    state: PathBuf,
}

impl TargetRepo {
    /// Open a target repository. Creates the factory state directory and
    /// adds it to the clone-local exclude file, so the target's working tree
    /// and `git status` stay untouched.
    pub fn open(root: &Path) -> Result<TargetRepo, GitError> {
        let root = root
            .canonicalize()
            .map_err(|e| GitError::Io(root.to_path_buf(), e))?;
        if !is_repo(&root) {
            return Err(GitError::NotARepo(root));
        }
        let repo = TargetRepo {
            state: root.join(".facty"),
            root,
        };
        repo.exclude_state()?;
        Ok(repo)
    }

    pub fn root(&self) -> &Path {
        &self.root
    }

    pub fn state_dir(&self) -> &Path {
        &self.state
    }

    fn exclude_state(&self) -> Result<(), GitError> {
        let exclude = self.root.join(".git").join("info").join("exclude");
        let mut text = std::fs::read_to_string(&exclude).unwrap_or_default();
        if !text.lines().any(|line| line.trim() == ".facty/") {
            if !text.is_empty() && !text.ends_with('\n') {
                text.push('\n');
            }
            text.push_str(".facty/\n");
            if let Some(parent) = exclude.parent() {
                std::fs::create_dir_all(parent)
                    .map_err(|e| GitError::Io(parent.to_path_buf(), e))?;
            }
            std::fs::write(&exclude, text).map_err(|e| GitError::Io(exclude.clone(), e))?;
        }
        Ok(())
    }

    /// Resolve a revision (branch, tag, ref, short sha) to a commit id.
    pub fn resolve(&self, rev: &str) -> Result<String, GitError> {
        let spec = format!("{rev}^{{commit}}");
        run(&self.root, &["rev-parse", "--verify", &spec]).map(|s| s.trim().to_string())
    }

    /// Detached worktree at `rev` (analysis of a PR head, a tag, a sha).
    pub fn worktree_detached(&self, name: &str, rev: &str) -> Result<PathBuf, GitError> {
        self.add_worktree(name, &["--detach", rev])
    }

    /// Worktree attached to an existing branch (an arm we may commit to).
    pub fn worktree_branch(&self, name: &str, branch: &str) -> Result<PathBuf, GitError> {
        self.add_worktree(name, &[branch])
    }

    fn add_worktree(&self, name: &str, tail: &[&str]) -> Result<PathBuf, GitError> {
        validate_name(name)?;
        let path = self.state.join("worktrees").join(name);
        if path.exists() {
            return Err(GitError::WorktreeExists(path));
        }
        if let Some(parent) = path.parent() {
            std::fs::create_dir_all(parent).map_err(|e| GitError::Io(parent.to_path_buf(), e))?;
        }
        let path_arg = path
            .to_str()
            .ok_or_else(|| GitError::InvalidName(path.display().to_string()))?;
        let mut args = vec!["worktree", "add", path_arg];
        args.extend_from_slice(tail);
        run(&self.root, &args)?;
        Ok(path)
    }

    pub fn remove_worktree(&self, name: &str) -> Result<(), GitError> {
        validate_name(name)?;
        let path = self.state.join("worktrees").join(name);
        run(
            &self.root,
            &["worktree", "remove", "--force", &path.to_string_lossy()],
        )
        .map(|_| ())
    }

    /// Create a branch at `rev` (an arm, a candidate revision).
    pub fn branch_from(&self, name: &str, rev: &str) -> Result<(), GitError> {
        validate_branch(name)?;
        run(&self.root, &["branch", name, rev]).map(|_| ())
    }

    pub fn delete_branch(&self, name: &str) -> Result<(), GitError> {
        validate_branch(name)?;
        run(&self.root, &["branch", "-D", name]).map(|_| ())
    }

    /// The changeset a gate judges: the merge-base diff `base...head`.
    pub fn changed(&self, base: &str, head: &str) -> Result<Vec<Change>, GitError> {
        let range = format!("{base}...{head}");
        let out = run(
            &self.root,
            &["diff", "--name-status", "--no-renames", &range],
        )?;
        Ok(out
            .lines()
            .filter_map(|line| {
                let (status, path) = line.split_once('\t')?;
                Some(Change {
                    status: status.trim().to_string(),
                    path: path.trim().to_string(),
                })
            })
            .collect())
    }

    /// Merge `branch` into the current branch. Fast-forward by default (the
    /// benchmark's auto-merge simulation); `no_ff` forces a merge commit.
    /// Requires a clean working tree; only local refs move.
    pub fn merge(&self, branch: &str, no_ff: bool) -> Result<(), GitError> {
        if !status_porcelain(&self.root)?.trim().is_empty() {
            return Err(GitError::Failed {
                dir: self.root.clone(),
                cmd: "merge".into(),
                stderr: "working tree is dirty".into(),
            });
        }
        let mut args = vec!["merge", "--no-edit"];
        args.push(if no_ff { "--no-ff" } else { "--ff-only" });
        args.push(branch);
        run_as_author(&self.root, &args).map(|_| ())
    }

    /// Push one branch to a remote, setting its upstream.
    ///
    /// Pushing is the step a person authorises; the run that calls this never
    /// does it on its own. `remote` is a remote name in the target checkout, or
    /// a URL, which is what makes this testable against a local bare repository.
    pub fn push(&self, remote: &str, branch: &str) -> Result<(), GitError> {
        run(&self.root, &["push", "-u", remote, branch]).map(|_| ())
    }

    /// Recent commits (one line each) reachable from `rev`.
    pub fn log(&self, rev: &str, limit: usize) -> Result<Vec<String>, GitError> {
        let n = limit.to_string();
        let out = run(&self.root, &["log", "--oneline", "-n", &n, rev])?;
        Ok(out.lines().map(str::to_string).collect())
    }
}

/// Branches and worktree directories have different rules, and one validator
/// for both forbade every conventional branch name: `facty/EXP-1` contains a
/// slash, which is fine in a ref and would nest a directory.
///
/// This is the ref rule: what `git check-ref-format` rejects, minus the parts
/// about path depth, because a flow of `owner/name` is the point of a prefix.
fn validate_branch(name: &str) -> Result<(), GitError> {
    let bad = name.is_empty()
        || name.starts_with('-')
        || name.starts_with('/')
        || name.ends_with('/')
        || name.ends_with('.')
        || name.contains("..")
        || name.contains("//")
        || name.ends_with(".lock")
        || name
            .chars()
            .any(|c| c.is_whitespace() || "~^:?*[\\".contains(c));
    if bad {
        return Err(GitError::InvalidName(name.to_string()));
    }
    Ok(())
}

fn validate_name(name: &str) -> Result<(), GitError> {
    let ok = !name.is_empty()
        && name
            .chars()
            .all(|c| c.is_ascii_alphanumeric() || c == '-' || c == '_');
    if ok {
        Ok(())
    } else {
        Err(GitError::InvalidName(name.to_string()))
    }
}
