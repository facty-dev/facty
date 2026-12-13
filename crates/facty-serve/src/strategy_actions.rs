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

    let reading = facty_store::signal::read(root, &source);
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
pub fn start_run(root: &Path, experiment: &str, proposer: &str, test: Option<&str>) -> Result<String, String> {
    if proposer.trim().is_empty() {
        return Err("a run needs a command to do the work: paste the harness you would run yourself".into());
    }
    let worktree = root.join(".facty/worktrees").join(format!("run-{experiment}"));
    if worktree.exists() {
        return Err(format!(
            "a run of {experiment} is already going at {}; wait for it or remove it",
            worktree.display()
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

    std::process::Command::new(&bin)
        .args(run_argv(experiment, proposer.trim(), test, root))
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
        let refused = start_run(&dir, "EXP-1", "  ", None).unwrap_err();
        assert!(refused.contains("needs a command"), "{refused}");
    }

    #[test]
    fn a_second_run_over_the_same_worktree_is_refused() {
        let dir = root("running");
        std::fs::create_dir_all(dir.join(".facty/worktrees/run-EXP-1")).unwrap();

        let refused = start_run(&dir, "EXP-1", "harness", None).unwrap_err();

        assert!(refused.contains("already going"), "{refused}");
    }

    #[test]
    fn no_binary_is_an_error_that_says_how_to_make_one() {
        let dir = root("no-binary");
        // A directory named like the wrapper is not executable, so resolution
        // has to fail rather than hand back something that cannot start.
        let refused = facty_bin(&dir).unwrap_err();
        assert!(refused.contains("cargo build --release"), "{refused}");
    }
}
