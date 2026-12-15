//! The code index (§4.5): structure, imports and test facts, with a census that says
//! what it could not read.
//!
//! The exit criterion is three sentences, and each has a test here: two runs produce
//! the same bytes, the census names a file the parser could not read, and a symbol's
//! span resolves to the lines it is on.

use std::path::{Path, PathBuf};

use facty_gate::index::{index_files, index_tree};

fn scratch(name: &str) -> PathBuf {
    let dir = std::env::temp_dir().join(format!("facty-index-{}-{name}", std::process::id()));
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

/// A tree with a crate, a module, an integration test and one file that does not
/// parse. Small enough to reason about line numbers by hand.
fn tree(name: &str) -> PathBuf {
    let dir = scratch(name);
    write(
        &dir,
        "Cargo.toml",
        "[package]\nname = \"demo\"\nversion = \"0.1.0\"\n",
    );
    write(
        &dir,
        "src/lib.rs",
        "mod util;\n\
         \n\
         pub struct Widget {\n\
         \x20   size: usize,\n\
         }\n\
         \n\
         pub fn build() -> Widget {\n\
         \x20   Widget { size: util::one() }\n\
         }\n",
    );
    write(&dir, "src/util.rs", "pub fn one() -> usize {\n    1\n}\n");
    write(
        &dir,
        "tests/it.rs",
        "use demo::build;\n\
         \n\
         #[test]\n\
         fn it_builds() {\n\
         \x20   assert_eq!(build().size, 1);\n\
         \x20   assert!(true);\n\
         }\n",
    );
    write(&dir, "src/broken.rs", "fn oops( {\n");
    dir
}

fn strings(index: &facty_gate::index::Index) -> String {
    serde_json::to_string(&index.facts).expect("serialise")
}

/// Two runs over one tree are the same bytes, which is what makes a diff of the index
/// mean a change in the code.
#[test]
fn two_runs_over_one_tree_are_byte_identical() {
    let dir = tree("identical");
    let first = index_tree(&dir).expect("index");
    let second = index_tree(&dir).expect("index");
    assert_eq!(strings(&first), strings(&second));
    let _ = std::fs::remove_dir_all(&dir);
}

/// A file the parser cannot read produces no symbols and a census entry. Without it a
/// rule would conclude "nothing untested here" from silence.
#[test]
fn the_census_names_the_file_it_could_not_read() {
    let dir = tree("census");
    let index = index_tree(&dir).expect("index");
    assert!(!index.complete());
    assert_eq!(index.census.unread.len(), 1, "{:?}", index.census.unread);
    assert_eq!(index.census.unread[0].path, "src/broken.rs");
    assert!(
        !index.census.unread[0].why.is_empty(),
        "a gap says why: {:?}",
        index.census.unread[0]
    );
    assert_eq!(index.census.files, 4);
    assert_eq!(index.census.parsed, 3);
    let _ = std::fs::remove_dir_all(&dir);
}

/// A symbol's span is the lines it occupies, because a review comment points at them.
#[test]
fn a_symbols_span_resolves_to_the_lines_it_is_on() {
    let dir = tree("span");
    let index = index_tree(&dir).expect("index");
    let span = |sym: &str| {
        index
            .facts
            .iter()
            .find(|fact| fact.predicate == "span" && fact.subject.ends_with(sym))
            .and_then(|fact| fact.values.value_string.clone())
            .unwrap_or_else(|| panic!("no span for {sym}: {:?}", index.facts))
    };
    // `pub struct Widget {` is line 3 and its closing brace is line 5.
    assert_eq!(span("src/lib.rs#Widget"), "3-5");
    // `pub fn build()` is line 7 and its closing brace is line 9.
    assert_eq!(span("src/lib.rs#build"), "7-9");
    let _ = std::fs::remove_dir_all(&dir);
}

/// The three fact families a rule can read: what a file defines, what it reaches, and
/// whether it is a test that asserts.
#[test]
fn structure_imports_and_tests_are_the_facts_a_rule_reads() {
    let dir = tree("families");
    let index = index_tree(&dir).expect("index");
    let has = |predicate: &str, subject: &str, value: &str| {
        index.facts.iter().any(|fact| {
            fact.predicate == predicate
                && fact.subject == subject
                && fact.values.value_string.as_deref() == Some(value)
        })
    };
    // structure
    assert!(has("defines", "src/lib.rs", "Widget"));
    assert!(has("kind", "src/lib.rs#Widget", "struct"));
    assert!(has("kind", "src/lib.rs#build", "fn"));
    assert!(has("package", "src/lib.rs", "demo"));
    // imports: `mod util;` is the edge across a crate's own modules
    assert!(has("imports", "src/lib.rs", "src/util.rs"));
    // tests: the integration test names the package it exercises and asserts twice
    assert!(
        index
            .facts
            .iter()
            .any(|fact| fact.predicate == "test" && fact.subject == "tests/it.rs"),
        "{:?}",
        index.facts
    );
    assert!(has("uses", "tests/it.rs", "demo"));
    let asserts = index
        .facts
        .iter()
        .find(|fact| fact.predicate == "asserts" && fact.subject == "tests/it.rs#it_builds")
        .and_then(|fact| fact.values.value_num);
    assert_eq!(
        asserts,
        Some(2.0),
        "the assertions in the test file: {:?}",
        index
            .facts
            .iter()
            .filter(|fact| fact.subject.starts_with("tests/it.rs"))
            .map(|fact| (fact.predicate.clone(), fact.subject.clone()))
            .collect::<Vec<_>>()
    );
    let _ = std::fs::remove_dir_all(&dir);
}

/// Indexing a diff and indexing a tree run the same code, so a fact about a file does
/// not depend on which asked for it.
#[test]
fn indexing_named_files_agrees_with_indexing_the_tree() {
    let dir = tree("files");
    let tree_index = index_tree(&dir).expect("tree");
    let one = index_files(&dir, &["src/util.rs".to_string()]);
    assert_eq!(one.census.files, 1);
    let from_tree: Vec<_> = tree_index
        .facts
        .iter()
        .filter(|fact| fact.subject.starts_with("src/util.rs"))
        .cloned()
        .collect();
    assert!(!from_tree.is_empty());
    assert!(
        from_tree
            .iter()
            .all(|fact| one.facts.iter().any(|other| other == fact)),
        "the same file gives the same facts either way"
    );
    let _ = std::fs::remove_dir_all(&dir);
}

/// An unreadable path is a gap, not a panic: a changeset naming a file that has been
/// deleted is an ordinary event, and the index has to survive it.
#[test]
fn a_missing_file_is_a_gap() {
    let dir = tree("missing");
    let index = index_files(&dir, &["src/gone.rs".to_string()]);
    assert_eq!(index.census.parsed, 0);
    assert_eq!(index.census.unread.len(), 1);
    assert_eq!(index.census.unread[0].path, "src/gone.rs");
    let _ = std::fs::remove_dir_all(&dir);
}

/// The store's primary key is `(index_key, id)`, so one index cannot carry two facts
/// with one id. Two `use super::…` lines in one file used to produce exactly that.
#[test]
fn every_fact_id_is_unique() {
    let dir = tree("unique");
    // two imports that resolve to nothing, with the same spelling
    write(
        &dir,
        "src/dup.rs",
        "use super::nothing;
use super::nothing;
",
    );
    let index = index_tree(&dir).expect("index");
    let mut ids: Vec<&str> = index.facts.iter().map(|fact| fact.id.as_str()).collect();
    ids.sort();
    let before = ids.len();
    ids.dedup();
    assert_eq!(before, ids.len(), "one fact per id");
    assert!(
        index.census.unresolved_imports > 0,
        "an unresolved import is counted, not guessed at"
    );
    let _ = std::fs::remove_dir_all(&dir);
}

/// The census travels with the facts, so a rule can tell an index that saw nothing
/// from an index nobody built.
#[test]
fn the_census_travels_with_the_facts() {
    let dir = tree("census-facts");
    let index = index_tree(&dir).expect("index");
    let facts = index.with_census();
    let count = |predicate: &str| {
        facts
            .iter()
            .find(|fact| fact.predicate == predicate)
            .and_then(|fact| fact.values.value_num)
    };
    assert_eq!(count("files"), Some(4.0));
    assert_eq!(count("parsed"), Some(3.0));
    assert_eq!(count("unread"), Some(1.0), "the broken file is counted");
    let _ = std::fs::remove_dir_all(&dir);
}
