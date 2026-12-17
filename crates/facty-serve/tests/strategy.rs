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

/// The picture is the same tree with no forms. It is drawn from a nested list,
/// so a browser with no JavaScript still shows the hierarchy.
#[laravel::test]
async fn the_tree_is_drawn_without_any_form(app: Application) {
    app.get("/strategy/map")
        .await
        .assert_ok()
        .assert_see("The outcome")
        .assert_see("The tree")
        .assert_see("map-root")
        .assert_dont_see("Add a problem")
        .assert_dont_see("Attach evidence");

    // and the working page points at it
    app.get("/strategy")
        .await
        .assert_ok()
        .assert_see("The tree as a picture");
}

/// The read-only view is the same tree with every write removed: a person sends
/// it on, and nothing in it can change the artifact.
#[laravel::test]
async fn the_read_only_view_hides_every_form(app: Application) {
    app.get("/strategy")
        .await
        .assert_ok()
        .assert_see("Add a problem")
        .assert_see("Attach evidence")
        .assert_see("Read-only view to send on");

    app.get("/strategy/brief")
        .await
        .assert_ok()
        .assert_see("Read-only view")
        .assert_dont_see("Add a problem")
        .assert_dont_see("Attach evidence")
        .assert_dont_see("Fix the wording")
        .assert_dont_see("Read the signal now");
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
async fn a_solution_against_a_problem_that_does_not_exist_is_refused_and_nothing_is_written() {
    let dir = scratch("browser-refuse");
    facty_store::strategy::StrategyStore::open(&dir)
        .edit(|tree| tree.set_goal("the maintainer trusts the merge", None, None))
        .expect("seed a goal");
    let before =
        std::fs::read_to_string(facty_store::strategy::StrategyStore::open(&dir).path()).expect("read the tree");

    let app = app::testing::configure()
        .with_env("FACTY_ROOT", dir.to_str().unwrap())
        .create();

    app.post("/strategy/solutions")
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
            tree.add_slice(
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
        .form(serde_json::json!({ "slice": "EXP-1" }))
        .await
        .assert_redirect();

    let tree = facty_store::strategy::StrategyStore::open(&dir)
        .load()
        .expect("load")
        .expect("a tree");
    assert_eq!(tree.slices[0].status, facty_model::ost::SliceStatus::Met);
}

/// Both directions of the link PRD-008 §6 asks for: a review names the slice it
/// serves, and the slice lists the reviews that named it.
#[test]
fn a_review_and_its_slice_point_at_each_other() {
    use facty_model::ost::{PassSignal, Threshold};

    let dir = scratch("two-way");
    let store = facty_store::strategy::StrategyStore::open(&dir);
    store
        .edit(|tree| {
            tree.set_goal("the maintainer trusts the merge", None, None)?;
            tree.add_opportunity(
                "the verdict is invisible",
                None,
                facty_model::ost::OpportunityStatus::Supported,
            )?;
            tree.add_solution("OPP-1", "keep the decision", None)?;
            tree.add_slice(
                "SOL-1",
                "a veto can be found after the fact",
                None,
                PassSignal {
                    measure: "false rejections".into(),
                    threshold: Threshold::AtMost(0.0),
                    source: "reviews:blocked".into(),
                },
            )?;
            Ok(())
        })
        .expect("seed");

    facty_store::review::ReviewStore::open(&dir)
        .save(
            &facty_store::review::ReviewRecord {
                repo: "facty-dev/facty".into(),
                number: 42,
                head: Some("a1b2c3d".into()),
                slice: Some("EXP-1".into()),
                at: "2026-12-11T09:14:07Z".into(),
                decision: facty_gate::Decision {
                    verdict: "ready".into(),
                    reasons: Vec::new(),
                    summary: "Ready.".into(),
                    checks: Vec::new(),
                    trace: Vec::new(),
                    calls: 0,
                    tokens: 0,
                    explanations: Vec::new(),
                },
            },
            None,
        )
        .expect("save the review");

    // From the review to the slice: the statement, not just the id.
    let card = app::reviews::card(&dir, "facty-dev-facty", 42).expect("card");
    assert_eq!(card.row.slice.as_deref(), Some("EXP-1"));
    assert_eq!(
        card.slice_statement.as_deref(),
        Some("a veto can be found after the fact")
    );

    // From the slice to the review: a link a person can follow.
    let page = app::strategy::page(&dir);
    let served = &page.opportunities[0].solutions[0].slices[0].served_by;
    assert_eq!(served.len(), 1);
    assert_eq!(served[0].number, 42);
    assert_eq!(served[0].href, "/reviews/facty-dev-facty/42");
    assert_eq!(served[0].tone, "ok");
}

/// One slice, end to end through HTTP, against a checkout the app was pointed
/// at: the page renders, and the JSON says where the slice is.
#[tokio::test]
async fn a_slice_page_says_what_happens_next() {
    use facty_model::ost::{PassSignal, Threshold};

    let dir = scratch("slice-page");
    facty_store::strategy::StrategyStore::open(&dir)
        .edit(|tree| {
            tree.set_goal("the maintainer trusts the merge", None, None)?;
            tree.add_opportunity(
                "claims without evidence",
                None,
                facty_model::ost::OpportunityStatus::Supported,
            )?;
            tree.add_solution("OPP-1", "keep the decision", Some("it will be read".into()))?;
            tree.add_slice(
                "SOL-1",
                "a veto can be found after the fact",
                Some("open a review and read why".to_string()),
                PassSignal {
                    measure: "false rejections".into(),
                    threshold: Threshold::AtMost(0.0),
                    source: "json:report.json#/misses".into(),
                },
            )?;
            Ok(())
        })
        .expect("seed");

    let app = app::testing::configure()
        .with_env("FACTY_ROOT", dir.to_str().unwrap())
        .create();

    app.get("/strategy/slices/EXP-1")
        .await
        .assert_ok()
        .assert_see("a veto can be found after the fact")
        .assert_see("What happens next")
        .assert_see("./facty strategy spec EXP-1");

    let body = app.get("/api/strategy/slices/EXP-1").await.json();
    assert_eq!(body["present"], true);
    assert_eq!(body["serves"], "claims without evidence");
    assert_eq!(body["next"][0]["command"], "./facty strategy spec EXP-1");
    assert_eq!(body["signal"]["passing"], serde_json::Value::Null);
}

#[tokio::test]
async fn an_unknown_slice_says_so_rather_than_rendering_an_empty_page() {
    let dir = scratch("slice-unknown");
    facty_store::strategy::StrategyStore::open(&dir)
        .edit(|tree| tree.set_goal("an outcome", None, None))
        .expect("seed a tree");
    let app = app::testing::configure()
        .with_env("FACTY_ROOT", dir.to_str().unwrap())
        .create();

    app.get("/strategy/slices/EXP-404")
        .await
        .assert_ok()
        .assert_see("EXP-404")
        .assert_see("not a slice");
}

/// The first step of a slice is a click, not a copy-paste: the spec is derived
/// from the tree and the ontology, with no model involved, so a button is safe.
#[tokio::test]
async fn the_spec_can_be_written_from_the_page() {
    let dir = scratch("spec-button");
    facty_store::strategy::StrategyStore::open(&dir)
        .edit(|tree| {
            tree.set_goal("the maintainer trusts the merge", None, None)?;
            tree.add_opportunity(
                "claims without evidence",
                None,
                facty_model::ost::OpportunityStatus::Supported,
            )?;
            tree.add_solution("OPP-1", "keep the decision", None)?;
            tree.add_slice(
                "SOL-1",
                "a veto can be found after the fact",
                Some("open a review and read why".to_string()),
                facty_model::ost::PassSignal {
                    measure: "false rejections".into(),
                    threshold: facty_model::ost::Threshold::AtMost(0.0),
                    source: "reviews:blocked".into(),
                },
            )?;
            Ok(())
        })
        .expect("seed a slice");
    std::fs::create_dir_all(dir.join(".facty")).unwrap();
    std::fs::write(
        dir.join(".facty/ontology.json"),
        r#"{"repo":"t","source":{"path_pattern":"crates/**","language":"rust"},
            "tests":{"path_pattern":"crates/**/tests/**","framework":"cargo test",
            "assertion_tokens":["assert!"]},"config":{"path_patterns":["*.md"]},"other":[]}"#,
    )
    .unwrap();

    let app = app::testing::configure()
        .with_env("FACTY_ROOT", dir.to_str().unwrap())
        .create();

    app.post("/strategy/slices/EXP-1/spec").await.assert_redirect();

    let spec = std::fs::read_to_string(dir.join("strategy/specs/EXP-1.md")).expect("the spec was written");
    assert!(spec.starts_with("# EXP-1 — a veto can be found after the fact"));
    assert!(spec.contains("cargo test"), "the ontology is quoted: {spec}");

    let tree = facty_store::strategy::StrategyStore::open(&dir)
        .load()
        .unwrap()
        .unwrap();
    assert_eq!(tree.slices[0].spec.as_deref(), Some("strategy/specs/EXP-1.md"));
}

/// The run form starts the loop: the route reaches the spawn, and the command
/// it starts carries the slice, the harness and the checkout. The binary is a
/// stand-in that records its arguments; nothing here runs a real loop.
#[tokio::test]
async fn starting_a_run_from_the_page_spawns_the_loop_with_the_right_arguments() {
    let dir = scratch("start-run");
    facty_store::strategy::StrategyStore::open(&dir)
        .edit(|tree| tree.set_goal("an outcome", None, None))
        .expect("seed a tree");
    std::fs::create_dir_all(dir.join(".facty")).unwrap();
    std::fs::write(
        dir.join("facty"),
        "#!/bin/sh\nprintf '%s\\n' \"$@\" > \"$PWD/argv.txt\"\n",
    )
    .unwrap_or_else(|e| panic!("write the stand-in: {e}"));
    let mut perms = std::fs::metadata(dir.join("facty")).unwrap().permissions();
    std::os::unix::fs::PermissionsExt::set_mode(&mut perms, 0o755);
    std::fs::set_permissions(dir.join("facty"), perms).unwrap();

    let app = app::testing::configure()
        .with_env("FACTY_ROOT", dir.to_str().unwrap())
        .create();

    app.post("/strategy/slices/EXP-1/run")
        .form(serde_json::json!({ "proposer": "my-harness --flag", "test": "cargo test" }))
        .await
        .assert_redirect();

    // The process is detached, so the test waits for what it wrote.
    let argv = dir.join("argv.txt");
    for _ in 0..40 {
        if argv.exists() {
            break;
        }
        std::thread::sleep(std::time::Duration::from_millis(50));
    }
    let recorded = std::fs::read_to_string(&argv).expect("the loop was started");
    let lines: Vec<&str> = recorded.lines().collect();
    assert_eq!(lines[0], "run");
    assert_eq!(lines[1], "EXP-1");
    assert!(lines.contains(&"my-harness --flag"), "{recorded}");
    assert!(lines.contains(&"cargo test"), "{recorded}");
    assert!(
        lines.contains(&dir.join(".facty/ontology.json").display().to_string().as_str()),
        "{recorded}"
    );
}

/// The ladder is edited from the slice page, and the edit lands in the tree the
/// CLI reads: one path for a browser and a terminal, as every other edit is.
#[tokio::test]
async fn the_browser_can_move_a_slice_up_the_ladder() {
    let dir = scratch("browser-stage");
    facty_store::strategy::StrategyStore::open(&dir)
        .edit(|tree| {
            tree.set_goal("the maintainer trusts the merge", None, None)?;
            tree.add_opportunity(
                "the verdict is invisible",
                None,
                facty_model::ost::OpportunityStatus::Supported,
            )?;
            tree.add_solution("OPP-1", "keep the decision", None)?;
            tree.add_slice(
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

    let app = app::testing::configure()
        .with_env("FACTY_ROOT", dir.to_str().unwrap())
        .create();

    let page = app.get("/strategy/slices/EXP-1").await;
    page.assert_ok()
        .assert_see("How far it has gone")
        .assert_see("Spike")
        // The page shows the signal read-out, so the button that changes it is
        // on the page rather than only on the tree.
        .assert_see("Read the signal now");

    app.post("/strategy/slices/EXP-1/stage")
        .form(serde_json::json!({ "slice": "EXP-1", "stage": "proof-of-concept" }))
        .await
        .assert_redirect_to("/strategy/slices/EXP-1");

    let tree = facty_store::strategy::StrategyStore::open(&dir)
        .load()
        .expect("load")
        .expect("a tree");
    assert_eq!(tree.slices[0].stage, facty_model::ost::Stage::ProofOfConcept);
    assert_eq!(tree.stage(), Some(facty_model::ost::Stage::ProofOfConcept));

    // And the page reads the new rung back in the words a person reads.
    app.get("/strategy/slices/EXP-1")
        .await
        .assert_ok()
        .assert_see("Proof of concept");
}

/// A rung nobody defined is refused, and the tree is left as it was.
#[tokio::test]
async fn an_unknown_rung_leaves_the_slice_where_it_was() {
    let dir = scratch("browser-stage-bad");
    facty_store::strategy::StrategyStore::open(&dir)
        .edit(|tree| {
            tree.set_goal("the maintainer trusts the merge", None, None)?;
            tree.add_opportunity(
                "the verdict is invisible",
                None,
                facty_model::ost::OpportunityStatus::Supported,
            )?;
            tree.add_solution("OPP-1", "keep the decision", None)?;
            tree.add_slice(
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
    let before = std::fs::read_to_string(facty_store::strategy::StrategyStore::open(&dir).path()).expect("read");

    let app = app::testing::configure()
        .with_env("FACTY_ROOT", dir.to_str().unwrap())
        .create();
    app.post("/strategy/slices/EXP-1/stage")
        .form(serde_json::json!({ "slice": "EXP-1", "stage": "production" }))
        .await
        .assert_redirect();

    let after = std::fs::read_to_string(facty_store::strategy::StrategyStore::open(&dir).path()).expect("read");
    assert_eq!(before, after, "a refused rung leaves the tree as it was");
}

/// The journey EXP-2 is on: open a problem, fix the wording, and see the tree
/// agree. The form carries the id the page is already showing, so nobody has to
/// remember that the problem in front of them is `OPP-1`. The correction changes
/// the sentence and nothing else — the id stays, because every other node and
/// every review record refers to it, and the evidence stays, because it is
/// evidence about the problem rather than about the words it was typed in.
#[tokio::test]
async fn a_problem_typed_wrong_is_corrected_where_it_is_shown() {
    let dir = scratch("browser-restate");
    facty_store::strategy::StrategyStore::open(&dir)
        .edit(|tree| {
            tree.set_goal("the maintainer trusts the merge", None, None)?;
            tree.add_opportunity(
                "the vereict is invisble",
                None,
                facty_model::ost::OpportunityStatus::Supported,
            )?;
            tree.attach_evidence(
                "OPP-1",
                facty_model::ost::Evidence {
                    kind: facty_model::ost::EvidenceKind::Incident,
                    reference: "INC-7".into(),
                    note: None,
                    confidence: 1.0,
                },
            )?;
            Ok(())
        })
        .expect("seed a problem, typed wrong");

    let app = app::testing::configure()
        .with_env("FACTY_ROOT", dir.to_str().unwrap())
        .create();

    // Open the problem: the page shows the words as they were typed, and offers
    // to fix them where they are.
    app.get("/strategy")
        .await
        .assert_ok()
        .assert_see("the vereict is invisble")
        .assert_see("Fix the wording");

    app.post("/strategy/statements")
        .form(serde_json::json!({
            "node": "OPP-1",
            "statement": "the verdict is invisible",
        }))
        .await
        .assert_redirect();

    // The tree agrees: a corrected sentence, the same node, the same evidence.
    let tree = facty_store::strategy::StrategyStore::open(&dir)
        .load()
        .expect("load")
        .expect("a tree");
    assert_eq!(tree.opportunities.len(), 1, "a correction adds no node");
    assert_eq!(tree.opportunities[0].id, "OPP-1", "the id is what everything refers to");
    assert_eq!(tree.opportunities[0].statement, "the verdict is invisible");
    assert_eq!(
        tree.opportunities[0].evidence.len(),
        1,
        "the evidence stays on the problem it was attached to"
    );

    // And the page a person reads says what the file says.
    app.get("/strategy")
        .await
        .assert_ok()
        .assert_see("the verdict is invisible")
        .assert_dont_see("the vereict is invisble");

    let body = app.get("/api/strategy").await.json();
    assert_eq!(body["opportunities"][0]["statement"], "the verdict is invisible");
}

/// A correction that cannot land leaves the artifact byte-identical: an emptied
/// sentence is not an edit, and the tree is not rewritten to say so.
#[tokio::test]
async fn a_statement_emptied_out_is_refused_and_the_tree_keeps_its_words() {
    let dir = scratch("browser-restate-empty");
    facty_store::strategy::StrategyStore::open(&dir)
        .edit(|tree| {
            tree.set_goal("the maintainer trusts the merge", None, None)?;
            tree.add_opportunity(
                "the verdict is invisible",
                None,
                facty_model::ost::OpportunityStatus::Supported,
            )?;
            Ok(())
        })
        .expect("seed a problem");
    let before = std::fs::read_to_string(facty_store::strategy::StrategyStore::open(&dir).path()).expect("read");

    let app = app::testing::configure()
        .with_env("FACTY_ROOT", dir.to_str().unwrap())
        .create();

    app.post("/strategy/statements")
        .form(serde_json::json!({ "node": "OPP-1", "statement": "   " }))
        .await
        .assert_redirect();

    let after = std::fs::read_to_string(facty_store::strategy::StrategyStore::open(&dir).path()).expect("read");
    assert_eq!(before, after, "a refused correction leaves the tree as it was");
}

/// A slice's own buttons answer on the slice's page. Sending them to the tree
/// leaves the person who pressed one on a screen the message is not about —
/// which is what the page did before this test existed.
#[tokio::test]
async fn the_slice_pages_own_buttons_answer_on_the_slice_page() {
    let dir = scratch("slice-returns");
    facty_store::strategy::StrategyStore::open(&dir)
        .edit(|tree| {
            tree.set_goal("the maintainer trusts the merge", None, None)?;
            tree.add_opportunity(
                "the verdict is invisible",
                None,
                facty_model::ost::OpportunityStatus::Supported,
            )?;
            tree.add_solution("OPP-1", "keep the decision", None)?;
            tree.add_slice(
                "SOL-1",
                "a verdict can be found again",
                Some("a maintainer opens it".into()),
                facty_model::ost::PassSignal {
                    measure: "verdicts found again".into(),
                    threshold: facty_model::ost::Threshold::AtLeast(1.0),
                    source: "json:report.json#/found".into(),
                },
            )?;
            Ok(())
        })
        .expect("seed a slice");

    let app = app::testing::configure()
        .with_env("FACTY_ROOT", dir.to_str().unwrap())
        .create();

    app.post("/strategy/slices/EXP-1/turn")
        .form(serde_json::json!({ "slice": "EXP-1" }))
        .await
        .assert_redirect_to("/strategy/slices/EXP-1");

    app.post("/strategy/slices/EXP-1/spec")
        .await
        .assert_redirect_to("/strategy/slices/EXP-1");

    // The same endpoint serves the tree, where the answer belongs on the tree.
    app.post("/strategy/evaluate")
        .form(serde_json::json!({ "slice": "EXP-1" }))
        .await
        .assert_redirect_to("/strategy");

    app.post("/strategy/evaluate")
        .form(serde_json::json!({ "slice": "EXP-1", "back": "slice" }))
        .await
        .assert_redirect_to("/strategy/slices/EXP-1");
}

/// A spec is derived, so it goes stale when the tree or the ontology moves. The
/// page that shows one offers to derive it again, next to the text it would
/// replace — otherwise the only way to refresh it is the CLI.
#[tokio::test]
async fn a_slice_with_a_spec_offers_to_derive_it_again() {
    let dir = scratch("spec-again");
    facty_store::strategy::StrategyStore::open(&dir)
        .edit(|tree| {
            tree.set_goal("the maintainer trusts the merge", None, None)?;
            tree.add_opportunity(
                "the verdict is invisible",
                None,
                facty_model::ost::OpportunityStatus::Supported,
            )?;
            tree.add_solution("OPP-1", "keep the decision", None)?;
            tree.add_slice(
                "SOL-1",
                "a verdict can be found again",
                Some("a maintainer opens it".into()),
                facty_model::ost::PassSignal {
                    measure: "verdicts found again".into(),
                    threshold: facty_model::ost::Threshold::AtLeast(1.0),
                    source: "json:report.json#/found".into(),
                },
            )?;
            Ok(())
        })
        .expect("seed a slice");
    // The derivation reads the ontology, so the checkout needs one to derive into.
    std::fs::create_dir_all(dir.join(".facty")).unwrap();
    std::fs::write(
        dir.join(".facty/ontology.json"),
        r#"{"repo":"t","source":{"path_pattern":"crates/**","language":"rust"},
            "tests":{"path_pattern":"crates/**/tests/**","framework":"cargo test",
            "assertion_tokens":["assert!"]},"config":{"path_patterns":["*.md"]},"other":[]}"#,
    )
    .unwrap();

    let app = app::testing::configure()
        .with_env("FACTY_ROOT", dir.to_str().unwrap())
        .create();

    app.get("/strategy/slices/EXP-1")
        .await
        .assert_see("Write the spec")
        .assert_dont_see("Derive it again");

    app.post("/strategy/slices/EXP-1/spec")
        .await
        .assert_redirect_to("/strategy/slices/EXP-1");

    app.get("/strategy/slices/EXP-1").await.assert_see("Derive it again");
}
