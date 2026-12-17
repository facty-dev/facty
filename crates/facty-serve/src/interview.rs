//! The interview as a screen: the same spiral the CLI asks, one question at a
//! time, with the state carried in the URL rather than in a session.
//!
//! A person who has never heard of an opportunity solution tree should not meet
//! a blank form. This asks the way a discovery interview asks — widen, then
//! choose, at each layer — and writes every answer through the same `OstTree`
//! methods every other surface uses, so an abandoned interview still leaves a
//! valid tree.
//!
//! The stage is the path: `/strategy/interview/problems`,
//! `/strategy/interview/solutions/OPP-1`, `/strategy/interview/slices/SOL-1`. Every
//! screen is a link a person can bookmark, send, or reload without losing their
//! place, and nothing depends on a session surviving a deploy.

use std::path::Path;

use serde::Serialize;

use facty_gate::interview as chain;
use facty_model::ost::OstTree;

use crate::strategy::{self, OpportunityView, SliceView, SolutionView, Strategy};

/// One row in a list the interview shows: what exists, under its id.
#[derive(Serialize, Clone)]
pub struct Row {
    pub id: String,
    pub statement: String,
    /// The second line: a solution's assumption, a slice's signal.
    pub note: String,
}

/// One lane of the spiral, and where it stands.
#[derive(Serialize, Clone)]
pub struct Step {
    pub label: &'static str,
    /// `done`, `current` or `waiting`, the class the rail wears.
    pub state: &'static str,
}

/// Everything a stage of the interview renders.
#[derive(Serialize)]
pub struct Page {
    /// The stage, as the template switches on it.
    pub stage: &'static str,
    /// The question this stage asks, as the heading.
    pub heading: String,
    /// One sentence on why the question is there.
    pub lede: String,
    pub steps: Vec<Step>,
    pub goal: Option<String>,
    pub problems: Vec<Row>,
    pub solutions: Vec<Row>,
    pub slices: Vec<Row>,
    pub problem: Option<String>,
    pub solution: Option<String>,
    /// Said in place of a form when there is nothing to choose from yet.
    pub wait: Option<String>,
    /// Which slot this screen asks for, as `goal.measure`: the outcome screen
    /// asks for a statement or a measure depending on what the chain said.
    pub asking: &'static str,
    /// The question itself, in the chain's words, so a screen cannot say one
    /// thing while `facty interview --next` says another.
    pub ask: Option<&'static str>,
    /// Why the tree could not be read, when it could not.
    pub unreadable: Option<String>,
}

const LABELS: [&str; 4] = ["The outcome", "The problems", "The solutions", "The slices"];

fn tree(root: &Path) -> Strategy {
    strategy::page(root)
}

fn flat(opportunities: &[OpportunityView], out: &mut Vec<Row>) {
    for opportunity in opportunities {
        out.push(Row {
            id: opportunity.id.clone(),
            statement: opportunity.statement.clone(),
            note: opportunity.status.clone(),
        });
        flat(&opportunity.children, out);
    }
}

fn all_solutions(strategy: &Strategy) -> Vec<SolutionView> {
    fn walk(opportunities: &[OpportunityView], out: &mut Vec<SolutionView>) {
        for opportunity in opportunities {
            out.extend(opportunity.solutions.iter().cloned());
            walk(&opportunity.children, out);
        }
    }
    let mut out = Vec::new();
    walk(&strategy.opportunities, &mut out);
    out
}

/// The solutions under one problem, which is what the interview offers once a
/// problem has been chosen. A solution shown under the wrong problem is a choice
/// nobody meant to offer.
fn solutions_under(strategy: &Strategy, problem: &str) -> Vec<Row> {
    fn walk(opportunities: &[OpportunityView], problem: &str, out: &mut Vec<Row>) {
        for opportunity in opportunities {
            if opportunity.id == problem {
                out.extend(opportunity.solutions.iter().map(|solution| Row {
                    id: solution.id.clone(),
                    statement: solution.statement.clone(),
                    note: solution.bet.clone().unwrap_or_default(),
                }));
            }
            walk(&opportunity.children, problem, out);
        }
    }
    let mut out = Vec::new();
    walk(&strategy.opportunities, problem, &mut out);
    match out.is_empty() {
        true => solutions_of(strategy),
        false => out,
    }
}

fn solutions_of(strategy: &Strategy) -> Vec<Row> {
    all_solutions(strategy)
        .into_iter()
        .map(|solution| Row {
            id: solution.id,
            statement: solution.statement,
            note: solution.bet.unwrap_or_default(),
        })
        .collect()
}

/// The rail: four lanes, each state decided by what the tree holds and by where
/// the person is now.
fn steps(strategy: &Strategy, stage: &str) -> Vec<Step> {
    let solutions = all_solutions(strategy);
    let done = [
        strategy.goal.is_some(),
        !strategy.opportunities.is_empty(),
        !solutions.is_empty(),
        solutions.iter().any(|solution| !solution.slices.is_empty()),
    ];
    let current = match stage {
        "outcome" => 0,
        "solutions" | "pick-solution" => 2,
        "slices" | "done" => 3,
        _ => 1,
    };
    LABELS
        .iter()
        .enumerate()
        .map(|(index, label)| Step {
            label,
            state: match (done[index], index == current) {
                (true, _) => "done",
                (false, true) => "current",
                _ => "waiting",
            },
        })
        .collect()
}

/// Build a page from a tree already loaded: the stage, its question, and why.
fn page(strategy: Strategy, stage: &'static str, heading: String, lede: &str) -> Page {
    let steps = steps(&strategy, stage);
    let mut problems = Vec::new();
    flat(&strategy.opportunities, &mut problems);
    Page {
        stage,
        heading,
        lede: lede.to_string(),
        steps,
        goal: strategy.goal.as_ref().map(|goal| goal.statement.clone()),
        problems,
        solutions: solutions_of(&strategy),
        slices: Vec::new(),
        problem: None,
        solution: None,
        wait: None,
        asking: "",
        ask: None,
        unreadable: strategy.problem.clone(),
    }
}

fn problem_statement(strategy: &Strategy, id: &str) -> Option<String> {
    let mut rows = Vec::new();
    flat(&strategy.opportunities, &mut rows);
    rows.into_iter().find(|row| row.id == id).map(|row| row.statement)
}

fn solution_statement(strategy: &Strategy, id: &str) -> Option<String> {
    all_solutions(strategy)
        .into_iter()
        .find(|solution| solution.id == id)
        .map(|solution| solution.statement)
}

fn slices_of(strategy: &Strategy, solution: &str) -> Vec<SliceView> {
    all_solutions(strategy)
        .into_iter()
        .find(|candidate| candidate.id == solution)
        .map(|candidate| candidate.slices)
        .unwrap_or_default()
}

/// The first screen: whichever question the chain says is next.
///
/// The order is not this screen's to choose. `facty_gate::interview` holds the
/// table and the engine decides, so the dashboard and `facty interview --next`
/// cannot disagree about what is still unstated — in particular, an outcome
/// with no measure is asked before any problem is.
pub fn start(root: &Path) -> Page {
    let stated = strategy::tree_of(root).unwrap_or_default();
    let Some(question) = chain::next_ost(&stated) else {
        return done(root);
    };
    match question.slot {
        "goal.statement" | "goal.measure" => outcome(root, question),
        "chosen.problem" => pick_problem(root),
        "solution" => solutions(root, &problem_in_play(&stated)),
        "chosen.solution" => pick_solution(root, &problem_in_play(&stated)),
        "slice.statement" | "slice.signal" => slices(root, &solution_in_play(&stated)),
        _ => problems_page(tree(root)),
    }
}

/// The problem the solution screens speak for when the chain asks for a solution: the one
/// that already carries solutions, otherwise the first one named.
fn problem_in_play(stated: &OstTree) -> String {
    stated
        .solutions
        .first()
        .map(|solution| solution.opportunity.clone())
        .or_else(|| stated.opportunities.first().map(|problem| problem.id.clone()))
        .unwrap_or_default()
}

/// The solution the slice screens speak for, by the same rule: the one the first
/// slice tests, otherwise the last solution named.
fn solution_in_play(stated: &OstTree) -> String {
    stated
        .slices
        .first()
        .map(|slice| slice.solution.clone())
        .or_else(|| stated.solutions.last().map(|solution| solution.id.clone()))
        .unwrap_or_default()
}

/// The outcome screen, asking for the one slot the chain says is open.
fn outcome(root: &Path, question: chain::Question) -> Page {
    let mut page = page(
        tree(root),
        "outcome",
        "What outcome does this project serve?".into(),
        "One sentence, in the words of the person it is for. Everything else in the tree is there because it moves this.",
    );
    page.asking = question.slot;
    page.ask = Some(question.asks);
    page
}

fn problems_page(strategy: Strategy) -> Page {
    page(
        strategy,
        "problems",
        "What is in the way?".into(),
        "One problem per line, in the words of whoever has it. Add as many as you can name; you choose which to work on next.",
    )
}

pub fn problems(root: &Path) -> Page {
    problems_page(tree(root))
}

pub fn pick_problem(root: &Path) -> Page {
    let mut page = page(
        tree(root),
        "pick-problem",
        "Which problem will you work on first?".into(),
        "You cannot work on all of them at once. Pick the one that costs the most, or the one you can learn the most from.",
    );
    if page.problems.is_empty() {
        page.wait = Some("There is no problem in the tree yet: state one first.".into());
    }
    page
}

pub fn solutions(root: &Path, problem: &str) -> Page {
    let strategy = tree(root);
    let heading = match problem_statement(&strategy, problem) {
        Some(statement) => format!("What could you do about {statement}?"),
        None => "What could you do about it?".to_string(),
    };
    let solutions = solutions_under(&strategy, problem);
    let mut page = page(
        strategy,
        "solutions",
        heading,
        "More than one, so the first idea is not the only one. A solution says what you would do and what you expect it to change.",
    );
    page.problem = Some(problem.to_string());
    page.solutions = solutions;
    page
}

pub fn pick_solution(root: &Path, problem: &str) -> Page {
    let strategy = tree(root);
    let heading = match problem_statement(&strategy, problem) {
        Some(statement) => format!("Which solution answers {statement}?"),
        None => "Which solution will you try?".to_string(),
    };
    let solutions = solutions_under(&strategy, problem);
    let mut page = page(
        strategy,
        "pick-solution",
        heading,
        "The one you would defend in a review: cheap enough to run, and wrong in a way you would notice.",
    );
    page.problem = Some(problem.to_string());
    page.solutions = solutions;
    page.wait = match page.solutions.is_empty() {
        true => Some("No solution on the table yet: name at least one first.".into()),
        false => None,
    };
    page
}

pub fn slices(root: &Path, solution: &str) -> Page {
    let strategy = tree(root);
    let heading = match solution_statement(&strategy, solution) {
        Some(statement) => format!("What would you test first for {statement}?"),
        None => "What would you test first?".to_string(),
    };
    let existing = slices_of(&strategy, solution);
    let mut page = page(
        strategy,
        "slices",
        heading,
        "The smallest thing a person can walk through and judge. It needs a measure, a threshold that could fail, and where that value is read from.",
    );
    page.solution = Some(solution.to_string());
    page.slices = existing
        .into_iter()
        .map(|slice| Row {
            id: slice.id,
            statement: slice.statement,
            note: slice.signal,
        })
        .collect();
    page
}

pub fn done(root: &Path) -> Page {
    let strategy = tree(root);
    let slices: Vec<Row> = all_solutions(&strategy)
        .into_iter()
        .flat_map(|solution| solution.slices)
        .map(|slice| Row {
            id: slice.id,
            statement: slice.statement,
            note: slice.signal,
        })
        .collect();
    let mut page = page(
        strategy,
        "done",
        "The tree is stated".into(),
        "Every screen in this product reads the same artifact: the queue, the map, the brief, the gate. Nothing here is a draft.",
    );
    page.slices = slices;
    page
}

/// The page when the checkout cannot be read at all: the interview still
/// renders, and says why there is nothing to ask about.
pub fn unavailable(problem: String) -> Page {
    Page {
        stage: "outcome",
        heading: "The interview needs a checkout".into(),
        lede: "The dashboard could not resolve the repository it renders.".into(),
        steps: Vec::new(),
        goal: None,
        problems: Vec::new(),
        solutions: Vec::new(),
        slices: Vec::new(),
        problem: None,
        solution: None,
        wait: None,
        asking: "",
        ask: None,
        unreadable: Some(problem),
    }
}
