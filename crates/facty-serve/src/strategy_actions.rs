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
