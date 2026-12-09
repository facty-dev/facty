//! End-to-end case lifecycle over the git store: create a case from a signed
//! bundle, add evidence, run, and prove the verdict is committed and replays
//! byte-identically. A tampered bundle must be refused before anything is
//! written.

use std::fs;
use std::path::{Path, PathBuf};
use std::process::{Command, Output};

fn run(bin: &str, args: &[&str]) -> Output {
    Command::new(bin)
        .args(args)
        .env("GIT_CONFIG_GLOBAL", "/dev/null")
        .env("GIT_CONFIG_SYSTEM", "/dev/null")
        .output()
        .expect("run facty-rs")
}

fn ok(bin: &str, args: &[&str]) -> String {
    let out = run(bin, args);
    assert!(
        out.status.success(),
        "command failed: {args:?}\nstdout: {}\nstderr: {}",
        String::from_utf8_lossy(&out.stdout),
        String::from_utf8_lossy(&out.stderr)
    );
    String::from_utf8_lossy(&out.stdout).into_owned()
}

fn copy_dir(from: &Path, to: &Path) {
    fs::create_dir_all(to).unwrap();
    for entry in fs::read_dir(from).unwrap() {
        let entry = entry.unwrap();
        let target = to.join(entry.file_name());
        if entry.path().is_dir() {
            copy_dir(&entry.path(), &target);
        } else {
            fs::copy(entry.path(), target).unwrap();
        }
    }
}

#[test]
fn case_lifecycle_commits_and_replays() {
    let bin = env!("CARGO_BIN_EXE_facty-rs");
    let bundles = PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../../../bundles");
    let store = std::env::temp_dir().join(format!("facty-case-it-{}", std::process::id()));
    let _ = fs::remove_dir_all(&store);
    let store_arg = store.to_str().unwrap().to_string();

    ok(bin, &["store", "init", &store_arg]);
    let bundle = bundles.join("small-business-contract-claim");
    ok(
        bin,
        &[
            "case",
            "create",
            "assembly-unpaid-invoice",
            "--bundle",
            bundle.to_str().unwrap(),
            "--store",
            &store_arg,
        ],
    );
    let facts = bundle.join("fixtures/facts-initial.json");
    ok(
        bin,
        &[
            "case",
            "add-facts",
            "assembly-unpaid-invoice",
            "--facts",
            facts.to_str().unwrap(),
            "--store",
            &store_arg,
        ],
    );

    let stdout = ok(
        bin,
        &[
            "case",
            "run",
            "assembly-unpaid-invoice",
            "--store",
            &store_arg,
        ],
    );
    let verdict: serde_json::Value = serde_json::from_str(&stdout).unwrap();
    assert_eq!(verdict["@type"], "Verdict");
    assert_eq!(verdict["winner"], "H1");
    assert_eq!(verdict["ranking"][0]["score"], 0.75);
    assert_eq!(verdict["recommendedTest"], "q-written-complaint");

    let case_dir = store
        .join(".facty/worktrees/assembly-unpaid-invoice")
        .join("cases/assembly-unpaid-invoice");
    let first = fs::read(case_dir.join("verdicts/1.json")).unwrap();
    assert!(String::from_utf8_lossy(&first).contains("\"winner\": \"H1\""));

    // Replay: same case, same phase → byte-identical verdict.
    ok(
        bin,
        &[
            "case",
            "run",
            "assembly-unpaid-invoice",
            "--store",
            &store_arg,
        ],
    );
    let second = fs::read(case_dir.join("verdicts/1.json")).unwrap();
    assert_eq!(first, second, "verdict replay must be byte-identical");

    // The verdict is committed on the case branch, not just on disk.
    let shown = Command::new("git")
        .args([
            "-C",
            &store_arg,
            "show",
            "case/assembly-unpaid-invoice:cases/assembly-unpaid-invoice/verdicts/1.json",
        ])
        .env("GIT_CONFIG_GLOBAL", "/dev/null")
        .env("GIT_CONFIG_SYSTEM", "/dev/null")
        .output()
        .unwrap();
    assert!(shown.status.success());
    assert_eq!(shown.stdout, first);

    // Facts on disk carry the artifact tag and the derived conclusions.
    let facts_json = fs::read_to_string(case_dir.join("facts.json")).unwrap();
    assert!(facts_json.contains("\"@type\": \"Fact\""));
    for derived in ["d1", "d2", "d3", "d4"] {
        assert!(
            facts_json.contains(&format!("\"id\": \"{derived}\"")),
            "missing derived fact {derived}"
        );
    }

    // Case listing sees the branch.
    let listed = ok(bin, &["case", "list", "--store", &store_arg]);
    assert!(listed.contains("assembly-unpaid-invoice"));

    // A tampered bundle is refused before anything is written.
    let tampered = std::env::temp_dir().join(format!("facty-tampered-{}", std::process::id()));
    let _ = fs::remove_dir_all(&tampered);
    copy_dir(&bundle, &tampered);
    let mut bundle_text = fs::read_to_string(tampered.join("bundle.json")).unwrap();
    bundle_text.push('\n');
    fs::write(tampered.join("bundle.json"), bundle_text).unwrap();
    let refused = run(
        bin,
        &[
            "case",
            "create",
            "tampered-case",
            "--bundle",
            tampered.to_str().unwrap(),
            "--store",
            &store_arg,
        ],
    );
    assert!(!refused.status.success(), "tampered bundle must be refused");
    let stderr = String::from_utf8_lossy(&refused.stderr);
    assert!(
        stderr.contains("content hashes differ") || stderr.contains("signature"),
        "stderr: {stderr}"
    );

    let _ = fs::remove_dir_all(&store);
    let _ = fs::remove_dir_all(&tampered);
}
