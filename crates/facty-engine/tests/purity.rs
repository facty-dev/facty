//! Guard tests for the verdict-path purity invariant (ADR-0003 §1,
//! PHILOSOPHY §3/§7): the engine never touches an LLM, a clock, a random
//! source, or the network, and its output is byte-identical on repeat.
//!
//! The Python suite checked this by walking the AST. In Rust the dependency
//! graph is the first half of the check — the engine crate simply must not
//! depend on anything that could reach a model or a clock — and a source scan
//! is the second half, because `std::time` and `std::net` need no dependency.

use std::path::{Path, PathBuf};

fn crate_root() -> PathBuf {
    PathBuf::from(env!("CARGO_MANIFEST_DIR"))
}

fn read(path: &Path) -> String {
    std::fs::read_to_string(path).unwrap_or_else(|e| panic!("read {}: {e}", path.display()))
}

/// Dependencies that would break the invariant if the engine ever grew them.
const FORBIDDEN_DEPS: &[&str] = &["ureq", "reqwest", "rand", "chrono", "time", "tokio"];

/// Call sites that reach outside the artifact: a clock, randomness, the
/// network, or the sensing layer.
const FORBIDDEN_CALLS: &[&str] = &[
    "SystemTime::now",
    "Instant::now",
    "std::time",
    "rand::",
    "std::net",
    "ureq::",
    "reqwest::",
    "facty_gate",
    "facty-sense",
];

#[test]
fn the_engine_does_not_depend_on_a_model_clock_or_network() {
    let manifest = read(&crate_root().join("Cargo.toml"));
    let mut in_deps = false;
    for line in manifest.lines() {
        let line = line.trim();
        if line.starts_with('[') {
            in_deps = line == "[dependencies]" || line == "[dev-dependencies]";
            continue;
        }
        if !in_deps || line.is_empty() || line.starts_with('#') {
            continue;
        }
        let name = line.split(['=', ' ']).next().unwrap_or("");
        assert!(
            !FORBIDDEN_DEPS.contains(&name),
            "facty-engine depends on {name}: the verdict path must stay pure"
        );
    }
}

#[test]
fn engine_sources_reach_for_no_clock_random_network_or_sensor() {
    let src = crate_root().join("src");
    let mut checked = 0;
    for entry in std::fs::read_dir(&src).expect("read src") {
        let path = entry.expect("dir entry").path();
        if path.extension().and_then(|e| e.to_str()) != Some("rs") {
            continue;
        }
        let text = read(&path);
        for needle in FORBIDDEN_CALLS {
            // a doc comment may name the rule; code may not call it
            for (n, line) in text.lines().enumerate() {
                let code = line.split("//").next().unwrap_or("");
                assert!(
                    !code.contains(needle),
                    "{}:{} calls {needle} — the verdict path must stay pure",
                    path.file_name().unwrap().to_string_lossy(),
                    n + 1
                );
            }
        }
        checked += 1;
    }
    assert!(
        checked >= 1,
        "expected at least the engine module, found {checked}"
    );
}

#[test]
fn a_pack_replays_to_the_same_bytes_twice() {
    // Build the same pack from the same documents twice and compare the run:
    // no clock, no map ordering, no hashing randomness in the output.
    let docs: serde_json::Value = serde_json::from_str(
        r#"[
          {"@type":"Rule","id":"r1","version":"1","pack":"p",
           "when":[{"@type":"Condition","subject":"claim:1","predicate":"amount","valueNum":5000}],
           "then":[{"@type":"Action","op":"conclude","hypotheses":["h1"]}],"salience":10},
          {"@type":"Hypothesis","id":"h1","statement":"the claim is covered","status":"open"}
        ]"#,
    )
    .expect("docs");
    let docs: Vec<serde_json::Value> = docs.as_array().cloned().unwrap_or_default();
    let mut runs = Vec::new();
    for _ in 0..2 {
        let mut facts: std::collections::BTreeMap<String, facty_model::Fact> = Default::default();
        let fact: facty_model::Fact = serde_json::from_str(
            r#"{"id":"f1","type":"Fact","subject":"claim:1","predicate":"amount","value":5000,"confidence":1.0,"source":"test","observedAt":"2026-01-01T00:00:00Z"}"#,
        )
        .expect("fact");
        facts.insert(fact.id.clone(), fact);
        let pack = facty_engine::Pack::from_docs(&docs).expect("pack");
        let state = facty_engine::State {
            facts,
            ..Default::default()
        };
        let mut state = state;
        let result = facty_engine::run_phase(&pack, &mut state, "case", "1");
        // Debug rather than JSON: RunResult has no Serialize impl, and the
        // point is repeatability, not a wire format.
        runs.push(format!("{result:?}"));
    }
    assert_eq!(runs[0], runs[1], "the engine is not deterministic");
}
