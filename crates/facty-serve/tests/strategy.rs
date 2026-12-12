//! The Strategy screen: the committed tree parses, the page renders, and the
//! evidence rule shows up on the surface a person reads.

use laravel::testing::prelude::*;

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
