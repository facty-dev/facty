//! Cold start: an ontology induced from the tree alone.
//!
//! The verdict behaviour of the gate is covered by `gate_corpus.rs`, which uses
//! a pinned ontology. This file covers what induction promises on its own: it
//! is deterministic, it places this repository's source and tests, and a fresh
//! induction has no drift.
//!
//! This repository is Rust-only since the prototype UI was deleted
//! (ADR-0023), so the rule that a manifest outranks file count is tested
//! against a synthetic mixed tree instead. That rule exists because counting
//! files once gave a Rust workspace jest tokens and a mocha framework; it is
//! about any mixed tree, not about this one's current contents.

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
    // A synthetic mixed tree: a Cargo.toml beside a frontend, where the
    // frontend has at least as many files as the Rust side.
    let dir = std::env::temp_dir().join(format!("facty-mixed-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&dir);
    std::fs::create_dir_all(dir.join("src")).expect("src");
    std::fs::create_dir_all(dir.join("web")).expect("web");
    std::fs::write(
        dir.join("Cargo.toml"),
        "[package]\nname = \"mixed\"\nversion = \"0.1.0\"\n",
    )
    .expect("manifest");
    std::fs::write(dir.join("src/lib.rs"), "pub fn one() -> i32 { 1 }\n").expect("rs");
    for page in ["app", "store", "utils"] {
        std::fs::write(dir.join(format!("web/{page}.js")), "export const x = 1;\n").expect("js");
    }

    let onto = induce_ontology(&dir).expect("induce");
    let _ = std::fs::remove_dir_all(&dir);

    assert_eq!(
        onto.source.language, "rust",
        "a workspace with a Cargo.toml is a Rust project even when a larger UI sits beside it"
    );
    let tokens = &onto.tests.assertion_tokens;
    assert!(
        tokens.iter().any(|t| t == "assert!"),
        "Rust tokens survive: {tokens:?}"
    );
    // The UI's tokens survive, even though the project is judged Rust. A Rust
    // test next to a JavaScript test must not lose either vocabulary.
    assert!(
        tokens.iter().any(|t| t == "expect("),
        "the UI's tokens survive: {tokens:?}"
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
    // The only source root left is the workspace (the prototype UI that used to
    // sit beside it was deleted, ADR-0023).
    assert!(
        onto.source.path_pattern.contains("rust"),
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
