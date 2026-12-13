//! What a person reads on the review list and the review card.
//!
//! Two jobs, kept apart. The gate decides and writes a record; this module
//! turns a record into rows a template can lay out without knowing the gate's
//! field names, and asks the reason registry for the plain-language title and
//! remedy of everything that fired. A slug never reaches the screen: rule 10
//! says the reason registry is the single source for the words a person reads,
//! and this is the surface where that has to hold.

use std::path::Path;

use facty_gate::reasons;
use facty_store::StoreError;
use facty_store::review::{ReviewRecord, ReviewStore};
use serde::Serialize;

/// One row of the review list.
#[derive(Serialize, Clone)]
pub struct ReviewRow {
    /// The directory key, so the link needs no escaping of `owner/repo`.
    pub key: String,
    pub repo: String,
    pub number: u64,
    pub verdict: String,
    /// `ok`, `bad` or `warn` — the class the template puts on the badge.
    pub tone: &'static str,
    /// The gate's own one-line summary, which was written for a person.
    pub headline: String,
    /// Why, in the registry's words.
    pub reasons: Vec<ReasonRow>,
    /// The same instant, phrased for a table cell. `at` stays exact.
    pub when: String,
    pub at: String,
    /// True unless the gate settled it on its own. The list splits on this,
    /// because a person's attention is the thing the page is spending.
    pub waiting: bool,
    /// The pull request on the forge, where a reviewer reads the code itself.
    /// Absent when the configured host is not one we can build a link for.
    pub url: Option<String>,
    /// The first seven characters of the judged commit, or a dash.
    pub head: String,
    pub experiment: Option<String>,
}

/// One reason the verdict came out as it did.
#[derive(Serialize, Clone)]
pub struct ReasonRow {
    pub title: String,
    pub remedy: String,
}

/// One check the gate ran, fired or not. A check that did not fire is worth
/// showing: "we looked and found nothing" is a different claim from silence.
#[derive(Serialize, Clone)]
pub struct CheckRow {
    /// What fired, when it fired: a failure, in the words a person reads.
    pub title: String,
    /// What the check asserts when it does not fire, as a positive claim. A
    /// clean row that repeats the failure phrasing tells a reader the opposite
    /// of what happened.
    pub held: String,
    pub fired: bool,
    pub detail: String,
}

/// One sentence about this repository's own habit, and the case that shows it.
#[derive(Serialize, Clone)]
pub struct ExplanationRow {
    pub claim: String,
    pub source: String,
}

/// The review card: the row plus the evidence a reviewer needs.
#[derive(Serialize, Clone)]
pub struct ReviewCard {
    /// The row, nested rather than flattened: the template reads `row.repo`, and
    /// `checks`, `trace` and the explanations beside it. Flattening the row made
    /// `row` undefined and the detail page unrenderable.
    pub row: ReviewRow,
    pub checks: Vec<CheckRow>,
    /// What this repository already knows about a change like this one: an
    /// exemption that covers every path in it, with the pull request that shows
    /// it in use. Beside the verdict, never among the reasons — it explains what
    /// the rules decided, it does not join them.
    pub explanations: Vec<ExplanationRow>,
    pub trace: Vec<String>,
    /// Model calls and tokens the verdict cost. Zero on a replay is the point.
    pub calls: u32,
    pub tokens: u64,
    /// The changeset, when the run kept one.
    pub diff: Option<String>,
    /// What the experiment the record names says it is testing, when the tree
    /// still holds it. The id alone would be a code on a page about words.
    pub experiment_statement: Option<String>,
}

/// Every record on disk, newest first.
///
/// Newest first is the operator's question — "what changed lately" — and the
/// timestamp sorts lexicographically because one writer stamps it, always in
/// UTC.
pub fn list(root: &Path) -> Result<Vec<ReviewRow>, StoreError> {
    let mut rows: Vec<ReviewRow> = ReviewStore::open(root).list()?.iter().map(row).collect();
    rows.sort_by(|a, b| (&b.at, b.number).cmp(&(&a.at, a.number)));
    Ok(rows)
}

/// One review, by the key the URL carries.
pub fn card(root: &Path, key: &str, number: u64) -> Result<ReviewCard, StoreError> {
    let store = ReviewStore::open(root);
    let record = store.read_key(key, number)?;
    // The id the record names, in the words the tree states it in. A tree that
    // has moved on leaves the id rather than nothing.
    let experiment_statement = record.experiment.as_deref().and_then(|id| {
        facty_store::strategy::StrategyStore::open(root)
            .load()
            .ok()
            .flatten()
            .and_then(|tree| {
                tree.experiments
                    .into_iter()
                    .find(|experiment| experiment.id == id)
                    .map(|experiment| experiment.statement)
            })
    });
    Ok(ReviewCard {
        row: row(&record),
        experiment_statement,
        checks: record.decision.checks.iter().map(check).collect(),
        explanations: record
            .decision
            .explanations
            .iter()
            .map(|explanation| ExplanationRow {
                claim: explanation.claim.clone(),
                source: explanation.source.clone(),
            })
            .collect(),
        trace: record.decision.trace.clone(),
        calls: record.decision.calls,
        tokens: record.decision.tokens,
        diff: store.diff_key(key, number).ok(),
    })
}

fn row(record: &ReviewRecord) -> ReviewRow {
    ReviewRow {
        key: record.key(),
        repo: record.repo.clone(),
        number: record.number,
        verdict: record.decision.verdict.clone(),
        tone: tone(&record.decision.verdict),
        headline: record.decision.summary.clone(),
        reasons: record
            .decision
            .reasons
            .iter()
            .map(|slug| ReasonRow {
                title: human(slug),
                remedy: reasons::remedy(slug).to_string(),
            })
            .collect(),
        when: crate::strategy::when(&record.at),
        at: record.at.clone(),
        waiting: record.decision.verdict != "ready",
        url: facty_forge::web::pull_url(&record.repo, record.number),
        head: record.head.as_deref().map(short).unwrap_or_else(|| "—".into()),
        experiment: record.experiment.clone(),
    }
}

fn check(check: &facty_gate::Check) -> CheckRow {
    CheckRow {
        title: human(&check.rule),
        held: held(&check.rule),
        fired: check.fired,
        detail: check.detail.clone(),
    }
}

/// The registry's positive phrasing for a rule that did not fire. An unknown
/// rule keeps its prose name rather than inventing a claim it cannot support.
fn held(slug: &str) -> String {
    let said = reasons::condition(slug);
    match said == slug {
        true => human(slug),
        false => said.to_string(),
    }
}

/// The three verdicts the gate can reach, as the class the badge wears. They
/// are the same three words the verdict vocabulary uses everywhere else.
fn tone(verdict: &str) -> &'static str {
    match verdict {
        "ready" => "ok",
        "blocked" => "bad",
        _ => "warn",
    }
}

/// The registry's title for a rule, and a name for one the registry does not
/// know. The registry returns the slug unchanged for an unknown key, which is
/// how a missing entry stays visible — but as a parenthetical trace key, never
/// as the sentence a person reads.
fn human(slug: &str) -> String {
    let title = reasons::title(slug);
    match title == slug {
        true => format!("Unregistered check ({slug})"),
        false => title.to_string(),
    }
}

fn short(sha: &str) -> String {
    sha.chars().take(7).collect()
}
