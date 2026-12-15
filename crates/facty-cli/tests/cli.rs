//! CLI smoke tests: the command surface, the bundle gate's exit codes, and
//! the acceptance command. These run the built binary, so they test what a
//! user gets, not an in-process API.

use std::path::{Path, PathBuf};
use std::process::Command;

fn repo_root() -> PathBuf {
    PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../..")
}

fn facty(args: &[&str]) -> (i32, String) {
    let output = Command::new(env!("CARGO_BIN_EXE_facty"))
        .args(args)
        .current_dir(repo_root())
        .output()
        .expect("run facty-rs");
    let mut text = String::from_utf8_lossy(&output.stdout).to_string();
    text.push_str(&String::from_utf8_lossy(&output.stderr));
    (output.status.code().unwrap_or(-1), text)
}

fn scratch(name: &str) -> PathBuf {
    let dir = std::env::temp_dir().join(format!("facty-cli-{}-{name}", std::process::id()));
    std::fs::create_dir_all(&dir).expect("scratch");
    dir
}

fn write(path: &Path, text: &str) {
    if let Some(parent) = path.parent() {
        std::fs::create_dir_all(parent).expect("parent");
    }
    std::fs::write(path, text).expect("write");
}

#[test]
fn help_lists_the_command_surface() {
    let (code, text) = facty(&["--help"]);
    assert_eq!(code, 0, "{text}");
    for cmd in [
        "verify",
        "run",
        "selftest",
        "store",
        "case",
        "target",
        "ontology",
        "author",
        "gate",
        "calibrate",
    ] {
        assert!(text.contains(cmd), "help is missing {cmd}:\n{text}");
    }
}

#[test]
fn a_signed_bundle_verifies() {
    let (code, text) = facty(&["verify", "bundles/insurance-claim-fraud"]);
    assert_eq!(code, 0, "{text}");
    assert!(text.contains("OK insurance-claim-fraud"), "{text}");
    assert!(text.contains("fingerprint"), "{text}");
    assert!(text.contains("files hashed"), "{text}");
}

#[test]
fn an_unsigned_bundle_exits_one() {
    let dir = scratch("unsigned");
    write(&dir.join("bundle.json"), "[]");
    write(
        &dir.join("manifest.json"),
        r#"{"contents":{},"id":"b","version":"2.0.0","fingerprint":"x","publicKey":"y","kind":"domain"}"#,
    );
    let (code, text) = facty(&["verify", dir.to_str().unwrap()]);
    assert_eq!(code, 1, "{text}");
    assert!(text.contains("unsigned"), "{text}");
    std::fs::remove_dir_all(&dir).ok();
}

#[test]
fn selftest_replays_every_signed_bundle() {
    let (code, text) = facty(&["selftest"]);
    assert_eq!(code, 0, "{text}");
    assert!(text.contains("SELFTEST PASS"), "{text}");
    assert_eq!(
        text.lines().filter(|l| l.starts_with("PASS ")).count(),
        7,
        "expected seven bundles:\n{text}"
    );
}

#[test]
fn the_gate_is_keyless_and_prints_json() {
    // Mechanical-only mode needs no key and no cache; the output is the
    // decision document a caller parses.
    let (code, text) = facty(&[
        "gate",
        "tests/gate-corpus/03-unparseable-diff",
        "--ontology",
        ".facty/ontologies/facty-dev-facty.corpus.json",
        "--mechanical-only",
    ]);
    assert_eq!(code, 0, "{text}");
    let decision: serde_json::Value = serde_json::from_str(&text).expect("json");
    assert_eq!(decision["verdict"], "blocked");
    assert_eq!(decision["reasons"][0], "unparseable-changeset");
    assert_eq!(decision["calls"], 0);
}

#[test]
fn cases_lists_signed_bundles() {
    let (code, text) = facty(&["cases"]);
    assert_eq!(code, 0, "{text}");
    assert!(
        text.lines()
            .any(|l| l.starts_with("bundle\tinsurance-claim-fraud\t")),
        "{text}"
    );
    assert!(text.contains("signed"), "{text}");
    assert!(
        !text.contains("UNSIGNED"),
        "every bundle is signed:\n{text}"
    );
}

/// The comment is the document rendered, so the ten sections are the comment's
/// own structure rather than a template wrapped around a verdict word.
#[test]
fn render_review_renders_the_document_it_is_given() {
    let dir = scratch("render");
    let path = dir.join("review-verdict.json");
    write(
        &path,
        r#"{"verdict":"ready",
            "summary":"Pass — no claim fired.",
            "findings":[{"fact":"diff:changeset:assertion_calls","statement":"6 assertion call(s) are added","source":"diff"}],
            "issues":[{"claim":"Tests have real assertions","outcome":"held"}],
            "analysis":[{"issue":0,"rule":"hollow-test","result":"did not fire",
                         "falsifier":"a changed test line that could fail — an assertion call or a data entry",
                         "evidence":"3 test edits, 6 asserts"}],
            "credibility":[{"source":"diff","class":"direct","corroborated":false,"discount":""}],
            "authorities":[],
            "checks":[{"rule":"hollow-test","fired":false,"detail":"3 test edits, 6 asserts","evaluated":true}],
            "order":[{"verb":"comment","target":"facty-dev/facty#51","reason":"no claim fired","licence":"pack:review-gate"},
                     {"verb":"recommend_merge","target":"facty-dev/facty#51","reason":"no claim fired","licence":"pack:review-gate"}],
            "calls":0,"tokens":0,
            "trace":["R1 examined the test files"]}"#,
    );
    let (code, text) = facty(&["render-review", path.to_str().unwrap()]);
    assert_eq!(code, 0, "{text}");
    for heading in [
        "1 Summary",
        "2 What I found",
        "3 What I had to decide",
        "4 The reasoning",
        "5 What I believed",
        "6 What came before",
        "7 The verdict",
        "8 What follows",
        "9 What it cost",
        "10 The trace",
    ] {
        assert!(text.contains(heading), "missing {heading}: {text}");
    }
    assert!(text.contains("6 assertion call(s) are added"), "{text}");
    assert!(
        text.contains("none cited"),
        "an empty section says so: {text}"
    );
    assert!(text.contains("recommend_merge"), "{text}");
    std::fs::remove_dir_all(&dir).ok();
}

#[test]
fn render_review_missing_file_exits_two() {
    let dir = scratch("render-missing");
    let path = dir.join("nope.json");
    let (code, text) = facty(&["render-review", path.to_str().unwrap()]);
    assert_eq!(code, 2, "{text}");
    assert!(text.contains("could not read"), "{text}");
    std::fs::remove_dir_all(&dir).ok();
}

fn copy_tree(from: &Path, to: &Path) {
    std::fs::create_dir_all(to).expect("mkdir");
    for entry in std::fs::read_dir(from).expect("read dir") {
        let entry = entry.expect("entry");
        let target = to.join(entry.file_name());
        if entry.path().is_dir() {
            copy_tree(&entry.path(), &target);
        } else {
            std::fs::copy(entry.path(), &target).expect("copy");
        }
    }
}

#[test]
fn keys_init_then_list_shows_the_new_fingerprint() {
    let dir = scratch("keys");
    let (code, text) = facty(&["keys", "list", "--dir", dir.to_str().unwrap()]);
    assert_eq!(code, 0, "{text}");
    assert!(text.contains("no keys"), "{text}");

    let (code, text) = facty(&[
        "keys",
        "init",
        "--name",
        "cli",
        "--dir",
        dir.to_str().unwrap(),
    ]);
    assert_eq!(code, 0, "{text}");
    assert!(text.contains("new key"), "{text}");
    let fingerprint = text
        .split_whitespace()
        .nth(2)
        .expect("fingerprint in output")
        .to_string();
    assert_eq!(fingerprint.len(), 16, "{text}");

    let (code, text) = facty(&["keys", "list", "--dir", dir.to_str().unwrap()]);
    assert_eq!(code, 0, "{text}");
    assert!(text.contains(&fingerprint), "{text}");
    assert!(text.contains("private=yes"), "{text}");
    std::fs::remove_dir_all(&dir).ok();
}

#[test]
fn a_bundle_signed_by_the_cli_verifies() {
    let dir = scratch("sign");
    let bundle = dir.join("bundle");
    copy_tree(&repo_root().join("bundles/insurance-claim-fraud"), &bundle);
    let keys = dir.join("keys");
    let (code, text) = facty(&[
        "keys",
        "init",
        "--name",
        "cli",
        "--dir",
        keys.to_str().unwrap(),
    ]);
    assert_eq!(code, 0, "{text}");

    let (code, text) = facty(&[
        "bundle",
        "sign",
        bundle.to_str().unwrap(),
        "--dir",
        keys.to_str().unwrap(),
    ]);
    assert_eq!(code, 0, "{text}");
    assert!(
        text.contains("signed insurance-claim-fraud@2.0.0"),
        "{text}"
    );

    let (code, text) = facty(&["bundle", "verify", bundle.to_str().unwrap()]);
    assert_eq!(code, 0, "{text}");
    assert!(text.contains("signature valid"), "{text}");
    std::fs::remove_dir_all(&dir).ok();
}

/// A recorded decision read back: the document, section by section. This is the
/// surface a person uses when a merge is questioned months later, so it has to
/// carry the argument and not just the verdict.
#[test]
fn explain_reads_a_blocked_decision_back_in_plain_language() {
    let dir = scratch("explain");
    let path = dir.join("decision.json");
    write(
        &path,
        r#"{"verdict":"blocked","reasons":["unexplained-file"],
            "summary":"Block — 1 claim(s) did not hold: A code file sits outside every tree the repository has.",
            "findings":[{"fact":"diff:changeset:test_files","statement":"0 test file(s) are touched","source":"diff"}],
            "issues":[{"claim":"Every changed file belongs to a known tree","outcome":"did not hold"}],
            "analysis":[{"issue":0,"rule":"unexplained-file","result":"fired",
                         "falsifier":"a path under a tree the repository knows, or a description that names the file",
                         "evidence":"src/ajax.js"}],
            "credibility":[{"source":"diff","class":"direct","corroborated":false,"discount":""}],
            "authorities":[],
            "checks":[{"rule":"unexplained-file","fired":true,"detail":"src/ajax.js","evaluated":true}],
            "order":[{"verb":"comment","target":"facty-dev/facty#51","reason":"1 claim(s) did not hold","licence":"pack:review-gate"}],
            "trace":["R5 fires (unexplained file): 1 source(s): src/ajax.js"]}"#,
    );
    let (code, text) = facty(&["explain", path.to_str().unwrap()]);
    assert_eq!(code, 0, "{text}");
    // the conclusion first
    assert!(text.contains("Block — 1 claim(s) did not hold"), "{text}");
    // then the question, the test applied, and what would settle it
    assert!(
        text.contains("Every changed file belongs to a known tree — did not hold"),
        "{text}"
    );
    assert!(
        text.contains("a path under a tree the repository knows"),
        "the falsifier is named: {text}"
    );
    // the source it believed, and the trace behind it
    assert!(text.contains("diff — direct"), "{text}");
    assert!(text.contains("R5 fires"), "{text}");
    std::fs::remove_dir_all(&dir).ok();
}

#[test]
fn adopt_induces_the_tree_and_writes_a_report() {
    let dir = scratch("adopt");
    write(&dir.join("src/app.py"), "def f():\n    return 1\n");
    write(
        &dir.join("tests/test_app.py"),
        "def test_f():\n    assert f()\n",
    );
    write(&dir.join("README.md"), "# demo\n");

    let (code, text) = facty(&["adopt", dir.to_str().unwrap()]);
    assert_eq!(code, 0, "{text}");
    assert!(text.contains("adopted"), "{text}");
    assert!(text.contains("ontology induced"), "{text}");

    let report = dir.join(".facty/adopt-report.md");
    assert!(report.exists());
    let body = std::fs::read_to_string(&report).expect("report");
    assert!(body.contains("src/**"), "{body}");
    // the induced test pattern is the naming shape here, not the directory
    assert!(body.contains("test_*.py"), "{body}");
    assert!(body.contains("auto-merge.json"), "{body}");
    // adopt never opts the repo in on its own
    assert!(!dir.join(".facty/auto-merge.json").exists());
    assert!(dir.join(".facty/ontology.json").exists());
    std::fs::remove_dir_all(&dir).ok();
}

#[test]
fn an_unported_command_says_where_it_lives() {
    let (code, text) = facty(&["sense"]);
    assert_eq!(code, 2, "{text}");
    assert!(text.contains("not ported"), "{text}");
    assert!(text.contains("facty-legacy"), "{text}");

    let (code, text) = facty(&["gate-calibrate"]);
    assert_eq!(code, 2, "{text}");
    assert!(text.contains("calibrate-prs"), "{text}");
}

/// The ontology this repository judges with is a signed pack, so a contributor
/// loads exactly what the gate uses. Seeding verifies first: an unsigned copy is
/// refused rather than written.
#[test]
fn a_signed_ontology_pack_seeds_a_checkout() {
    let dir = scratch("seed");
    let target = dir.join("ontology.json");
    let (code, text) = facty(&[
        "bundle",
        "seed",
        "bundles/ontology-facty-dev",
        "--to",
        target.to_str().unwrap(),
    ]);
    assert_eq!(code, 0, "{text}");
    assert!(text.contains("seeded"), "{text}");

    let written: serde_json::Value =
        serde_json::from_str(&std::fs::read_to_string(&target).expect("the seeded file"))
            .expect("valid JSON");
    assert_eq!(written["@type"], "Ontology");
    assert_eq!(written["repo"], "facty");
    assert!(
        written["tests"]["path_pattern"]
            .as_str()
            .unwrap_or_default()
            .contains("tests"),
        "the seeded ontology says where tests live: {written}"
    );

    // The refusal matters more than the success: a checkout must not end up
    // judging with an ontology nobody signed.
    let unsigned = scratch("seed-unsigned");
    for file in ["bundle.json", "manifest.json", "README.md"] {
        std::fs::copy(
            repo_root().join("bundles/ontology-facty-dev").join(file),
            unsigned.join(file),
        )
        .expect("copy the pack");
    }
    let (code, text) = facty(&[
        "bundle",
        "seed",
        unsigned.to_str().unwrap(),
        "--to",
        dir.join("never.json").to_str().unwrap(),
    ]);
    assert_eq!(code, 1, "{text}");
    assert!(text.contains("unsigned"), "{text}");
    assert!(
        !dir.join("never.json").exists(),
        "a refused seed writes nothing"
    );

    std::fs::remove_dir_all(&dir).ok();
    std::fs::remove_dir_all(&unsigned).ok();
}
