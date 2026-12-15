//! Hydration and the incremental pass: the invariant that makes a shortcut legal.
//!
//! `incremental(base, Δ) == full(new tree)` byte for byte. Every incremental system
//! that goes wrong goes wrong quietly, so the comparison is over the whole index —
//! paths, facts and census — and not over a count that happens to match.

use std::path::{Path, PathBuf};

use facty_gate::Ontology;
use facty_gate::index::{self, Cache, Index, hydrate, incremental, index_tree};

fn scratch(name: &str) -> PathBuf {
    let dir = std::env::temp_dir().join(format!("facty-hydrate-{}-{name}", std::process::id()));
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

/// A small crate: a library, a module it imports, and a test that names the package.
fn tree(name: &str) -> PathBuf {
    let dir = scratch(name);
    write(&dir, "Cargo.toml", "[package]\nname = \"demo\"\n");
    write(
        &dir,
        "src/lib.rs",
        "mod util;\n\npub fn build() -> usize {\n    util::one()\n}\n",
    );
    write(&dir, "src/util.rs", "pub fn one() -> usize {\n    1\n}\n");
    write(
        &dir,
        "tests/it.rs",
        "use demo::build;\n\n#[test]\nfn it_builds() {\n    assert_eq!(build(), 1);\n}\n",
    );
    write(&dir, "README.md", "# demo\n");
    dir
}

fn bytes(index: &Index) -> String {
    serde_json::to_string(index).expect("serialise")
}

/// The invariant, once, for a change of any shape.
///
/// The delta is an input, exactly as it is in production: the caller knows which paths
/// it changed, and the reverse closure is the incremental pass's job and nobody else's.
fn assert_equivalent(name: &str, changed: &[&str], edit: impl FnOnce(&Path)) {
    let dir = tree(name);
    let base = index_tree(&dir).expect("base");
    edit(&dir);
    let delta: Vec<String> = changed.iter().map(|path| path.to_string()).collect();
    let shortcut = incremental(&dir, &base, &delta);
    let full = index_tree(&dir).expect("full");
    assert_eq!(
        bytes(&shortcut),
        bytes(&full),
        "incremental and full disagree after: {name}"
    );
}

/// A source file edited: its symbols change, and so does everything that points at it.
#[test]
fn a_source_edit_matches_a_full_pass() {
    assert_equivalent("source", &["src/util.rs"], |dir| {
        write(dir, "src/util.rs", "pub fn one() -> usize {\n    2\n}\n");
    });
}

/// A test edited: nothing in the source tree changed, and the reach facts did.
#[test]
fn a_test_edit_matches_a_full_pass() {
    assert_equivalent("test", &["tests/it.rs"], |dir| {
        write(
            dir,
            "tests/it.rs",
            "use demo::build;\n\n#[test]\nfn it_builds() {\n    assert_eq!(build(), 1);\n    \
             assert!(true);\n}\n",
        );
    });
}

/// A file added that nothing imports: one new fact set, no dependents.
#[test]
fn an_unreached_file_matches_a_full_pass() {
    assert_equivalent("unreached", &["src/extra.rs"], |dir| {
        write(dir, "src/extra.rs", "pub fn spare() -> usize {\n    0\n}\n");
    });
}

/// A file deleted: its facts go, and the files that imported it are re-resolved.
#[test]
fn a_deletion_matches_a_full_pass() {
    // Only the deletion is named: `src/lib.rs` reaches it, and finding that is the
    // reverse closure's job.
    assert_equivalent("deletion", &["src/util.rs"], |dir| {
        std::fs::remove_file(dir.join("src/util.rs")).expect("delete");
        write(dir, "src/lib.rs", "pub fn build() -> usize {\n    1\n}\n");
    });
}

/// A file that stops parsing: the gap has to appear, and be carried, in both passes.
#[test]
fn a_file_that_stops_parsing_matches_a_full_pass() {
    assert_equivalent("broken", &["src/util.rs"], |dir| {
        write(dir, "src/util.rs", "pub fn one( {\n");
    });
}

/// Nothing changed at all: the shortcut must reproduce the base exactly, which is the
/// case a cache gets wrong by re-deriving something that did not move.
#[test]
fn no_change_matches_a_full_pass() {
    let dir = tree("none");
    let base = index_tree(&dir).expect("base");
    let shortcut = incremental(&dir, &base, &[]);
    let full = index_tree(&dir).expect("full");
    assert_eq!(bytes(&shortcut), bytes(&full));
}

/// The key is what a fact set is a function of: the same tree twice is one key, a
/// changed byte is another, and the ontology that decides where to look is a third.
#[test]
fn the_key_moves_when_any_input_moves() {
    let dir = tree("key");
    let onto = ontology();
    let first = index::key(&dir, &onto).expect("key");
    assert_eq!(first, index::key(&dir, &onto).expect("key"));
    assert!(first.starts_with("sha256:"));
    assert_eq!(first.len(), "sha256:".len() + 64);

    write(&dir, "src/util.rs", "pub fn one() -> usize {\n    7\n}\n");
    let after = index::key(&dir, &onto).expect("key");
    assert_ne!(after, first, "a changed byte is a different index");

    let mut elsewere = ontology();
    elsewere.tests.path_pattern = "test/**".into();
    assert_ne!(
        index::key(&dir, &elsewere).expect("key"),
        after,
        "the ontology is an input: it decides what counts as source"
    );
}

/// Full hydration answers from the cache the second time, and the answer is the same
/// one it wrote — a cache that changed the facts would be a store.
#[test]
fn hydration_reads_back_what_it_wrote() {
    let dir = tree("hydrate");
    let cache = Cache::new(dir.join(".facty/index"));
    let onto = ontology();
    let first = hydrate(&dir, &onto, &cache).expect("hydrate");
    let second = hydrate(&dir, &onto, &cache).expect("rehydrate");
    assert_eq!(bytes(&first), bytes(&second));
    let key = index::key(&dir, &onto).expect("key");
    assert!(
        cache.load(&key).is_some(),
        "the answer was kept under its key"
    );
}
