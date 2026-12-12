//! Running a child process with a deadline, and killing what it started.
//!
//! The loop's children are shells that start agents, which start tests and
//! compilers. Two things follow, and neither is `std::process` alone:
//!
//! - **A deadline.** An attempt that hangs must fail as *timed out*, not as a
//!   test failure and not as nothing at all. `Child::wait` has no timeout.
//! - **A process group.** Killing the shell leaves its grandchildren running,
//!   still holding the worktree the next attempt will read. The child is spawned
//!   as its own group leader so one signal reaches the tree.
//!
//! [`process-wrap`] supplies the group on both platforms; the deadline is a poll,
//! because it is three lines and a crate that owns the clock would own the
//! policy too.

use std::io::Write;
use std::path::Path;
use std::process::Stdio;
use std::time::{Duration, Instant};

use process_wrap::std::{CommandWrap, ProcessGroup};

/// What a command did. `timed_out` is a third answer on purpose: a killed
/// process and a failing one both have a non-zero status, and the loop has to
/// tell them apart to say anything useful to the next attempt.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Verdict {
    pub ok: bool,
    pub output: String,
    pub timed_out: bool,
}

impl Verdict {
    fn failed(output: String) -> Verdict {
        Verdict {
            ok: false,
            output,
            timed_out: false,
        }
    }
}

/// Run `command` through a shell in `dir`, feed it `stdin`, and stop waiting
/// after `timeout`, killing the group.
pub fn run_bounded(
    command: &str,
    dir: &Path,
    stdin: &str,
    env: &[(&str, String)],
    timeout: Duration,
) -> Verdict {
    let mut wrap = CommandWrap::with_new("sh", |sh| {
        sh.arg("-c")
            .arg(command)
            .current_dir(dir)
            .envs(env.iter().map(|(key, value)| (*key, value)))
            .stdin(Stdio::piped())
            .stdout(Stdio::piped())
            .stderr(Stdio::piped());
    });
    wrap.wrap(ProcessGroup::leader());

    let mut child = match wrap.spawn() {
        Ok(child) => child,
        Err(error) => return Verdict::failed(format!("{command}: {error}")),
    };

    // The pipes are drained while the child runs. Reading them after it exits
    // would deadlock on a chatty agent: the child blocks writing to a full pipe
    // and never reaches its own exit.
    let out = drain(child.stdout().take());
    let err = drain(child.stderr().take());

    if let Some(mut handle) = child.stdin().take() {
        // Dropped at the end of this block, which is the EOF the harness waits
        // for. Leaving it open turns every attempt into a timeout.
        let _ = handle.write_all(stdin.as_bytes());
    }

    let started = Instant::now();
    let status = loop {
        match child.try_wait() {
            Ok(Some(status)) => break Some(status),
            Ok(None) => {}
            Err(error) => return Verdict::failed(format!("{command}: {error}")),
        }
        if started.elapsed() >= timeout {
            // The process group was created with this child as its leader, so one
            // kill reaches the harness and everything it started.
            let _ = child.kill();
            let _ = child.wait();
            break None;
        }
        std::thread::sleep(Duration::from_millis(25));
    };

    let mut text = join(out);
    text.push_str(&join(err));
    match status {
        None => Verdict {
            ok: false,
            output: format!(
                "{command}: stopped after {} minute(s); the whole process group was killed\n{text}",
                timeout.as_secs() / 60
            ),
            timed_out: true,
        },
        Some(status) => Verdict {
            ok: status.success(),
            output: text,
            timed_out: false,
        },
    }
}

/// Read one pipe to the end on its own thread.
fn drain<R: std::io::Read + Send + 'static>(
    pipe: Option<R>,
) -> Option<std::thread::JoinHandle<String>> {
    let mut pipe = pipe?;
    Some(std::thread::spawn(move || {
        let mut text = String::new();
        let _ = pipe.read_to_string(&mut text);
        text
    }))
}

fn join(handle: Option<std::thread::JoinHandle<String>>) -> String {
    handle
        .and_then(|handle| handle.join().ok())
        .unwrap_or_default()
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::time::Duration;

    fn tmp() -> std::path::PathBuf {
        let dir = std::env::temp_dir().join(format!("facty-process-{}", std::process::id()));
        std::fs::create_dir_all(&dir).expect("scratch");
        dir
    }

    /// The brief arrives on stdin and the child must see the end of it: a pipe
    /// left open turns every attempt into a timeout.
    #[test]
    fn stdin_reaches_the_child_and_closes() {
        let verdict = run_bounded("cat", &tmp(), "the brief\n", &[], Duration::from_secs(10));
        assert!(verdict.ok, "{verdict:?}");
        assert!(verdict.output.contains("the brief"));
        assert!(!verdict.timed_out);
    }

    #[test]
    fn a_failing_command_is_not_a_timeout() {
        let verdict = run_bounded("exit 3", &tmp(), "", &[], Duration::from_secs(10));
        assert!(!verdict.ok);
        assert!(
            !verdict.timed_out,
            "a non-zero exit is a failure, not a hang"
        );
    }

    /// A child that fills its stdout pipe must not deadlock the reader: the
    /// threads drain while it runs.
    #[test]
    fn a_chatty_child_is_drained_rather_than_blocking() {
        let verdict = run_bounded(
            "yes facty | head -c 200000",
            &tmp(),
            "",
            &[],
            Duration::from_secs(20),
        );
        assert!(!verdict.timed_out, "output volume must not become a hang");
        assert!(
            verdict.output.len() >= 200_000,
            "captured {} bytes",
            verdict.output.len()
        );
    }

    /// The point of the process group: killing the shell must take the
    /// grandchild with it. Without it the next attempt inherits a worktree that
    /// something else is still writing to.
    #[test]
    fn a_timeout_kills_the_grandchild_too() {
        let marker = format!("sleep 31.{}", std::process::id() % 1000);
        let verdict = run_bounded(
            &format!("{marker} & {marker} & wait"),
            &tmp(),
            "",
            &[],
            Duration::from_millis(300),
        );
        assert!(verdict.timed_out, "{verdict:?}");

        // The shell and both children are gone; nothing matches the marker.
        std::thread::sleep(Duration::from_millis(250));
        let out = std::process::Command::new("pgrep")
            .args(["-f", &marker])
            .output()
            .expect("pgrep");
        assert!(
            out.stdout.is_empty(),
            "the process group survived the kill: {}",
            String::from_utf8_lossy(&out.stdout)
        );
    }
}
