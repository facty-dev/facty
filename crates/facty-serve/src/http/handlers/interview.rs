//! The interview's screens and the four writes behind them.
//!
//! Reads are free and always available; writes go through `strategy_actions`,
//! the same code path the CLI uses. Each answer is written through the domain
//! model, so an abandoned interview leaves a valid tree and every other screen
//! agrees with what was just said.

use laravel::prelude::*;
use laravel::routing::Params;
use laravel::view::View;

use crate::interview::{self, Page};
use crate::root;
use crate::strategy_actions as actions;

fn page(built: impl FnOnce(&std::path::Path) -> Page) -> View {
    let data = match root::configured() {
        Ok(dir) => built(&dir),
        Err(error) => interview::unavailable(error.to_string()),
    };
    view("interview", data)
}

pub async fn start() -> View {
    page(interview::start)
}

pub async fn problems() -> View {
    page(interview::problems)
}

pub async fn pick_problem() -> View {
    page(interview::pick_problem)
}

pub async fn solutions(Params(problem): Params<String>) -> View {
    page(|dir| interview::solutions(dir, &problem))
}

pub async fn pick_solution(Params(problem): Params<String>) -> View {
    page(|dir| interview::pick_solution(dir, &problem))
}

pub async fn slices(Params(solution): Params<String>) -> View {
    page(|dir| interview::slices(dir, &solution))
}

pub async fn done() -> View {
    page(interview::done)
}

#[laravel::input]
struct OutcomeForm {
    statement: Option<String>,
    measure: Option<String>,
    horizon: Option<String>,
}

#[laravel::input]
struct ProblemForm {
    statement: Option<String>,
}

#[laravel::input]
struct SolutionForm {
    problem: Option<String>,
    statement: Option<String>,
    bet: Option<String>,
}

#[laravel::input]
struct SliceForm {
    solution: Option<String>,
    statement: Option<String>,
    journey: Option<String>,
    measure: Option<String>,
    threshold: Option<String>,
    source: Option<String>,
}

#[laravel::input]
struct PickForm {
    problem: Option<String>,
    solution: Option<String>,
}

/// An empty text input means "not given", not "the empty string".
fn given(value: Option<String>) -> Option<String> {
    value.filter(|text| !text.trim().is_empty())
}

fn checkout() -> Result<std::path::PathBuf, String> {
    root::configured().map_err(|e| e.to_string())
}

pub async fn post_outcome(request: Request) -> laravel::Result<Redirect> {
    let form = request.parse::<OutcomeForm>()?;
    let outcome = checkout().and_then(|dir| {
        actions::set_goal(
            &dir,
            form.statement.as_deref().unwrap_or_default(),
            given(form.measure),
            given(form.horizon),
        )
    });
    // Back to the entry point, which asks the chain what is next: an outcome
    // that arrived without a measure must be asked for it before the problems.
    Ok(match outcome {
        Ok(_) => Redirect::to("/strategy/interview"),
        Err(error) => Redirect::to("/strategy/interview").with("error", error),
    })
}

pub async fn post_problem(request: Request) -> laravel::Result<Redirect> {
    let form = request.parse::<ProblemForm>()?;
    let said =
        checkout().and_then(|dir| actions::add_problem(&dir, form.statement.as_deref().unwrap_or_default(), None));
    Ok(match said {
        Ok(message) => Redirect::to("/strategy/interview/problems").with("status", message),
        Err(error) => Redirect::to("/strategy/interview/problems").with("error", error),
    })
}

pub async fn post_solution(request: Request) -> laravel::Result<Redirect> {
    let form = request.parse::<SolutionForm>()?;
    let problem = form.problem.clone().unwrap_or_default();
    let back = format!("/strategy/interview/solutions/{problem}");
    let said = checkout().and_then(|dir| {
        actions::add_solution(
            &dir,
            problem.trim(),
            form.statement.as_deref().unwrap_or_default(),
            given(form.bet),
        )
    });
    Ok(match said {
        Ok(message) => Redirect::to(&back).with("status", message),
        Err(error) => Redirect::to(&back).with("error", error),
    })
}

pub async fn post_slice(request: Request) -> laravel::Result<Redirect> {
    let form = request.parse::<SliceForm>()?;
    let solution = form.solution.clone().unwrap_or_default();
    let back = format!("/strategy/interview/slices/{solution}");
    let said = checkout().and_then(|dir| {
        actions::add_slice(
            &dir,
            solution.trim(),
            form.statement.as_deref().unwrap_or_default(),
            given(form.journey),
            form.threshold.as_deref().unwrap_or_default(),
            form.measure.as_deref().unwrap_or_default(),
            form.source.as_deref().unwrap_or_default(),
        )
    });
    Ok(match said {
        Ok(message) => Redirect::to(&back).with("status", message),
        Err(error) => Redirect::to(&back).with("error", error),
    })
}

/// Choosing is not an edit: the problem or solution chosen is carried in the path of
/// the next screen, so the tree stays what it is until an answer changes it.
pub async fn post_pick_problem(request: Request) -> laravel::Result<Redirect> {
    let form = request.parse::<PickForm>()?;
    let problem = form.problem.unwrap_or_default();
    Ok(match problem.trim().is_empty() {
        true => Redirect::to("/strategy/interview/pick-problem").with("error", "Pick one of the problems."),
        false => Redirect::to(&format!("/strategy/interview/solutions/{problem}")),
    })
}

pub async fn post_pick_solution(request: Request) -> laravel::Result<Redirect> {
    let form = request.parse::<PickForm>()?;
    let solution = form.solution.unwrap_or_default();
    Ok(match solution.trim().is_empty() {
        true => Redirect::to("/strategy/interview/pick-problem").with("error", "Pick one of the solutions."),
        false => Redirect::to(&format!("/strategy/interview/slices/{solution}")),
    })
}
