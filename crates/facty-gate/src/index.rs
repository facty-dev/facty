//! The code index: what the repository is made of, as facts (§4.5).
//!
//! A fact family exists because a rule reads it. These are the three families a
//! review gate needs before it can say anything a person would not have to check by
//! hand: **structure** (what symbols a file defines, and where they are), **imports**
//! (what reaches what), and **tests** (what asserts, and how often).
//!
//! The index parses rather than guesses. A regex over source can be made to look
//! right, and it fails in the one direction that matters here: a symbol it misses
//! becomes "nothing untested here", which is the single most dangerous inference the
//! system can make (§4.7). So a file the parser cannot read produces no symbols *and*
//! a census entry — silence is recorded, never assumed.
//!
//! Two runs over one tree produce the same bytes: facts are sorted before they are
//! returned, no clock is read, and nothing about the machine enters a value.

use std::path::{Path, PathBuf};

use facty_model::{Fact, Values};
use syn::spanned::Spanned;
use syn::visit::Visit;
use syn::{ExprMacro, ImplItem, Item, UseTree};

use crate::GateError;
use crate::ontology::Ontology;

/// A file the index could not read, and why. Recorded so a rule can tell "measured
/// and clean" from "not measured" — the same discipline the sensor census follows.
#[derive(Debug, Clone, PartialEq, serde::Serialize, serde::Deserialize)]
pub struct Gap {
    /// Repo-relative, so a fact and a gap name the same file the same way.
    pub path: String,
    pub why: String,
}

/// What the index measured, and what it could not.
#[derive(Debug, Clone, Default, PartialEq, serde::Serialize, serde::Deserialize)]
pub struct Census {
    pub files: usize,
    pub parsed: usize,
    /// Files that did not parse. An absence claim over these is `unproven`.
    pub unread: Vec<Gap>,
    /// Imports the index could not resolve to a file in this tree. Counted rather
    /// than guessed: a guessed edge is worse than a missing one.
    pub unresolved_imports: usize,
}

/// What one run produced.
#[derive(Debug, Clone, Default, serde::Serialize, serde::Deserialize)]
pub struct Index {
    /// The files this index covers, repo-relative and sorted. Incremental hydration
    /// needs to know what was read, not only what came out of it.
    #[serde(default)]
    pub paths: Vec<String>,
    pub facts: Vec<Fact>,
    pub census: Census,
}

impl Index {
    /// Whether every file was read, which is what an absence claim needs.
    pub fn complete(&self) -> bool {
        self.census.unread.is_empty()
    }

    /// The facts, plus what the census counted.
    ///
    /// A rule that concludes from absence has to know whether the index ran at all: an
    /// index that saw no tests and an index nobody built are the same shape, and they
    /// mean opposite things (§4.7, "no suite" versus "we never measured this").
    pub fn with_census(&self) -> Vec<Fact> {
        let mut facts = self.facts.clone();
        let mut count = |predicate: &str, value: usize| {
            facts.push(Fact {
                id: format!("index:census:{predicate}"),
                kind: Some("index".into()),
                subject: "index".into(),
                predicate: predicate.into(),
                values: Values {
                    value_num: Some(value as f64),
                    ..Default::default()
                },
                confidence: Some(1.0),
                source: Some("syn 3".into()),
                observed_at: None,
            })
        };
        count("files", self.census.files);
        count("parsed", self.census.parsed);
        count("unread", self.census.unread.len());
        count("unresolved_imports", self.census.unresolved_imports);
        facts
    }
}

/// Index every Rust file under `root`, skipping what is not source.
pub fn index_tree(root: &Path) -> Result<Index, GateError> {
    let mut paths = Vec::new();
    walk(root, Path::new(""), &mut paths)?;
    paths.sort();
    Ok(index_files(root, &paths))
}

/// Index exactly these files, named repo-relative.
///
/// The entry point a changeset uses: the same code indexes a whole tree and a diff,
/// so a fact about one file cannot depend on which of the two asked for it.
pub fn index_files(root: &Path, paths: &[String]) -> Index {
    let mut index = Index {
        paths: {
            let mut paths = paths.to_vec();
            paths.sort();
            paths.dedup();
            paths
        },
        ..Default::default()
    };
    let packages = Packages::new(root);
    for path in paths {
        index.census.files += 1;
        match read_one(root, path, &packages) {
            Ok(facts) => {
                index.census.parsed += 1;
                index.facts.extend(facts);
            }
            Err(gap) => index.census.unread.push(gap),
        }
    }
    // Deterministic order, so two runs are byte-identical and a diff of the index
    // means a change in the code rather than a change in iteration order.
    index
        .facts
        .sort_by(|a, b| (&a.predicate, &a.subject, &a.id).cmp(&(&b.predicate, &b.subject, &b.id)));
    // One fact per id: the store's primary key is `(index_key, id)`, and two `use
    // super::…` lines in one file would otherwise arrive as a duplicate row. Two
    // proofs of one fact belong in `derivations`, not here.
    index.facts.dedup_by(|a, b| a.id == b.id);
    index.census.unresolved_imports = index
        .facts
        .iter()
        .filter(|fact| fact.predicate == "unresolved_import")
        .count();
    index.census.unread.sort_by(|a, b| a.path.cmp(&b.path));
    index
}

/// Directories that hold no source worth indexing.
const SKIP: &[&str] = &[
    ".git",
    "target",
    "node_modules",
    ".venv",
    "venv",
    "dist",
    ".facty",
];

fn walk(root: &Path, rel: &Path, out: &mut Vec<String>) -> Result<(), GateError> {
    let dir = root.join(rel);
    let entries = std::fs::read_dir(&dir).map_err(|e| GateError::Io(dir.clone(), e))?;
    for entry in entries {
        let entry = entry.map_err(|e| GateError::Io(dir.clone(), e))?;
        let name = entry.file_name().to_string_lossy().into_owned();
        let child = rel.join(&name);
        if entry.path().is_dir() {
            if SKIP.contains(&name.as_str()) {
                continue;
            }
            walk(root, &child, out)?;
        } else if name.ends_with(".rs") {
            out.push(child.to_string_lossy().replace('\\', "/"));
        }
    }
    Ok(())
}

/// What one file says, or why it could not be read.
fn read_one(root: &Path, path: &str, packages: &Packages) -> Result<Vec<Fact>, Gap> {
    let full = root.join(path);
    let text = std::fs::read_to_string(&full).map_err(|error| Gap {
        path: path.to_string(),
        why: format!("could not be read: {error}"),
    })?;
    let file = syn::parse_file(&text).map_err(|error| Gap {
        path: path.to_string(),
        why: trim(&format!("{error}")),
    })?;

    let mut facts = Vec::new();
    let package = packages.package_of(path);
    if let Some(package) = &package {
        facts.push(fact("package", path, Some(package), None, None, "cargo"));
    }
    // An integration test lives in the tests tree; a unit test declares itself. Both
    // are tests, and the fact says which file is one either way.
    let is_test_file = path.contains("/tests/") || path.starts_with("tests/");
    let mut items = Items::new(root, path, &text);
    for item in &file.items {
        items.item(item);
    }
    let found = items.finish();
    if found.any_test || is_test_file {
        facts.push(fact("test", path, None, Some(true), None, "syn 3"));
    }
    facts.extend(found.facts);
    Ok(facts)
}

/// One fact, with the id convention the store already uses: `producer:predicate:subject`.
fn fact(
    predicate: &str,
    subject: &str,
    value_string: Option<&str>,
    value_bool: Option<bool>,
    value_num: Option<f64>,
    source: &str,
) -> Fact {
    let id = match value_string {
        Some(value) => format!("index:{predicate}:{subject}->{value}"),
        None => format!("index:{predicate}:{subject}"),
    };
    Fact {
        id,
        kind: Some("index".into()),
        subject: subject.to_string(),
        predicate: predicate.into(),
        values: Values {
            value_string: value_string.map(str::to_string),
            value_bool,
            value_num,
        },
        confidence: Some(1.0),
        source: Some(source.into()),
        observed_at: None,
    }
}

/// Everything one file contributed, accumulated rather than returned piecemeal.
struct Items<'a> {
    /// The tree being indexed. Import resolution asks this whether a candidate file
    /// exists, because a resolved edge to a file that is not there is a lie.
    root: &'a Path,
    path: &'a str,
    facts: Vec<Fact>,
    any_test: bool,
}

impl<'a> Items<'a> {
    fn new(root: &'a Path, path: &'a str, _text: &'a str) -> Self {
        Self {
            root,
            path,
            facts: Vec::new(),
            any_test: false,
        }
    }

    fn symbol(&mut self, name: &str, kind: &str, span: proc_macro2::Span) {
        let sym = format!("{}#{name}", self.path);
        self.facts
            .push(fact("defines", self.path, Some(name), None, None, "syn 3"));
        self.facts
            .push(fact("kind", &sym, Some(kind), None, None, "syn 3"));
        let start = span.start().line;
        let end = span.end().line.max(start);
        self.facts.push(fact(
            "span",
            &sym,
            Some(&format!("{start}-{end}")),
            None,
            None,
            "syn 3",
        ));
    }

    fn item(&mut self, item: &Item) {
        match item {
            Item::Fn(item_fn) => {
                let name = item_fn.sig.ident.to_string();
                self.symbol(&name, "fn", item_fn.span());
                if is_test(&item_fn.attrs) {
                    self.any_test = true;
                    let sym = format!("{}#{name}", self.path);
                    self.facts
                        .push(fact("test_fn", &sym, None, Some(true), None, "syn 3"));
                }
                self.asserts(&name, &item_fn.block, item_fn.sig.ident.span());
            }
            Item::Struct(item_struct) => {
                self.symbol(&item_struct.ident.to_string(), "struct", item_struct.span());
            }
            Item::Enum(item_enum) => {
                self.symbol(&item_enum.ident.to_string(), "enum", item_enum.span());
            }
            Item::Trait(item_trait) => {
                self.symbol(&item_trait.ident.to_string(), "trait", item_trait.span());
            }
            Item::Mod(item_mod) => {
                self.symbol(&item_mod.ident.to_string(), "mod", item_mod.span());
                match &item_mod.content {
                    Some((_, items)) => {
                        for inner in items {
                            self.item(inner);
                        }
                    }
                    // `mod util;` is Rust's import edge to another file, and the only
                    // one that reaches across a crate's own modules.
                    None => self.module_file(&item_mod.ident.to_string()),
                }
            }
            Item::Impl(item_impl) => {
                let owner = type_name(&item_impl.self_ty);
                for inner in &item_impl.items {
                    if let ImplItem::Fn(method) = inner {
                        let name = format!("{owner}::{}", method.sig.ident);
                        self.symbol(&name, "method", method.span());
                        if is_test(&method.attrs) {
                            self.any_test = true;
                        }
                        self.asserts(&name, &method.block, method.sig.ident.span());
                    }
                }
            }
            Item::Use(item_use) => {
                let mut targets = Vec::new();
                flatten(&item_use.tree, String::new(), &mut targets);
                for (segments, glob) in targets {
                    self.use_path(&segments, glob);
                }
            }
            _ => {}
        }
    }

    /// Count the assertions in one function body, and record it when it has any.
    ///
    /// A count of zero is not written: absence stays absent, and a rule that wants
    /// "this test asserts nothing" asks for the test fact and the missing count.
    fn asserts(&mut self, name: &str, block: &syn::Block, _span: proc_macro2::Span) {
        let mut counter = Asserts::default();
        counter.visit_block(block);
        if counter.count > 0 {
            let sym = format!("{}#{name}", self.path);
            self.facts.push(fact(
                "asserts",
                &sym,
                None,
                None,
                Some(counter.count as f64),
                "syn 3",
            ));
        }
    }

    /// `mod name;` as an edge to the file that declares it, if one does.
    fn module_file(&mut self, name: &str) {
        let Some(dir) = self.path.rsplit_once('/').map(|(dir, _)| dir) else {
            return;
        };
        let stem = match self.path.rsplit('/').next() {
            Some(file) => file.trim_end_matches(".rs"),
            None => return,
        };
        let base = match stem {
            "lib" | "main" | "mod" => format!("{dir}/"),
            other => format!("{dir}/{other}/"),
        };
        for candidate in [format!("{base}{name}.rs"), format!("{base}{name}/mod.rs")] {
            if self.text_exists(&candidate) {
                self.facts.push(fact(
                    "imports",
                    self.path,
                    Some(&candidate),
                    None,
                    None,
                    "syn 3",
                ));
                return;
            }
        }
    }

    /// One `use` path: an edge into this tree when it starts at the crate root, an
    /// edge out of it otherwise. Anything else is counted, not guessed.
    fn use_path(&mut self, segments: &[String], glob: bool) {
        let Some(first) = segments.first() else {
            return;
        };
        match first.as_str() {
            "crate" | "self" | "super" => {
                if self.resolve_crate_relative(segments, glob) {
                    return;
                }
                self.facts.push(fact(
                    "unresolved_import",
                    self.path,
                    Some(&segments.join("::")),
                    None,
                    None,
                    "syn 3",
                ));
            }
            // Not rooted in this crate: a package edge. `std`/`core`/`alloc` are the
            // language, not a dependency, and saying so keeps the edge list honest.
            other => {
                self.facts
                    .push(fact("uses", self.path, Some(other), None, None, "syn 3"));
            }
        }
    }

    /// A `use crate::a::b` becomes an edge to the file that defines `b`, if one does.
    fn resolve_crate_relative(&mut self, segments: &[String], glob: bool) -> bool {
        let crate_root = match crate_dir(self.root, self.path) {
            Some(dir) => dir,
            None => return false,
        };
        let mut module: Vec<&str> = segments
            .iter()
            .filter(|segment| !matches!(segment.as_str(), "crate" | "self" | "super"))
            .map(String::as_str)
            .collect();
        if glob {
            module.pop();
        }
        if module.is_empty() {
            return false;
        }
        // `a::b::c` may be a file `a/b.rs` with item `c`, or `a/b/c.rs`. Try the
        // longest module path first and shorten until something exists.
        for cut in (1..=module.len()).rev() {
            let parts = &module[..cut];
            let joined = parts.join("/");
            for candidate in [
                format!("{crate_root}src/{joined}.rs"),
                format!("{crate_root}src/{joined}/mod.rs"),
            ] {
                if self.text_exists(&candidate) {
                    self.facts.push(fact(
                        "imports",
                        self.path,
                        Some(&candidate),
                        None,
                        None,
                        "syn 3",
                    ));
                    return true;
                }
            }
        }
        false
    }

    /// Whether a repo-relative path is a file in this tree.
    fn text_exists(&self, candidate: &str) -> bool {
        self.root.join(candidate).is_file()
    }

    fn finish(self) -> Found {
        Found {
            facts: self.facts,
            any_test: self.any_test,
        }
    }
}

struct Found {
    facts: Vec<Fact>,
    any_test: bool,
}

/// Count the assertion macros in a body. `assert`, `assert_eq`, `assert_ne` and the
/// `debug_` forms are the Rust spellings of "this can fail".
#[derive(Default)]
struct Asserts {
    count: usize,
}

impl Asserts {
    /// Whether this macro is an assertion. `assert!(x);` is a statement and
    /// `let y = assert!(x);` is an expression, so both paths arrive here.
    fn count_macro(&mut self, mac: &syn::Macro) {
        let name = mac
            .path
            .segments
            .last()
            .map(|segment| segment.ident.to_string())
            .unwrap_or_default();
        if matches!(
            name.as_str(),
            "assert" | "assert_eq" | "assert_ne" | "debug_assert" | "debug_assert_eq"
        ) {
            self.count += 1;
        }
    }
}

impl<'ast> Visit<'ast> for Asserts {
    fn visit_expr_macro(&mut self, node: &'ast ExprMacro) {
        self.count_macro(&node.mac);
        syn::visit::visit_expr_macro(self, node);
    }

    /// A macro invocation as a statement — which is what an assertion with a
    /// semicolon is — arrives here, not at `visit_expr_macro`. Reading syn's
    /// generated visitor is what found this; a count of zero looked like a test with
    /// no assertions.
    fn visit_stmt_macro(&mut self, node: &'ast syn::StmtMacro) {
        self.count_macro(&node.mac);
        syn::visit::visit_stmt_macro(self, node);
    }
}

/// Whether an item carries a test attribute, by last segment so `#[tokio::test]`,
/// `#[test]` and `#[async_std::test]` all count.
fn is_test(attrs: &[syn::Attribute]) -> bool {
    attrs.iter().any(|attr| {
        attr.path()
            .segments
            .last()
            .is_some_and(|segment| segment.ident == "test")
    })
}

/// One `use` tree as the segments it names, plus whether it ends in a glob.
fn flatten(tree: &UseTree, prefix: String, out: &mut Vec<(Vec<String>, bool)>) {
    match tree {
        UseTree::Path(path) => {
            let ident = path.ident.to_string();
            let next = match prefix.is_empty() {
                true => ident,
                false => format!("{prefix}::{ident}"),
            };
            flatten(&path.tree, next, out);
        }
        UseTree::Name(name) => {
            let ident = name.ident.to_string();
            let mut segments = segments_of(&prefix);
            segments.push(ident);
            out.push((segments, false));
        }
        UseTree::Rename(rename) => {
            let mut segments = segments_of(&prefix);
            segments.push(rename.ident.to_string());
            out.push((segments, false));
        }
        UseTree::Glob(_) => out.push((segments_of(&prefix), true)),
        UseTree::Group(group) => {
            for inner in &group.items {
                flatten(inner, prefix.clone(), out);
            }
        }
    }
}

fn segments_of(path: &str) -> Vec<String> {
    match path.is_empty() {
        true => Vec::new(),
        false => path.split("::").map(str::to_string).collect(),
    }
}

/// The `impl` owner's name, for a method symbol: `Type::method`.
fn type_name(ty: &syn::Type) -> String {
    match ty {
        syn::Type::Path(path) => path
            .path
            .segments
            .last()
            .map(|segment| segment.ident.to_string())
            .unwrap_or_else(|| "impl".into()),
        _ => "impl".into(),
    }
}

/// The crate directory a file belongs to, repo-relative and with a trailing slash.
fn crate_dir(root: &Path, path: &str) -> Option<String> {
    let mut parts: Vec<&str> = path.split('/').collect();
    parts.pop();
    while !parts.is_empty() {
        let dir = parts.join("/");
        if root.join(&dir).join("Cargo.toml").is_file() {
            return Some(format!("{dir}/"));
        }
        parts.pop();
    }
    None
}

/// Package names by crate directory, so a file's package is one lookup.
///
/// Read from each `Cargo.toml`'s `[package] name`, which is the only field this
/// needs; a full TOML parser for one key would be a dependency for nothing.
struct Packages {
    by_dir: Vec<(String, String)>,
}

impl Packages {
    fn new(root: &Path) -> Self {
        let mut by_dir = Vec::new();
        let mut paths = Vec::new();
        let _ = walk_manifests(root, Path::new(""), &mut paths);
        paths.sort();
        for manifest in paths {
            let Ok(text) = std::fs::read_to_string(root.join(&manifest)) else {
                continue;
            };
            let Some(name) = package_name(&text) else {
                continue;
            };
            let dir = match manifest.rsplit_once('/') {
                Some((dir, _)) => format!("{dir}/"),
                None => String::new(),
            };
            by_dir.push((dir, name));
        }
        Self { by_dir }
    }

    fn package_of(&self, path: &str) -> Option<String> {
        self.by_dir
            .iter()
            .filter(|(dir, _)| path.starts_with(dir.as_str()))
            .max_by_key(|(dir, _)| dir.len())
            .map(|(_, name)| name.clone())
    }
}

fn walk_manifests(root: &Path, rel: &Path, out: &mut Vec<String>) -> Result<(), GateError> {
    let dir = root.join(rel);
    let Ok(entries) = std::fs::read_dir(&dir) else {
        return Ok(());
    };
    for entry in entries.flatten() {
        let name = entry.file_name().to_string_lossy().into_owned();
        let child = rel.join(&name);
        if entry.path().is_dir() {
            if !SKIP.contains(&name.as_str()) {
                walk_manifests(root, &child, out)?;
            }
        } else if name == "Cargo.toml" {
            out.push(child.to_string_lossy().replace('\\', "/"));
        }
    }
    Ok(())
}

/// The `name` inside a `[package]` section, without parsing the rest.
fn package_name(text: &str) -> Option<String> {
    let mut in_package = false;
    for line in text.lines() {
        let line = line.trim();
        if line.starts_with('[') {
            in_package = line == "[package]";
            continue;
        }
        if in_package && let Some(rest) = line.strip_prefix("name") {
            let rest = rest.trim_start().strip_prefix('=')?.trim();
            let rest = rest.strip_prefix('"')?.split('"').next()?;
            return Some(rest.to_string());
        }
    }
    None
}

/// A parse error's first line: the message without the source excerpt under it.
fn trim(message: &str) -> String {
    message.lines().next().unwrap_or(message).to_string()
}

#[cfg(test)]
mod tests {
    use super::*;

    /// The visitor is the only thing that counts assertions, so it is checked on a
    /// parsed body rather than through the index, where a zero is ambiguous.
    #[test]
    fn the_visitor_counts_assertion_macros() {
        let file = syn::parse_file(
            "fn t() {\n    assert!(true);\n    assert_eq!(1, 1);\n    println!(\"x\");\n}\n",
        )
        .expect("parse");
        let syn::Item::Fn(item) = &file.items[0] else {
            panic!("expected a fn");
        };
        let mut counter = Asserts::default();
        counter.visit_block(&item.block);
        assert_eq!(counter.count, 2);
    }
}

// ── hydration: the key, the cache, and the incremental pass ─────────────────

/// The index key: what a fact set is a function of (ADR-0027).
///
/// Every input that could change a fact goes in — the tree's contents, the ontology
/// that decided where to look, and the parser's name — so a key change *is* a full
/// rebuild by construction rather than a rule somebody has to remember. Nothing about
/// the machine or the clock enters it.
pub fn key(root: &Path, onto: &Ontology) -> Result<String, GateError> {
    use sha2::{Digest, Sha256};
    let mut paths = Vec::new();
    walk(root, Path::new(""), &mut paths)?;
    paths.sort();
    let mut hasher = Sha256::new();
    hasher.update(b"index-v1\0");
    for path in &paths {
        hasher.update(path.as_bytes());
        hasher.update([0]);
        let bytes =
            std::fs::read(root.join(path)).map_err(|e| GateError::Io(root.join(path), e))?;
        hasher.update(Sha256::digest(&bytes));
        hasher.update([0]);
    }
    // The resolved view, not the document: two documents that judge the same way
    // produce the same facts, and should share an index.
    let shape = serde_json::to_vec(&onto.resolved()).unwrap_or_default();
    hasher.update(Sha256::digest(&shape));
    Ok(format!(
        "sha256:{}",
        hasher
            .finalize()
            .iter()
            .map(|byte| format!("{byte:02x}"))
            .collect::<String>()
    ))
}

/// The on-disk index, one file per key.
///
/// A cache and never a store: deleting the directory costs a rebuild and nothing
/// else, which is what makes it safe to delete when the shape of a fact changes.
#[derive(Debug, Clone)]
pub struct Cache {
    dir: PathBuf,
}

impl Cache {
    pub fn new(dir: impl Into<PathBuf>) -> Self {
        Self { dir: dir.into() }
    }

    fn path(&self, key: &str) -> PathBuf {
        let name = key.replace(':', "-");
        self.dir.join(format!("{name}.json"))
    }

    /// What was indexed under this key, if anything was.
    pub fn load(&self, key: &str) -> Option<Index> {
        let text = std::fs::read_to_string(self.path(key)).ok()?;
        serde_json::from_str(&text).ok()
    }

    pub fn store(&self, key: &str, index: &Index) -> Result<(), GateError> {
        std::fs::create_dir_all(&self.dir).map_err(|e| GateError::Io(self.dir.clone(), e))?;
        let path = self.path(key);
        let text = serde_json::to_string(index)
            .map_err(|e| GateError::Index(format!("could not serialise the index: {e}")))?;
        std::fs::write(&path, text).map_err(|e| GateError::Io(path, e))
    }
}

/// Full hydration: the cache's answer for this key, or a fresh build that is then
/// written for the next one.
pub fn hydrate(root: &Path, onto: &Ontology, cache: &Cache) -> Result<Index, GateError> {
    let key = key(root, onto)?;
    if let Some(index) = cache.load(&key) {
        return Ok(index);
    }
    let index = index_tree(root)?;
    cache.store(&key, &index)?;
    Ok(index)
}

/// Incremental hydration: the changed paths, plus everything that points at them.
///
/// The reverse closure is what makes this legal rather than merely fast. A touched
/// file re-derives its symbols, and then the files that import it, because their
/// resolution depends on what exists — without that, an incremental pass would report
/// a change as untested while the test covering it sits one edge away, which is the
/// wrong-pass failure and not a stale one.
pub fn incremental(root: &Path, base: &Index, changed: &[String]) -> Index {
    let affected = with_dependents(base, changed);
    // Everything the base holds that the change cannot have touched, kept as it is.
    let kept: Vec<Fact> = base
        .facts
        .iter()
        .filter(|fact| {
            let owner = fact.subject.split('#').next().unwrap_or(&fact.subject);
            !affected.iter().any(|path| path == owner)
        })
        .cloned()
        .collect();
    // Only what is still on disk is read again: a deleted file's facts are dropped,
    // and recording it as a file with a gap would invent a failure that did not happen.
    let redo: Vec<String> = {
        let mut paths: Vec<String> = base
            .paths
            .iter()
            .filter(|path| {
                affected.iter().any(|affected| affected == *path) && root.join(path).is_file()
            })
            .cloned()
            .collect();
        for path in changed {
            if root.join(path).is_file() && !paths.contains(path) {
                paths.push(path.clone());
            }
        }
        paths.sort();
        paths
    };
    let fresh = index_files(root, &redo);
    let mut facts = kept;
    facts.extend(fresh.facts);
    facts.sort_by(|a, b| (&a.predicate, &a.subject, &a.id).cmp(&(&b.predicate, &b.subject, &b.id)));
    facts.dedup_by(|a, b| a.id == b.id);

    // The paths the base knew that the change did not take away, plus whatever was
    // re-read: a deleted file leaves the list, and a new one joins it.
    let mut paths: Vec<String> = base
        .paths
        .iter()
        .filter(|path| root.join(path).is_file())
        .cloned()
        .collect();
    paths.extend(redo.iter().cloned());
    paths.sort();
    paths.dedup();

    // Gaps are carried forward the same way facts are: a file the base could not read
    // and this pass did not re-read is still a gap.
    let mut unread: Vec<Gap> = base
        .census
        .unread
        .iter()
        .filter(|gap| !redo.contains(&gap.path) && paths.contains(&gap.path))
        .cloned()
        .collect();
    unread.extend(fresh.census.unread);
    unread.sort_by(|a, b| a.path.cmp(&b.path));
    let parsed = paths.len().saturating_sub(unread.len());

    Index {
        paths,
        facts,
        census: Census {
            files: 0,
            parsed,
            unread,
            unresolved_imports: 0,
        },
    }
    .with_census_totals()
}

/// The changed paths and every file that reaches one, transitively.
fn with_dependents(base: &Index, changed: &[String]) -> Vec<String> {
    let mut affected: Vec<String> = changed.to_vec();
    let edges: Vec<(String, String)> = base
        .facts
        .iter()
        .filter(|fact| fact.predicate == "imports" || fact.predicate == "uses")
        .filter_map(|fact| Some((fact.subject.clone(), fact.values.value_string.clone()?)))
        .collect();
    loop {
        let before = affected.len();
        for (importer, target) in &edges {
            if affected.iter().any(|path| path == target) && !affected.contains(importer) {
                affected.push(importer.clone());
            }
        }
        if affected.len() == before {
            break;
        }
    }
    affected.sort();
    affected
}

impl Index {
    /// Recompute the counts an index reports about itself, so an incremental result
    /// answers the same questions a full one does.
    fn with_census_totals(mut self) -> Index {
        self.census.files = self.paths.len();
        self.census.unresolved_imports = self
            .facts
            .iter()
            .filter(|fact| fact.predicate == "unresolved_import")
            .count();
        self
    }
}
