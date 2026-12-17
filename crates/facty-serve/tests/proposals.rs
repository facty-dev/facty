//! Asking the model from the page.
//!
//! The whole path is under test here: the button posts, the queue runs the job,
//! the job asks through `facty_gate`, the tree judges, and the draft comes back
//! on the page. No network: the answer is pinned in the checkout's cache first,
//! which is the same thing an operator does by running the command line once.
//!
//! Two properties matter beyond "it renders". The tree must be untouched — a
//! proposal is a draft — and the page must offer the accept step, because a
//! proposal nobody can act on is a paragraph.

use laravel::testing::prelude::*;

fn scratch(name: &str) -> std::path::PathBuf {
    let dir = std::env::temp_dir().join(format!("facty-serve-propose-{}-{name}", std::process::id()));
    let _ = std::fs::remove_dir_all(&dir);
    std::fs::create_dir_all(&dir).expect("scratch");
    dir
}

/// A goal, a problem and a bet: the least a slice can hang from.
fn seed(dir: &std::path::Path) {
    facty_store::strategy::StrategyStore::open(dir)
        .edit(|tree| {
            tree.set_goal("a reviewer can trust a merge without reading every line", None, None)?;
            tree.add_opportunity(
                "the verdict is invisible until the diff is read",
                None,
                facty_model::ost::OpportunityStatus::Supported,
            )?;
            tree.add_solution("OPP-1", "show the verdict beside the change", None)?;
            Ok(())
        })
        .expect("seed the tree");
}

/// Pin what the model would answer, under exactly the prompt the job will build.
fn pin(dir: &std::path::Path) -> String {
    let tree = facty_store::strategy::StrategyStore::open(dir)
        .load()
        .expect("load")
        .expect("a tree");
    let bet = tree.solutions.iter().find(|s| s.id == "SOL-1").expect("the bet");
    let opportunity = tree
        .opportunities
        .iter()
        .find(|o| o.id == bet.opportunity)
        .expect("the problem");
    let prompt = facty_gate::propose::prompt(&facty_gate::slices::proposal(&tree, bet, opportunity));
    let cache = facty_gate::SenseCache::new(&dir.join(".facty/claims"));
    let answer = r#"{"slices": [
        {"statement": "a reviewer sees the verdict before the diff",
         "journey": "a reviewer opens a pull request and reads why it was judged ready",
         "measure": "reviews read before the diff",
         "threshold": "at least 1",
         "source": "reviews:ready"},
        {"statement": "",
         "journey": "",
         "measure": "",
         "threshold": "at least 1",
         "source": ""}
    ]}"#;
    cache.remember(&prompt, answer).expect("pin the answer");
    prompt
}

#[tokio::test]
async fn asking_for_slices_keeps_a_draft_and_leaves_the_tree_alone() {
    let dir = scratch("draft");
    seed(&dir);
    pin(&dir);
    let before =
        std::fs::read_to_string(facty_store::strategy::StrategyStore::open(&dir).path()).expect("read the tree");

    let app = app::testing::configure()
        .with_env("FACTY_ROOT", dir.to_str().unwrap())
        .create();

    app.post("/strategy/solutions/SOL-1/propose")
        .form(serde_json::json!({}))
        .await
        .assert_redirect();

    let draft = app::proposals::read(&dir, "SOL-1").expect("a draft is kept");
    assert_eq!(draft.judged.accepted.len(), 1, "one slice the tree would take");
    assert_eq!(draft.judged.refused.len(), 1, "and one it would not");
    assert!(!draft.judged.wrote, "a proposal never claims to have written");
    assert_eq!(draft.judged.accepted[0].source, "reviews:ready");
    assert_eq!(
        draft.judged.accepted[0].measure, "reviews read before the diff",
        "the measure comes back, so the accept form can be filled from it"
    );

    let after =
        std::fs::read_to_string(facty_store::strategy::StrategyStore::open(&dir).path()).expect("read the tree");
    assert_eq!(before, after, "asking is not writing: the tree is as it was");
}

#[tokio::test]
async fn the_page_shows_the_draft_and_offers_to_accept_a_slice() {
    let dir = scratch("show");
    seed(&dir);
    pin(&dir);
    let app = app::testing::configure()
        .with_env("FACTY_ROOT", dir.to_str().unwrap())
        .create();

    app.post("/strategy/solutions/SOL-1/propose")
        .form(serde_json::json!({}))
        .await
        .assert_redirect();

    app.get("/strategy")
        .await
        .assert_ok()
        .assert_see("What the model proposed")
        .assert_see("a reviewer sees the verdict before the diff")
        .assert_see("Add this slice")
        .assert_see("Ask the model for slices")
        // The refusal is on the page in the tree's words, because a proposal the
        // tree rejected is the most useful thing a person can read.
        .assert_see("Refused");
}

/// An unasked bet shows the button and no draft, and a failed question comes
/// back as a message rather than as a broken page.
#[tokio::test]
async fn a_question_nothing_has_answered_is_reported_not_invented() {
    let dir = scratch("miss");
    seed(&dir);
    let app = app::testing::configure()
        .with_env("FACTY_ROOT", dir.to_str().unwrap())
        .create();

    app.get("/strategy")
        .await
        .assert_ok()
        .assert_see("Ask the model for slices");

    let response = app
        .post("/strategy/solutions/SOL-1/propose")
        .form(serde_json::json!({}))
        .await;
    response.assert_redirect();
    assert!(
        app::proposals::read(&dir, "SOL-1").is_none(),
        "a question that was never answered leaves no draft"
    );
}

/// A replay is a cache read, so it is answered before the page comes back: a
/// question nothing has pinned says so, and no job is queued for a worker to
/// fail at. A live question is the one that goes to the queue, because it takes
/// as long as the provider does.
#[tokio::test]
async fn a_replay_answers_here_and_only_a_live_question_is_queued() {
    use app::jobs::propose_slices::ProposeSlices;
    use laravel::queue;

    let dir = scratch("replay-vs-live");
    seed(&dir);
    let app = app::testing::configure()
        .with_env("FACTY_ROOT", dir.to_str().unwrap())
        .create();
    // The fake lives in the application's scope, which is where a dispatch runs.
    app.scope(async || {
        let queue = queue::fake();

        app.post("/strategy/solutions/SOL-1/propose")
            .form(serde_json::json!({}))
            .await
            .assert_redirect()
            // The sentence a person reads, so a press with nothing pinned is
            // answered rather than queued.
            .assert_session_has(
                "status",
                "Nothing is pinned for SOL-1 yet, so a replay has no answer. Tick live to pay for a miss.",
            );
        queue.assert_nothing_pushed();

        app.post("/strategy/solutions/SOL-1/propose")
            .form(serde_json::json!({ "live": "1" }))
            .await
            .assert_redirect();
        queue.assert_pushed::<ProposeSlices>();
    })
    .await;
}

/// A question that fails is kept beside the draft it did not become, and the page
/// says so where the draft would appear: a button that spends a call owes an
/// answer either way, and a queue's log is not somewhere a person looks.
#[tokio::test]
async fn a_failed_question_is_shown_where_the_draft_would_be() {
    let dir = scratch("failure");
    seed(&dir);
    let app = app::testing::configure()
        .with_env("FACTY_ROOT", dir.to_str().unwrap())
        .create();

    app::proposals::write_failure(&dir, "SOL-1", "the provider refused the key (401)").expect("record it");

    app.get("/strategy")
        .await
        .assert_ok()
        .assert_see("The last question there failed")
        .assert_see("the provider refused the key (401)");

    // A later answer replaces it, so a stale failure cannot outlive the question.
    pin(&dir);
    app.post("/strategy/solutions/SOL-1/propose")
        .form(serde_json::json!({}))
        .await
        .assert_redirect();
    assert!(
        app::proposals::read_failure(&dir, "SOL-1").is_none(),
        "an answer clears the failure before it"
    );
    app.get("/strategy")
        .await
        .assert_ok()
        .assert_dont_see("The last question there failed");
}
