//! The acceptance test: the Rust engine replays every signed bundle to its
//! expected verdict — the same contract `./facty selftest` asserts.

use std::path::PathBuf;
use std::process::Command;

#[test]
fn every_signed_bundle_replays_to_its_expected_verdict() {
    let bundles = PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../../../bundles");
    let output = Command::new(env!("CARGO_BIN_EXE_facty-rs"))
        .arg("selftest")
        .arg("--bundles")
        .arg(&bundles)
        .output()
        .expect("run facty-rs selftest");
    let stdout = String::from_utf8_lossy(&output.stdout);
    let stderr = String::from_utf8_lossy(&output.stderr);
    assert!(
        output.status.success(),
        "selftest failed\nstdout:\n{stdout}\nstderr:\n{stderr}"
    );
    assert!(stdout.contains("SELFTEST PASS"), "{stdout}");
    let pass_lines = stdout.lines().filter(|l| l.starts_with("PASS ")).count();
    assert_eq!(pass_lines, 7, "expected 7 PASS lines:\n{stdout}");
}
