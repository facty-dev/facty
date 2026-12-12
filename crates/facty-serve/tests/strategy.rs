//! The Strategy screen: the committed tree parses, the page renders, and the
//! evidence rule shows up on the surface a person reads.

use laravel::testing::prelude::*;

fn scratch(name: &str) -> std::path::PathBuf {
    let dir = std::env::temp_dir().join(format!("facty-serve-page-{}-{name}", std::process::id()));
    let _ = std::fs::remove_dir_all(&dir);
    std::fs::create_dir_all(&dir).expect("scratch");
    dir
}

/// The committed tree is an artifact, so it has to satisfy the same checks a
/// person would run: every reference resolves, every node has an id whose
/// siblings are unique. A tree that fails them would render a screen nobody
/// could act on.
#[test]
fn the_committed_tree_parses_and_has_no_problems() {
    // The checkout this test runs in, found the way the application finds it.
    let root = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("../..");
    let tree = facty_store::strategy::StrategyStore::open(&root)
        .load()
        .expect("the committed tree parses")
        .expect("strategy/tree.json is committed");
    assert_eq!(tree.problems(), Vec::new(), "the committed tree has problems to fix");
    assert!(
        !tree.opportunities.is_empty(),
        "a tree with no opportunities says nothing about what is in the way"
    );
    assert!(
        tree.opportunities.iter().any(|o| o.parent.is_some()),
        "at least one problem should sit under another"
    );
}

/// The page must render with whatever the checkout holds, so this asserts the
/// heading and the outcome line rather than any particular node: the tree is
/// meant to change.
#[laravel::test]
async fn the_strategy_page_renders(app: Application) {
    app.get("/strategy")
        .await
        .assert_ok()
        .assert_see("Strategy")
        .assert_see("The outcome");
}

#[laravel::test]
async fn the_strategy_api_reports_whether_a_tree_exists(app: Application) {
    let response = app.get("/api/strategy").await;
    response.assert_ok();
    let body = response.json();
    assert!(
        body["present"].is_boolean(),
        "the API says whether a tree exists: {body}"
    );
}

/// The browser writes through the same edit the CLI does, against a checkout
/// the application was pointed at — so this test cannot edit the repository it
/// runs in.
#[tokio::test]
async fn a_problem_added_in_the_browser_is_written_to_the_tree() {
    let dir = scratch("browser-write");
    facty_store::strategy::StrategyStore::open(&dir)
        .edit(|tree| tree.set_goal("the maintainer trusts the merge", None, None))
        .expect("seed a goal");

    let app = app::testing::configure()
        .with_env("FACTY_ROOT", dir.to_str().unwrap())
        .create();

    app.post("/strategy/problems")
        .form(serde_json::json!({ "statement": "nobody can find the verdict later" }))
        .await
        .assert_redirect();

    let tree = facty_store::strategy::StrategyStore::open(&dir)
        .load()
        .expect("load")
        .expect("a tree");
    assert_eq!(tree.opportunities.len(), 1);
    assert_eq!(tree.opportunities[0].statement, "nobody can find the verdict later");
    assert_eq!(tree.opportunities[0].id, "OPP-1");
}

/// A form that posts something the model refuses lands back on the page with
/// the reason, and the tree is untouched.
#[tokio::test]
async fn a_bet_against_a_problem_that_does_not_exist_is_refused_and_nothing_is_written() {
    let dir = scratch("browser-refuse");
    facty_store::strategy::StrategyStore::open(&dir)
        .edit(|tree| tree.set_goal("the maintainer trusts the merge", None, None))
        .expect("seed a goal");
    let before =
        std::fs::read_to_string(facty_store::strategy::StrategyStore::open(&dir).path()).expect("read the tree");

    let app = app::testing::configure()
        .with_env("FACTY_ROOT", dir.to_str().unwrap())
        .create();

    app.post("/strategy/bets")
        .form(serde_json::json!({ "opportunity": "OPP-404", "statement": "a bet" }))
        .await
        .assert_redirect();

    let after =
        std::fs::read_to_string(facty_store::strategy::StrategyStore::open(&dir).path()).expect("read the tree");
    assert_eq!(before, after, "a refused edit must leave the tree as it was");
}

/// Reading the signal from the browser is the same call the CLI makes.
#[tokio::test]
async fn the_browser_can_read_a_signal_and_see_the_new_status() {
    let dir = scratch("browser-evaluate");
    facty_store::strategy::StrategyStore::open(&dir)
        .edit(|tree| {
            tree.set_goal("the maintainer trusts the merge", None, None)?;
            tree.add_opportunity(
                "the verdict is invisible",
                None,
                facty_model::ost::OpportunityStatus::Supported,
            )?;
            tree.add_solution("OPP-1", "keep the decision", None)?;
            tree.add_experiment(
                "SOL-1",
                "a verdict can be found again",
                None,
                facty_model::ost::PassSignal {
                    measure: "false rejections".into(),
                    threshold: facty_model::ost::Threshold::AtMost(0.0),
                    source: "json:report.json#/misses".into(),
                },
            )?;
            Ok(())
        })
        .expect("seed a slice");
    std::fs::write(dir.join("report.json"), r#"{"misses": 0}"#).expect("write the artifact");

    let app = app::testing::configure()
        .with_env("FACTY_ROOT", dir.to_str().unwrap())
        .create();

    app.post("/strategy/evaluate")
        .form(serde_json::json!({ "experiment": "EXP-1" }))
        .await
        .assert_redirect();

    let tree = facty_store::strategy::StrategyStore::open(&dir)
        .load()
        .expect("load")
        .expect("a tree");
    assert_eq!(tree.experiments[0].status, facty_model::ost::ExperimentStatus::Met);
}
