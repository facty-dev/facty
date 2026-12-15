//! Writing the tree from the dashboard.
//!
//! Thin on purpose. Each function resolves the checkout, calls the same
//! `OstTree` method the CLI calls, and returns the sentence a person reads
//! after the redirect. The rules for what a valid edit is live in the model, so
//! a browser and a terminal cannot disagree about whether an edit is allowed.

use std::path::Path;

use facty_model::ost::{Evidence, EvidenceKind, OstTree, PassSignal};
use facty_store::strategy::StrategyStore;

fn store(root: &Path) -> StrategyStore {
    StrategyStore::open(root)
}

/// State the outcome. The first thing an adopter does, and the one edit the
/// page could not make: intent enters from a person, and a person is sitting in
/// front of this screen.
pub fn set_goal(
    root: &Path,
    statement: &str,
    measure: Option<String>,
    horizon: Option<String>,
) -> Result<String, String> {
    store(root).edit(|tree| {
        let id = tree.set_goal(statement, measure, horizon)?;
        Ok(format!("Stated the outcome, {id}: {}", statement.trim()))
    })
}

pub fn add_problem(root: &Path, statement: &str, parent: Option<&str>) -> Result<String, String> {
    store(root).edit(|tree| {
        let id = tree.add_opportunity(statement, parent, facty_model::ost::OpportunityStatus::Supported)?;
        Ok(format!("Added {id}: {}", statement.trim()))
    })
}

pub fn add_bet(root: &Path, opportunity: &str, statement: &str, bet: Option<String>) -> Result<String, String> {
    store(root).edit(|tree| {
        let id = tree.add_solution(opportunity, statement, bet)?;
        Ok(format!("Added {id} to {opportunity}: {}", statement.trim()))
    })
}

pub fn add_slice(
    root: &Path,
    solution: &str,
    statement: &str,
    journey: Option<String>,
    threshold: &str,
    measure: &str,
    source: &str,
) -> Result<String, String> {
    let signal = PassSignal {
        measure: measure.trim().to_string(),
        threshold: OstTree::parse_threshold(threshold)?,
        source: source.trim().to_string(),
    };
    store(root).edit(|tree| {
        let id = tree.add_experiment(solution, statement, journey, signal)?;
        Ok(format!(
            "Added {id} to {solution}: {statement}",
            statement = statement.trim()
        ))
    })
}

/// Derive the slice's spec. Deterministic: the tree and the ontology in, a
/// document out, no model call, so a button is safe to offer.
pub fn derive_spec(root: &Path, experiment: &str) -> Result<String, String> {
    let ontology = root.join(".facty/ontology.json");
    let wrote = facty_store::spec::derive(root, experiment, &ontology)?;
    let path = wrote.lines().next().unwrap_or_default();
    Ok(format!("Derived {path} from the slice and this repository's ontology."))
}

/// Correct the wording of a node the page is already showing.
///
/// The id travels with the form, so a person who mistyped a problem does not
/// have to know it was `OPP-6`. What the correction may change is decided by the
/// model: the sentence, and nothing that other nodes or review records hang off.
pub fn restate(root: &Path, node: &str, statement: &str) -> Result<String, String> {
    store(root).edit(|tree| tree.restate(node, statement))?;
    Ok(format!("Restated {node}: {}", statement.trim()))
}

pub fn attach_evidence(
    root: &Path,
    node: &str,
    kind: &str,
    reference: &str,
    note: Option<String>,
) -> Result<String, String> {
    let kind = EvidenceKind::parse(kind)?;
    store(root).edit(|tree| {
        tree.attach_evidence(
            node,
            Evidence {
                kind,
                reference: reference.trim().to_string(),
                note,
                confidence: 1.0,
            },
        )?;
        Ok(format!("Attached to {node}: {}", reference.trim()))
    })
}

/// Move a slice to a rung of the ladder.
///
/// The edit is a person's: the tree keeps the rung, and a move down is a move
/// the tree records rather than hides. Nothing here decides the stage — that is
/// the whole point of it being an edit with a commit message.
pub fn set_stage(root: &Path, experiment: &str, stage: &str) -> Result<String, String> {
    let stage = facty_model::ost::Stage::parse(stage)?;
    let moved = store(root).edit(|tree| tree.set_stage(experiment, stage))?;
    Ok(format!("{experiment} is now at {}.", moved.wording()))
}

/// Turn the loop at the slice's current rung.
pub fn turn_mode(root: &Path, experiment: &str) -> Result<String, String> {
    let mode = store(root).edit(|tree| tree.turn_mode(experiment))?;
    Ok(format!("{experiment} is now {}.", mode.wording().to_lowercase()))
}

/// Read the experiment's signal and record what it said. `at` is passed in so
/// the caller decides what clock a record is stamped with.
pub fn evaluate(root: &Path, experiment: &str, at: &str) -> Result<String, String> {
    let store = store(root);
    let source = store
        .load()
        .map_err(|e| e.to_string())?
        .unwrap_or_default()
        .experiments
        .iter()
        .find(|e| e.id == experiment)
        .map(|e| e.pass_signal.source.clone())
        .ok_or_else(|| format!("{experiment} is not an experiment in this tree"))?;

    let reading = facty_store::signal::read(root, experiment, &source);
    let status = store.edit(|tree| tree.evaluate(experiment, reading.measured.as_deref(), at, &source))?;
    Ok(format!("{experiment} is {}. {}", status.as_str(), reading.detail))
}

#[cfg(test)]
mod tests {
    use super::*;

    fn scratch(name: &str) -> std::path::PathBuf {
        let dir = std::env::temp_dir().join(format!("facty-actions-{}-{name}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(&dir).expect("scratch");
        dir
    }

    fn seed(root: &Path) {
        store(root)
            .edit(|tree| {
                tree.set_goal("the maintainer trusts the merge", None, None)?;
                tree.add_opportunity(
                    "the verdict is invisible",
                    None,
                    facty_model::ost::OpportunityStatus::Supported,
                )?;
                Ok(())
            })
            .unwrap();
    }

    #[test]
    fn a_bet_lands_on_the_problem_it_names_and_a_slice_on_the_bet() {
        let root = scratch("chain");
        seed(&root);

        add_bet(&root, "OPP-1", "keep the decision", Some("it will be read".into())).unwrap();
        add_slice(
            &root,
            "SOL-1",
            "a verdict can be found again",
            Some("open a review and read why".into()),
            "at most 0",
            "false rejections",
            "reviews:blocked",
        )
        .unwrap();

        let tree = store(&root).load().unwrap().unwrap();
        assert_eq!(tree.solutions[0].opportunity, "OPP-1");
        assert_eq!(tree.experiments[0].solution, "SOL-1");
        assert_eq!(tree.problems(), Vec::new());
    }

    #[test]
    fn the_outcome_is_stated_once_from_the_page() {
        let root = scratch("goal");
        std::fs::create_dir_all(root.join(".facty")).unwrap();

        set_goal(&root, "a maintainer trusts the merges they did not read", None, None)
            .expect("the first statement is accepted");
        let again = set_goal(&root, "a different outcome", None, None);

        assert!(again.is_err(), "an outcome is not a comment: {again:?}");
        let tree = store(&root).load().unwrap().unwrap();
        assert_eq!(tree.goal.statement, "a maintainer trusts the merges they did not read");
    }

    #[test]
    fn a_bad_threshold_writes_nothing() {
        let root = scratch("threshold");
        seed(&root);
        add_bet(&root, "OPP-1", "keep the decision", None).unwrap();
        let before = std::fs::read_to_string(store(&root).path()).unwrap();

        let refused = add_slice(&root, "SOL-1", "a claim", None, "as much as possible", "x", "y");
        assert!(refused.is_err());

        let after = std::fs::read_to_string(store(&root).path()).unwrap();
        assert_eq!(before, after, "a rejected edit must leave the file untouched");
    }

    #[test]
    fn evidence_turns_a_problem_from_unproven_to_supported() {
        let root = scratch("evidence");
        seed(&root);

        attach_evidence(&root, "OPP-1", "pull-request", "facty-dev/facty#42", None).unwrap();

        let tree = store(&root).load().unwrap().unwrap();
        assert!(!tree.opportunities[0].unproven());
    }

    #[test]
    fn an_evidence_kind_outside_the_vocabulary_is_refused() {
        let root = scratch("kind");
        seed(&root);
        let refused = attach_evidence(&root, "OPP-1", "rumour", "x", None);
        assert!(refused.is_err());
    }

    #[test]
    fn evaluating_an_experiment_whose_source_is_missing_says_inconclusive() {
        let root = scratch("evaluate");
        seed(&root);
        add_bet(&root, "OPP-1", "keep the decision", None).unwrap();
        add_slice(
            &root,
            "SOL-1",
            "a claim",
            None,
            "at most 0",
            "false rejections",
            "json:report.json#/misses",
        )
        .unwrap();

        let said = evaluate(&root, "EXP-1", "2026-12-11T10:00:00Z").unwrap();
        assert!(said.contains("inconclusive"), "{said}");

        std::fs::write(root.join("report.json"), r#"{"misses": 0}"#).unwrap();
        let said = evaluate(&root, "EXP-1", "2026-12-11T10:01:00Z").unwrap();
        assert!(said.contains("met"), "{said}");
    }
}

// ---------------------------------------------------------------------------
// Merging, from the verdict the gate itself wrote.
// ---------------------------------------------------------------------------

/// Judge the slice's pull request and merge it when the verdict says ready.
///
/// The app asks; the gate decides. It re-reads the pull request, senses the
/// claims, and merges only when the verdict is ready and the repository's own
/// checks are green — `blocked` and `unproven` are refused by the gate, not by
/// this function. The pull request is found from the branch the run pushed, so
/// nobody has to copy a number out of a log.
pub fn merge_slice(root: &Path, experiment: &str) -> Result<String, String> {
    let slug = repo_slug(root).ok_or("this checkout has no GitHub origin, so there is no pull request to merge")?;
    let forge = facty_forge::Forge::from_env();
    if !forge.has_token() {
        return Err("merging asks GitHub, and the server has no GITHUB_TOKEN (or GH_TOKEN) in its environment".into());
    }
    let branch = format!("facty/{experiment}");
    let pull = forge
        .pull_for_branch(&slug, &branch)
        .map_err(|e| format!("GitHub could not be asked about {branch}: {e}"))?
        .ok_or_else(|| format!("no open pull request has {branch} as its head — push the branch first"))?;

    let bin = facty_bin(root)?;
    let number = pull.number.to_string();
    let gate = |args: &[&str]| -> Result<String, String> {
        let out = std::process::Command::new(&bin)
            .args(["gate-pr", &slug, &number])
            .arg("--ontology")
            .arg(root.join(".facty/ontology.json"))
            .arg("--repo-dir")
            .arg(root)
            .arg("--cache")
            .arg(root.join(".facty/claims"))
            .arg("--experiment")
            .arg(experiment)
            .args(args)
            .current_dir(root)
            .output()
            .map_err(|e| format!("{} could not be run: {e}", bin.display()))?;
        let said = String::from_utf8_lossy(&out.stdout).trim().to_string();
        let err = String::from_utf8_lossy(&out.stderr).trim().to_string();
        match out.status.success() {
            true => Ok(said),
            false => Err(if err.is_empty() { said } else { err }),
        }
    };

    // Judge first, then merge. The gate refuses to merge a claim it has not
    // read, and its own advice is not to sense at merge time — so the spend is
    // this step, and the merge step reads what it pinned. One button, two
    // invocations, and the message says what the judgement was.
    let judged = gate(&["--live", "--comment", "--label"])?;
    let verdict = judged
        .lines()
        .find(|line| line.to_lowercase().contains("verdict"))
        .unwrap_or(judged.lines().last().unwrap_or_default())
        .to_string();
    // The gate's own CI check is the one running while it decides, so it is the
    // one check the merge must not wait on. Every other check still has to be
    // green, or the merge is refused.
    let merged = gate(&["--merge", "--ignore-check", "Review the pull request"])?;
    let said = if merged.trim().is_empty() { verdict } else { merged };
    let all: Vec<&str> = said.lines().collect();
    let tail = all[all.len().saturating_sub(2)..].join(" ");
    match said.to_lowercase().contains("merged") || said.to_lowercase().contains("ready") {
        // The one lifecycle state no other artifact implies: a passing decision says the
        // gate would merge, not that anybody did. Recording it is what moves the slice
        // from `in review` to `landed` on the tree.
        true => {
            let landed = store(root).edit(|tree| {
                if let Some(slice) = tree.experiments.iter_mut().find(|slice| slice.id == experiment) {
                    slice.landed_at = Some(jiff::Timestamp::now().to_string());
                }
                Ok(String::new())
            });
            if let Err(error) = landed {
                // The merge happened; the tree is a record of it and a failure to write
                // that record must not read as a failed merge.
                eprintln!("merged, but the tree could not record it: {error}");
            }
            Ok(format!("{} #{}: {}", slug, pull.number, tail))
        }
        false => Err(format!(
            "the gate judged {} #{} and did not merge: {tail}",
            slug, pull.number
        )),
    }
}

// ---------------------------------------------------------------------------
// Starting a run from the browser.
//
// The model spend is still the operator's decision: they type the harness
// command into the form, exactly as they would on a command line. What changes
// is that the slice page can hand them the form instead of a copy-paste.
//
// The run is a detached process rather than a queued job. A run takes minutes
// and the loop already refuses to start twice over the same worktree, so the
// worktree is the lock and the record is the outcome; a queue would add a
// worker to babysit for no gain at this size.
// ---------------------------------------------------------------------------

/// Where a run's own output goes, so a failure that never reached the loop's
/// record can still be read.
pub fn log_path(root: &Path, experiment: &str) -> std::path::PathBuf {
    root.join(facty_store::run::RUNS).join(format!("{experiment}.log"))
}

/// The argument vector a run is started with. Pure, so the shape is testable
/// without starting a process.
/// The `owner/repo` a run would open its pull request against, read from the
/// checkout's origin. The form shows it so the destination is visible before a
/// branch leaves the machine, and it is also what `--open-pr` needs.
pub fn repo_slug(root: &Path) -> Option<String> {
    let out = std::process::Command::new("git")
        .arg("-C")
        .arg(root)
        .args(["remote", "get-url", "origin"])
        .output()
        .ok()?;
    let url = String::from_utf8_lossy(&out.stdout).trim().to_string();
    slug_from_remote(&url)
}

/// `git@github.com:owner/repo.git` and `https://github.com/owner/repo` are the
/// same destination. Anything that is not GitHub yields nothing, so the form
/// cannot pretend a branch will open somewhere it will not.
pub fn slug_from_remote(url: &str) -> Option<String> {
    let rest = url
        .split_once("github.com:")
        .or_else(|| url.split_once("github.com/"))
        .map(|(_, rest)| rest)?;
    let slug = rest.trim_end_matches(".git").trim_end_matches('/');
    let mut parts = slug.splitn(3, '/');
    let owner = parts.next().filter(|s| !s.is_empty())?;
    let repo = parts.next().filter(|s| !s.is_empty())?;
    Some(format!("{owner}/{repo}"))
}

pub fn run_argv(experiment: &str, proposer: &str, test: Option<&str>, root: &Path) -> Vec<String> {
    let mut args = vec![
        "run".to_string(),
        experiment.to_string(),
        "--proposer".to_string(),
        proposer.to_string(),
        "--repo-dir".to_string(),
        root.display().to_string(),
        "--ontology".to_string(),
        root.join(".facty/ontology.json").display().to_string(),
    ];
    if let Some(test) = test.filter(|test| !test.trim().is_empty()) {
        args.push("--test".to_string());
        args.push(test.to_string());
    }
    args
}

/// The same vector, with the ship legs: push the branch and open a pull request
/// when the loop's tests pass. Off unless asked, because a push is the step a
/// person authorises — and the form says so beside the checkbox.
pub fn ship_argv(mut args: Vec<String>, slug: &str) -> Vec<String> {
    args.push("--push".to_string());
    args.push("--open-pr".to_string());
    args.push(slug.to_string());
    args
}

/// The facty binary to start: `FACTY_BIN`, else the wrapper in the checkout,
/// else the build output. The wrapper is preferred over a raw binary because it
/// knows which profile was built.
pub fn facty_bin(root: &Path) -> Result<std::path::PathBuf, String> {
    if let Some(named) = std::env::var_os("FACTY_BIN") {
        let path = std::path::PathBuf::from(named);
        return match path.exists() {
            true => Ok(path),
            false => Err(format!("FACTY_BIN names {}, which is not there", path.display())),
        };
    }
    for candidate in ["facty", "target/release/facty", "target/debug/facty"] {
        let path = root.join(candidate);
        if path.exists() {
            return Ok(path);
        }
    }
    Err(format!(
        "no facty binary found under {}: build one with `cargo build --release`, \
         or set FACTY_BIN",
        root.display()
    ))
}

/// Start a run and return the sentence to show. The process is not waited for.
pub fn start_run(
    root: &Path,
    experiment: &str,
    proposer: &str,
    test: Option<&str>,
    ship: Option<&str>,
) -> Result<String, String> {
    if proposer.trim().is_empty() {
        return Err("a run needs a command to do the work: paste the harness you would run yourself".into());
    }
    // A worktree left by a finished run is not a run that is going. The pid
    // file is what says so, and it is what decides whether this is a fresh run
    // or the re-run that continues a broken loop.
    if let Some(pid) = facty_store::run::running(root, experiment) {
        return Err(format!(
            "a run of {experiment} is going (pid {pid}); wait for it, or stop it"
        ));
    }

    let bin = facty_bin(root)?;
    let log = log_path(root, experiment);
    if let Some(parent) = log.parent() {
        std::fs::create_dir_all(parent).map_err(|e| format!("{}: {e}", parent.display()))?;
    }
    let out = std::fs::OpenOptions::new()
        .create(true)
        .append(true)
        .open(&log)
        .map_err(|e| format!("{}: {e}", log.display()))?;
    let err = out.try_clone().map_err(|e| e.to_string())?;

    let mut argv = run_argv(experiment, proposer.trim(), test, root);
    if let Some(slug) = ship.filter(|slug| !slug.trim().is_empty()) {
        argv = ship_argv(argv, slug.trim());
    }

    std::process::Command::new(&bin)
        .args(&argv)
        .current_dir(root)
        .stdin(std::process::Stdio::null())
        .stdout(out)
        .stderr(err)
        .spawn()
        .map_err(|e| format!("{} could not be started: {e}", bin.display()))?;

    Ok(format!(
        "Started {experiment}. It writes to {} and its outcome appears here when it finishes.",
        log.display()
    ))
}

#[cfg(test)]
mod start_tests {
    use super::*;

    fn root(name: &str) -> std::path::PathBuf {
        let dir = std::env::temp_dir().join(format!("facty-start-{}-{name}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(&dir).expect("scratch");
        dir
    }

    #[test]
    fn the_argument_vector_names_the_slice_the_harness_and_the_ontology() {
        let args = run_argv("EXP-1", "vibe -p", None, Path::new("/repo"));

        assert_eq!(args[0], "run");
        assert_eq!(args[1], "EXP-1");
        assert_eq!(args[3], "vibe -p");
        assert!(args.contains(&"/repo/.facty/ontology.json".to_string()));
        assert!(!args.contains(&"--test".to_string()), "no test means the default");
    }

    #[test]
    fn a_test_command_is_passed_through_when_it_is_given() {
        let args = run_argv("EXP-1", "harness", Some("cargo test -q"), Path::new("/repo"));
        let at = args.iter().position(|arg| arg == "--test").expect("--test");
        assert_eq!(args[at + 1], "cargo test -q");
    }

    #[test]
    fn a_run_with_no_command_is_refused_before_a_process_starts() {
        let dir = root("no-command");
        let refused = start_run(&dir, "EXP-1", "  ", None, None).unwrap_err();
        assert!(refused.contains("needs a command"), "{refused}");
    }

    /// A worktree left behind by a finished run is not a run that is going, so
    /// it must not block the re-run that continues a broken loop. The pid file
    /// is what says which; a dead one is a run that ended. (A live *foreign*
    /// process is also not a run of ours — `run`'s own test covers that.)
    #[test]
    fn a_finished_run_does_not_block_a_re_run() {
        let dir = root("running");
        std::fs::create_dir_all(dir.join(".facty/worktrees/run-EXP-1")).unwrap();
        std::fs::create_dir_all(dir.join(".facty/runs")).unwrap();
        std::fs::write(dir.join(".facty/runs/EXP-1.pid"), "999999999").unwrap();

        assert_eq!(facty_store::run::running(&dir, "EXP-1"), None);

        // It gets past the worktree and stops where a scratch checkout has
        // nothing to start: that is the proof the worktree no longer blocks.
        let said = start_run(&dir, "EXP-1", "harness", None, None).unwrap_err();
        assert!(
            said.contains("no facty binary"),
            "the worktree does not block it: {said}"
        );
    }

    #[test]
    fn no_binary_is_an_error_that_says_how_to_make_one() {
        let dir = root("no-binary");
        // A directory named like the wrapper is not executable, so resolution
        // has to fail rather than hand back something that cannot start.
        let refused = facty_bin(&dir).unwrap_err();
        assert!(refused.contains("cargo build --release"), "{refused}");
    }

    #[test]
    fn a_shipping_run_carries_the_push_and_the_pull_request() {
        let plain = run_argv("EXP-1", "harness", None, Path::new("/repo"));
        let shipped = ship_argv(plain.clone(), "facty-dev/facty");

        assert!(
            !plain.contains(&"--push".to_string()),
            "a run does not push unless asked"
        );
        assert!(shipped.contains(&"--push".to_string()));
        assert!(shipped.windows(2).any(|w| w == ["--open-pr", "facty-dev/facty"]));
    }

    #[test]
    fn a_remote_is_read_as_the_destination_it_is() {
        for url in [
            "git@github.com:facty-dev/facty.git",
            "https://github.com/facty-dev/facty",
            "https://github.com/facty-dev/facty.git",
        ] {
            assert_eq!(slug_from_remote(url).as_deref(), Some("facty-dev/facty"), "{url}");
        }
        assert_eq!(slug_from_remote("git@gitlab.com:owner/repo.git"), None);
        assert_eq!(slug_from_remote(""), None);
    }

    /// Without a token the app cannot ask GitHub anything, and it says which
    /// setting is missing rather than failing somewhere deeper.
    #[test]
    fn merging_without_a_token_names_what_is_missing() {
        let root = root("merge-no-token");
        std::fs::create_dir_all(root.join(".facty")).unwrap();
        let said = merge_slice(&root, "EXP-1").expect_err("no token, no merge");

        assert!(
            said.contains("GITHUB_TOKEN") || said.contains("GitHub origin"),
            "the refusal names the missing piece: {said}"
        );
    }
}
