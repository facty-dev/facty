//! Cold start: an ontology induced from the tree alone.
//!
//! The verdict behaviour of the gate is covered by `gate_corpus.rs`, which uses
//! a pinned ontology. This file covers what induction promises on its own: it
//! is deterministic, it places this repository's source and tests, and a fresh
//! induction has no drift.
//!
//! The repository now holds a Rust engine and a larger JavaScript UI. Induction
//! must read the Cargo.toml and call this a Rust project; counting files gave
//! it jest tokens and a mocha framework, which is why that rule exists.

use std::path::PathBuf;

use facty_gate::{drift, induce_ontology, observe};

fn repo() -> PathBuf {
    PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../../..")
}

#[test]
fn induction_is_deterministic() {
    let first = serde_json::to_string(&induce_ontology(&repo()).expect("induce")).unwrap();
    let second = serde_json::to_string(&induce_ontology(&repo()).expect("induce")).unwrap();
    assert_eq!(first, second, "induction must not vary between runs");
}

#[test]
fn a_manifest_outranks_file_count() {
    let onto = induce_ontology(&repo()).expect("induce");
    assert_eq!(
        onto.source.language, "rust",
        "a workspace with a Cargo.toml is a Rust project even when a larger UI sits beside it"
    );
    assert!(
        onto.source.path_pattern.contains("rust"),
        "{}",
        onto.source.path_pattern
    );
    assert!(
        onto.tests.assertion_tokens.iter().any(|t| t == "assert!"),
        "Rust tokens survive: {:?}",
        onto.tests.assertion_tokens
    );
    // A mixed repository keeps the other tree's tokens too.
    assert!(
        onto.tests.assertion_tokens.iter().any(|t| t == "expect("),
        "the UI's tokens survive: {:?}",
        onto.tests.assertion_tokens
    );
}

#[test]
fn the_repos_own_files_are_placed() {
    let onto = induce_ontology(&repo()).expect("induce");
    assert!(
        onto.source
            .touches(&["rust/crates/facty-gate/src/lib.rs".to_string()]),
        "{}",
        onto.source.path_pattern
    );
    assert!(
        onto.tests
            .touches(&["rust/crates/facty-gate/tests/gate_corpus.rs".to_string()]),
        "{}",
        onto.tests.path_pattern
    );
    assert!(
        onto.source.touches(&["web/src/App.tsx".to_string()]),
        "{}",
        onto.source.path_pattern
    );
}

#[test]
fn observation_sees_the_repo() {
    let observed = observe(&repo()).expect("observe");
    assert!(observed.code_files > 0);
    assert!(
        observed.test_frameworks.iter().any(|f| f == "cargo test"),
        "{:?}",
        observed.test_frameworks
    );
    assert!(
        observed
            .conventions
            .iter()
            .any(|c| c.ends_with("AGENTS.md"))
    );
    assert!(observed.has_git);
}

#[test]
fn a_fresh_induction_has_no_drift() {
    let fresh = induce_ontology(&repo()).expect("induce");
    let clean = drift(&fresh, &repo()).expect("drift");
    assert!(
        clean.unmatched_code.is_empty(),
        "{:?}",
        clean.unmatched_code
    );
    assert!(
        clean.unmatched_tests.is_empty(),
        "{:?}",
        clean.unmatched_tests
    );
    assert!(clean.new_top_level.is_empty(), "{:?}", clean.new_top_level);
}
