//! What a person reads on the review list and the review card.
//!
//! Two jobs, kept apart. The gate decides and writes a record; this module
//! turns a record into rows a template can lay out without knowing the gate's
//! field names, and asks the reason registry for the plain-language title and
//! remedy of everything that fired. A slug never reaches the screen: rule 10
//! says the reason registry is the single source for the words a person reads,
//! and this is the surface where that has to hold.

use std::path::Path;

use facty_gate::judgment::{DispositionPolicy, Tone};
use facty_gate::order::{Outcome, Severity};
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
    /// The reasons this row prints: the ones whose title the headline does not already
    /// say in full.
    pub reasons: Vec<ReasonRow>,
    /// What to do about every reason the record names, printed or not. A list may skip
    /// a chip its headline repeats; it may not skip the remedy.
    pub remedies: Vec<String>,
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

/// One of the document's ten sections, as the page lays it out.
///
/// The text comes from the gate (`Decision::sections`), so this screen, the pull
/// request comment and the command line are three renderings of one document and
/// cannot disagree about what was decided (ADR-0035 §8). Only `anchor` and the
/// question's presentation are the page's own.
#[derive(Serialize, Clone)]
pub struct SectionView {
    pub key: String,
    /// `#s3-issues`, so a section can be linked to from a review comment.
    pub anchor: String,
    pub heading: String,
    /// The question the section answers, which a first-time reader arrives with.
    pub question: String,
    pub lines: Vec<LineView>,
    /// What the section says when it has nothing in it.
    pub empty: String,
    /// True for the sections that fold: the trace is long and rarely the reason a
    /// person opened the page.
    pub folded: bool,
}

/// One line, and how it came out.
#[derive(Serialize, Clone)]
pub struct LineView {
    pub text: String,
    /// `held`, `failed`, `unopened`, `note` or `plain`: the class the row wears.
    pub tone: String,
}

/// One element of the order, with what a run actually did about it.
///
/// The verdict says what follows; the executor's log says what happened. They are
/// two different questions and the page shows them as two, because "the comment
/// recommends a merge" and "a comment was posted" are not the same claim.
#[derive(Serialize, Clone)]
pub struct ActionView {
    pub verb: String,
    pub target: String,
    pub licence: String,
    pub reason: String,
    /// `done`, `skipped`, `blocked`, `failed`, or `not run` when no run has.
    pub outcome: String,
    pub severity: String,
    pub detail: String,
    pub when: String,
}

/// The review card: the row, the document, and what was done about it.
#[derive(Serialize, Clone)]
pub struct ReviewCard {
    /// The row, nested rather than flattened: the template reads `row.repo`. A
    /// flattened row made `row` undefined and the detail page unrenderable.
    pub row: ReviewRow,
    pub sections: Vec<SectionView>,
    /// What a run performed, from the executor's log beside the record. Empty when
    /// no run has, and `actions_note` says so rather than leaving a blank.
    pub actions: Vec<ActionView>,
    pub actions_note: Option<String>,
    /// How many of the order's elements a run carried out, for the headline.
    pub performed: usize,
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
    // A verdict recorded before the document had sections still has an argument to
    // show. The page derives the presentation and never the verdict.
    let mut decision = record.decision.clone();
    if decision.has_no_sections() {
        decision.derive_sections(&DispositionPolicy::default());
    }
    // The log is read against the same decision the page renders, so the note about
    // what was performed cannot contradict the order in section eight.
    let (actions, actions_note) = performed(&store, &record, &decision);
    let performed = actions
        .iter()
        .filter(|action| action.outcome == "done" || action.outcome == "skipped")
        .count();
    Ok(ReviewCard {
        row: row(&record),
        experiment_statement,
        sections: decision
            .sections()
            .iter()
            .enumerate()
            .map(|(nth, section)| section_view(nth, section))
            .collect(),
        actions,
        actions_note,
        performed,
        diff: store.diff_key(key, number).ok(),
    })
}

/// The document's sections, as the page lays them out.
fn section_view(nth: usize, section: &facty_gate::judgment::Section) -> SectionView {
    SectionView {
        key: section.key.to_string(),
        anchor: format!("s{}-{}", nth + 1, section.key),
        heading: section.heading.to_string(),
        question: section.question.to_string(),
        lines: section
            .lines
            .iter()
            .map(|line| LineView {
                text: line.text.clone(),
                tone: match line.tone {
                    Tone::Plain => "plain",
                    Tone::Held => "held",
                    Tone::Failed => "failed",
                    Tone::Unopened => "unopened",
                    Tone::Note => "note",
                }
                .to_string(),
            })
            .collect(),
        empty: section.empty.to_string(),
        folded: section.key == "trace",
    }
}

/// What a run performed, from the executor's log (`order.jsonl`) beside the record.
///
/// A record with no log is not a record of failure: a gate run that was not asked to
/// comment or label performs nothing and writes nothing. The page says which of the
/// two it is looking at instead of guessing.
fn performed(
    store: &ReviewStore,
    record: &ReviewRecord,
    decision: &facty_gate::Decision,
) -> (Vec<ActionView>, Option<String>) {
    let dir = store.dir(&record.repo, record.number);
    let path = dir.join("order.jsonl");
    let Ok(text) = std::fs::read_to_string(&path) else {
        return (
            Vec::new(),
            Some(match decision.order.is_empty() {
                true => "This verdict carries no order: no action followed from it.".to_string(),
                false => "Nothing has been performed: a run that is not asked to comment or label \
                          reaches the verdict and stops."
                    .to_string(),
            }),
        );
    };
    let mut actions = Vec::new();
    for line in text.lines().filter(|line| !line.trim().is_empty()) {
        let Ok(entry) = serde_json::from_str::<facty_gate::order::Record>(line) else {
            continue;
        };
        actions.push(ActionView {
            verb: entry.verb,
            target: entry.target,
            licence: String::new(),
            reason: entry.detail.clone(),
            outcome: outcome_name(entry.outcome).to_string(),
            severity: severity_name(entry.severity).to_string(),
            detail: entry.detail,
            when: crate::strategy::when(&entry.at),
        });
    }
    // The licence and the reason are the order's, not the log's: the log records
    // what was done, and why the element exists is a fact about the verdict.
    for action in &mut actions {
        if let Some(element) = decision.order.iter().find(|element| element.verb == action.verb) {
            action.licence = element.licence.clone();
            action.reason = element.reason.clone();
        }
    }
    let note = actions
        .is_empty()
        .then(|| "The executor ran and performed nothing: every element was skipped or refused.".to_string());
    (actions, note)
}

fn outcome_name(outcome: facty_gate::order::Outcome) -> &'static str {
    match outcome {
        Outcome::Done => "done",
        Outcome::Skipped => "skipped",
        Outcome::Blocked => "blocked",
        Outcome::Failed => "failed",
    }
}

fn severity_name(severity: Severity) -> &'static str {
    match severity {
        Severity::Harmless => "harmless",
        Severity::Recoverable => "recoverable",
        Severity::NeedsPerson => "needs a person",
    }
}

fn row(record: &ReviewRecord) -> ReviewRow {
    let headline = record.decision.summary.clone();
    // Sentence case is not a difference in meaning: a summary that opens "Blocked: the
    // tests assert nothing" already says what the reason's title says.
    let said = headline.to_lowercase();
    ReviewRow {
        key: record.key(),
        repo: record.repo.clone(),
        number: record.number,
        verdict: record.decision.verdict.clone(),
        tone: tone(&record.decision.verdict),
        // A reason the headline already says in full is not repeated beside it: the row
        // is one line of a list, and a list whose every row says the same thing twice
        // reads as boilerplate. The remedies are collected from the whole set, because
        // the chip is the claim and the remedy is what a person does about it.
        remedies: record
            .decision
            .reasons
            .iter()
            .map(|slug| reasons::remedy(slug).to_string())
            .collect(),
        reasons: record
            .decision
            .reasons
            .iter()
            .filter(|slug| !said.contains(&human(slug).to_lowercase()))
            .map(|slug| ReasonRow {
                title: human(slug),
                remedy: reasons::remedy(slug).to_string(),
            })
            .collect(),
        headline,
        when: crate::strategy::when(&record.at),
        at: record.at.clone(),
        waiting: record.decision.verdict != "ready",
        url: facty_forge::web::pull_url(&record.repo, record.number),
        head: record.head.as_deref().map(short).unwrap_or_else(|| "—".into()),
        experiment: record.experiment.clone(),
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
