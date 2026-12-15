//! The gate regression corpus: six synthetic cases, one per rule path
//! (clean, hollow test, unparseable diff, claim-vs-diff, smuggled source,
//! config-only). Sensing replays from a committed cache, so this suite is
//! deterministic and keyless: a rule change that flips a verdict fails here,
//! and a prompt change misses the cache and fails loudly here too.
//!
//! The cache under `.cache-rs` is the Rust port's own — the prompts carry the
//! quote-and-corroborate ladder, so the pre-port cache cannot serve them. The
//! old `.cache` stays in place while the Python gate is still the parity
//! oracle; it goes when the Python package does.

use std::path::{Path, PathBuf};

use facty_gate::{Ontology, SenseCache, decide};

fn repo_root() -> PathBuf {
    PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../..")
}

fn cases() -> Vec<PathBuf> {
    let dir = repo_root().join("tests/gate-corpus");
    let mut cases: Vec<PathBuf> = std::fs::read_dir(&dir)
        .unwrap_or_else(|e| panic!("read {}: {e}", dir.display()))
        .filter_map(|e| e.ok().map(|e| e.path()))
        .filter(|p| p.join("evidence/diff.patch").exists() && p.join("expected.json").exists())
        .collect();
    cases.sort();
    cases
}

fn load(case: &Path, onto: &Ontology, cache: &SenseCache) -> serde_json::Value {
    let decision = decide(case, onto, Some(cache), &[])
        .unwrap_or_else(|e| panic!("decide {}: {e}", case.display()));
    serde_json::to_value(&decision).expect("serialize decision")
}

fn expect(case: &Path) -> (String, Vec<String>) {
    let text = std::fs::read_to_string(case.join("expected.json")).expect("expected.json");
    let value: serde_json::Value = serde_json::from_str(&text).expect("parse expected.json");
    let verdict = value["verdict"].as_str().expect("verdict").to_string();
    let reasons: Vec<String> = value["reasons"]
        .as_array()
        .expect("reasons")
        .iter()
        .map(|r| r.as_str().expect("reason").to_string())
        .collect();
    (verdict, reasons)
}

#[test]
fn corpus_has_six_cases() {
    assert_eq!(cases().len(), 6, "{:?}", cases());
}

#[test]
fn every_case_replays_its_frozen_verdict() {
    let onto = Ontology::load(&repo_root().join(".facty/ontologies/facty-dev-facty.corpus.json"))
        .expect("load ontology");
    let cache = SenseCache::new(&repo_root().join("tests/gate-corpus/.cache-rs"));
    let mut failures = Vec::new();
    for case in cases() {
        let (verdict, reasons) = expect(&case);
        let out = load(&case, &onto, &cache);
        let got_verdict = out["verdict"].as_str().unwrap_or("").to_string();
        let got_reasons: Vec<String> = out["reasons"]
            .as_array()
            .map(|a| {
                a.iter()
                    .map(|r| r.as_str().unwrap_or("").to_string())
                    .collect()
            })
            .unwrap_or_default();
        if got_verdict != verdict || got_reasons != reasons {
            let trace: Vec<String> = out["trace"]
                .as_array()
                .map(|a| {
                    a.iter()
                        .map(|t| t.as_str().unwrap_or("").to_string())
                        .collect()
                })
                .unwrap_or_default();
            failures.push(format!(
                "{}: expected {verdict}/{reasons:?}, got {got_verdict}/{got_reasons:?} (trace: {})",
                case.file_name().unwrap().to_string_lossy(),
                trace.join(" | ")
            ));
        }
    }
    assert!(
        failures.is_empty(),
        "gate regression:\n{}",
        failures.join("\n")
    );
}

#[test]
fn a_ready_verdict_is_as_auditable_as_a_blocked_one() {
    let onto = Ontology::load(&repo_root().join(".facty/ontologies/facty-dev-facty.corpus.json"))
        .expect("load ontology");
    let cache = SenseCache::new(&repo_root().join("tests/gate-corpus/.cache-rs"));
    let case = cases()
        .into_iter()
        .find(|c| c.ends_with("01-clean-feature"))
        .expect("clean case");
    let out = load(&case, &onto, &cache);
    assert_eq!(out["verdict"], "ready");
    let checks = out["checks"].as_array().expect("checks");
    assert!(
        checks.len() >= 3,
        "at minimum parse, exemption, hollow-test"
    );
    for check in checks {
        assert!(check["rule"].is_string(), "{check}");
        assert!(check["fired"].is_boolean(), "{check}");
        assert!(check["detail"].is_string(), "{check}");
        assert_eq!(
            check["fired"], false,
            "the clean case fires nothing: {check}"
        );
    }
}

#[test]
fn replay_is_byte_identical() {
    let onto = Ontology::load(&repo_root().join(".facty/ontologies/facty-dev-facty.corpus.json"))
        .expect("load ontology");
    let cache = SenseCache::new(&repo_root().join("tests/gate-corpus/.cache-rs"));
    for case in cases() {
        let first = load(&case, &onto, &cache);
        let second = load(&case, &onto, &cache);
        assert_eq!(
            serde_json::to_string(&first).unwrap(),
            serde_json::to_string(&second).unwrap(),
            "{} is not deterministic",
            case.display()
        );
    }
}

#[test]
fn a_cache_miss_abstains_instead_of_crashing() {
    // Production mode: no live call at merge time. A claim that is not pinned
    // means the verdict cannot be replayed, so the gate says so and the caller
    // routes it to a person.
    let onto = Ontology::load(&repo_root().join(".facty/ontologies/facty-dev-facty.corpus.json"))
        .expect("load ontology");
    let empty = std::env::temp_dir().join(format!("facty-empty-cache-{}", std::process::id()));
    std::fs::create_dir_all(&empty).expect("cache dir");
    let cache = SenseCache::new(&empty);
    let case = repo_root().join("tests/gate-corpus/04-claim-vs-diff");
    let decision = decide(&case, &onto, Some(&cache), &[]).expect("decide");
    assert_eq!(decision.verdict, "unproven");
    assert!(decision.reasons.is_empty());
    assert_eq!(decision.calls, 0);
    assert!(
        decision.trace.iter().any(|t| t.contains("not pinned")),
        "{:?}",
        decision.trace
    );
    // The abstention is a richness finding that names the claim it could not
    // read, which is what makes the verdict `unproven` rather than `ready`.
    assert!(
        decision
            .findings
            .iter()
            .any(|f| f.kind == facty_gate::judgment::Kind::Richness
                && f.claim == "description-mismatch"),
        "{:?}",
        decision.findings
    );
    std::fs::remove_dir_all(&empty).ok();
}
