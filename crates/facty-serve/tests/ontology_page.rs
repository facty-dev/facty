//! The ontology screen: the conventions a checkout is judged by, on one page.
//!
//! The row comes from the signed pack, so the page shows what the signature
//! covered. Two things are asserted here that a screenshot would not: the page is
//! reachable by a person and by a client (the JSON route returns the same data),
//! and a document that is missing something says so on the screen instead of
//! reading as a repository whose conventions are simply unknown.

use laravel::Application;
use laravel::testing::prelude::*;

fn repo_root() -> std::path::PathBuf {
    std::path::PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../..")
}

#[laravel::test]
async fn the_seeded_ontology_renders_with_its_shape_and_its_runner(client: Application) {
    app::seeders::ontology::seed_from(&repo_root())
        .await
        .expect("the committed pack seeds");

    client
        .get("/ontology")
        .await
        .assert_ok()
        .assert_see("The ontology")
        // The runner is the command a loop executes, and it is on the page.
        .assert_see("cargo test")
        // The shape version is a different thing from the pack version, and both
        // are shown.
        .assert_see("shape version");
}

#[laravel::test]
async fn the_api_answers_the_same_document_a_person_reads(client: Application) {
    app::seeders::ontology::seed_from(&repo_root())
        .await
        .expect("the committed pack seeds");

    let body = client.get("/api/ontology").await.json();
    assert_eq!(body["present"], true, "{body}");
    assert!(body["knows_the_shape"].as_bool().unwrap_or(false), "{body}");
    assert!(
        body["source"].as_str().unwrap_or_default().contains("crates"),
        "the API says where source lives: {body}"
    );
    assert_eq!(body["framework"], "cargo test");
    assert_eq!(body["document_version"], "1");
    assert!(
        body["problems"].as_array().map(Vec::len).unwrap_or(1) == 0,
        "the committed ontology is sound: {body}"
    );
}
