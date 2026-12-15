//! The inbox screen: a question a person can read, and two writes that go through the
//! same store the command line uses.

use laravel::testing::prelude::*;

fn scratch(name: &str) -> std::path::PathBuf {
    let dir = std::env::temp_dir().join(format!("facty-inbox-web-{}-{name}", std::process::id()));
    let _ = std::fs::remove_dir_all(&dir);
    std::fs::create_dir_all(&dir).expect("scratch");
    dir
}

/// Raise a question the way the gate does, so the page has something real to show.
fn raise(root: &std::path::Path) -> String {
    let store = facty_store::questions::QuestionStore::open(root);
    let question = facty_gate::questions::Question::raised("description-mismatch", "2026-12-15T06:00:00Z");
    store.raise(std::slice::from_ref(&question)).expect("raise");
    question.id
}

#[laravel::test]
async fn an_empty_inbox_says_so(_app: Application) {
    let root = scratch("empty");
    let app = app::testing::configure()
        .with_env("FACTY_ROOT", root.to_str().unwrap())
        .create();
    app.get("/inbox")
        .await
        .assert_ok()
        .assert_see("Nothing is waiting on a person");
    let _ = std::fs::remove_dir_all(&root);
}

#[laravel::test]
async fn a_question_shows_what_would_settle_it(_app: Application) {
    let root = scratch("one");
    raise(&root);
    let app = app::testing::configure()
        .with_env("FACTY_ROOT", root.to_str().unwrap())
        .create();
    app.get("/inbox")
        .await
        .assert_ok()
        .assert_see("Description matches the diff")
        .assert_see("It would take")
        .assert_see("a description that says what the diff does")
        .assert_see("What you saw");
    let _ = std::fs::remove_dir_all(&root);
}

/// Answering from the page is the same write as `facty answer`, so the queue is empty
/// afterwards and the verdict the next run reads is on disk.
#[laravel::test]
async fn answering_from_the_page_settles_the_question(_app: Application) {
    let root = scratch("answered");
    let id = raise(&root);
    let app = app::testing::configure()
        .with_env("FACTY_ROOT", root.to_str().unwrap())
        .create();
    app.post("/inbox/answer")
        .form((
            ("id", id.as_str()),
            ("held", "yes"),
            ("because", "the body lists the three files"),
            ("by", "chart"),
        ))
        .await
        .assert_redirect_to("/inbox");

    let store = facty_store::questions::QuestionStore::open(&root);
    let question = store.read(&id).expect("read back");
    assert_eq!(question.status, facty_gate::questions::Status::Answered);
    assert_eq!(
        question.answer.as_ref().map(|a| a.by.as_str()),
        Some("chart"),
        "the answer names who gave it"
    );
    assert!(
        store
            .facts()
            .expect("facts")
            .iter()
            .any(|fact| fact.predicate == "settles"),
        "the answer is a fact the next run reads"
    );
    let _ = std::fs::remove_dir_all(&root);
}

/// An answer with no name is refused, because an answer nobody signed is not evidence.
#[laravel::test]
async fn an_answer_without_a_name_is_refused(_app: Application) {
    let root = scratch("nameless");
    let id = raise(&root);
    let app = app::testing::configure()
        .with_env("FACTY_ROOT", root.to_str().unwrap())
        .create();
    app.post("/inbox/answer")
        .form((
            ("id", id.as_str()),
            ("held", "yes"),
            ("because", "the body lists the three files"),
            ("by", "  "),
        ))
        .await
        // A refusal is still a redirect: the page carries the message.
        .assert_redirect_to("/inbox");

    let store = facty_store::questions::QuestionStore::open(&root);
    assert_eq!(
        store.read(&id).expect("read back").status,
        facty_gate::questions::Status::Open,
        "the question is still waiting"
    );
    let _ = std::fs::remove_dir_all(&root);
}

/// A decline is kept as a decline, with its reason, and it is not an answer.
#[laravel::test]
async fn declining_from_the_page_keeps_the_reason(_app: Application) {
    let root = scratch("declined");
    let id = raise(&root);
    let app = app::testing::configure()
        .with_env("FACTY_ROOT", root.to_str().unwrap())
        .create();
    app.post("/inbox/decline")
        .form((
            ("id", id.as_str()),
            ("because", "the diff is generated"),
            ("by", "chart"),
        ))
        .await
        .assert_redirect_to("/inbox");

    let store = facty_store::questions::QuestionStore::open(&root);
    let question = store.read(&id).expect("read back");
    assert_eq!(question.status, facty_gate::questions::Status::Declined);
    assert!(question.declined_because.contains("generated"));
    assert!(question.fact().is_none(), "a decline settles nothing");
    let _ = std::fs::remove_dir_all(&root);
}
