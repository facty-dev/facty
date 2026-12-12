//! `facty run` — the code loop a slice entails.
//!
//! A spec says what should become true; this drives somebody to make it true
//! and stops when the repository's own tests agree. The *somebody* is a command:
//! it reads the brief on standard input, works in a worktree of the target
//! repository, and is free to be a model, a harness, or a shell script. That
//! choice is deliberate — the engine has no business calling a model to write
//! code (ADR-0003), and a command is the seam every harness already has.
//!
//! The loop is bounded twice. `max_attempts` counts work; `max_stalled` counts
//! rounds in which the failing test output did not change, which is the shape
//! of a loop that is busy without getting anywhere. Both stop the run rather
//! than letting a spend continue against no progress.
//!
//! A run ends at a commit on a branch. It does not push: pushing is a person's
//! action, and the branch is the artifact they decide what to do with.

use std::io::Write;
use std::path::Path;
use std::process::{Command, Stdio};

use facty_gate::Ontology;
use facty_git::TargetRepo;
use facty_model::ost::OstTree;
use facty_store::run::{RunRecord, RunStore};
use facty_store::strategy::StrategyStore;

/// How many lines of failure output are carried into the next brief.
const FAILURE_TAIL: usize = 40;

pub struct RunOptions {
    pub experiment: String,
    /// The command that does the work: brief on stdin, worktree as its cwd.
    pub proposer: String,
    /// The command that decides. Defaults to the ontology's test framework.
    pub test: Option<String>,
    pub max_attempts: usize,
    /// Consecutive rounds with unchanged failures before stopping. Zero leaves
    /// only `max_attempts`.
    pub max_stalled: usize,
}

pub fn run(root: &Path, ontology: &Path, options: &RunOptions) -> Result<RunRecord, String> {
    let tree = StrategyStore::open(root)
        .load()
        .map_err(|e| e.to_string())?
        .ok_or_else(|| "this repository has no strategy tree yet".to_string())?;
    let experiment = tree
        .experiments
        .iter()
        .find(|e| e.id == options.experiment)
        .ok_or_else(|| format!("{} is not an experiment in this tree", options.experiment))?;

    // A run without a spec is a run without a brief. Derive one first, so the
    // thing the loop works from exists on disk where a person can read it.
    if experiment.spec.is_none() {
        crate::spec::derive(root, &options.experiment, ontology)?;
    }
    let spec_path = crate::spec::path_for(root, &options.experiment);
    let spec =
        std::fs::read_to_string(&spec_path).map_err(|e| format!("{}: {e}", spec_path.display()))?;

    let onto = Ontology::load(ontology).map_err(|e| e.to_string())?;
    let test = options
        .test
        .clone()
        .or_else(|| non_empty(&onto.tests.framework))
        .unwrap_or_else(|| "cargo test".to_string());

    let repo = TargetRepo::open(root).map_err(|e| e.to_string())?;
    let branch = format!("facty/{}", options.experiment);
    let name = format!("run-{}", options.experiment);
    if repo.state_dir().join("worktrees").join(&name).exists() {
        return Err(format!(
            "a run of {} is already in progress at {}; finish or remove it first",
            options.experiment,
            repo.state_dir().join("worktrees").join(&name).display()
        ));
    }
    // A branch that already exists is a run that was resumed; one that does
    // not is a run starting from the current head.
    let _ = repo.branch_from(&branch, "HEAD");
    let worktree = repo
        .worktree_branch(&name, &branch)
        .map_err(|e| e.to_string())?;

    let at = jiff::Timestamp::now().to_string();
    let mut failures: Vec<String> = Vec::new();
    let mut previous: Vec<String> = Vec::new();
    let mut stalled_for = 0usize;
    let mut attempts = 0usize;
    let mut green = false;

    for attempt in 1..=options.max_attempts {
        attempts = attempt;
        let brief = describe(&spec, attempt, options.max_attempts, &failures);
        let _ = run_command(&options.proposer, &worktree, &brief);

        let verdict = run_command(&test, &worktree, "");
        if verdict.ok {
            green = true;
            break;
        }
        failures = tail(&verdict.output);

        stalled_for = match failures == previous {
            true => stalled_for + 1,
            false => 0,
        };
        previous = failures.clone();
        if options.max_stalled > 0 && stalled_for >= options.max_stalled {
            break;
        }
    }

    let committed = match green {
        true => Some(commit(
            &worktree,
            &options.experiment,
            &experiment.statement,
        )?),
        false => None,
    };

    let record = RunRecord {
        experiment: options.experiment.clone(),
        branch,
        worktree: worktree.display().to_string(),
        attempts,
        green,
        stalled: !green && options.max_stalled > 0 && stalled_for >= options.max_stalled,
        committed,
        last_output: failures,
        at,
    };
    RunStore::open(root)
        .save(&record)
        .map_err(|e| e.to_string())?;

    Ok(record)
}

fn non_empty(text: &str) -> Option<String> {
    match text.trim() {
        "" => None,
        other => Some(other.to_string()),
    }
}

/// The brief the proposer works from: the spec, where in the loop it is, and
/// what went wrong last time. Everything a person would want in its place.
pub fn describe(spec: &str, attempt: usize, max_attempts: usize, failures: &[String]) -> String {
    let mut out = vec![spec.trim_end().to_string(), String::new()];
    out.push("---".to_string());
    out.push(format!(
        "Attempt {attempt} of {max_attempts}. Work in this worktree. Do not push."
    ));
    if failures.is_empty() {
        out.push("Nothing has run yet, so there is no failure to work from.".into());
    } else {
        out.push(String::new());
        out.push("## What the last attempt got wrong".into());
        out.push(String::new());
        out.push("```".into());
        out.extend(failures.iter().cloned());
        out.push("```".into());
    }
    out.join("\n")
}

struct Verdict {
    ok: bool,
    output: String,
}

fn run_command(command: &str, dir: &Path, stdin: &str) -> Verdict {
    let mut child = match Command::new("sh")
        .arg("-c")
        .arg(command)
        .current_dir(dir)
        .stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .stderr(Stdio::piped())
        .spawn()
    {
        Ok(child) => child,
        Err(error) => {
            return Verdict {
                ok: false,
                output: format!("{command}: {error}"),
            };
        }
    };
    if let Some(handle) = child.stdin.as_mut() {
        let _ = handle.write_all(stdin.as_bytes());
    }
    match child.wait_with_output() {
        Ok(output) => {
            let mut text = String::from_utf8_lossy(&output.stdout).into_owned();
            text.push_str(&String::from_utf8_lossy(&output.stderr));
            Verdict {
                ok: output.status.success(),
                output: text,
            }
        }
        Err(error) => Verdict {
            ok: false,
            output: format!("{command}: {error}"),
        },
    }
}

fn tail(output: &str) -> Vec<String> {
    let lines: Vec<&str> = output
        .lines()
        .filter(|line| !line.trim().is_empty())
        .collect();
    let start = lines.len().saturating_sub(FAILURE_TAIL);
    lines[start..].iter().map(|line| line.to_string()).collect()
}

fn commit(worktree: &Path, experiment: &str, statement: &str) -> Result<String, String> {
    facty_git::commit_all(worktree, &format!("feat({experiment}): {statement}"))
        .map_err(|e| e.to_string())?;
    facty_git::run(worktree, &["rev-parse", "--short", "HEAD"])
        .map(|sha| sha.trim().to_string())
        .map_err(|e| e.to_string())
}

/// The title and body a pull request is opened with.
///
/// Built from the tree, so a reviewer reads what the slice promised and how it
/// will be measured rather than a restatement of the diff. Deterministic: the
/// same slice always produces the same words.
pub fn pull_request_text(tree: &OstTree, experiment: &str) -> Result<(String, String), String> {
    let slice = tree
        .experiments
        .iter()
        .find(|e| e.id == experiment)
        .ok_or_else(|| format!("{experiment} is not an experiment in this tree"))?;
    let solution = tree.solutions.iter().find(|s| s.id == slice.solution);
    let problem = solution.and_then(|solution| {
        tree.opportunities
            .iter()
            .find(|o| o.id == solution.opportunity)
    });

    let title = format!("feat({}): {}", slice.id, slice.statement);
    let mut body = vec![
        slice.statement.clone(),
        String::new(),
        match (problem, solution) {
            (Some(problem), Some(solution)) => format!(
                "A slice of **{}** ({}), testing **{}** ({}).",
                problem.statement, problem.id, solution.statement, solution.id
            ),
            _ => "The tree no longer holds the problem and bet this slice came from.".to_string(),
        },
        String::new(),
        format!(
            "Passes when {} {}, read from `{}`.",
            slice.pass_signal.threshold.wording(),
            slice.pass_signal.measure,
            slice.pass_signal.source
        ),
    ];
    if let Some(journey) = slice.journey.as_deref().filter(|j| !j.trim().is_empty()) {
        body.push(String::new());
        body.push(format!("A person walks this path: {journey}"));
    }
    body.push(String::new());
    body.push(format!(
        "Worked by `facty run {}`. The tree is the source of truth: {}.",
        slice.id,
        facty_model::ost::TREE_PATH
    ));
    Ok((title, body.join("\n")))
}

/// The experiments that have a spec, so a caller can see what is ready to run.
#[allow(dead_code)] // the CLI lists readiness through `strategy tree`; tests use it
pub fn ready(tree: &OstTree) -> Vec<&facty_model::ost::Experiment> {
    tree.experiments
        .iter()
        .filter(|experiment| experiment.spec.is_some())
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;
    use facty_model::ost::{
        Goal, GoalStatus, Opportunity, OpportunityStatus, PassSignal, Solution, Threshold,
    };

    fn scratch(name: &str) -> std::path::PathBuf {
        let dir = std::env::temp_dir().join(format!("facty-run-{}-{name}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(&dir).expect("scratch");
        dir
    }

    /// A repository with a tree holding one slice that has a happy path.
    fn prepared(name: &str) -> std::path::PathBuf {
        let root = scratch(name);
        facty_git::init(&root).expect("git init");
        std::fs::write(root.join("README.md"), "a repository\n").unwrap();
        facty_git::commit_all(&root, "init").expect("first commit");
        std::fs::create_dir_all(root.join(".facty")).unwrap();
        std::fs::write(
            root.join(".facty/ontology.json"),
            r#"{"repo":"scratch","source":{"path_pattern":"src/**","language":"rust"},
                "tests":{"path_pattern":"tests/**","framework":"test -f done","assertion_tokens":["assert!"]},
                "config":{"path_patterns":["*.md"]},"other":[]}"#,
        )
        .unwrap();

        StrategyStore::open(&root)
            .edit(|tree| {
                tree.set_goal("the slice is built", None, None)?;
                tree.add_opportunity("nothing is built", None, OpportunityStatus::Supported)?;
                tree.add_solution("OPP-1", "build it", Some("it can be built".into()))?;
                tree.add_experiment(
                    "SOL-1",
                    "the feature exists and its test passes",
                    Some("a person uses the feature".to_string()),
                    PassSignal {
                        measure: "files that are done".into(),
                        threshold: Threshold::AtLeast(1.0),
                        source: "json:count.json#/done".into(),
                    },
                )?;
                Ok(())
            })
            .expect("seed the tree");
        root
    }

    fn options(proposer: &str) -> RunOptions {
        RunOptions {
            experiment: "EXP-1".into(),
            proposer: proposer.into(),
            test: Some("test -f done".into()),
            max_attempts: 3,
            max_stalled: 2,
        }
    }

    #[test]
    fn a_loop_that_gets_there_stops_at_once_and_leaves_a_commit() {
        let root = prepared("green");
        // The "model": does nothing the first time, finishes the work the
        // second. It proves the brief reaches it and that the test decides.
        let proposer = "cat > /dev/null; if [ -f tried ]; then touch done; else touch tried; fi";

        let run = run(
            &root,
            &root.join(".facty/ontology.json"),
            &options(proposer),
        )
        .expect("run");

        assert!(run.green, "{run:?}");
        assert_eq!(run.attempts, 2, "it stopped when the tests passed");
        assert!(run.committed.is_some());
        assert_eq!(run.branch, "facty/EXP-1");
        let committed = run.committed.clone().unwrap();
        let log = facty_git::run(&root, &["log", "--oneline", "-n", "2", "facty/EXP-1"]).unwrap();
        assert!(log.contains(&committed), "{log}");
        assert!(log.contains("feat(EXP-1)"), "{log}");
    }

    #[test]
    fn the_run_record_says_what_happened_and_where_it_lives() {
        let root = prepared("record");
        let proposer = "cat > /dev/null; if [ -f tried ]; then touch done; else touch tried; fi";
        let _ = run(
            &root,
            &root.join(".facty/ontology.json"),
            &options(proposer),
        )
        .expect("run");

        let store = RunStore::open(&root);
        assert!(store.root().starts_with(root.join(".facty/runs")));
        let listed = store.list().expect("a record");
        assert_eq!(listed.len(), 1, "one run, one record");
        assert!(listed[0].green);
        assert_eq!(listed[0].attempts, 2);
        assert_eq!(listed[0].experiment, "EXP-1");
        assert_eq!(listed[0].outcome(), "the tests pass");
    }

    #[test]
    fn a_loop_that_never_changes_anything_stops_stalled_and_commits_nothing() {
        let root = prepared("stalled");
        // Runs, changes nothing, so the failure output never changes either.
        // The test reports on every round, which is what a real runner does.
        let proposer = "cat > /dev/null; echo working";
        let options = RunOptions {
            // The `false` matters: without it the echo masks the failure and
            // the loop would commit work the test never accepted.
            test: Some("test -f done || { echo 'done is missing'; false; }".into()),
            ..options(proposer)
        };

        let run = run(&root, &root.join(".facty/ontology.json"), &options).expect("run");

        assert!(!run.green);
        assert!(run.stalled, "{run:?}");
        // The first attempt establishes the baseline, so two rounds with an
        // unchanged failure set is the third attempt.
        assert_eq!(run.attempts, 3);
        assert!(run.committed.is_none());
        assert!(
            run.last_output
                .iter()
                .any(|line| line.contains("done is missing")),
            "the record keeps what the test said: {:?}",
            run.last_output
        );
    }

    #[test]
    fn the_brief_carries_the_spec_the_attempt_and_the_last_failure() {
        let brief = describe(
            "# EXP-1 — the slice\n\nA person walks…",
            2,
            3,
            &["error[E1]: boom".into()],
        );

        assert!(brief.contains("A person walks"), "{brief}");
        assert!(brief.contains("Attempt 2 of 3"), "{brief}");
        assert!(brief.contains("error[E1]: boom"), "{brief}");
        assert!(
            brief.contains("Do not push"),
            "the loop never pushes: {brief}"
        );
    }

    #[test]
    fn a_run_of_something_that_is_not_a_slice_is_refused_before_a_worktree_exists() {
        let root = prepared("unknown");
        let refused = run(
            &root,
            &root.join(".facty/ontology.json"),
            &RunOptions {
                experiment: "EXP-404".into(),
                ..options("true")
            },
        )
        .unwrap_err();

        assert!(refused.contains("not an experiment"), "{refused}");
        assert!(!root.join(".facty/worktrees/run-EXP-404").exists());
    }

    #[test]
    fn the_pull_request_says_what_the_slice_promised_and_how_it_is_measured() {
        let tree = StrategyStore::open(prepared("pr-text"))
            .load()
            .expect("load")
            .expect("a tree");

        let (title, body) = pull_request_text(&tree, "EXP-1").expect("text");

        assert_eq!(title, "feat(EXP-1): the feature exists and its test passes");
        assert!(
            body.contains("A slice of **nothing is built** (OPP-1)"),
            "{body}"
        );
        assert!(body.contains("testing **build it** (SOL-1)"), "{body}");
        assert!(
            body.contains("Passes when at least 1 files that are done"),
            "{body}"
        );
        assert!(body.contains("read from `json:count.json#/done`"), "{body}");
        assert!(body.contains("A person walks this path"), "{body}");
        assert!(body.contains("Worked by `facty run EXP-1`"), "{body}");
    }

    #[test]
    fn only_a_slice_with_a_spec_is_ready_to_run() {
        let mut tree = OstTree {
            goal: Goal {
                id: "GOAL-1".into(),
                statement: String::new(),
                measure: None,
                horizon: None,
                status: GoalStatus::Active,
                evidence: Vec::new(),
            },
            opportunities: Vec::<Opportunity>::new(),
            solutions: Vec::<Solution>::new(),
            experiments: Vec::new(),
        };
        tree.experiments.push(facty_model::ost::Experiment {
            id: "EXP-1".into(),
            solution: "SOL-1".into(),
            statement: String::new(),
            journey: None,
            pass_signal: PassSignal {
                measure: String::new(),
                threshold: Threshold::AtMost(0.0),
                source: String::new(),
            },
            spec: None,
            status: facty_model::ost::ExperimentStatus::Planned,
            outcome: None,
            evidence: Vec::new(),
        });
        assert!(ready(&tree).is_empty());
        tree.experiments[0].spec = Some("strategy/specs/EXP-1.md".into());
        assert_eq!(ready(&tree).len(), 1);
    }
}
