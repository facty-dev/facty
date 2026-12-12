//! What needs a person now.
//!
//! The front door answers one question, and it is not "what exists". A verdict
//! the gate reached on its own is settled; a run that passed is settled. What
//! remains is the work only a person can do: judge a change the gate would not
//! decide alone, restart a slice whose attempt stopped, and give a built slice
//! the pull request that claims it.
//!
//! Everything here is read from artifacts that already exist — the review
//! records the gate wrote and the strategy tree the engine committed. Nothing
//! calls a model, and a queue that says nothing is waiting has looked.

use std::path::Path;

use serde::Serialize;

use crate::reviews::{self, ReviewRow};
use crate::strategy::{self, ExperimentView, OpportunityView};

/// A slice pulled out of the tree, carrying only what a queue row shows.
#[derive(Serialize, Clone)]
pub struct SliceRow {
    pub id: String,
    pub statement: String,
    /// The rung it has reached, in words.
    pub stage: String,
    /// What the slice's attempt last did, when it was tried.
    pub attempt: Option<String>,
    pub tone: &'static str,
}

/// The count line. Numbers on the front door are counted from records, so each
/// one can be opened.
#[derive(Serialize)]
pub struct Settled {
    pub verdicts: usize,
    pub ready: usize,
    pub slices: usize,
    pub met: usize,
}

#[derive(Serialize)]
pub struct Queue {
    /// Verdicts a person has to act on, newest first, one row per pull request.
    pub verdicts: Vec<ReviewRow>,
    /// Slices whose last attempt did not pass.
    pub stopped: Vec<SliceRow>,
    /// Slices with no pull request naming them. Empty means every slice in the
    /// tree has been claimed.
    pub unclaimed: Vec<SliceRow>,
    pub settled: Settled,
    /// Why a source could not be read, when one could not.
    pub problem: Option<String>,
    pub root: String,
}

/// The queue for one checkout.
pub fn queue(root: &Path) -> Queue {
    let mut problem = None;
    let (verdicts, settled_verdicts, ready) = read_reviews(root, &mut problem);
    let tree = strategy::page(root);
    if problem.is_none() {
        problem = tree.problem.clone();
    }
    let slices = every_slice(&tree.opportunities);
    let (stopped, unclaimed) = (stopped(&slices), unclaimed(&slices));
    Queue {
        verdicts,
        stopped,
        unclaimed,
        settled: Settled {
            verdicts: settled_verdicts,
            ready,
            slices: slices.len(),
            met: slices.iter().filter(|s| s.status == "met").count(),
        },
        problem,
        root: root.display().to_string(),
    }
}

/// Every review that still wants a person, one row per pull request.
///
/// A pull request can be judged more than once. The list is newest first, so
/// the first row for a pair is the current verdict, and a later record for the
/// same pair is history.
fn read_reviews(root: &Path, problem: &mut Option<String>) -> (Vec<ReviewRow>, usize, usize) {
    let rows = match reviews::list(root) {
        Ok(rows) => rows,
        Err(e) => {
            *problem = Some(e.to_string());
            return (Vec::new(), 0, 0);
        }
    };
    let ready = rows.iter().filter(|row| row.verdict == "ready").count();
    let mut seen: Vec<(String, u64)> = Vec::new();
    let waiting = rows
        .iter()
        .filter(|row| row.verdict != "ready")
        .filter(|row| {
            let pair = (row.key.clone(), row.number);
            match seen.contains(&pair) {
                true => false,
                false => {
                    seen.push(pair);
                    true
                }
            }
        })
        .cloned()
        .collect();
    (waiting, rows.len(), ready)
}

/// Every slice in the tree, in tree order, parents before their children.
fn every_slice(opportunities: &[OpportunityView]) -> Vec<&ExperimentView> {
    let mut out = Vec::new();
    visit(opportunities, &mut out);
    out
}

fn visit<'a>(opportunities: &'a [OpportunityView], out: &mut Vec<&'a ExperimentView>) {
    for opportunity in opportunities {
        for solution in &opportunity.solutions {
            out.extend(solution.experiments.iter());
        }
        visit(&opportunity.children, out);
    }
}

/// Slices whose last attempt did not pass. A slice never tried is not stopped;
/// it is unclaimed, which is a different row and a different action.
fn stopped(slices: &[&ExperimentView]) -> Vec<SliceRow> {
    slices
        .iter()
        .filter(|slice| slice.last_run.as_ref().is_some_and(|run| run.tone != "ok"))
        .map(|slice| row(slice, slice.last_run.as_ref().map(|run| run.outcome.clone())))
        .collect()
}

/// Slices nobody has claimed with a pull request.
fn unclaimed(slices: &[&ExperimentView]) -> Vec<SliceRow> {
    slices
        .iter()
        .filter(|slice| slice.served_by.is_empty())
        .map(|slice| {
            let attempt = slice.last_run.as_ref().map(|run| run.outcome.clone());
            row(slice, attempt)
        })
        .collect()
}

fn row(slice: &ExperimentView, attempt: Option<String>) -> SliceRow {
    let tone = match &slice.last_run {
        Some(run) => run.tone,
        None => "warn",
    };
    SliceRow {
        id: slice.id.clone(),
        statement: slice.statement.clone(),
        stage: slice.stage.clone(),
        attempt,
        tone,
    }
}

/// A checkout the dashboard could not find. The page still renders, and names
/// the directory it failed to resolve: an empty queue and an unreadable one are
/// different claims.
pub fn unreadable(problem: String) -> Queue {
    Queue {
        verdicts: Vec::new(),
        stopped: Vec::new(),
        unclaimed: Vec::new(),
        settled: Settled {
            verdicts: 0,
            ready: 0,
            slices: 0,
            met: 0,
        },
        problem: Some(problem),
        root: String::new(),
    }
}
