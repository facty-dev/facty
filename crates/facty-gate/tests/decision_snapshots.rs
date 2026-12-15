//! The gate's decisions are documents. Snapshot them: a change to a check
//! detail, a trace line, or the shape of the output shows up as a reviewable
//! diff instead of passing silently because the verdict happened to match.

use std::path::PathBuf;

use facty_gate::{Ontology, SenseCache, decide};

fn repo_root() -> PathBuf {
    PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../..")
}

#[test]
fn every_corpus_case_decision_matches_its_snapshot() {
    let onto = Ontology::load(&repo_root().join(".facty/ontologies/facty-dev-facty.corpus.json"))
        .expect("load ontology");
    let cache = SenseCache::new(&repo_root().join("tests/gate-corpus/.cache-rs"));
    let dir = repo_root().join("tests/gate-corpus");
    let mut cases: Vec<PathBuf> = std::fs::read_dir(&dir)
        .expect("read corpus")
        .filter_map(|e| e.ok().map(|e| e.path()))
        .filter(|p| p.join("evidence/diff.patch").exists())
        .collect();
    cases.sort();
    assert!(!cases.is_empty(), "no corpus cases found");
    for case in cases {
        let name = case.file_name().unwrap().to_string_lossy().into_owned();
        let decision = decide(&case, &onto, Some(&cache), &[]).expect("decide");
        let value = serde_json::to_value(&decision).expect("serialize");
        insta::assert_json_snapshot!(name, value);
    }
}
