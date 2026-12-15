//! The review record's contract: what a gate run leaves behind, and what a
//! dashboard may believe about it.

use std::path::PathBuf;

use facty_gate::{Check, Decision};
use facty_store::StoreError;
use facty_store::review::{ReviewRecord, ReviewStore};

/// A directory of this test binary's own, emptied before each use so a re-run
/// starts clean without depending on a tempfile crate the workspace does not
/// carry.
fn scratch(name: &str) -> PathBuf {
    let dir = std::env::temp_dir().join(format!("facty-review-{}-{name}", std::process::id()));
    let _ = std::fs::remove_dir_all(&dir);
    std::fs::create_dir_all(&dir).expect("scratch");
    dir
}

fn decision(verdict: &str, reason: &str) -> Decision {
    Decision {
        verdict: verdict.into(),
        reasons: if reason.is_empty() {
            Vec::new()
        } else {
            vec![reason.into()]
        },
        summary: "Blocked.".into(),
        checks: vec![Check {
            rule: "hollow-test".into(),
            fired: true,
            detail: "test body asserts nothing".into(),
            evaluated: true,
        }],
        trace: vec!["evidence/diff.patch: 1 file".into()],
        calls: 2,
        explanations: Vec::new(),
        tokens: 4096,
        ..Default::default()
    }
}

fn record(repo: &str, number: u64, verdict: &str) -> ReviewRecord {
    ReviewRecord {
        repo: repo.into(),
        number,
        head: Some("a1b2c3".into()),
        experiment: None,
        at: "2026-12-11T09:14:07Z".into(),
        decision: decision(verdict, "hollow-test"),
    }
}

#[test]
fn a_saved_record_reads_back_byte_for_byte() {
    let store = ReviewStore::open(scratch("roundtrip"));
    let written = record("facty-dev/facty", 42, "blocked");

    store.save(&written, Some("diff --git a/x b/x\n")).unwrap();
    let read = store.read("facty-dev/facty", 42).unwrap();

    assert_eq!(read.repo, "facty-dev/facty");
    assert_eq!(read.number, 42);
    assert_eq!(read.head.as_deref(), Some("a1b2c3"));
    assert_eq!(read.at, "2026-12-11T09:14:07Z");
    assert_eq!(read.decision, written.decision);
    assert!(read.blocked());
    assert_eq!(
        store.diff("facty-dev/facty", 42).unwrap(),
        "diff --git a/x b/x\n"
    );
}

#[test]
fn two_repositories_reviewing_the_same_number_stay_apart() {
    let store = ReviewStore::open(scratch("apart"));

    store
        .save(&record("facty-dev/facty", 7, "blocked"), None)
        .unwrap();
    store.save(&record("other/repo", 7, "ready"), None).unwrap();

    assert_eq!(
        store.read("facty-dev/facty", 7).unwrap().verdict(),
        "blocked"
    );
    assert_eq!(store.read("other/repo", 7).unwrap().verdict(), "ready");
}

#[test]
fn re_reviewing_replaces_the_record_rather_than_stacking_copies() {
    let store = ReviewStore::open(scratch("replace"));

    store
        .save(&record("facty-dev/facty", 42, "blocked"), None)
        .unwrap();
    store
        .save(&record("facty-dev/facty", 42, "ready"), None)
        .unwrap();

    assert_eq!(store.list().unwrap().len(), 1);
    assert_eq!(
        store.read("facty-dev/facty", 42).unwrap().verdict(),
        "ready"
    );
}

#[test]
fn a_repository_name_that_would_escape_the_reviews_directory_is_refused() {
    let store = ReviewStore::open(scratch("escape"));

    for name in ["../../etc", "nobody", "/abs", "a//b", "a/.."] {
        let err = store.save(&record(name, 1, "ready"), None).unwrap_err();
        assert!(
            matches!(err, StoreError::InvalidId(_)),
            "{name} should be refused, got {err}"
        );
    }
}

#[test]
fn a_record_that_will_not_parse_is_an_error_not_a_missing_review() {
    let store = ReviewStore::open(scratch("parse"));
    store
        .save(&record("facty-dev/facty", 42, "ready"), None)
        .unwrap();
    let path = store.dir("facty-dev/facty", 42).join("record.json");
    std::fs::write(&path, "{\"repo\": ").unwrap();

    assert!(matches!(store.list(), Err(StoreError::Json { .. })));
}

#[test]
fn the_index_is_ordered_by_repository_then_number() {
    let store = ReviewStore::open(scratch("order"));
    for (repo, number) in [("zeta/z", 3), ("alpha/a", 9), ("alpha/a", 2), ("zeta/z", 1)] {
        store.save(&record(repo, number, "ready"), None).unwrap();
    }

    let listed: Vec<(String, u64)> = store
        .list()
        .unwrap()
        .into_iter()
        .map(|r| (r.repo, r.number))
        .collect();
    assert_eq!(
        listed,
        vec![
            ("alpha/a".to_string(), 2),
            ("alpha/a".to_string(), 9),
            ("zeta/z".to_string(), 1),
            ("zeta/z".to_string(), 3),
        ]
    );
}

#[test]
fn an_unreviewed_repository_is_empty_rather_than_absent() {
    let store = ReviewStore::open(scratch("empty"));

    assert!(store.list().unwrap().is_empty());
    assert!(!store.root().exists());
}

/// The review records as history facts: what was judged, how it came out, which paths,
/// and how old it is. The age is what a precedent is discounted for, so it travels.
#[test]
fn settled_facts_carry_paths_and_age() {
    let root = scratch("settled-facts");
    ReviewStore::open(&root)
        .save(
            &record("facty-dev/facty", 1, "blocked"),
            Some("diff --git a/src/lib.rs b/src/lib.rs\n"),
        )
        .expect("seed");
    let facts = facty_store::review::settled_facts(&root, "2027-01-20T00:00:00Z");
    let of = |predicate: &str| {
        facts
            .iter()
            .filter(|fact| fact.predicate == predicate)
            .collect::<Vec<_>>()
    };
    assert_eq!(of("settled").len(), 1);
    assert_eq!(
        of("verdict")[0].values.value_string.as_deref(),
        Some("blocked")
    );
    assert!(
        !of("touches").is_empty(),
        "the paths it was about: {facts:?}"
    );
    let age = of("age_days");
    assert_eq!(age.len(), 1, "the age is a fact: {facts:?}");
    assert!(age[0].values.value_num.unwrap_or(0.0) > 30.0);

    // The realistic case: a record a couple of days old, read today.
    let soon = facty_store::review::settled_facts(&root, "2026-12-15T06:35:00Z");
    let days = soon
        .iter()
        .find(|fact| fact.predicate == "age_days")
        .and_then(|fact| fact.values.value_num);
    // Whole days, floored: 2026-12-11T09:14 to 2026-12-15T06:35 is three days and
    // change, and a precedent three days old is three days old.
    assert_eq!(
        days,
        Some(3.0),
        "2026-12-11 to 2026-12-15 is three days: {soon:?}"
    );
    let _ = std::fs::remove_dir_all(&root);
}
