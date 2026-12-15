//! Deriving a code spec from a slice.
//!
//! Two artifacts already say most of what an implementer needs. The tree says
//! what should become true and how it will be measured; the ontology says what
//! a well-formed change to *this* repository looks like, because `facty adopt`
//! induced it from the code. A spec is those two facts written down together,
//! which turns a sentence in JSON into a brief somebody can work from.
//!
//! What a spec is not: a design. It states the slice, the measurement, where
//! code goes and what is still undecided. The undecided list is the point —
//! a spec that pretended to have settled the contract test's name and fixture
//! would be inventing decisions nobody made.

use std::path::{Path, PathBuf};

use crate::strategy::StrategyStore;
use facty_gate::Ontology;
use facty_model::ost::{Experiment, OstTree};

/// Where specs live, relative to the repository they belong to.
pub const SPECS: &str = "strategy/specs";

/// Derive the spec for one experiment, write it, and record the path on the
/// node so the screen and the tree agree about where it is.
pub fn derive(root: &Path, experiment: &str, ontology: &Path) -> Result<String, String> {
    let tree = StrategyStore::open(root)
        .load()
        .map_err(|e| e.to_string())?
        .ok_or_else(|| "this repository has no strategy tree yet".to_string())?;

    let onto = Ontology::load(ontology).map_err(|e| {
        format!(
            "{} could not be read: {e}. Induce it with `./facty ontology induce --repo . --out {}`",
            ontology.display(),
            ontology.display()
        )
    })?;

    let spec = find(&tree, experiment)?;
    let text = render(&tree, spec, &onto)?;

    let relative = format!("{SPECS}/{experiment}.md");
    let path = path_for(root, experiment);
    if let Some(parent) = path.parent() {
        std::fs::create_dir_all(parent).map_err(|e| format!("{}: {e}", parent.display()))?;
    }
    std::fs::write(&path, &text).map_err(|e| format!("{}: {e}", path.display()))?;

    StrategyStore::open(root).edit(|tree| {
        match tree.experiments.iter_mut().find(|e| e.id == experiment) {
            Some(node) => {
                node.spec = Some(relative.clone());
                Ok(())
            }
            None => Err(format!("{experiment} disappeared from the tree")),
        }
    })?;

    Ok(format!("{relative}\n{}", path.display()))
}

fn find<'a>(tree: &'a OstTree, experiment: &str) -> Result<&'a Experiment, String> {
    tree.experiments
        .iter()
        .find(|e| e.id == experiment)
        .ok_or_else(|| format!("{experiment} is not an experiment in this tree"))
}

/// The spec as text. Public so a test can read it without touching a disk.
pub fn render(tree: &OstTree, experiment: &Experiment, onto: &Ontology) -> Result<String, String> {
    let journey = experiment
        .journey
        .as_deref()
        .map(str::trim)
        .filter(|journey| !journey.is_empty())
        .ok_or_else(|| {
            format!(
                "{} states no happy path, so nothing can show the slice working. State the path \
                 a person walks in {}, then derive again.",
                experiment.id,
                facty_model::ost::TREE_PATH
            )
        })?;

    let solution = tree
        .solutions
        .iter()
        .find(|s| s.id == experiment.solution)
        .ok_or_else(|| {
            format!(
                "{} names solution {} which is not in the tree",
                experiment.id, experiment.solution
            )
        })?;
    let problem = tree
        .opportunities
        .iter()
        .find(|o| o.id == solution.opportunity)
        .ok_or_else(|| {
            format!(
                "{} answers problem {} which is not in the tree",
                solution.id, solution.opportunity
            )
        })?;

    let mut out = vec![
        format!("# {} — {}", experiment.id, experiment.statement),
        String::new(),
        format!(
            "Derived from `{}`. The tree is the source of truth: edit it and derive \
             again rather than editing this file.",
            facty_model::ost::TREE_PATH
        ),
        String::new(),
        "## The problem this serves".into(),
        String::new(),
        format!("**{} — {}**", problem.id, problem.statement),
        String::new(),
        "## The bet".into(),
        String::new(),
    ];

    match solution
        .bet
        .as_deref()
        .map(str::trim)
        .filter(|b| !b.is_empty())
    {
        Some(bet) => out.push(format!(
            "**{} — {}.** It bets that {bet}",
            solution.id, solution.statement
        )),
        None => out.push(format!(
            "**{} — {}.** Nobody has written down what it bets will change.",
            solution.id, solution.statement
        )),
    }

    out.extend([
        String::new(),
        "## The slice".into(),
        String::new(),
        experiment.statement.clone(),
        String::new(),
        format!("A person walks this path: {journey}"),
        String::new(),
        "## What passes".into(),
        String::new(),
        format!(
            "{} {}. The value is read from `{}`.",
            experiment.pass_signal.threshold.wording(),
            experiment.pass_signal.measure,
            experiment.pass_signal.source
        ),
        String::new(),
        format!(
            "`facty strategy experiment-evaluate {}` reads it and records met, missed or \
             inconclusive. Nothing about this measurement goes through a model.",
            experiment.id
        ),
        String::new(),
        "## What a change to this repository looks like".into(),
        String::new(),
        format!(
            "- source lives in `{}`{}",
            onto.source.path_pattern,
            match onto.source.language.trim() {
                "" => String::new(),
                language => format!(" ({language})"),
            }
        ),
        format!(
            "- tests live in `{}` and run with `{}`",
            onto.tests.path_pattern,
            match onto.tests.framework.trim() {
                "" => "the repository's own runner",
                framework => framework,
            }
        ),
    ]);

    if !onto.tests.assertion_tokens.is_empty() {
        out.push(format!(
            "- an assertion reads as one of {}",
            onto.tests
                .assertion_tokens
                .iter()
                .map(|token| format!("`{token}`"))
                .collect::<Vec<_>>()
                .join(", ")
        ));
    }
    if !onto.other.is_empty() {
        out.push(format!(
            "- the repository also holds {}; a new file there is neither source nor test",
            onto.other
                .iter()
                .map(|tree| format!("`{tree}`"))
                .collect::<Vec<_>>()
                .join(", ")
        ));
    }

    out.extend([
        String::new(),
        "## Still to decide".into(),
        String::new(),
        "- the contract test's name, and the journey above written as the steps a test takes"
            .into(),
        "- the fixture, record or request the test starts from".into(),
        "- what this change must not break, beyond the checks the gate already runs".into(),
        String::new(),
    ]);

    Ok(out.join("\n"))
}

/// The file a spec for this experiment lives at.
pub fn path_for(root: &Path, experiment: &str) -> PathBuf {
    root.join(SPECS).join(format!("{experiment}.md"))
}

#[cfg(test)]
mod tests {
    use super::*;
    use facty_model::ost::{
        Goal, GoalStatus, Opportunity, OpportunityStatus, PassSignal, Solution, SolutionStatus,
        Threshold,
    };

    fn ontology() -> Ontology {
        Ontology::load(Path::new(
            &PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../../.facty/ontology.json"),
        ))
        .expect("the committed ontology")
    }

    fn tree(journey: Option<&str>) -> OstTree {
        OstTree {
            goal: Goal {
                id: "GOAL-1".into(),
                statement: "the maintainer trusts the merge".into(),
                measure: None,
                horizon: None,
                status: GoalStatus::Active,
                evidence: Vec::new(),
            },
            opportunities: vec![Opportunity {
                id: "OPP-1".into(),
                parent: None,
                statement: "claims without evidence".into(),
                status: OpportunityStatus::Supported,
                evidence: Vec::new(),
            }],
            solutions: vec![Solution {
                id: "SOL-1".into(),
                opportunity: "OPP-1".into(),
                statement: "keep the decision".into(),
                bet: Some("a decision that names its evidence is reviewable later".into()),
                status: SolutionStatus::Testing,
                evidence: Vec::new(),
            }],
            experiments: vec![Experiment {
                landed_at: None,
                id: "EXP-1".into(),
                solution: "SOL-1".into(),
                statement: "a veto can be found after the fact".into(),
                journey: journey.map(str::to_string),
                pass_signal: PassSignal {
                    measure: "false rejections".into(),
                    threshold: Threshold::AtMost(0.0),
                    source: "reviews:blocked".into(),
                },
                stage: facty_model::ost::Stage::Spike,
                mode: facty_model::ost::Mode::Diverge,
                spec: None,
                status: facty_model::ost::ExperimentStatus::Planned,
                outcome: None,
                evidence: Vec::new(),
            }],
        }
    }

    #[test]
    fn the_spec_states_the_slice_its_problem_its_bet_and_how_it_passes() {
        let tree = tree(Some("open a review and read why it was blocked"));
        let text = render(&tree, &tree.experiments[0], &ontology()).unwrap();

        assert!(text.contains("# EXP-1 — a veto can be found after the fact"));
        assert!(text.contains("**OPP-1 — claims without evidence**"));
        assert!(text.contains("It bets that a decision that names its evidence"));
        assert!(
            text.contains("A person walks this path: open a review and read why it was blocked")
        );
        assert!(text.contains("at most 0 false rejections"));
        assert!(text.contains("`reviews:blocked`"));
        assert!(
            text.contains("`crates/**/tests/**`"),
            "the ontology's test tree is quoted: {text}"
        );
        assert!(text.contains("cargo test"));
        assert!(text.contains("## Still to decide"));
    }

    #[test]
    fn a_slice_with_no_happy_path_cannot_be_derived() {
        let tree = tree(None);
        let refused = render(&tree, &tree.experiments[0], &ontology()).unwrap_err();

        assert!(
            refused.contains("states no happy path"),
            "the refusal says what is missing: {refused}"
        );
    }

    #[test]
    fn a_solution_without_a_bet_says_so_rather_than_inventing_one() {
        let mut tree = tree(Some("open a review"));
        tree.solutions[0].bet = None;

        let text = render(&tree, &tree.experiments[0], &ontology()).unwrap();
        assert!(text.contains("Nobody has written down what it bets"));
    }

    #[test]
    fn the_spec_is_written_and_the_node_points_at_it() {
        let root = std::env::temp_dir().join(format!("facty-spec-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&root);
        std::fs::create_dir_all(&root).unwrap();
        StrategyStore::open(&root)
            .save(&tree(Some("open a review")))
            .unwrap();

        let ontology = PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../../.facty/ontology.json");
        derive(&root, "EXP-1", &ontology).expect("derive");

        let written = std::fs::read_to_string(path_for(&root, "EXP-1")).expect("a spec file");
        assert!(written.starts_with("# EXP-1"));

        let after = StrategyStore::open(&root).load().unwrap().unwrap();
        assert_eq!(
            after.experiments[0].spec.as_deref(),
            Some("strategy/specs/EXP-1.md")
        );
    }

    #[test]
    fn an_unknown_experiment_is_refused_before_anything_is_written() {
        let root = std::env::temp_dir().join(format!("facty-spec-unknown-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&root);
        std::fs::create_dir_all(&root).unwrap();
        StrategyStore::open(&root)
            .save(&tree(Some("open a review")))
            .unwrap();

        let ontology = PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../../.facty/ontology.json");
        assert!(derive(&root, "EXP-404", &ontology).is_err());
        assert!(!path_for(&root, "EXP-404").exists());
    }
}
