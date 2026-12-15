//! `facty strategy` — managing the intent tree.
//!
//! The tree is an artifact in git, so an edit is a file change a person can
//! review and commit. Nothing here commits: a strategy edit changes what the
//! project intends, and that is worth its own commit message.
//!
//! Every edit prints the id it created. Ids are trace keys (rule 10), so they
//! appear as keys and the sentences around them stay in plain words.

use std::path::Path;

use facty_gate::slices::{self, Judged};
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
pub fn render(root: &Path, tree: &OstTree) -> String {
    let story = facty_store::phase::Story::of(root, tree);
    let mut out = vec![
        format!("{}  {}", tree.goal.id, tree.goal.statement),
        format!("  {}", story.headline()),
    ];
    if let Some(measure) = &tree.goal.measure {
        out.push(format!("    how we will know: {measure}"));
    }
    walk(root, tree, None, 1, &mut out);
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

fn walk(root: &Path, tree: &OstTree, parent: Option<&str>, depth: usize, out: &mut Vec<String>) {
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
        walk(root, tree, Some(&opportunity.id), depth + 1, out);
        for solution in tree.solutions_for(&opportunity.id) {
            out.push(format!(
                "{pad}  {}  {}  [{}]",
                solution.id,
                solution.statement,
                solution.status.as_str()
            ));
            for experiment in tree.experiments_for(&solution.id) {
                let phase = facty_store::phase::of(root, tree, experiment);
                out.push(format!(
                    "{pad}    {}  {}  [{} · {} · {} · {}] — passes when {} {}",
                    experiment.id,
                    experiment.statement,
                    phase.name(),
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
    Ok(render(root, &tree))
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
    // A slice with no happy path cannot be specified, and `facty run` refuses it later
    // with a message about a file the person did not know they had to edit. Saying so
    // here is the difference between a warning and a dead end two commands away.
    let said = journey.is_none().then_some(
        "note: no --journey was given, so `facty run` will refuse this slice until the path a \
         person walks is stated. Add it with the next `strategy` edit or in strategy/tree.json.",
    );
    store(root).edit(|tree| {
        let id = tree.add_experiment(solution, statement, journey, signal)?;
        let experiment = tree
            .experiments
            .iter()
            .find(|e| e.id == id)
            .expect("just added");
        let line = format!(
            "{id}  {solution}  passes when {} {}",
            experiment.pass_signal.threshold.wording(),
            experiment.pass_signal.measure
        );
        Ok(match said {
            Some(note) => format!("{line}\n{note}"),
            None => line,
        })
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

/// The slices a bet's work would be broken into, proposed by the model and
/// judged by the tree.
///
/// The question and the judge live in `facty_gate::slices`, because the
/// dashboard's job asks the same one: two surfaces must not put different
/// questions to a model and then compare answers as if they were the same.
///
/// Nothing is written. A proposal is printed, with the reason each rejected one
/// was refused, and a person decides what lands in the tree.
pub fn propose_slices(
    root: &Path,
    solution: &str,
    cache_dir: &Path,
    live: bool,
) -> Result<String, String> {
    Ok(slices::as_prose(&judging(root, solution, cache_dir, live)?))
}

/// The same call, answered as JSON, for a caller that wants the types rather
/// than the sentences. It is the one an MCP tool returns (ADR-0026).
pub fn propose_slices_json(
    root: &Path,
    solution: &str,
    cache_dir: &Path,
    live: bool,
) -> Result<String, String> {
    let judged = judging(root, solution, cache_dir, live)?;
    serde_json::to_string_pretty(&judged).map_err(|e| e.to_string())
}

/// Ask, then judge. The one place the call is made, so the prose and the JSON
/// surfaces cannot ask different questions.
fn judging(root: &Path, solution: &str, cache_dir: &Path, live: bool) -> Result<Judged, String> {
    let tree = store(root)
        .load()
        .map_err(|e| e.to_string())?
        .unwrap_or_default();
    let mut cache = facty_gate::SenseCache::new(cache_dir);
    cache.live = live;
    // Named for the ledger: a reader of the spend log should not have to guess
    // which surface spent the tokens.
    cache.op = "ost_propose_slices".into();
    slices::ask(&cache, &tree, solution).map_err(|error| match error {
        // The one error a CLI can act on, in the words a terminal needs.
        slices::SliceError::Sense(facty_gate::GateError::Unpinned(_)) => format!(
            "this question is not pinned in {} yet; pass --live to pay for it once, then it replays",
            cache_dir.display()
        ),
        other => other.to_string(),
    })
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

    let reading = facty_store::signal::read(root, experiment, &source);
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

/// Why one slice exists: the chain from the outcome to the change, as JSON.
///
/// The answer an agent needs before it decides a request is out of scope, and
/// the one a person needs when a slice looks arbitrary a month later. Every
/// field is read from an artifact: the tree for the chain, the run store for
/// what has been tried, the review store for the pull requests that served it.
/// Nothing here judges; `facty gate` and `facty why` do that.
pub fn why_slice(root: &Path, id: &str) -> Result<String, String> {
    let tree = store(root)
        .load()
        .map_err(|e| e.to_string())?
        .ok_or_else(|| "this repository has no strategy tree".to_string())?;
    let slice = tree
        .experiments
        .iter()
        .find(|e| e.id == id)
        .ok_or_else(|| format!("{id} is not a slice in this tree"))?;
    let bet = tree
        .solutions
        .iter()
        .find(|s| s.id == slice.solution)
        .ok_or_else(|| {
            format!(
                "{id} names {}, which is not a bet in this tree",
                slice.solution
            )
        })?;

    // The problems between the goal and the slice, outermost first.
    let mut chain: Vec<&facty_model::ost::Opportunity> = Vec::new();
    let mut cursor = tree.opportunities.iter().find(|o| o.id == bet.opportunity);
    while let Some(problem) = cursor {
        chain.push(problem);
        cursor = problem
            .parent
            .as_deref()
            .and_then(|parent| tree.opportunities.iter().find(|o| o.id == parent));
    }
    chain.reverse();

    let evidence: Vec<serde_json::Value> = slice
        .evidence
        .iter()
        .map(|e| {
            serde_json::json!({
                "kind": format!("{:?}", e.kind).to_ascii_lowercase(),
                "reference": e.reference,
                "note": e.note,
            })
        })
        .collect();

    let runs: Vec<serde_json::Value> = facty_store::run::RunStore::open(root)
        .list()
        .unwrap_or_default()
        .into_iter()
        .filter(|run| run.experiment == id)
        .map(|run| {
            serde_json::json!({
                "outcome": run.outcome(),
                "attempts": run.attempts,
                "committed": run.committed,
                "at": run.at,
            })
        })
        .collect();

    let reviews: Vec<serde_json::Value> = facty_store::review::ReviewStore::open(root)
        .list()
        .unwrap_or_default()
        .into_iter()
        .filter(|record| record.experiment.as_deref() == Some(id))
        .map(|record| {
            serde_json::json!({
                "pullRequest": format!("{}#{}", record.repo, record.number),
                "verdict": record.decision.verdict,
                "why": record.decision.reasons,
                "at": record.at,
            })
        })
        .collect();

    let doc = serde_json::json!({
        "slice": {
            "id": slice.id,
            "statement": slice.statement,
            "journey": slice.journey,
            "status": slice.status.as_str(),
            "stage": slice.stage.as_str(),
            "mode": slice.mode.as_str(),
            "spec": slice.spec,
            "passSignal": {
                "measure": slice.pass_signal.measure,
                "threshold": slice.pass_signal.threshold.wording(),
                "source": slice.pass_signal.source,
            },
            "outcome": slice.outcome.as_ref().map(|o| serde_json::json!({
                "measured": o.measured,
                "status": o.status.as_str(),
                "artifact": o.artifact,
                "at": o.at,
            })),
        },
        "serves": {
            "bet": { "id": bet.id, "statement": bet.statement, "changes": bet.bet },
            "problems": chain.iter().map(|p| serde_json::json!({
                "id": p.id,
                "statement": p.statement,
                "status": p.effective_status().as_str(),
            })).collect::<Vec<_>>(),
            "goal": {
                "id": tree.goal.id,
                "statement": tree.goal.statement,
                "measure": tree.goal.measure,
            },
        },
        "evidence": evidence,
        "runs": runs,
        "reviews": reviews,
        "productStage": tree.stage().map(|s| s.as_str()),
    });
    serde_json::to_string_pretty(&doc).map_err(|e| e.to_string())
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

    /// Seed a tree with one bet, and hand back the bet's id.
    fn seeded(dir: &Path) -> String {
        goal_create(
            dir,
            "a maintainer trusts the merge",
            Some("false rejections".into()),
            None,
        )
        .unwrap();
        let opportunity = opportunity_create(dir, "the verdict is invisible", None, None)
            .unwrap()
            .split_whitespace()
            .next()
            .unwrap()
            .to_string();
        solution_create(
            dir,
            &opportunity,
            "keep the decision",
            Some("it will be read".into()),
        )
        .unwrap()
        .split_whitespace()
        .next()
        .unwrap()
        .to_string()
    }

    /// A proposal is a question with a pinned answer. The same tree asks the
    /// same thing, the cached reply comes back, and the tree judges each slice
    /// before anybody reads it.
    #[test]
    fn a_proposal_replays_from_the_cache_and_the_tree_judges_it() {
        let dir = scratch("propose");
        let solution = seeded(&dir);

        let tree = store(&dir).load().unwrap().unwrap();
        let bet = tree.solutions.iter().find(|s| s.id == solution).unwrap();
        let opportunity = tree
            .opportunities
            .iter()
            .find(|o| o.id == bet.opportunity)
            .unwrap();
        let prompt = facty_gate::propose::prompt(&slices::proposal(&tree, bet, opportunity));

        let cache_dir = dir.join(".facty/claims");
        let cache = facty_gate::SenseCache::new(&cache_dir);
        cache
            .remember(
                &prompt,
                r#"{"slices": [
                    {"statement": "a change names its slice",
                     "journey": "open a pull request and see the slice it serves",
                     "measure": "pull requests naming a slice",
                     "threshold": "at least 1",
                     "source": "reviews:ready"},
                    {"statement": "nobody reads the verdict",
                     "journey": "open the review",
                     "measure": "",
                     "threshold": "at least 1",
                     "source": "reviews:ready"}
                ]}"#,
            )
            .expect("pin the answer");

        let said = propose_slices(&dir, &solution, &cache_dir, false).expect("the answer replays");
        assert!(
            said.contains("1 slice(s) the tree would accept, 1 it would not"),
            "{said}"
        );
        assert!(said.contains("a change names its slice"), "{said}");
        assert!(
            said.contains("needs a measure"),
            "the tree refuses it: {said}"
        );
        assert!(
            store(&dir).load().unwrap().unwrap().experiments.is_empty(),
            "a proposal writes nothing"
        );
    }

    /// The JSON surface answers the same judgement as the prose one, with the
    /// refusals as data: a caller can act on `refused[].reason` without
    /// parsing a sentence.
    #[test]
    fn the_json_answer_says_what_the_tree_decided() {
        let dir = scratch("propose-json");
        let solution = seeded(&dir);

        let tree = store(&dir).load().unwrap().unwrap();
        let bet = tree.solutions.iter().find(|s| s.id == solution).unwrap();
        let opportunity = tree
            .opportunities
            .iter()
            .find(|o| o.id == bet.opportunity)
            .unwrap();
        let prompt = facty_gate::propose::prompt(&slices::proposal(&tree, bet, opportunity));
        let cache_dir = dir.join(".facty/claims");
        facty_gate::SenseCache::new(&cache_dir)
            .remember(
                &prompt,
                r#"{"slices": [
                    {"statement": "a change names its slice", "journey": "open it",
                     "measure": "pull requests naming a slice",
                     "threshold": "at least 1", "source": "reviews:ready"},
                    {"statement": "no measure at all", "journey": "open it",
                     "measure": "", "threshold": "at least 1", "source": "reviews:ready"}
                ]}"#,
            )
            .expect("pin");

        let said = propose_slices_json(&dir, &solution, &cache_dir, false).expect("replays");
        let value: serde_json::Value = serde_json::from_str(&said).expect("valid JSON");
        assert_eq!(value["solution"], solution.as_str());
        assert_eq!(
            value["accepted"][0]["statement"],
            "a change names its slice"
        );
        assert_eq!(value["accepted"][0]["passes_when"], "at least 1");
        assert_eq!(value["refused"][0]["statement"], "no measure at all");
        assert!(
            value["refused"][0]["reason"]
                .as_str()
                .unwrap()
                .contains("measure"),
            "the tree's own reason: {said}"
        );
        assert_eq!(value["wrote"], false, "a proposal writes nothing");
    }

    /// The chain an agent reads before judging scope: outcome, the problems
    /// between it and the slice, the bet, the signal, and the stage.
    #[test]
    fn the_slice_answer_carries_the_whole_chain() {
        let dir = scratch("why-slice");
        goal_create(&dir, "a maintainer trusts the merge", None, None).unwrap();
        opportunity_create(&dir, "the verdict is invisible", None, None).unwrap();
        opportunity_create(
            &dir,
            "nobody knows which slice a change serves",
            Some("OPP-1".into()),
            None,
        )
        .unwrap();
        solution_create(
            &dir,
            "OPP-2",
            "keep the decision",
            Some("it will be read".into()),
        )
        .unwrap();
        experiment_create(
            &dir,
            "SOL-1",
            "a change names its slice",
            "at least 1",
            "pull requests naming a slice",
            "reviews:ready",
            Some("open a pull request and see the slice it serves".into()),
        )
        .unwrap();

        let said = why_slice(&dir, "EXP-1").expect("the chain answers");
        let doc: serde_json::Value = serde_json::from_str(&said).expect("valid JSON");

        assert_eq!(
            doc["serves"]["goal"]["statement"],
            "a maintainer trusts the merge"
        );
        assert_eq!(
            doc["serves"]["problems"][0]["id"], "OPP-1",
            "problems come outermost first"
        );
        assert_eq!(doc["serves"]["problems"][1]["id"], "OPP-2");
        assert_eq!(doc["serves"]["bet"]["changes"], "it will be read");
        assert_eq!(doc["slice"]["passSignal"]["threshold"], "at least 1");
        assert_eq!(doc["slice"]["stage"], "spike");
        assert_eq!(doc["slice"]["mode"], "diverge");
        assert!(
            doc["runs"].as_array().unwrap().is_empty(),
            "nobody has tried yet"
        );
        assert!(doc["reviews"].as_array().unwrap().is_empty());
        assert_eq!(doc["productStage"], "spike");
    }

    #[test]
    fn an_unknown_slice_says_so_rather_than_describing_nothing() {
        let dir = scratch("why-slice-missing");
        goal_create(&dir, "a maintainer trusts the merge", None, None).unwrap();
        let error = why_slice(&dir, "EXP-9").expect_err("no such slice");
        assert!(error.contains("not a slice"), "{error}");
    }

    /// A question nobody has paid for says so, and says what to do about it.
    #[test]
    fn an_unpinned_proposal_names_the_flag_that_fetches_it() {
        let dir = scratch("propose-unpinned");
        let solution = seeded(&dir);
        let error = propose_slices(&dir, &solution, &dir.join(".facty/claims"), false)
            .expect_err("nothing is pinned");
        assert!(error.contains("--live"), "{error}");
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
