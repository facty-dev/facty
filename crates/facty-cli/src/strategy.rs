//! `facty strategy` — managing the intent tree.
//!
//! The tree is an artifact in git, so an edit is a file change a person can
//! review and commit. Nothing here commits: a strategy edit changes what the
//! project intends, and that is worth its own commit message.
//!
//! Every edit prints the id it created. Ids are trace keys (rule 10), so they
//! appear as keys and the sentences around them stay in plain words.

use std::path::Path;

use facty_model::ost::{Evidence, EvidenceKind, OpportunityStatus, OstTree, PassSignal};
use facty_store::strategy::StrategyStore;

fn store(root: &Path) -> StrategyStore {
    StrategyStore::open(root)
}

/// The tree as text: ids and statements, indented by depth.
///
/// A screen reads this as groups; a terminal reads it as indentation. Both show
/// the statement first, because that is what a person recognises, with the id
/// beside it as the key they quote.
pub fn render(tree: &OstTree) -> String {
    let mut out = vec![format!("{}  {}", tree.goal.id, tree.goal.statement)];
    if let Some(measure) = &tree.goal.measure {
        out.push(format!("    how we will know: {measure}"));
    }
    walk(tree, None, 1, &mut out);
    let problems = tree.problems();
    if !problems.is_empty() {
        out.push(String::new());
        out.push("to fix:".into());
        for problem in problems {
            out.push(format!("  {}: {}", problem.node, problem.detail));
        }
    }
    out.join("\n")
}

fn walk(tree: &OstTree, parent: Option<&str>, depth: usize, out: &mut Vec<String>) {
    let pad = "  ".repeat(depth);
    for opportunity in tree
        .opportunities
        .iter()
        .filter(|o| o.parent.as_deref() == parent)
    {
        out.push(format!(
            "{pad}{}  {}  [{}]",
            opportunity.id,
            opportunity.statement,
            opportunity.effective_status().as_str()
        ));
        walk(tree, Some(&opportunity.id), depth + 1, out);
        for solution in tree.solutions_for(&opportunity.id) {
            out.push(format!(
                "{pad}  {}  {}  [{}]",
                solution.id,
                solution.statement,
                solution.status.as_str()
            ));
            for experiment in tree.experiments_for(&solution.id) {
                out.push(format!(
                    "{pad}    {}  {}  [{} · {} · {}] — passes when {} {}",
                    experiment.id,
                    experiment.statement,
                    experiment.status.as_str(),
                    experiment.stage.as_str(),
                    experiment.mode.as_str(),
                    experiment.pass_signal.threshold.wording(),
                    experiment.pass_signal.measure
                ));
            }
        }
    }
}

pub fn tree(root: &Path, json: bool) -> Result<String, String> {
    let store = StrategyStore::open(root);
    let Some(tree) = store.load().map_err(|e| e.to_string())? else {
        return Err(format!(
            "no strategy tree at {}: write one with `facty strategy goal-create`",
            store.path().display()
        ));
    };
    if json {
        return serde_json::to_string_pretty(&tree.to_doc()).map_err(|e| e.to_string());
    }
    Ok(render(&tree))
}

pub fn goal_create(
    root: &Path,
    statement: &str,
    measure: Option<String>,
    horizon: Option<String>,
) -> Result<String, String> {
    store(root).edit(|tree| {
        let id = tree.set_goal(statement, measure, horizon)?;
        Ok(format!("{id}  {}", tree.goal.statement))
    })
}

pub fn opportunity_create(
    root: &Path,
    statement: &str,
    parent: Option<String>,
    status: Option<String>,
) -> Result<String, String> {
    let status = match status.as_deref() {
        None => OpportunityStatus::Supported,
        Some("supported") => OpportunityStatus::Supported,
        Some("validated") => OpportunityStatus::Validated,
        Some("retired") => OpportunityStatus::Retired,
        Some(other) => {
            return Err(format!(
                "{other:?} is not a status; use supported, validated or retired"
            ));
        }
    };
    store(root).edit(|tree| {
        let id = tree.add_opportunity(statement, parent.as_deref(), status)?;
        Ok(format!("{id}  {}", statement.trim()))
    })
}

pub fn solution_create(
    root: &Path,
    opportunity: &str,
    statement: &str,
    bet: Option<String>,
) -> Result<String, String> {
    store(root).edit(|tree| {
        let id = tree.add_solution(opportunity, statement, bet)?;
        Ok(format!("{id}  {opportunity}  {}", statement.trim()))
    })
}

pub fn experiment_create(
    root: &Path,
    solution: &str,
    statement: &str,
    threshold: &str,
    measure: &str,
    source: &str,
    journey: Option<String>,
) -> Result<String, String> {
    let signal = PassSignal {
        measure: measure.trim().to_string(),
        threshold: OstTree::parse_threshold(threshold)?,
        source: source.trim().to_string(),
    };
    store(root).edit(|tree| {
        let id = tree.add_experiment(solution, statement, journey, signal)?;
        let experiment = tree
            .experiments
            .iter()
            .find(|e| e.id == id)
            .expect("just added");
        Ok(format!(
            "{id}  {solution}  passes when {} {}",
            experiment.pass_signal.threshold.wording(),
            experiment.pass_signal.measure
        ))
    })
}

/// Read an experiment's signal and record what it said.
///
/// The reading is mechanical, so this is the one status change that needs no
/// judgement: the artifact decides. `inconclusive` is a real answer and is left
/// visible rather than retried into something that looks like a result.
/// Move a slice to a rung of the ladder.
///
/// The rung is a claim about how far the work has gone, so the CLI records it and
/// leaves the commit to a person, exactly as an edit to the tree does.
pub fn stage(root: &Path, experiment: &str, stage: &str) -> Result<String, String> {
    let rung = facty_model::ost::Stage::parse(stage)?;
    let moved = store(root).edit(|tree| tree.set_stage(experiment, rung))?;
    Ok(format!("{experiment} is at {}.", moved.wording()))
}

/// Turn the loop at a slice's current rung.
pub fn turn_mode(root: &Path, experiment: &str) -> Result<String, String> {
    let mode = store(root).edit(|tree| tree.turn_mode(experiment))?;
    Ok(format!(
        "{experiment} is now {}.",
        mode.wording().to_lowercase()
    ))
}

pub fn experiment_evaluate(root: &Path, experiment: &str, at: &str) -> Result<String, String> {
    let store = StrategyStore::open(root);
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
    let status =
        store.edit(|tree| tree.evaluate(experiment, reading.measured.as_deref(), at, &source))?;
    Ok(format!(
        "{experiment}  {}  — {}. {}",
        status.as_str(),
        reading.detail,
        reading.measured.map_or_else(
            || "Nothing to compare, so the experiment is inconclusive.".to_string(),
            |value| format!("Measured {value} against {}.", source)
        )
    ))
}

pub fn evidence_attach(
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
        Ok(format!("{node}  ← {kind:?} {}", reference.trim()))
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    fn scratch(name: &str) -> std::path::PathBuf {
        let dir =
            std::env::temp_dir().join(format!("facty-cli-strategy-{}-{name}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(&dir).expect("scratch");
        dir
    }

    #[test]
    fn an_empty_checkout_is_told_to_state_an_outcome_rather_than_shown_an_empty_tree() {
        let dir = scratch("empty");
        let error = tree(&dir, false).unwrap_err();
        assert!(error.contains("no strategy tree"), "{error}");
    }

    #[test]
    fn the_edits_compose_into_a_tree_a_person_can_read() {
        let dir = scratch("compose");
        goal_create(&dir, "a maintainer trusts the merge", None, None).unwrap();
        let opportunity = opportunity_create(&dir, "the verdict is invisible", None, None)
            .unwrap()
            .split_whitespace()
            .next()
            .unwrap()
            .to_string();
        let solution = solution_create(
            &dir,
            &opportunity,
            "keep the decision",
            Some("it will be read".into()),
        )
        .unwrap()
        .split_whitespace()
        .next()
        .unwrap()
        .to_string();
        experiment_create(
            &dir,
            &solution,
            "a verdict can be found again",
            "at most 0",
            "false rejections",
            "the calibration report",
            Some("open a review and read why".into()),
        )
        .unwrap();

        let rendered = tree(&dir, false).unwrap();
        assert!(
            rendered.contains("a maintainer trusts the merge"),
            "{rendered}"
        );
        assert!(rendered.contains("the verdict is invisible"), "{rendered}");
        assert!(rendered.contains("keep the decision"), "{rendered}");
        assert!(
            rendered.contains("passes when at most 0 false rejections"),
            "{rendered}"
        );
        // Nothing is broken, so nothing is reported as broken.
        assert!(!rendered.contains("to fix:"), "{rendered}");
    }

    #[test]
    fn evidence_turns_an_unproven_problem_into_a_supported_one() {
        let dir = scratch("evidence");
        goal_create(&dir, "the outcome", None, None).unwrap();
        let opportunity = opportunity_create(&dir, "nobody can find the verdict", None, None)
            .unwrap()
            .split_whitespace()
            .next()
            .unwrap()
            .to_string();
        assert!(tree(&dir, false).unwrap().contains("[unproven]"));

        evidence_attach(
            &dir,
            &opportunity,
            "pull-request",
            "facty-dev/facty#42",
            None,
        )
        .unwrap();

        let rendered = tree(&dir, false).unwrap();
        assert!(rendered.contains("[supported]"), "{rendered}");
    }

    #[test]
    fn advice_names_the_kinds_it_will_accept() {
        let dir = scratch("kind");
        goal_create(&dir, "the outcome", None, None).unwrap();
        let error = evidence_attach(&dir, "GOAL-1", "rumour", "x", None).unwrap_err();
        assert!(error.contains("fact, pull-request"), "{error}");
    }
}
