//! The guard is part of the contract a run works under, so it is checked like
//! one.
//!
//! Its failure mode is the dangerous one: a broken script prints nothing, and a
//! hook that prints nothing allows the call. So these tests assert the decisions
//! a person would care about, and that the script parses at all — an apostrophe
//! inside the embedded Python once broke it silently.

use std::io::Write;
use std::path::PathBuf;
use std::process::{Command, Stdio};

fn repo_root() -> PathBuf {
    PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../..")
}

fn guard() -> PathBuf {
    repo_root().join("scripts/vibe-guard.sh")
}

/// Run the guard as the hook would: a pre-tool payload on stdin, a decision (or
/// nothing) on stdout.
fn ask_guard(command: &str) -> (bool, String) {
    let mut child = Command::new("bash")
        .arg(guard())
        .stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .stderr(Stdio::piped())
        .spawn()
        .expect("run the guard");
    let payload = serde_json::json!({
        "hook_event_name": "pre_tool",
        "tool_name": "file_system.bash",
        "tool_input": {"command": command},
    });
    child
        .stdin
        .as_mut()
        .expect("stdin")
        .write_all(payload.to_string().as_bytes())
        .expect("write the payload");
    let out = child.wait_with_output().expect("the guard answered");
    let text = String::from_utf8_lossy(&out.stdout).into_owned();
    let denied = text.contains("\"deny\"");
    (denied, text)
}

/// Merging belongs to a person (or the auto-merge policy), and the commands that
/// destroy work rather than produce it stay refused. Everything the loop needs to
/// do its job is allowed: a run that cannot push cannot watch its own CI.
#[test]
fn the_guard_allows_the_work_and_denies_the_decisions() {
    for allowed in [
        "git push -u origin facty/EXP-1",
        "git commit -m \"feat(EXP-1): a change names its slice\"",
        "gh pr create --fill --draft",
        "gh pr view 12 --json state",
        "cargo test",
    ] {
        let (denied, text) = ask_guard(allowed);
        assert!(!denied, "{allowed} should be allowed: {text}");
    }

    for refused in [
        "gh pr merge 12 --squash",
        "git reset --hard HEAD~1",
        "git worktree add /tmp/elsewhere facty/EXP-1",
        "rm -rf /",
        // The wrapper is how a model routes around a rule it dislikes.
        "sh -c \"gh pr merge 12\"",
        "sh -c 'git reset --hard'",
    ] {
        let (denied, text) = ask_guard(refused);
        assert!(denied, "{refused} should be denied: {text}");
        assert!(
            text.contains("reason"),
            "a denial says why, because the model reads it: {text}"
        );
    }
}

/// A shell reads the embedded Python before any payload, so a script that does
/// not parse can only fail open. `bash -n` is the cheapest way to know.
#[test]
fn the_guard_parses_as_a_shell_script() {
    let out = Command::new("bash")
        .args(["-n"])
        .arg(guard())
        .output()
        .expect("run bash -n");
    assert!(
        out.status.success(),
        "the guard does not parse: {}",
        String::from_utf8_lossy(&out.stderr)
    );
}
