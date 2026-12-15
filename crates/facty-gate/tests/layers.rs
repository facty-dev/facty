//! Layers, provenance and the ratchet (ADR-0030).
//!
//! The point of these tests is the sentence the gate could not say before: *which
//! layer said this, and did anybody accept it*. A proposed layer may be reported and
//! must never judge, which is the difference between a model's reading and a
//! repository's convention.

use std::path::PathBuf;

use facty_gate::{
    From, Layer, Ontology, Provenance, SenseCache, SourceTree, Statements, Status, TestTree, decide,
};

fn repo_root() -> PathBuf {
    PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../..")
}

fn corpus() -> Ontology {
    Ontology::load(&repo_root().join(".facty/ontologies/facty-dev-facty.corpus.json"))
        .expect("load ontology")
}

fn sensed_layer(status: Status, source: &str, by: &str) -> Layer {
    Layer {
        name: "a-reading".into(),
        kind: "shape".into(),
        provenance: Provenance {
            from: From::Sensed,
            source: "pyproject.toml".into(),
            sensor: "adopt 0.1.0".into(),
            at: "2026-12-15T01:00:00Z".into(),
            by: by.into(),
        },
        status,
        statements: Statements {
            // The test tree is the lever: the case under judgement changes a test
            // file, so whether that file is a test decides what the gate can say.
            tests: Some(TestTree {
                path_pattern: source.into(),
                framework: "pytest".into(),
                assertion_tokens: vec!["assert ".into()],
                ..Default::default()
            }),
            ..Default::default()
        },
    }
}

/// The exit criterion, in one test: a proposed layer is in the artifact and absent
/// from the judgement, and ratifying it puts it in.
#[test]
fn a_proposed_layer_changes_no_verdict_and_ratifying_it_does() {
    let case = repo_root().join("tests/gate-corpus/01-clean-feature");
    let cache = SenseCache::new(&repo_root().join("tests/gate-corpus/.cache-rs"));

    let plain = corpus();
    let judged = |onto: &Ontology| {
        serde_json::to_string(&decide(&case, onto, Some(&cache), &[]).expect("decide"))
            .expect("serialise")
    };

    let mut proposed = plain.clone();
    // A layer that contradicts what is in force: if it judged, the changed test
    // file would no longer be a test, and the change would read differently.
    proposed.layers = vec![sensed_layer(Status::Proposed, "somewhere/else/**", "")];
    assert_eq!(
        judged(&plain),
        judged(&proposed),
        "a proposed layer is reported and never used"
    );

    let mut ratified = plain.clone();
    ratified.layers = vec![sensed_layer(Status::Ratified, "somewhere/else/**", "chart")];
    assert_ne!(
        judged(&plain),
        judged(&ratified),
        "once ratified the layer judges, so the verdict changes"
    );
}

/// A reading that outranks what it read is a reading nobody checked: the order is
/// base, then sensed, then stated, and a stated layer wins the same statement.
#[test]
fn a_stated_layer_wins_over_a_sensed_one_without_being_a_contradiction() {
    let mut onto = corpus();
    onto.layers = vec![
        sensed_layer(Status::Ratified, "sensed/**", "chart"),
        Layer {
            name: "a-person-said".into(),
            kind: "shape".into(),
            provenance: Provenance {
                from: From::Stated,
                source: "a pull request".into(),
                by: "chart".into(),
                ..Default::default()
            },
            status: Status::Ratified,
            statements: Statements {
                source: Some(SourceTree {
                    path_pattern: "stated/**".into(),
                    language: "python".into(),
                }),
                ..Default::default()
            },
        },
    ];
    let view = onto.resolved();
    assert_eq!(view.source.path_pattern, "stated/**");
    assert!(
        !onto
            .problems()
            .iter()
            .any(|issue| issue.detail.contains("disagree")),
        "different provenance is the order working, not a contradiction: {:?}",
        onto.problems()
    );
}

/// Two layers of the same provenance that disagree are a contradiction a person has
/// to settle, and the error names both so they can find them.
#[test]
fn two_committed_layers_that_disagree_are_an_error_naming_both() {
    let layer = |name: &str, pattern: &str| Layer {
        name: name.into(),
        kind: "shape".into(),
        provenance: Provenance {
            from: From::Stated,
            by: "chart".into(),
            ..Default::default()
        },
        status: Status::Ratified,
        statements: Statements {
            source: Some(SourceTree {
                path_pattern: pattern.into(),
                language: "python".into(),
            }),
            ..Default::default()
        },
    };
    let mut onto = corpus();
    onto.layers = vec![layer("one", "a/**"), layer("two", "b/**")];

    let problems = onto.problems();
    let contradiction = problems
        .iter()
        .find(|issue| issue.detail.contains("disagree"))
        .unwrap_or_else(|| panic!("no contradiction reported: {problems:?}"));
    assert!(
        contradiction.detail.contains("`one`"),
        "{}",
        contradiction.detail
    );
    assert!(
        contradiction.detail.contains("`two`"),
        "{}",
        contradiction.detail
    );
}

/// A retired layer stops acting and is never deleted, so an old verdict can still
/// explain itself by citing it.
#[test]
fn a_retired_layer_stops_acting() {
    let mut onto = corpus();
    let mut layer = sensed_layer(Status::Ratified, "retired/**", "chart");
    onto.layers = vec![layer.clone()];
    assert_eq!(onto.resolved().tests.path_pattern, "retired/**");

    layer.status = Status::Retired;
    onto.layers = vec![layer];
    assert_eq!(
        onto.resolved().tests.path_pattern,
        corpus().tests.path_pattern,
        "a retired layer is not applied"
    );
}

/// Where a reading came from has to be checkable, and a ratification has to name
/// somebody. Both are `problems()`, not conventions.
#[test]
fn a_sensed_layer_needs_a_source_and_a_ratifier() {
    let mut onto = corpus();
    let mut layer = sensed_layer(Status::Ratified, "somewhere/**", "chart");
    layer.provenance.source = String::new();
    layer.provenance.by = String::new();
    onto.layers = vec![layer];

    let problems = onto.problems();
    assert!(
        problems
            .iter()
            .any(|issue| issue.detail.contains("does not name the source")),
        "{problems:?}"
    );
    assert!(
        problems
            .iter()
            .any(|issue| issue.detail.contains("nobody ratified it")),
        "{problems:?}"
    );
}

/// A version 1 document has no layers, is its own resolved view, and is not a
/// problem: it was always one layer.
#[test]
fn a_version_one_document_loads_as_one_base_layer() {
    let onto = corpus();
    assert!(onto.layers.is_empty());
    assert_eq!(
        onto.resolved().source.path_pattern,
        onto.source.path_pattern
    );
    // The document has gaps of its own — priors without sources, exemptions without
    // scope — and they are not layer problems: nothing about them is layered.
    assert!(
        !onto.problems().iter().any(|issue| issue.field == "layers"),
        "a version 1 document has no layer problems: {:?}",
        onto.problems()
    );
}

/// A document whose only layer is proposed says so, rather than reading like a
/// repository with no conventions at all.
#[test]
fn a_document_with_nothing_in_force_says_so() {
    let mut onto = corpus();
    onto.layers = vec![sensed_layer(Status::Proposed, "somewhere/**", "")];
    let problems = onto.problems();
    assert!(
        problems
            .iter()
            .any(|issue| issue.detail.contains("no layer is in force")),
        "{problems:?}"
    );
}

/// The test tree is a different statement from the source tree, and a layer that
/// states one says nothing about the other.
#[test]
fn a_layer_states_only_what_it_states() {
    let onto = Layer {
        name: "tests-only".into(),
        kind: "shape".into(),
        provenance: Provenance {
            from: From::Stated,
            by: "chart".into(),
            ..Default::default()
        },
        status: Status::Ratified,
        statements: Statements {
            tests: Some(TestTree {
                path_pattern: "spec/**".into(),
                ..Default::default()
            }),
            ..Default::default()
        },
    };
    let mut document = corpus();
    let before = document.source.path_pattern.clone();
    document.layers = vec![onto];
    let view = document.resolved();
    assert_eq!(view.tests.path_pattern, "spec/**");
    assert_eq!(
        view.source.path_pattern, before,
        "a layer that says nothing about the source leaves it alone"
    );
}
