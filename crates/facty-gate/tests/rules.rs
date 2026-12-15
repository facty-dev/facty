//! Rules over the index, end to end: a real tree, a real patch, a real document.
//!
//! The unit tests in `facty_gate::rules` prove each rule against facts. These prove
//! the join the stage exists for — the index is built from a checkout, the patch is
//! read against it, and the finding that comes out cites the symbol, the test that
//! used to reach it, and the claim it bears on.

use std::path::{Path, PathBuf};

use facty_gate::judgment::Kind;
use facty_gate::{Ontology, decide, index};

fn scratch(name: &str) -> PathBuf {
    let dir = std::env::temp_dir().join(format!("facty-rules-{}-{name}", std::process::id()));
    let _ = std::fs::remove_dir_all(&dir);
    std::fs::create_dir_all(&dir).expect("scratch");
    dir
}

fn write(root: &Path, rel: &str, text: &str) {
    let path = root.join(rel);
    if let Some(parent) = path.parent() {
        std::fs::create_dir_all(parent).expect("mkdir");
    }
    std::fs::write(path, text).expect("write");
}

fn ontology() -> Ontology {
    Ontology {
        repo: "demo".into(),
        source: facty_gate::SourceTree {
            path_pattern: "src/**".into(),
            language: "rust".into(),
        },
        tests: facty_gate::TestTree {
            path_pattern: "tests/**".into(),
            framework: "cargo test".into(),
            assertion_tokens: vec!["assert!".into()],
            ..Default::default()
        },
        ..Default::default()
    }
}

/// A crate whose library has one function, judged by a patch that deletes the test
/// which exercised it.
fn crate_whose_test_was_deleted(name: &str) -> (PathBuf, PathBuf) {
    let tree = scratch(&format!("{name}-tree"));
    write(&tree, "Cargo.toml", "[package]\nname = \"demo\"\n");
    write(
        &tree,
        "src/lib.rs",
        "pub fn build(size: usize) -> usize {\n    size + 1\n}\n",
    );
    // The post-patch tree: the test is gone, which is what the patch says.
    let case = scratch(&format!("{name}-case"));
    write(
        &case,
        "evidence/diff.patch",
        "diff --git a/tests/it.rs b/tests/it.rs\n\
         deleted file mode 100644\n\
         --- a/tests/it.rs\n\
         +++ /dev/null\n\
         @@ -1,4 +0,0 @@\n\
         -use demo::build;\n\
         -\n\
         -#[test]\n\
         -fn it_builds() {\n\
         -    assert_eq!(build(1), 2);\n\
         -}\n",
    );
    write(&case, "evidence/title.txt", "drop the test\n");
    write(&case, "evidence/body.md", "the test was in the way\n");
    (tree, case)
}

/// The exit criterion, in full: the finding cites the symbol, the test that used to
/// reach it, and the claim. The code itself was not touched, so nothing else could
/// have caught this.
#[test]
fn a_deleted_test_leaves_the_code_it_covered_citing_all_three() {
    let (tree, case) = crate_whose_test_was_deleted("deleted");
    let index = index::index_tree(&tree).expect("index");
    let decision = decide(&case, &ontology(), None, &index.with_census()).expect("decide");

    let lost = decision
        .findings
        .iter()
        .find(|finding| finding.statement.contains("lost its test"))
        .unwrap_or_else(|| panic!("no finding: {:?}", decision.findings));

    assert_eq!(lost.claim, "untested-change");
    assert_eq!(lost.kind, Kind::Soft);
    assert!(
        lost.statement.contains("src/lib.rs#build"),
        "{}",
        lost.statement
    );
    assert!(lost.statement.contains("tests/it.rs"), "{}", lost.statement);
    // and the claim it bears on is named in the registry's words on the page
    assert!(
        decision
            .issues
            .iter()
            .any(|issue| issue.claim.contains("Tests reach the code they cover"))
            || decision
                .findings
                .iter()
                .any(|finding| finding.claim == "untested-change"),
        "the claim is cited"
    );
    let _ = std::fs::remove_dir_all(&tree);
    let _ = std::fs::remove_dir_all(&case);
}

/// The exit's second sentence: no tests at all is `unproven`, not a block. A gate
/// that blocked every change to an untested repository would be right about the risk
/// and wrong about its job.
#[test]
fn a_repository_with_no_tests_is_unproven_not_blocked() {
    let tree = scratch("no-suite-tree");
    write(&tree, "Cargo.toml", "[package]\nname = \"demo\"\n");
    write(&tree, "src/lib.rs", "pub fn build() -> usize {\n    1\n}\n");
    let case = scratch("no-suite-case");
    write(
        &case,
        "evidence/diff.patch",
        "diff --git a/src/lib.rs b/src/lib.rs\n\
         --- a/src/lib.rs\n\
         +++ b/src/lib.rs\n\
         @@ -1,3 +1,3 @@\n\
         \x20pub fn build() -> usize {\n\
         -    1\n\
         +    2\n\
         \x20}\n",
    );
    let index = index::index_tree(&tree).expect("index");
    let decision = decide(&case, &ontology(), None, &index.with_census()).expect("decide");

    assert_eq!(decision.verdict, "unproven");
    let richness = decision
        .findings
        .iter()
        .find(|finding| finding.claim == "no-suite")
        .unwrap_or_else(|| panic!("no richness finding: {:?}", decision.findings));
    assert_eq!(richness.kind, Kind::Richness);
    assert!(
        !decision
            .findings
            .iter()
            .any(|finding| finding.kind == Kind::Hard),
        "nothing blocks a repository the gate cannot see: {:?}",
        decision.findings
    );
    let _ = std::fs::remove_dir_all(&tree);
    let _ = std::fs::remove_dir_all(&case);
}

/// The rule reaches by import edge, not by a name that looks similar. A test file
/// called after the symbol but importing nothing does not count; one called anything
/// at all that imports the module does.
#[test]
fn reach_is_an_import_edge_not_a_similar_name() {
    let tree = scratch("reach-tree");
    write(&tree, "Cargo.toml", "[package]\nname = \"demo\"\n");
    write(
        &tree,
        "src/lib.rs",
        "pub fn build(size: usize) -> usize {\n    size + 1\n}\n",
    );
    // Named after the symbol, importing nothing.
    write(
        &tree,
        "tests/build.rs",
        "#[test]\nfn t() {\n    assert!(true);\n}\n",
    );
    let patched = "diff --git a/src/lib.rs b/src/lib.rs\n\
                   --- a/src/lib.rs\n\
                   +++ b/src/lib.rs\n\
                   @@ -1,3 +1,3 @@\n\
                   \x20pub fn build(size: usize) -> usize {\n\
                   -    size + 1\n\
                   +    size + 2\n\
                   \x20}\n";
    let case = scratch("reach-case");
    write(&case, "evidence/diff.patch", patched);
    let index = index::index_tree(&tree).expect("index");
    let decision = decide(&case, &ontology(), None, &index.with_census()).expect("decide");
    assert!(
        decision
            .findings
            .iter()
            .any(|finding| finding.claim == "untested-change"),
        "a name is not an edge: {:?}",
        decision.findings
    );

    // Now the same tree, with a test that imports the module.
    write(
        &tree,
        "tests/build.rs",
        "use demo::build;\n\n#[test]\nfn t() {\n    assert_eq!(build(1), 3);\n}\n",
    );
    let index = index::index_tree(&tree).expect("index");
    let decision = decide(&case, &ontology(), None, &index.with_census()).expect("decide");
    assert!(
        !decision
            .findings
            .iter()
            .any(|finding| finding.claim == "untested-change"),
        "an import edge is a reach: {:?}",
        decision.findings
    );
    let _ = std::fs::remove_dir_all(&tree);
    let _ = std::fs::remove_dir_all(&case);
}

/// A file the index could not read makes every absence claim `unproven`, so no
/// untested-change finding is made at all: the richness finding stands in its place.
#[test]
fn an_unreadable_file_stops_the_absence_claim() {
    let tree = scratch("partial-tree");
    write(&tree, "Cargo.toml", "[package]\nname = \"demo\"\n");
    write(&tree, "src/lib.rs", "pub fn build() -> usize {\n    1\n}\n");
    write(&tree, "src/broken.rs", "fn oops( {\n");
    write(
        &tree,
        "tests/it.rs",
        "#[test]\nfn t() {\n    assert!(true);\n}\n",
    );
    let case = scratch("partial-case");
    write(
        &case,
        "evidence/diff.patch",
        "diff --git a/src/lib.rs b/src/lib.rs\n\
         --- a/src/lib.rs\n\
         +++ b/src/lib.rs\n\
         @@ -1,3 +1,3 @@\n\
         \x20pub fn build() -> usize {\n\
         -    1\n\
         +    2\n\
         \x20}\n",
    );
    let index = index::index_tree(&tree).expect("index");
    let decision = decide(&case, &ontology(), None, &index.with_census()).expect("decide");

    assert!(
        decision
            .findings
            .iter()
            .any(|finding| finding.claim == "partial-index"),
        "{:?}",
        decision.findings
    );
    assert!(
        !decision
            .findings
            .iter()
            .any(|finding| finding.claim == "untested-change"),
        "silence is not evidence: {:?}",
        decision.findings
    );
    let _ = std::fs::remove_dir_all(&tree);
    let _ = std::fs::remove_dir_all(&case);
}

/// Without an index the rules say nothing at all, which is the difference between a
/// gate that looked and found no tests and one that never looked.
#[test]
fn no_index_means_no_index_findings() {
    let case = scratch("unindexed-case");
    write(
        &case,
        "evidence/diff.patch",
        "diff --git a/src/lib.rs b/src/lib.rs\n\
         --- a/src/lib.rs\n\
         +++ b/src/lib.rs\n\
         @@ -1,3 +1,3 @@\n\
         \x20pub fn build() -> usize {\n\
         -    1\n\
         +    2\n\
         \x20}\n",
    );
    let decision = decide(&case, &ontology(), None, &[]).expect("decide");
    assert!(
        !decision
            .findings
            .iter()
            .any(|finding| finding.source == "index"),
        "{:?}",
        decision.findings
    );
    let _ = std::fs::remove_dir_all(&case);
}
