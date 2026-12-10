//! CLI smoke tests: the command surface, the bundle gate's exit codes, and
//! the acceptance command. These run the built binary, so they test what a
//! user gets, not an in-process API.

use std::path::{Path, PathBuf};
use std::process::Command;

fn repo_root() -> PathBuf {
    PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../../..")
}

fn facty(args: &[&str]) -> (i32, String) {
    let output = Command::new(env!("CARGO_BIN_EXE_facty-rs"))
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
        ".facty/ontologies/facty-dev-facty.json",
        "--mechanical-only",
    ]);
    assert_eq!(code, 0, "{text}");
    let decision: serde_json::Value = serde_json::from_str(&text).expect("json");
    assert_eq!(decision["verdict"], "blocked");
    assert_eq!(decision["reasons"][0], "unparseable-changeset");
    assert_eq!(decision["calls"], 0);
}
