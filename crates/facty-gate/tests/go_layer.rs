//! The repository's own ontology names two source trees.
//!
//! This is stage 0 of [docs/PORT-TO-GO.md]: the gate learns Go before it can
//! judge the port that teaches it. A `.go` file is already a code path
//! (`CODE_EXTENSIONS`), so a document that names no Go tree makes the gate
//! report `unexplained-file` about a file somebody asked for. These tests hold
//! the committed document to the shape induction would find, so the gate judges
//! a Go changeset as a changeset rather than as an unknown.

use std::path::PathBuf;

use facty_gate::{Ontology, facts_from_diff, unclassified_code_paths};

fn repo_root() -> PathBuf {
    PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../..")
}

fn the_ontology() -> Ontology {
    Ontology::load(&repo_root().join(".facty/ontology.json")).expect("load the repo's ontology")
}

#[test]
fn the_document_says_what_it_knows() {
    let onto = the_ontology();
    let problems = onto.problems();
    assert!(problems.is_empty(), "{problems:?}");
    assert!(onto.knows_the_shape());
}

#[test]
fn a_go_source_file_falls_in_the_source_tree() {
    let onto = the_ontology();
    for path in ["internal/model/fact.go", "cmd/facty/main.go"] {
        assert!(
            onto.source.touches(&[path.to_string()]),
            "{path} is not source: {}",
            onto.source.path_pattern
        );
    }
    // The Rust workspace is still source: two trees, not a swap.
    assert!(
        onto.source
            .touches(&["crates/facty-gate/src/lib.rs".to_string()]),
        "{}",
        onto.source.path_pattern
    );
}

#[test]
fn a_go_test_file_falls_in_the_test_tree() {
    let onto = the_ontology();
    assert!(
        onto.tests
            .touches(&["internal/model/fact_test.go".to_string()]),
        "{:?}",
        onto.tests.extra_patterns
    );
}

#[test]
fn a_go_changeset_is_classified_rather_than_flagged() {
    let onto = the_ontology();
    let diff = "diff --git a/internal/model/fact.go b/internal/model/fact.go\n+package model\n";
    assert_eq!(
        unclassified_code_paths(diff, &onto),
        Vec::<String>::new(),
        "a Go source file must fall in a known tree"
    );
}

#[test]
fn a_go_assertion_counts_as_an_assertion() {
    let onto = the_ontology();
    let diff = "diff --git a/internal/model/fact_test.go b/internal/model/fact_test.go\n\
                +func TestIt(t *testing.T) {\n+\tt.Error(\"no\")\n+}\n";
    let facts = facts_from_diff(diff, &onto);
    let get = |p: &str| {
        facts
            .iter()
            .find(|f| f.predicate == p)
            .and_then(|f| f.values.value_num)
            .unwrap_or(0.0)
    };
    assert_eq!(get("test_files"), 1.0, "the Go test file is a test file");
    assert_eq!(
        get("assertion_calls"),
        1.0,
        "t.Error is the Go spelling of an assertion"
    );
}
