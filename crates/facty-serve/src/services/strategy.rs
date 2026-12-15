//! Projecting the committed tree into the schema, and reading it back.
//!
//! The tree at `strategy/tree.json` is the artifact; these tables are a
//! projection of it. One function walks the tree and fills both, so the two
//! cannot describe different trees. A sync replaces the projection wholesale
//! inside one transaction: a half-written projection would be a screen that
//! disagrees with the repository, which is worse than a screen that says the
//! projection is stale.
//!
//! The read functions here are the reason the schema exists. `slice_for_reference`
//! answers "which slice is this pull request evidence for" by index rather than
//! by scanning every node, and `unproven` answers "what has nobody earned"
//! across the whole tree.

use std::collections::{BTreeMap, BTreeSet};
use std::path::Path;

use facty_model::ost::{Evidence, OstTree, Threshold};
use facty_store::strategy::StrategyStore;
use laravel::db;
use laravel::model::create;

use crate::models::{StrategyEvidence, StrategyExperiment, StrategyGoal, StrategyOpportunity, StrategySolution};
use crate::services::projection;

/// The node types evidence can hang from. The words are the column values, and
/// a test pins every one of them to a node type in the artifact.
pub const OWNERS: [&str; 4] = ["goal", "opportunity", "solution", "experiment"];

/// What a sync wrote.
#[derive(Debug, Default, PartialEq, Eq)]
pub struct Synced {
    pub opportunities: usize,
    pub solutions: usize,
    pub experiments: usize,
    pub evidence: usize,
}

/// Replace the projection with the tree the repository has committed.
///
/// A tree that fails its own checks is refused rather than projected: an
/// unreachable parent or a slice pointing at no bet is a problem to fix in the
/// artifact, and a database that accepted it would hand a screen a tree the
/// model already rejected.
pub async fn sync(root: &Path) -> Result<Synced, String> {
    let tree = load(root)?;
    // Ancestry is computed before the write, so the transaction holds no
    // failure of its own and a cycle is a message rather than a partial table.
    let paths = paths(&tree)?;
    let synced = Synced {
        opportunities: tree.opportunities.len(),
        solutions: tree.solutions.len(),
        experiments: tree.experiments.len(),
        evidence: evidence_count(&tree),
    };

    db::transaction(async |_| {
        for table in [
            "strategy_evidence",
            "strategy_experiments",
            "strategy_solutions",
            "strategy_opportunities",
            "strategy_goals",
        ] {
            db::table(table).delete().await?;
        }

        let goal = &tree.goal;
        create!(StrategyGoal {
            id: &goal.id,
            statement: &goal.statement,
            measure: &goal.measure,
            horizon: &goal.horizon,
            status: goal.status.as_str(),
            path: &paths[&goal.id],
        })
        .await?;

        for opportunity in &tree.opportunities {
            create!(StrategyOpportunity {
                id: &opportunity.id,
                parent_id: &opportunity.parent,
                statement: &opportunity.statement,
                status: opportunity.status.as_str(),
                path: &paths[&opportunity.id],
            })
            .await?;
        }

        for solution in &tree.solutions {
            create!(StrategySolution {
                id: &solution.id,
                opportunity_id: &solution.opportunity,
                statement: &solution.statement,
                bet: &solution.bet,
                status: solution.status.as_str(),
                path: &paths[&solution.id],
            })
            .await?;
        }

        for experiment in &tree.experiments {
            let (kind, number, text) = threshold_parts(&experiment.pass_signal.threshold);
            let outcome = experiment.outcome.as_ref();
            create!(StrategyExperiment {
                id: &experiment.id,
                solution_id: &experiment.solution,
                statement: &experiment.statement,
                journey: &experiment.journey,
                spec: &experiment.spec,
                status: experiment.status.as_str(),
                stage: experiment.stage.as_str(),
                mode: experiment.mode.as_str(),
                measure: &experiment.pass_signal.measure,
                threshold_kind: kind,
                threshold_number: number,
                threshold_text: text.as_deref(),
                signal_source: &experiment.pass_signal.source,
                landed_at: experiment.landed_at.as_deref(),
                outcome_at: outcome.map(|o| o.at.as_str()),
                outcome_measured: outcome.map(|o| o.measured.as_str()),
                outcome_status: outcome.map(|o| o.status.as_str()),
                outcome_artifact: outcome.map(|o| o.artifact.as_str()),
                path: &paths[&experiment.id],
            })
            .await?;
        }

        for (owner, id, evidence) in evidence_of(&tree) {
            for (position, item) in evidence.iter().enumerate() {
                create!(StrategyEvidence {
                    owner_type: owner,
                    owner_id: id,
                    kind: evidence_word(item),
                    reference: &item.reference,
                    note: &item.note,
                    confidence: item.confidence,
                    position: position as i16,
                })
                .await?;
            }
        }

        Ok(())
    })
    .await
    .map_err(|e| e.to_string())?;

    let (digest, nodes) = fingerprint(root);
    projection::record(projection::STRATEGY, &digest, nodes).await?;

    Ok(synced)
}

/// The tree's identity: the digest of the file as it is on disk, and how many
/// nodes the projection wrote from it.
///
/// The file's bytes rather than the parsed tree, because a person edits this
/// document by hand and a whitespace-only edit is still an edit: a projection
/// that claimed to be current after one would be claiming to have read something
/// it had not.
fn fingerprint(root: &Path) -> (String, usize) {
    let bytes = std::fs::read(StrategyStore::open(root).path()).unwrap_or_default();
    let nodes = load(root)
        .map(|tree| {
            usize::from(!tree.goal.statement.is_empty())
                + tree.opportunities.len()
                + tree.solutions.len()
                + tree.experiments.len()
        })
        .unwrap_or_default();
    (projection::digest_of_bytes(&bytes), nodes)
}

/// Whether the projection on screen is still about the tree on disk.
pub async fn watermark(root: &Path) -> projection::Watermark {
    let (digest, nodes) = fingerprint(root);
    projection::watermark(projection::STRATEGY, &digest, nodes).await
}

/// Which slice a pull request is evidence for, if the tree says.
///
/// The gate writes what it was told; the tree says what the change was meant to
/// move. This is the lookup that joins them, and it is an index rather than a
/// scan of every node.
pub async fn slice_for_reference(reference: &str) -> Result<Option<String>, String> {
    let row = StrategyEvidence::query()
        .filter(StrategyEvidence::reference.eq(reference) & StrategyEvidence::owner_type.eq("experiment"))
        .first()
        .await
        .map_err(|e| e.to_string())?;
    Ok(row.map(|row| row.owner_id))
}

/// Every slice whose signal nobody has read, with the measure it is waiting on.
pub async fn unproven() -> Result<Vec<(String, String)>, String> {
    let rows = StrategyExperiment::query()
        .filter(StrategyExperiment::status.eq("planned"))
        .order_by(StrategyExperiment::id)
        .get()
        .await
        .map_err(|e| e.to_string())?;
    Ok(rows.into_iter().map(|row| (row.id, row.measure)).collect())
}

fn load(root: &Path) -> Result<OstTree, String> {
    let tree = StrategyStore::open(root)
        .load()
        .map_err(|e| e.to_string())?
        .unwrap_or_default();
    let problems = tree.problems();
    if !problems.is_empty() {
        return Err(format!(
            "the tree fails its own checks, so it is not projected: {}",
            problems
                .iter()
                .map(|p| format!("{} — {}", p.node, p.detail))
                .collect::<Vec<_>>()
                .join("; ")
        ));
    }
    Ok(tree)
}

/// The three shapes of a threshold, kept lossless: at most one of the number and
/// the text is populated, and the kind says which.
/// A node and everything under it, one query across all four types.
#[derive(Debug, Clone, PartialEq, serde::Serialize, db::FromRow)]
pub struct NodeRow {
    /// `goal`, `opportunity`, `solution` or `experiment`.
    pub kind: String,
    pub id: String,
    pub statement: String,
    pub status: String,
    pub path: String,
}

/// The vertical slice under a node: itself, the problems below it, the bets
/// that answer them and the slices those bets are tested by.
///
/// This is the query the ltree column exists for. The named node's path is read
/// once, then every descendant in every table matches it with `<@` against a
/// GiST index. Asking the same question through parent pointers would be one
/// round trip per level, and asking it of the file would parse the whole tree to
/// look at one branch.
pub async fn subtree(id: &str) -> Result<Vec<NodeRow>, String> {
    db::query!(
        "with root as (
             select path from (
                 select id, path from strategy_goals
                 union all select id, path from strategy_opportunities
                 union all select id, path from strategy_solutions
                 union all select id, path from strategy_experiments
             ) every_node where id = {id}
         ),
         branch as (
             select 'goal' as kind, strategy_goals.id, statement, status, strategy_goals.path
                 from strategy_goals, root where strategy_goals.path::ltree <@ root.path::ltree
             union all
             select 'opportunity', strategy_opportunities.id, statement, status, strategy_opportunities.path
                 from strategy_opportunities, root where strategy_opportunities.path::ltree <@ root.path::ltree
             union all
             select 'solution', strategy_solutions.id, statement, status, strategy_solutions.path
                 from strategy_solutions, root where strategy_solutions.path::ltree <@ root.path::ltree
             union all
             select 'experiment', strategy_experiments.id, statement, status, strategy_experiments.path
                 from strategy_experiments, root where strategy_experiments.path::ltree <@ root.path::ltree
         )
         select kind, id, statement, status, path from branch order by path::ltree"
    )
    .select_as::<NodeRow>()
    .await
    .map_err(|e| e.to_string())
}

/// Every node's whole path, keyed by id.
///
/// One walk builds all four: the goal is the root, a problem is the root plus
/// its own chain of parents, a bet is the path of the problem it answers, and a
/// slice is the path of the bet it tests. A slice's path is therefore the whole
/// vertical slice as one value — `goal_1.opp_2.sol_1.exp_1` — which is what makes
/// "the slices under this problem" a prefix match rather than a join.
///
/// Computed before a sync writes anything: a cycle is a message the person
/// editing the tree can act on, not a half-written table.
fn paths(tree: &OstTree) -> Result<BTreeMap<String, String>, String> {
    let parents: BTreeMap<&str, Option<&str>> = tree
        .opportunities
        .iter()
        .map(|o| (o.id.as_str(), o.parent.as_deref()))
        .collect();
    let root = label(&tree.goal.id);

    let mut all = BTreeMap::from([(tree.goal.id.clone(), root.clone())]);
    for opportunity in &tree.opportunities {
        let chain = ancestry(&opportunity.id, &parents)?;
        all.insert(opportunity.id.clone(), format!("{root}.{chain}"));
    }
    for solution in &tree.solutions {
        let under = parent_path(&all, &solution.opportunity, &solution.id)?;
        all.insert(solution.id.clone(), format!("{under}.{}", label(&solution.id)));
    }
    for experiment in &tree.experiments {
        let under = parent_path(&all, &experiment.solution, &experiment.id)?;
        all.insert(experiment.id.clone(), format!("{under}.{}", label(&experiment.id)));
    }
    Ok(all)
}

/// A problem's chain of ids from the outermost problem down to itself, as ltree
/// labels. A cycle is refused rather than followed.
fn ancestry(id: &str, parents: &BTreeMap<&str, Option<&str>>) -> Result<String, String> {
    let mut labels = vec![label(id)];
    let mut seen = BTreeSet::from([id]);
    let mut cursor = *parents
        .get(id)
        .ok_or_else(|| format!("{id} is not a problem in this tree"))?;
    while let Some(parent) = cursor {
        if !seen.insert(parent) {
            return Err(format!(
                "{id} sits under {parent}, and {parent} sits under it: the ancestry never ends"
            ));
        }
        labels.push(label(parent));
        cursor = *parents
            .get(parent)
            .ok_or_else(|| format!("{id} sits under {parent}, which is not a problem in this tree"))?;
    }
    labels.reverse();
    Ok(labels.join("."))
}

fn parent_path(all: &BTreeMap<String, String>, parent: &str, child: &str) -> Result<String, String> {
    all.get(parent)
        .cloned()
        .ok_or_else(|| format!("{child} hangs off {parent}, which is not in this tree"))
}

/// An ltree label allows letters, digits and underscores, so `OPP-1` becomes
/// `opp_1`. The path is therefore a label path rather than a list of raw ids,
/// which is the price of asking Postgres to index the ancestry.
fn label(id: &str) -> String {
    id.chars()
        .map(|c| match c.is_ascii_alphanumeric() {
            true => c.to_ascii_lowercase(),
            false => '_',
        })
        .collect()
}

fn threshold_parts(threshold: &Threshold) -> (&'static str, Option<f64>, Option<String>) {
    match threshold {
        Threshold::AtLeast(want) => ("at-least", Some(*want), None),
        Threshold::AtMost(want) => ("at-most", Some(*want), None),
        Threshold::Exactly(want) => ("exactly", None, Some(want.clone())),
    }
}

/// The evidence vocabulary is the artifact's, not this module's: the word comes
/// from the enum so a new kind cannot be spelled twice.
fn evidence_word(evidence: &Evidence) -> &'static str {
    match evidence.kind {
        facty_model::ost::EvidenceKind::Fact => "fact",
        facty_model::ost::EvidenceKind::PullRequest => "pull-request",
        facty_model::ost::EvidenceKind::Decision => "decision",
        facty_model::ost::EvidenceKind::Incident => "incident",
        facty_model::ost::EvidenceKind::Document => "document",
    }
}

/// Every piece of evidence in the tree, with the node it belongs to.
fn evidence_of(tree: &OstTree) -> Vec<(&'static str, &str, &Vec<Evidence>)> {
    let mut all = vec![("goal", tree.goal.id.as_str(), &tree.goal.evidence)];
    all.extend(
        tree.opportunities
            .iter()
            .map(|o| ("opportunity", o.id.as_str(), &o.evidence)),
    );
    all.extend(tree.solutions.iter().map(|s| ("solution", s.id.as_str(), &s.evidence)));
    all.extend(
        tree.experiments
            .iter()
            .map(|e| ("experiment", e.id.as_str(), &e.evidence)),
    );
    all
}

fn evidence_count(tree: &OstTree) -> usize {
    evidence_of(tree).iter().map(|(_, _, e)| e.len()).sum()
}
