# Spike — managing the processes facty orchestrates

**Date:** 2026-12-12 · **Status:** adopted the same day — see the outcome at the end. The prototype below was the gate, and it passed.
**Question:** facty shells out to `git`, `pmat`, a proposer command and (through the
harness) the Vibe CLI. Is `std::process` the right tool for that, or should we use
the ecosystem crates and their conventions?

## What we spawn today

| Call site | Spawns | Captured | Timeout | Process group |
|---|---|---|---|---|
| `crates/facty-cli/src/run.rs` `run_command` | `sh -c <proposer>` (the harness), and `sh -c <test>` | stdout + stderr, both buffered to the end | none | no |
| `crates/facty-author/src/lib.rs` | `sh -c <proposer>` | stdout | none | no |
| `crates/facty-gate/src/pmat.rs` | `pmat` (version check, complexity, satd) | stdout | none | no |
| `crates/facty-git/src/lib.rs`, `crates/facty-store/src/lib.rs` | `git` | stdout | none | no |
| `crates/facty-cli/src/hook.rs` | `git`, `pmat` | stdout | hook-level 20–60 s (Vibe kills the hook) | no |
| `crates/facty-serve/src/strategy_actions.rs` | `facty run` (detached from the page) | none | none | no |

## What goes wrong, concretely

1. **A hung harness hangs the loop, forever.** `child.wait_with_output()` has no
   deadline. `vibe -p` waiting for input, a test that blocks on a socket, a build
   that never finishes: the run does not fail, it stops existing, holding a
   worktree and a branch. The turn limit does not help — it bounds turns, not
   wall-clock. This is the risk worth fixing on its own.
2. **Killing the shell leaves the grandchildren.** `sh -c` starts the harness,
   which starts `vibe`, which starts tests and compilers. `Child::kill()` signals
   one pid. Every descendant survives, keeps the worktree busy, and an orphaned
   test run can keep writing files the next attempt then reads.
3. **A timeout would be indistinguishable from a failure.** `status.success()` is
   `false` for a killed process, so the loop would report "the tests failed" and
   the next attempt would try to fix tests that never ran. The verdict needs a
   third value.
4. **Output is unbounded in memory.** `wait_with_output` buffers everything. The
   harness log trims what it *writes*, but a runaway agent emitting hundreds of
   megabytes is read into `String` first.
5. **Writing stdin before reading output can deadlock**, if a child fills its
   stdout pipe while we are still writing a large brief. Our brief is a few
   kilobytes against a 64 KiB pipe buffer, so this is a latent bug rather than a
   live one — worth removing while the code is open.

## The candidates, with numbers read 2026-12-12

| Crate | Version | Downloads | Last release | What it gives | Verdict |
|---|---|---|---|---|---|
| `process-wrap` | 11.1.0 | 33,966,958 | 2026-12-09 | composable wrappers: process group, kill-on-drop, timeout, std or tokio frontend. MIT/Apache-2.0, MSRV 1.88 | **the live option**: this week's release, maintained by watchexec |
| `command-group` | 5.0.1 | 8,969,995 | 2023-11-18 | process group, one cross-platform API | superseded: its README says `process-wrap` is the successor and "no further work will be done" |
| `process_control` | 5.2.0 | 1,601,222 | 2025-09-06 | timeout + group kill in one API | viable; smaller adoption, one maintainer, no release in 14 months |
| `duct` | 1.1.2 | 48,355,072 | 2026-09-03 | ergonomic pipes over `std::process` | convenience only: no deadline, no group kill, which is the part we need |
| `xshell` | 0.3.0-pre.2 | 24,097,028 | 2024-12-23 | shell-script ergonomics | still a pre-release; built for build scripts, not supervision |
| `wait-timeout` | 0.2.1 | 310,841,116 | 2025-02-03 | `Child::wait_timeout` | a primitive to build on, not a solution: it does not kill the tree |
| `subprocess` | 1.2.3 | 21,892,690 | 2026-11-02 | pipe management, signals | broad and current, but we need two things: a deadline and a group kill |

Read in full: `command-group`'s and `process-wrap`'s READMEs. Not yet read: the
`process-wrap` API at 11.1.0, which is the precondition for adopting it.

## Recommendation

1. **Adopt `process-wrap` (std frontend) for the spawns that can hang**, behind one
   helper in the CLI: `run_bounded(command, dir, stdin, env, timeout) -> Verdict`,
   where `Verdict` gains `TimedOut` and holds the last N KiB of output. Call sites:
   `run.rs::run_command` (harness, tests), `facty-author`'s proposer, and the pmat
   call. Leave `git` on `std::process` for now — it is short-lived, and a hung git
   hook is a separate, smaller problem.
2. **Make the loop read a timeout as an outcome, not a test failure.** A timed-out
   attempt should record `timed out after N minutes` in the run record and count
   as a stalled round, so the outer loop stops rather than retrying a hang.
3. **Give the deadline a knob** (`FACTY_RUN_TIMEOUT`, default generous: 45 minutes
   for one attempt), because the number belongs to the operator, not the code.
4. **Bound the capture** at a few hundred KiB; the harness log already trims what
   it writes, and the in-memory copy should match.
5. **The dashboard's detached spawn needs its own decision** (it reaps nothing and
   inherits the page's lifetime). Not this spike, but do not forget it.

## What would make this an adoption rather than a spike

A prototype: a child that spawns a grandchild and then sleeps forever; the helper
must return `TimedOut` after the deadline **and** the grandchild must be gone
(`ps` after the call). If `process-wrap`'s std frontend cannot kill the tree
without tokio, the fallback is `process_control`, which does it in one API and is
a year quieter.

Nothing in the tree changed for this note. The dependency decision waits for that
prototype, and it gets logged in [deps-log.md](deps-log.md) when it is made.

## Outcome (2026-12-12, later the same day)

`process-wrap` 11.1.0 (`features = ["std"]`) is in `crates/facty-cli`, behind one
helper: `process::run_bounded(command, dir, stdin, env, timeout) -> Verdict`, where
`Verdict` carries `timed_out` as a third answer. It wraps the child in a
`ProcessGroup::leader()`, drains both pipes on their own threads (a chatty agent
would otherwise block on a full pipe and look like a hang), takes stdin so the
child sees EOF, and polls `try_wait` against the deadline.

The four prototype tests are the acceptance and they all pass:

| Test | What it proves |
|---|---|
| `stdin_reaches_the_child_and_closes` | the brief arrives and EOF happens — a pipe left open would make every attempt a timeout |
| `a_failing_command_is_not_a_timeout` | a non-zero exit and a hang are distinguishable |
| `a_chatty_child_is_drained_rather_than_blocking` | 200 KB of output, no deadlock |
| `a_timeout_kills_the_grandchild_too` | 300 ms deadline, then `pgrep` finds nothing: the group died with the shell |

Wired into the loop: `FACTY_RUN_TIMEOUT` (default 45 min) for the harness,
`FACTY_TEST_TIMEOUT` (default 20 min) for the tests, and a timeout breaks the
attempt loop rather than being retried as a test failure — retrying a hang is how
a run spends an hour learning nothing.

Still open, and unchanged by this: the dashboard's detached spawn reaps nothing
and inherits the page's lifetime; and the pmat/author spawns are still
`std::process`, because their worst case is a slow analyzer rather than a hung
agent.
