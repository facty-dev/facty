//! The inbox, end to end: a claim nobody could read, a person who settles it, and a
//! verdict that changes because of it.
//!
//! The exit is three sentences. Answering re-derives without a rebuild, the answer is a
//! fact with a source, and a declined question is visible as declined rather than
//! missing. Each has a test here, and the first is the one that matters: if answering
//! needed the index rebuilt, the loop would be too slow to use and nobody would.

use std::path::PathBuf;

use facty_gate::questions::{self, Status};
use facty_gate::{Ontology, decide};

fn scratch(name: &str) -> PathBuf {
    let dir = std::env::temp_dir().join(format!("facty-inbox-gate-{}-{name}", std::process::id()));
    let _ = std::fs::remove_dir_all(&dir);
    std::fs::create_dir_all(dir.join("evidence")).expect("scratch");
    dir
}

fn ontology() -> Ontology {
    Ontology {
        repo: "demo".into(),
        source: facty_gate::SourceTree {
            path_pattern: "src/**".into(),
            language: "rust".into(),
        },
        tests: facty_gate::TestTree {
            path_pattern: "tests/**".into(),
            framework: "cargo test".into(),
            assertion_tokens: vec!["assert!".into()],
            ..Default::default()
        },
        ..Default::default()
    }
}

/// A case whose description nobody can read without a model, so the keyless gate
/// abstains on it.
fn case(name: &str) -> PathBuf {
    let dir = scratch(name);
    std::fs::write(
        dir.join("evidence/diff.patch"),
        "diff --git a/src/lib.rs b/src/lib.rs\n\
         --- a/src/lib.rs\n\
         +++ b/src/lib.rs\n\
         @@ -1,3 +1,3 @@\n\
         \x20pub fn build() -> usize {\n\
         -    1\n\
         +    2\n\
         \x20}\n",
    )
    .expect("diff");
    std::fs::write(dir.join("evidence/title.txt"), "change build\n").expect("title");
    std::fs::write(dir.join("evidence/body.md"), "build now returns two\n").expect("body");
    dir
}

/// Without a model the description claim cannot be read, so the verdict is `unproven`
/// and the gate leaves a question behind.
#[test]
fn a_claim_nobody_could_read_becomes_a_question() {
    let case = case("raised");
    let decision = decide(&case, &ontology(), None, &[]).expect("decide");
    assert_eq!(decision.verdict, "unproven");

    let asked = questions::raised_by(&decision, "2026-12-15T06:00:00Z");
    assert_eq!(asked.len(), 1, "{asked:?}");
    assert_eq!(asked[0].claim, "description-mismatch");
    assert_eq!(asked[0].status, Status::Open);
    assert!(asked[0].wants_a_person());
    let _ = std::fs::remove_dir_all(&case);
}

/// The exit's first two sentences: the answer is a fact with a source, and the next
/// decision reads it without rebuilding anything.
#[test]
fn an_answer_settles_the_claim_without_a_rebuild() {
    let case = case("answered");
    let before = decide(&case, &ontology(), None, &[]).expect("decide");
    assert_eq!(before.verdict, "unproven");

    let question = questions::raised_by(&before, "2026-12-15T06:00:00Z")
        .into_iter()
        .next()
        .expect("a question");
    let answered = question.answered(
        true,
        "the body says build now returns two",
        "chart",
        "2026-12-15T07:00:00Z",
    );
    let fact = answered.fact().expect("an answer is a fact");
    assert_eq!(fact.source.as_deref(), Some("answered by chart"));

    // No re-index, no model call: the same case, one extra fact.
    let after = decide(&case, &ontology(), None, std::slice::from_ref(&fact)).expect("decide");
    assert_eq!(after.verdict, "ready", "the claim was settled by a person");
    assert!(
        after
            .trace
            .iter()
            .any(|line| line.contains("settled by an answer")),
        "the trace says how: {:?}",
        after.trace
    );
    let issue = after
        .issues
        .iter()
        .find(|issue| issue.claim.contains("Description"))
        .expect("the description claim is still named");
    assert_eq!(issue.outcome, "held");
    let _ = std::fs::remove_dir_all(&case);
}

/// An answer can also settle a claim against the change, which is how a person blocks
/// something the gate could not see.
#[test]
fn an_answer_against_the_change_blocks_it() {
    let case = case("against");
    let before = decide(&case, &ontology(), None, &[]).expect("decide");
    let question = questions::raised_by(&before, "2026-12-15T06:00:00Z")
        .into_iter()
        .next()
        .expect("a question");
    let fact = question
        .answered(false, "the body says nothing about build", "chart", "t1")
        .fact()
        .expect("a fact");

    let after = decide(&case, &ontology(), None, std::slice::from_ref(&fact)).expect("decide");
    assert_eq!(after.verdict, "blocked");
    assert_eq!(after.reasons, vec!["description-mismatch"]);
    let _ = std::fs::remove_dir_all(&case);
}

/// The exit's third sentence: a decline is visible as declined, and it settles nothing —
/// the verdict is still `unproven`, which is the honest answer to "nobody checked".
#[test]
fn a_declined_question_is_visible_and_settles_nothing() {
    let case = case("declined");
    let before = decide(&case, &ontology(), None, &[]).expect("decide");
    let question = questions::raised_by(&before, "2026-12-15T06:00:00Z")
        .into_iter()
        .next()
        .expect("a question")
        .declined("generated by a tool; nobody wrote it", "t1");

    assert_eq!(question.status, Status::Declined);
    assert_eq!(question.status.name(), "declined");
    assert!(question.fact().is_none());
    assert!(!question.wants_a_person());

    let after = decide(&case, &ontology(), None, &[]).expect("decide");
    assert_eq!(after.verdict, "unproven", "a decline is not evidence");
    let _ = std::fs::remove_dir_all(&case);
}
