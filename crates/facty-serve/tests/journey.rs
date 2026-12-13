//! One slice, walked from an empty checkout to a spec'd, measured experiment
//! through the app's own routes.
//!
//! The unit tests each prove one edit. This proves the journey: a person with
//! nothing but a browser states an outcome, adds the problem in the way, bets on
//! it, states a slice that can fail, derives its spec, and reads its signal —
//! and at every step the pages agree with the artifact. It is the app's golden
//! journey, and it is here so CI walks it on every change instead of a person
//! walking it by hand.

use laravel::testing::prelude::*;

fn scratch(name: &str) -> std::path::PathBuf {
    let dir = std::env::temp_dir().join(format!("facty-serve-journey-{}-{name}", std::process::id()));
    let _ = std::fs::remove_dir_all(&dir);
    std::fs::create_dir_all(dir.join(".facty")).expect("scratch");
    dir
}

#[tokio::test]
async fn a_slice_is_stated_specified_and_measured_through_the_app() {
    let dir = scratch("whole");
    std::fs::write(dir.join("report.json"), r#"{"misses": 0}"#).unwrap();
    let app = app::testing::configure()
        .with_env("FACTY_ROOT", dir.to_str().unwrap())
        .create();

    // 1. Nothing is stated yet, and the page offers the one thing to do.
    app.get("/strategy")
        .await
        .assert_ok()
        .assert_see("State the outcome this project serves")
        .assert_dont_see("The outcome this project serves</h1>");

    // 2. The outcome.
    app.post("/strategy/goal")
        .form(serde_json::json!({
            "statement": "a maintainer trusts the merges they did not read",
            "measure": "human attention per merged pull request"
        }))
        .await
        .assert_redirect();
    app.get("/strategy")
        .await
        .assert_see("a maintainer trusts the merges they did not read")
        .assert_see("human attention per merged pull request");

    // 3. The problem in the way, in the words of whoever has it.
    app.post("/strategy/problems")
        .form(serde_json::json!({ "statement": "stating the tree is data entry" }))
        .await
        .assert_redirect();
    app.get("/strategy")
        .await
        .assert_see("stating the tree is data entry")
        .assert_see("unproven");

    // 4. A bet against that problem.
    app.post("/strategy/bets")
        .form(serde_json::json!({
            "opportunity": "OPP-1",
            "statement": "the app states the tree one node at a time",
            "bet": "typing fewer ids means stating more of the tree"
        }))
        .await
        .assert_redirect();

    // 5. A slice that can fail, with its signal.
    app.post("/strategy/slices")
        .form(serde_json::json!({
            "solution": "SOL-1",
            "statement": "the outcome can be stated from the page that shows it",
            "journey": "open Strategy with no outcome, state it, see it at the top",
            "measure": "misses when the signal is read",
            "threshold": "at most 0",
            "source": "json:report.json#/misses"
        }))
        .await
        .assert_redirect();

    // 6. The slice page shows where it is, and the spec is the next step.
    app.get("/strategy/slices/EXP-1")
        .await
        .assert_ok()
        .assert_see("the outcome can be stated from the page that shows it")
        .assert_see("Spec written")
        .assert_see("Write down what this slice entails");

    // 7. Derive the spec from the tree and this repository's ontology.
    app.post("/strategy/slices/EXP-1/spec").await.assert_redirect();
    app.get("/strategy/slices/EXP-1")
        .await
        .assert_see("The spec")
        .assert_see("Spec written");

    // 8. Read the signal against the committed artifact.
    app.post("/strategy/evaluate")
        .form(serde_json::json!({ "experiment": "EXP-1" }))
        .await
        .assert_redirect();
    let tree = facty_store::strategy::StrategyStore::open(&dir)
        .load()
        .expect("load")
        .expect("a tree");
    let experiment = tree.experiments.iter().find(|e| e.id == "EXP-1").expect("the slice");
    assert_eq!(experiment.status.as_str(), "met", "0 misses is at most 0");

    // 9. The same tree, read-only and drawn, agrees with the writes.
    app.get("/strategy/brief")
        .await
        .assert_ok()
        .assert_see("stating the tree is data entry")
        .assert_dont_see("Add a problem");
    app.get("/strategy/map")
        .await
        .assert_ok()
        .assert_see("the outcome can be stated from the page that shows it");
}
