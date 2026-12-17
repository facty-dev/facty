//! The interview as a person walks it: one screen per question, through the
//! routes the templates post to.
//!
//! The CLI test proves the spiral; this proves the screens. Every stage is a
//! URL, every answer is a POST, and the assertion at the end is the artifact —
//! because the point of asking through the domain model is that a tree the
//! interview wrote is a tree every other surface can read.

use laravel::testing::prelude::*;

fn scratch(name: &str) -> std::path::PathBuf {
    let dir = std::env::temp_dir().join(format!("facty-serve-interview-{}-{name}", std::process::id()));
    let _ = std::fs::remove_dir_all(&dir);
    std::fs::create_dir_all(dir.join(".facty")).expect("scratch");
    dir
}

/// The order of the screens is not the dashboard's to choose. An outcome stated
/// without a measure is the next thing the chain asks for, so that is the screen
/// — a fixed "goal, then problems" order would have asked for a problem and let
/// the outcome stand unmeasurable.
#[laravel::test]
async fn an_outcome_with_no_measure_is_asked_for_before_any_problem(_injected: Application) {
    let dir = scratch("measure");
    let mut tree = facty_model::ost::OstTree::default();
    tree.set_goal("a maintainer trusts the merges they did not read", None, None)
        .expect("state the outcome");
    facty_store::strategy::StrategyStore::open(&dir)
        .save(&tree)
        .expect("save the tree");

    let app = app::testing::configure()
        .with_env("FACTY_ROOT", dir.to_str().unwrap())
        .create();

    app.get("/strategy/interview")
        .await
        .assert_ok()
        .assert_see("How would you recognise that outcome?")
        .assert_see("Add the measure")
        .assert_dont_see("What is in the way?");

    // Answering it leaves the problems as the next question, which is the same
    // sequence `facty interview --next` prints.
    app.post("/strategy/interview/outcome")
        .form(serde_json::json!({
            "statement": "a maintainer trusts the merges they did not read",
            "measure": "human attention per merged pull request"
        }))
        .await
        .assert_redirect();
    app.get("/strategy/interview")
        .await
        .assert_ok()
        .assert_see("What is in the way?");
}

#[laravel::test]
async fn the_interview_walks_from_an_empty_checkout_to_a_slice(_injected: Application) {
    let dir = scratch("whole");
    let app = app::testing::configure()
        .with_env("FACTY_ROOT", dir.to_str().unwrap())
        .create();

    // 1. Nothing is stated: the first question is the outcome.
    app.get("/strategy/interview")
        .await
        .assert_ok()
        .assert_see("What outcome does this project serve?")
        .assert_see("State it");

    // 2. Answer it, and the next screen asks for the problems.
    app.post("/strategy/interview/outcome")
        .form(serde_json::json!({
            "statement": "a maintainer trusts the merges they did not read",
            "measure": "human attention per merged pull request"
        }))
        .await
        .assert_redirect();
    app.get("/strategy/interview")
        .await
        .assert_ok()
        .assert_see("What is in the way?");

    // 3. Two problems, then choose one.
    for statement in ["stating the tree is data entry", "nobody can find the verdict later"] {
        app.post("/strategy/interview/problem")
            .form(serde_json::json!({ "statement": statement }))
            .await
            .assert_redirect();
    }
    app.get("/strategy/interview/problems")
        .await
        .assert_ok()
        .assert_see("stating the tree is data entry")
        .assert_see("I have named them all");
    app.post("/strategy/interview/pick-problem")
        .form(serde_json::json!({ "problem": "OPP-1" }))
        .await
        .assert_redirect();

    // 4. The solutions screen is about the chosen problem, by name.
    app.get("/strategy/interview/solutions/OPP-1")
        .await
        .assert_ok()
        .assert_see("stating the tree is data entry")
        .assert_see("What could you do about");
    app.post("/strategy/interview/solution")
        .form(serde_json::json!({
            "problem": "OPP-1",
            "statement": "the app states the tree one node at a time",
            "bet": "typing fewer ids means stating more of the tree"
        }))
        .await
        .assert_redirect();
    app.post("/strategy/interview/pick-solution")
        .form(serde_json::json!({ "problem": "OPP-1", "solution": "SOL-1" }))
        .await
        .assert_redirect();

    // 5. The slice, with the signal that lets it fail.
    app.post("/strategy/interview/slice")
        .form(serde_json::json!({
            "solution": "SOL-1",
            "statement": "a statement can be corrected where it is shown",
            "journey": "open a problem, fix the wording, see the tree agree",
            "measure": "blocked verdicts on the pull request that lands it",
            "threshold": "at most 0",
            "source": "reviews:blocked"
        }))
        .await
        .assert_redirect();

    // 6. The summary reads the artifact back.
    app.get("/strategy/interview/done")
        .await
        .assert_ok()
        .assert_see("The tree is stated")
        .assert_see("a statement can be corrected where it is shown");

    let tree = facty_store::strategy::StrategyStore::open(&dir)
        .load()
        .expect("load")
        .expect("a tree");
    assert_eq!(tree.goal.statement, "a maintainer trusts the merges they did not read");
    assert_eq!(tree.opportunities.len(), 2);
    assert_eq!(tree.solutions[0].opportunity, "OPP-1");
    assert_eq!(tree.slices[0].solution, "SOL-1");
    assert_eq!(tree.slices[0].pass_signal.source, "reviews:blocked");
    assert!(tree.problems().is_empty(), "{:?}", tree.problems());
}
