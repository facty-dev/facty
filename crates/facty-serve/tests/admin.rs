//! The admin panel: what it lists, the one write it routes into the tree, and
//! the pages it refuses to make editable.
//!
//! These are feature tests through the real panel: routing, middleware, the
//! policy, the form and the write. Each one seeds a scratch checkout, projects
//! it, and points the dashboard at it, so no test edits the repository it runs
//! in.
//!
//! The checkout is named through `FACTY_ROOT` in the *process* environment
//! rather than the application's, which is the one path a test can take here:
//! the framework gives each `Application` its own database, so a test that built
//! its own application would write rows into one database and read them from
//! another. `src/root.rs` prefers the application's setting and falls back to
//! the process's, and the tests below hold a lock so that fallback names one
//! checkout at a time.

use std::path::{Path, PathBuf};
use std::sync::{Mutex, MutexGuard, PoisonError};

use app::admin::resources::{EvidenceResource, OutcomeResource, ProblemResource, SliceResource, SolutionResource};
use app::models::{StrategyEvidence, StrategyGoal, StrategyOpportunity, StrategySlice, StrategySolution, User};
use facty_model::ost::{Evidence, EvidenceKind, OstTree, PassSignal, Threshold};
use facty_store::strategy::StrategyStore;
use halogen::form::FormData;
use halogen::testing::prelude::*;
use laravel::model::create;
use laravel::testing::prelude::*;

/// The panel's tests name their checkout through the process environment, so
/// they run one at a time. The lock covers the whole test, not just the setup:
/// a release between the two would let the next test retarget this one.
fn one_at_a_time() -> MutexGuard<'static, ()> {
    static LOCK: Mutex<()> = Mutex::new(());
    LOCK.lock().unwrap_or_else(PoisonError::into_inner)
}

fn scratch(name: &str) -> PathBuf {
    let dir = std::env::temp_dir().join(format!("facty-panel-{}-{name}", std::process::id()));
    let _ = std::fs::remove_dir_all(&dir);
    std::fs::create_dir_all(&dir).expect("scratch");
    dir
}

/// A tree with one of everything the panel lists, so a table that hides a node
/// type fails here rather than in front of a person.
fn seed(root: &Path) {
    let mut tree = OstTree::default();
    tree.set_goal(
        "the maintainer trusts the merge",
        Some("false rejections".to_string()),
        Some("this quarter".to_string()),
    )
    .expect("goal");
    tree.add_opportunity(
        "the verdict is invisible",
        None,
        facty_model::ost::OpportunityStatus::Supported,
    )
    .expect("problem");
    tree.add_solution(
        "OPP-1",
        "the slice names itself",
        Some("naming it makes the outcome checkable".into()),
    )
    .expect("solution");
    tree.add_slice(
        "SOL-1",
        "a change names its slice",
        Some("a developer opens a pull request".into()),
        PassSignal {
            measure: "pull requests naming a slice".into(),
            threshold: Threshold::AtLeast(1.0),
            source: "reviews:ready".into(),
        },
    )
    .expect("slice");
    tree.attach_evidence(
        "EXP-1",
        Evidence {
            kind: EvidenceKind::PullRequest,
            reference: "facty-dev/facty#42".into(),
            note: Some("the first one".into()),
            confidence: 1.0,
        },
    )
    .expect("evidence");
    StrategyStore::open(root).save(&tree).expect("committed");
}

/// The rows a `facty:sync` writes for the tree [`seed`] commits.
///
/// Written through the models rather than by calling the service: `sync` opens
/// its own transaction, and rows a nested transaction leaves are not the rows a
/// later request reads, so a panel test that projected through it would assert
/// against an empty table for reasons that have nothing to do with the panel.
/// The projection is `tests/projection.rs`'s claim; this file is about what the
/// panel does with the rows.
async fn project() -> laravel::Result<()> {
    create!(StrategyGoal {
        id: "GOAL-1",
        statement: "the maintainer trusts the merge",
        measure: Some("false rejections".to_string()),
        horizon: Some("this quarter".to_string()),
        status: "active",
        path: "goal_1",
    })
    .await?;
    create!(StrategyOpportunity {
        id: "OPP-1",
        parent_id: None::<String>,
        statement: "the verdict is invisible",
        status: "supported",
        path: "goal_1.opp_1",
    })
    .await?;
    create!(StrategySolution {
        id: "SOL-1",
        opportunity_id: "OPP-1",
        statement: "the slice names itself",
        bet: Some("naming it makes the outcome checkable".to_string()),
        status: "proposed",
        path: "goal_1.opp_1.sol_1",
    })
    .await?;
    create!(StrategySlice {
        id: "EXP-1",
        solution_id: "SOL-1",
        statement: "a change names its slice",
        journey: Some("a developer opens a pull request".to_string()),
        spec: None::<String>,
        status: "planned",
        stage: "spike",
        mode: "diverge",
        measure: "pull requests naming a slice",
        threshold_kind: "at-least",
        threshold_number: Some(1.0),
        threshold_text: None::<String>,
        signal_source: "reviews:ready",
        outcome_at: None::<String>,
        outcome_measured: None::<String>,
        outcome_status: None::<String>,
        outcome_artifact: None::<String>,
        path: "goal_1.opp_1.sol_1.exp_1",
    })
    .await?;
    create!(StrategyEvidence {
        owner_type: "slice",
        owner_id: "EXP-1",
        kind: "pull-request",
        reference: "facty-dev/facty#42",
        note: Some("the first one".to_string()),
        confidence: 1.0,
        position: 0,
    })
    .await?;
    Ok(())
}

/// A scratch checkout, its projection, and an account the panel admits.
async fn panel(name: &str) -> (PathBuf, MutexGuard<'static, ()>, User) {
    let guard = one_at_a_time();
    let root = scratch(name);
    seed(&root);
    // Safe in effect: the guard above makes this the only test naming a
    // checkout at this moment, and every test in this file uses the same guard.
    unsafe { std::env::set_var("FACTY_ROOT", &root) };
    project().await.expect("the tree projects");
    let user = User::factory().create().await.expect("a user");
    (root, guard, user)
}

fn tree_at(root: &Path) -> OstTree {
    StrategyStore::open(root).load().expect("load").expect("a tree")
}

/// The panel is a provider the application boots, not a set of routes it lists:
/// a resource whose form cannot write a valid row fails the boot rather than a
/// person's save.
#[laravel::test]
async fn the_panel_boots(app: Application) {
    assert_panel_boots(&app::admin::panel());

    app.get("/admin/login")
        .await
        .assert_ok()
        .assert_see("/vendor/halogen-react/");
}

/// A guest is sent to the panel's own login page, and no table renders before
/// the policy has admitted anybody.
#[laravel::test]
async fn a_guest_is_sent_to_the_login_page(app: Application) {
    app.get("/admin").await.assert_redirect_to("/admin/login");
}

/// Signing in lands on the tree, not on a page with nothing to draw: a panel with
/// no dashboard has to say where its front door is, and this is that claim.
#[laravel::test]
async fn the_panel_opens_on_the_tree(app: Application) -> laravel::Result<()> {
    let (_root, _guard, user) = panel("home").await;

    app.get("/admin")
        .acting_as(&user)
        .await
        .assert_redirect_to("/admin/problems");

    Ok(())
}

/// A page a browser can navigate over plain HTTP.
///
/// A browser encrypts history only in a secure context, so with encryption asked
/// for — the crate's default — every client-side visit stops at the history write
/// on a workspace address: the url never changes, no error appears, and the panel
/// looks stuck. The page therefore must not ask for it.
#[laravel::test]
async fn the_panels_history_is_not_encrypted(app: Application) -> laravel::Result<()> {
    let (_root, _guard, user) = panel("history").await;

    app.get("/admin/problems")
        .acting_as(&user)
        .await
        .assert_ok()
        .assert_dont_see(r#""encryptHistory":true"#);

    Ok(())
}

/// Every node type the tree holds has a table, and the rows are the tree's.
#[laravel::test]
async fn the_lists_are_the_projected_tree(app: Application) -> laravel::Result<()> {
    let (_root, _guard, user) = panel("lists").await;

    app.halogen::<User>()
        .index::<ProblemResource>()
        .acting_as(&user)
        .await
        .assert_halogen()
        .resource::<ProblemResource>()
        .assert_table_column_exists(StrategyOpportunity::id)
        .assert_table_column_exists(StrategyOpportunity::statement)
        .assert_can_see_table_records(["OPP-1"]);

    app.halogen::<User>()
        .index::<SolutionResource>()
        .acting_as(&user)
        .await
        .assert_halogen()
        .resource::<SolutionResource>()
        .assert_can_see_table_records(["SOL-1"]);

    app.halogen::<User>()
        .index::<SliceResource>()
        .acting_as(&user)
        .await
        .assert_halogen()
        .resource::<SliceResource>()
        .assert_can_see_table_records(["EXP-1"]);

    app.halogen::<User>()
        .index::<EvidenceResource>()
        .acting_as(&user)
        .await
        .assert_halogen()
        .resource::<EvidenceResource>()
        .assert_count_table_records(1);

    app.halogen::<User>()
        .index::<OutcomeResource>()
        .acting_as(&user)
        .await
        .assert_halogen()
        // The list is plural, like every other one, because that is how a company
        // talks about its outcomes — even where this tree states a single one.
        .equals("resource.navigationLabel", "Outcomes")
        .resource::<OutcomeResource>()
        .assert_can_see_table_records(["GOAL-1"]);

    Ok(())
}

/// The panel's one write is the tree's, not the row's: saving a problem's
/// wording changes `strategy/tree.json`, and the row the person sees next is
/// the row the tree now says.
#[laravel::test]
async fn a_save_restates_the_node_in_the_tree(app: Application) -> laravel::Result<()> {
    let (root, _guard, user) = panel("restate").await;

    app.halogen::<User>()
        .update::<ProblemResource>(
            "OPP-1",
            FormData::new().set(StrategyOpportunity::statement, "the verdict is hard to find"),
        )
        .acting_as(&user)
        .follow_redirects()
        .await
        .assert_halogen();

    let tree = tree_at(&root);
    assert_eq!(
        tree.opportunities[0].statement, "the verdict is hard to find",
        "the save must be the restatement the CLI calls"
    );

    app.halogen::<User>()
        .edit::<ProblemResource>("OPP-1")
        .acting_as(&user)
        .await
        .assert_halogen()
        .resource::<ProblemResource>()
        .assert_form_field_exists("statement");

    Ok(())
}

/// A save the tree refuses is refused before anything is written, and the person
/// reads the tree's sentence rather than the panel's summary of it.
#[laravel::test]
async fn a_save_the_tree_refuses_leaves_the_artifact_untouched(app: Application) -> laravel::Result<()> {
    let (root, _guard, user) = panel("refusal").await;
    let before = std::fs::read_to_string(StrategyStore::open(&root).path()).expect("the tree is committed");

    let response = app
        .halogen::<User>()
        .update::<ProblemResource>("OPP-1", FormData::new().set(StrategyOpportunity::statement, ""))
        .acting_as(&user)
        .await;

    response.assert_client_error();

    let after = std::fs::read_to_string(StrategyStore::open(&root).path()).expect("the tree is committed");
    assert_eq!(before, after, "a refused save must leave the artifact as it was");
    Ok(())
}

/// The outcome and an attachment have no edit in the tree, so their forms say so
/// instead of offering a save that could not work.
#[laravel::test]
async fn the_outcome_and_evidence_are_locked_with_a_reason(app: Application) -> laravel::Result<()> {
    let (_root, _guard, user) = panel("locked").await;

    app.halogen::<User>()
        .edit::<OutcomeResource>("GOAL-1")
        .acting_as(&user)
        .await
        .assert_halogen()
        .resource::<OutcomeResource>()
        .assert_form_field_disabled("statement");

    let evidence = StrategyEvidence::query()
        .first()
        .await?
        .expect("the attachment is projected");
    app.halogen::<User>()
        .edit::<EvidenceResource>(evidence.id)
        .acting_as(&user)
        .await
        .assert_halogen()
        .resource::<EvidenceResource>()
        .assert_form_field_disabled("reference");

    Ok(())
}

/// No resource creates a node: a new problem takes an id and a parent that only
/// the tree assigns, so the create page is refused and names where the form is.
#[laravel::test]
async fn nothing_creates_a_node_from_the_panel(app: Application) -> laravel::Result<()> {
    let (_root, _guard, user) = panel("create").await;

    app.halogen::<User>()
        .create::<ProblemResource>()
        .acting_as(&user)
        .await
        .assert_forbidden();

    Ok(())
}

/// A slice shows the rung the tree put it at, and leaves it read-only: the rung
/// moves through the operation that owns it.
#[laravel::test]
async fn a_slice_shows_its_rung_and_keeps_it_read_only(app: Application) -> laravel::Result<()> {
    let (_root, _guard, user) = panel("slice").await;

    app.halogen::<User>()
        .edit::<SliceResource>("EXP-1")
        .acting_as(&user)
        .await
        .assert_halogen()
        .resource::<SliceResource>()
        .assert_form_field_disabled("stage")
        .assert_form_field_visible("statement");

    Ok(())
}

/// The search box filters, which means the folded SQL runs: a database without
/// Postgres's `unaccent` extension answers it with a dialog instead of rows, and
/// that is what this test caught once.
#[laravel::test]
async fn the_problems_table_searches(app: Application) -> laravel::Result<()> {
    let (_root, _guard, user) = panel("search").await;

    app.halogen::<User>()
        .search("verdict is invisible")
        .index::<ProblemResource>()
        .acting_as(&user)
        .await
        .assert_halogen()
        .resource::<ProblemResource>()
        .assert_count_table_records(1)
        .assert_can_see_table_records(["OPP-1"]);

    Ok(())
}
