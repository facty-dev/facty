//! The Strategy screen, and the forms that change it.
//!
//! Reads are cheap and always available; writes go through `strategy_actions`,
//! which is the same code path the CLI uses. A failed edit redirects back with
//! the reason rather than rendering an error page: the person was in the middle
//! of something, and losing the form is the worse outcome.

use laravel::prelude::*;
use laravel::routing::Params;
use laravel::view::View;

use crate::root;
use crate::strategy::{self, Strategy};
use crate::strategy_actions as actions;

fn data() -> Strategy {
    match root::configured() {
        Ok(dir) => strategy::page(&dir),
        Err(error) => strategy::unavailable(error.to_string()),
    }
}

pub async fn show() -> View {
    view("strategy", data())
}

/// The tree as a picture: one hierarchy, drawn with nesting and borders.
pub async fn map() -> View {
    view("map", data())
}

/// The same tree with every form and draft hidden: what a person sends on
/// rather than the screen they steer with. One template, so the two cannot
/// disagree about what the tree says.
pub async fn brief() -> View {
    let mut data = data();
    data.brief = true;
    view("strategy", data)
}

pub async fn json() -> Json<Strategy> {
    Json(data())
}

/// One slice, in full: where it is in the chain and the step that advances it.
pub async fn slice(Params(id): Params<String>) -> View {
    match root::configured() {
        Ok(dir) => view("slice", crate::strategy::slice(&dir, &id)),
        Err(error) => view("slice", crate::strategy::unavailable_slice(&id, error.to_string())),
    }
}

pub async fn slice_json(Params(id): Params<String>) -> Json<crate::strategy::SlicePage> {
    let page = match root::configured() {
        Ok(dir) => crate::strategy::slice(&dir, &id),
        Err(error) => crate::strategy::unavailable_slice(&id, error.to_string()),
    };
    Json(page)
}

/// A node and everything under it, read from the projection.
///
/// The branch is one indexed Postgres query
/// ([`crate::services::strategy::subtree`]): the dashboard's own tree is a file
/// it parses whole, but a client asking about one branch should not have to load
/// every node to answer, and the answer is the vertical slice — problems, bets
/// and slices together.
pub async fn subtree_json(Params(id): Params<String>) -> laravel::Result<Json<serde_json::Value>> {
    let rows = crate::services::strategy::subtree(&id)
        .await
        .map_err(|e| laravel::abort_with(503, format!("the projection is not readable: {e}")))?;
    if rows.is_empty() {
        return Err(laravel::abort_with(
            404,
            format!("{id} is not in the projection; run facty:sync after editing the tree"),
        ));
    }
    Ok(Json(serde_json::json!({ "id": id, "nodes": rows })))
}

/// Where a write lands: back on the page that carries the form.
fn tell(message: Result<String, String>) -> Redirect {
    tell_back(message, "/strategy")
}

/// The same, for a form that lives on a page other than the tree. A run's
/// outcome and a merge's refusal are about the slice, and sending them to a
/// different screen means the person who pressed the button sees nothing.
fn tell_back(message: Result<String, String>, back: &str) -> Redirect {
    match message {
        Ok(said) => Redirect::to(back).with("status", said),
        Err(error) => Redirect::to(back).with("error", error),
    }
}

fn checkout() -> Result<std::path::PathBuf, String> {
    root::configured().map_err(|e| e.to_string())
}

/// An empty text input means "not given", not "the empty string".
fn given(value: Option<String>) -> Option<String> {
    value.filter(|text| !text.trim().is_empty())
}

#[laravel::input]
struct GoalForm {
    statement: Option<String>,
    measure: Option<String>,
    horizon: Option<String>,
}

#[laravel::input]
struct ProblemForm {
    statement: Option<String>,
    parent: Option<String>,
}

/// State the outcome from the page that shows it. Refused when one is already
/// stated: an outcome is not a comment, and rewriting it silently would move
/// every problem's ground.
pub async fn create_goal(request: Request) -> laravel::Result<Redirect> {
    let form = request.parse::<GoalForm>()?;
    let outcome = checkout().and_then(|dir| {
        actions::set_goal(
            &dir,
            form.statement.as_deref().unwrap_or_default(),
            given(form.measure),
            given(form.horizon),
        )
    });
    Ok(tell(outcome))
}

pub async fn create_problem(request: Request) -> laravel::Result<Redirect> {
    let form = request.parse::<ProblemForm>()?;
    let outcome = checkout().and_then(|dir| {
        actions::add_problem(
            &dir,
            form.statement.as_deref().unwrap_or_default(),
            given(form.parent).as_deref(),
        )
    });
    Ok(tell(outcome))
}

#[laravel::input]
struct BetForm {
    opportunity: Option<String>,
    statement: Option<String>,
    bet: Option<String>,
}

pub async fn create_bet(request: Request) -> laravel::Result<Redirect> {
    let form = request.parse::<BetForm>()?;
    let outcome = checkout().and_then(|dir| {
        actions::add_bet(
            &dir,
            form.opportunity.as_deref().unwrap_or_default(),
            form.statement.as_deref().unwrap_or_default(),
            given(form.bet),
        )
    });
    Ok(tell(outcome))
}

#[laravel::input]
struct SliceForm {
    solution: Option<String>,
    statement: Option<String>,
    journey: Option<String>,
    threshold: Option<String>,
    measure: Option<String>,
    source: Option<String>,
}

pub async fn create_slice(request: Request) -> laravel::Result<Redirect> {
    let form = request.parse::<SliceForm>()?;
    let outcome = checkout().and_then(|dir| {
        actions::add_slice(
            &dir,
            form.solution.as_deref().unwrap_or_default(),
            form.statement.as_deref().unwrap_or_default(),
            given(form.journey),
            form.threshold.as_deref().unwrap_or_default(),
            form.measure.as_deref().unwrap_or_default(),
            form.source.as_deref().unwrap_or_default(),
        )
    });
    Ok(tell(outcome))
}

#[laravel::input]
struct RestateForm {
    node: Option<String>,
    statement: Option<String>,
}

/// Correct a sentence the page already shows.
///
/// The node is a hidden field rather than something to type: the person is
/// looking at the wording, so the form knows which node it belongs to. What the
/// edit may change is the model's rule, and a refusal lands back on the page
/// with the reason, like every other refused edit.
pub async fn restate(request: Request) -> laravel::Result<Redirect> {
    let form = request.parse::<RestateForm>()?;
    let outcome = checkout().and_then(|dir| {
        actions::restate(
            &dir,
            form.node.as_deref().unwrap_or_default(),
            form.statement.as_deref().unwrap_or_default(),
        )
    });
    Ok(tell(outcome))
}

#[laravel::input]
struct EvidenceForm {
    node: Option<String>,
    kind: Option<String>,
    reference: Option<String>,
    note: Option<String>,
}

pub async fn attach_evidence(request: Request) -> laravel::Result<Redirect> {
    let form = request.parse::<EvidenceForm>()?;
    let outcome = checkout().and_then(|dir| {
        actions::attach_evidence(
            &dir,
            form.node.as_deref().unwrap_or_default(),
            form.kind.as_deref().unwrap_or_default(),
            form.reference.as_deref().unwrap_or_default(),
            given(form.note),
        )
    });
    Ok(tell(outcome))
}

/// Write the spec for one slice. No model, no spend: the tree and the
/// repository's ontology decide every word.
pub async fn derive_spec(Params(id): Params<String>) -> laravel::Result<Redirect> {
    let outcome = checkout().and_then(|dir| actions::derive_spec(&dir, &id));
    Ok(tell(outcome))
}

#[laravel::input]
struct ProposalForm {
    /// Present means this question may cost money. Absent means only a pinned
    /// answer is read, which costs nothing — the safe default for a button.
    live: Option<String>,
}

/// Ask the model for slices at one bet, from the page.
///
/// Queued rather than answered here: the client is blocking, and a request that
/// waits on a provider is a request that times out on the day it matters. The
/// draft lands in `.facty/proposals/` and the page shows it on the next read.
///
/// The switch is the same one the command line takes. Off, only an answer that
/// is already pinned replays, so a person can press the button to see what the
/// last question said without spending anything.
pub async fn propose_slices(Params(id): Params<String>, request: Request) -> laravel::Result<Redirect> {
    let form = request.parse::<ProposalForm>()?;
    let live = form.live.as_deref().is_some_and(|value| value == "1");
    let dir = match checkout() {
        Ok(dir) => dir,
        Err(error) => return Ok(tell(Err(error))),
    };
    let job = crate::jobs::propose_slices::ProposeSlices {
        root: dir.to_string_lossy().to_string(),
        solution: id.clone(),
        live,
    };
    let told = match job.dispatch().await {
        Ok(_) => format!("Asked for slices at {id}. The draft appears on this page when the queue runs it."),
        Err(error) => format!("the question was not answered: {error}"),
    };
    Ok(tell(Ok(told)))
}

#[laravel::input]
struct RunForm {
    proposer: Option<String>,
    test: Option<String>,
    /// The destination, when the operator asked the run to ship. Present means
    /// push the branch and open a pull request once the tests pass.
    remote: Option<String>,
    ship: Option<String>,
}

/// Start a run from the slice page.
///
/// The operator types the harness command, which is the same act as typing it
/// on a command line: the spend is theirs. The process is detached, so this
/// answers immediately and the outcome arrives as a run record.
pub async fn start_run(Params(id): Params<String>, request: Request) -> laravel::Result<Redirect> {
    let form = request.parse::<RunForm>()?;
    let back = format!("/strategy/slices/{id}");
    let outcome = checkout().and_then(|dir| {
        let ship = match form.ship.as_deref() {
            Some("1") => Some(form.remote.clone().unwrap_or_default()),
            _ => None,
        };
        actions::start_run(
            &dir,
            &id,
            form.proposer.as_deref().unwrap_or_default(),
            given(form.test).as_deref(),
            ship.as_deref(),
        )
    });
    Ok(tell_back(outcome, &back))
}

/// Judge the slice's pull request and merge it when the gate says ready.
pub async fn merge_slice(Params(id): Params<String>) -> laravel::Result<Redirect> {
    let back = format!("/strategy/slices/{id}");
    let outcome = checkout().and_then(|dir| actions::merge_slice(&dir, &id));
    Ok(tell_back(outcome, &back))
}

#[laravel::input]
struct EvaluateForm {
    experiment: Option<String>,
}

#[laravel::input]
struct StageForm {
    experiment: Option<String>,
    stage: Option<String>,
}

/// Move a slice up or down the ladder from the slice page.
pub async fn set_stage(request: Request) -> laravel::Result<Redirect> {
    let form = request.parse::<StageForm>()?;
    let outcome = checkout().and_then(|dir| {
        actions::set_stage(
            &dir,
            form.experiment.as_deref().unwrap_or_default(),
            form.stage.as_deref().unwrap_or_default(),
        )
    });
    Ok(tell(outcome))
}

#[laravel::input]
struct TurnForm {
    experiment: Option<String>,
}

/// Turn the loop: diverging becomes converging, and back.
pub async fn turn_mode(request: Request) -> laravel::Result<Redirect> {
    let form = request.parse::<TurnForm>()?;
    let outcome = checkout().and_then(|dir| actions::turn_mode(&dir, form.experiment.as_deref().unwrap_or_default()));
    Ok(tell(outcome))
}

pub async fn evaluate(request: Request) -> laravel::Result<Redirect> {
    let form = request.parse::<EvaluateForm>()?;
    let at = jiff::Timestamp::now().to_string();
    let outcome =
        checkout().and_then(|dir| actions::evaluate(&dir, form.experiment.as_deref().unwrap_or_default(), &at));
    Ok(tell(outcome))
}
