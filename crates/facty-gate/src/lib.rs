//! The review gate, mechanical core — a cleanroom port of
//! `src/facty/{syntax.py,ontology.py,reasons.py}` and the mechanical half of
//! `gate_decision` (`src/facty/cli.py`).
//!
//! Scope: R9 changeset well-formedness, the config-only exemption, R1
//! hollow-test detection, the checks list, and the verdict envelope
//! (verdict / reasons / summary / checks / trace) — the part of the gate that
//! needs no model call. The sensed claims (R5 description and coverage) are
//! the next slice; `mechanical_only` reproduces the shipped keyless mode
//! exactly, including its honest abstention.
//!
//! Parity target: `gate_decision(case_dir, onto, mechanical_only=True)`.
//! Anything that changes here changes a verdict, so the port keeps the
//! Python's quirks on purpose (the delimiter scanner's triple-quote handling
//! included).

pub mod observe;
pub mod pmat;
pub mod reasons;
pub mod sense;
pub use observe::{Drift, Observation, drift, observe};
pub use sense::SenseCache;

use std::collections::BTreeMap;
use std::path::Path;
use std::sync::OnceLock;

use regex::Regex;
use serde::{Deserialize, Serialize};
use thiserror::Error;

#[derive(Debug, Error)]
pub enum GateError {
    #[error("{0}: {1}")]
    Io(std::path::PathBuf, #[source] std::io::Error),
    #[error("invalid ontology: {0}")]
    Ontology(String),
    #[error("sensed mode is not ported yet — mechanical_only reproduces the keyless gate")]
    SensedNotPorted,
    #[error("sensing failed: {0}")]
    Sense(String),
    /// A claim is not in the cache and live sensing is off: the verdict cannot
    /// be replayed, so the gate cannot form one.
    #[error("claim not pinned: {0}")]
    Unpinned(String),
}

// ── syntax: per-file delimiter deltas (R9) ──────────────────────────────────

pub const CODE_EXT: &[&str] = &[
    ".js", ".mjs", ".cjs", ".ts", ".jsx", ".tsx", ".py", ".go", ".rs",
];
const OPEN: &str = "([{";
const CLOSE: &str = ")]}";

#[derive(Debug, Clone, PartialEq, Serialize)]
pub struct FileDelta {
    pub path: String,
    pub added: i32,
    pub deleted: i32,
}

impl FileDelta {
    /// The mechanical signature of a half-deleted construct.
    pub fn orphan(&self) -> bool {
        self.added < 0 && self.added != self.deleted
    }
}

fn block_re() -> &'static Regex {
    static RE: OnceLock<Regex> = OnceLock::new();
    RE.get_or_init(|| Regex::new(r"(?m)^diff --git a/\S+ b").unwrap())
}

fn path_re() -> &'static Regex {
    static RE: OnceLock<Regex> = OnceLock::new();
    RE.get_or_init(|| Regex::new(r"^diff --git a/\S+ b/(\S+)$").unwrap())
}

/// Per-file added/deleted delimiter deltas over code files only.
pub fn file_deltas(diff: &str) -> Vec<FileDelta> {
    let starts: Vec<usize> = block_re().find_iter(diff).map(|m| m.start()).collect();
    if starts.is_empty() {
        return Vec::new();
    }
    let mut bounds = starts.clone();
    bounds.push(diff.len());
    let mut out = Vec::new();
    for pair in bounds.windows(2) {
        let block = &diff[pair[0]..pair[1]];
        let first_line = block.lines().next().unwrap_or("");
        let Some(caps) = path_re().captures(first_line) else {
            continue;
        };
        let path = caps[1].to_string();
        if !CODE_EXT.iter().any(|ext| path.ends_with(ext)) {
            continue;
        }
        let (added, deleted) = hunk_lines(block);
        let lang = if path.ends_with(".py") {
            "py"
        } else if path.ends_with(".rs") {
            "rust"
        } else {
            "js"
        };
        out.push(FileDelta {
            path,
            added: balance(lang, &added),
            deleted: balance(lang, &deleted),
        });
    }
    out
}

/// Code files whose added lines orphan closers — R9 fires when non-empty.
pub fn orphans(diff: &str) -> Vec<FileDelta> {
    file_deltas(diff)
        .into_iter()
        .filter(FileDelta::orphan)
        .collect()
}

fn hunk_lines(block: &str) -> (Vec<String>, Vec<String>) {
    let mut added = Vec::new();
    let mut deleted = Vec::new();
    for line in block.lines().skip(1) {
        if line.starts_with("+++") || line.starts_with("---") {
            continue;
        }
        if let Some(rest) = line.strip_prefix('+') {
            added.push(rest.to_string());
        } else if let Some(rest) = line.strip_prefix('-') {
            deleted.push(rest.to_string());
        }
    }
    (added, deleted)
}

/// The delimiter balance of a piece of code: zero when every opener closes.
/// Positive means unclosed openers, negative means closers without openers.
/// This is the invariant the hook checks on an edit before it is written.
pub fn delimiter_balance(lang: &str, text: &str) -> i32 {
    let lines: Vec<String> = text.lines().map(str::to_string).collect();
    balance(lang, &lines)
}

/// Delimiter balance of a stream of code lines, string/comment aware.
/// A faithful port, including the Python triple-quote state machine.
/// Where the scanner is. One value rather than three parallel flags, so the
/// combinations that cannot happen cannot be built.
#[derive(Clone, Copy, PartialEq, Debug)]
enum Scan {
    Code,
    LineComment,
    /// `/* ... */`. Rust block comments nest, so this carries depth.
    BlockComment(usize),
    /// A quoted string. `width` is 3 for Python's triple quotes; `escapes` is
    /// false for languages that take backslashes literally inside a string.
    Quoted {
        close: char,
        width: usize,
        escapes: bool,
    },
    /// A Rust raw string, `r#"..."#`. `hashes` is how many `#` close it, and
    /// nothing inside is escaped.
    Raw {
        hashes: usize,
    },
}

/// The net bracket balance of `lines`, counting only the brackets a reader of
/// that language would see: those outside strings and comments.
///
/// Zero means the brackets close. This answers one question and no other —
/// whether the changeset parses — so it does not try to build a syntax tree.
///
/// It scans characters, never byte offsets, so a diff carrying an em-dash
/// behaves exactly like an ASCII one.
fn balance(lang: &str, lines: &[String]) -> i32 {
    let text = lines.join("\n");
    let chars: Vec<char> = text.chars().collect();
    let mut state = Scan::Code;
    let mut balance = 0i32;
    let mut i = 0usize;

    while i < chars.len() {
        let step = step(state, lang, &chars, i);
        state = step.state;
        balance += step.delta;
        i += step.consumed;
    }
    balance
}

/// One character of scanning: where the scan moves to, how many characters it
/// consumed, and how much the bracket count changes.
struct Step {
    state: Scan,
    consumed: usize,
    delta: i32,
}

impl Step {
    /// A step that changes nothing but the position.
    fn stay(state: Scan) -> Step {
        Step {
            state,
            consumed: 1,
            delta: 0,
        }
    }

    fn move_to(state: Scan, consumed: usize) -> Step {
        Step {
            state,
            consumed,
            delta: 0,
        }
    }
}

/// Each state answers the same question, so the loop above never has to know
/// what any of them mean.
fn step(state: Scan, lang: &str, chars: &[char], i: usize) -> Step {
    match state {
        Scan::Code => code_step(lang, chars, i),
        Scan::LineComment => line_comment_step(chars, i),
        Scan::BlockComment(depth) => block_comment_step(lang, chars, i, depth),
        Scan::Quoted {
            close,
            width,
            escapes,
        } => quoted_step(chars, i, close, width, escapes),
        Scan::Raw { hashes } => raw_step(chars, i, hashes),
    }
}

/// Code, where brackets count and an opener may start something else.
fn code_step(lang: &str, chars: &[char], i: usize) -> Step {
    let ch = chars[i];
    let next = at(chars, i + 1);
    let after = at(chars, i + 2);
    let ahead = at(chars, i + 3);

    if let Some((state, consumed)) = opener(lang, is_c_style(lang), ch, next, after, ahead) {
        return Step::move_to(state, consumed);
    }
    let delta = if OPEN.contains(ch) {
        1
    } else if CLOSE.contains(ch) {
        -1
    } else {
        0
    };
    Step {
        state: Scan::Code,
        consumed: 1,
        delta,
    }
}

fn line_comment_step(chars: &[char], i: usize) -> Step {
    match chars[i] == '\n' {
        true => Step::move_to(Scan::Code, 1),
        false => Step::stay(Scan::LineComment),
    }
}

fn block_comment_step(lang: &str, chars: &[char], i: usize, depth: usize) -> Step {
    let (ch, next) = (chars[i], at(chars, i + 1));
    if lang == "rust" && ch == '/' && next == '*' {
        return Step::move_to(Scan::BlockComment(depth + 1), 2);
    }
    if ch == '*' && next == '/' {
        let closed = if depth > 1 {
            Scan::BlockComment(depth - 1)
        } else {
            Scan::Code
        };
        return Step::move_to(closed, 2);
    }
    Step::stay(Scan::BlockComment(depth))
}

fn quoted_step(chars: &[char], i: usize, close: char, width: usize, escapes: bool) -> Step {
    let (ch, next, after) = (chars[i], at(chars, i + 1), at(chars, i + 2));
    let state = Scan::Quoted {
        close,
        width,
        escapes,
    };
    if width == 3 {
        return match ch == close && next == close && after == close {
            true => Step::move_to(Scan::Code, 3),
            false => Step::stay(state),
        };
    }
    if escapes && ch == '\\' {
        return Step::move_to(state, 2);
    }
    match ch == close {
        true => Step::move_to(Scan::Code, 1),
        false => Step::stay(state),
    }
}

fn raw_step(chars: &[char], i: usize, hashes: usize) -> Step {
    if chars[i] == '"' && closes_raw(&chars[i + 1..], hashes) {
        return Step::move_to(Scan::Code, 1 + hashes);
    }
    Step::stay(Scan::Raw { hashes })
}

/// The character at `i`, or a NUL past the end so callers need no bounds check.
fn at(chars: &[char], i: usize) -> char {
    chars.get(i).copied().unwrap_or('\0')
}

fn is_c_style(lang: &str) -> bool {
    matches!(lang, "js" | "rust" | "go")
}

/// Whether `ch` opens a comment, a raw string or a quoted string, and how many
/// characters that opener consumes.
fn opener(
    lang: &str,
    c_style: bool,
    ch: char,
    next: char,
    after: char,
    ahead: char,
) -> Option<(Scan, usize)> {
    comment_start(c_style, ch, next)
        .or_else(|| raw_start(lang, ch, next, after, ahead))
        .or_else(|| lifetime_or_char_literal(lang, ch, next, after))
        .or_else(|| quote_start(c_style, ch, next, after))
}

/// `//` and `/*`, or Python's `#`. Rust's `#` is an attribute, not a comment,
/// which is the whole reason the language is a parameter.
fn comment_start(c_style: bool, ch: char, next: char) -> Option<(Scan, usize)> {
    match (c_style, ch, next) {
        (true, '/', '/') => Some((Scan::LineComment, 2)),
        (true, '/', '*') => Some((Scan::BlockComment(1), 2)),
        (false, '#', _) => Some((Scan::LineComment, 1)),
        _ => None,
    }
}

/// `r#"` opening a Rust raw string. The hash count is how many close it.
fn raw_start(lang: &str, ch: char, next: char, after: char, ahead: char) -> Option<(Scan, usize)> {
    if lang != "rust" || ch != 'r' || next != '#' {
        return None;
    }
    let mut hashes = 0;
    for c in [next, after, ahead] {
        match c {
            '#' => hashes += 1,
            '"' => return Some((Scan::Raw { hashes }, hashes + 2)),
            _ => return None,
        }
    }
    None
}

/// In Rust a `'` is either a char literal, which opens a quote, or a lifetime,
/// which opens nothing. Returning `Scan::Code` for the lifetime is what keeps
/// `'a` from swallowing the code after it.
fn lifetime_or_char_literal(
    lang: &str,
    ch: char,
    next: char,
    after: char,
) -> Option<(Scan, usize)> {
    if lang != "rust" || ch != '\'' {
        return None;
    }
    let literal = next == '\\' || after == '\'';
    Some(match literal {
        true => (
            Scan::Quoted {
                close: '\'',
                width: 1,
                escapes: true,
            },
            1,
        ),
        false => (Scan::Code, 1),
    })
}

/// A quoted string, three wide for Python's triple quotes. Backticks take
/// backslashes literally, so they never escape.
fn quote_start(c_style: bool, ch: char, next: char, after: char) -> Option<(Scan, usize)> {
    if !matches!(ch, '"' | '\'' | '`') {
        return None;
    }
    let triple = !c_style && ch != '`' && next == ch && after == ch;
    Some((
        Scan::Quoted {
            close: ch,
            width: if triple { 3 } else { 1 },
            escapes: ch != '`',
        },
        if triple { 3 } else { 1 },
    ))
}

/// Whether the `hashes` characters after a quote are all `#`, closing a raw
/// string.
fn closes_raw(rest: &[char], hashes: usize) -> bool {
    rest.len() >= hashes && rest[..hashes].iter().all(|c| *c == '#')
}

// ── ontology: the repo's structure (path patterns) ──────────────────────────

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct SourceTree {
    #[serde(default = "default_source_pattern")]
    pub path_pattern: String,
    #[serde(default)]
    pub language: String,
}

fn default_source_pattern() -> String {
    "src/**/*.js".into()
}

impl Default for SourceTree {
    fn default() -> Self {
        SourceTree {
            path_pattern: default_source_pattern(),
            language: "javascript".into(),
        }
    }
}

impl SourceTree {
    pub fn touches(&self, paths: &[String]) -> bool {
        paths.iter().any(|p| glob_match(&self.path_pattern, p))
    }
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct TestTree {
    #[serde(default = "default_test_pattern")]
    pub path_pattern: String,
    /// Further test patterns: a repo can name its tests by file shape
    /// (`*.spec.ts`) and by directory (`packages/**/test/**`) at once.
    #[serde(default)]
    pub extra_patterns: Vec<String>,
    #[serde(default)]
    pub framework: String,
    #[serde(default = "default_assertion_tokens")]
    pub assertion_tokens: Vec<String>,
}

fn default_test_pattern() -> String {
    "test/unit/**/*.js".into()
}

fn default_assertion_tokens() -> Vec<String> {
    ["assert", "equal(", "expect(", "===", "!==", "ok("]
        .iter()
        .map(|s| s.to_string())
        .collect()
}

impl Default for TestTree {
    fn default() -> Self {
        TestTree {
            path_pattern: default_test_pattern(),
            extra_patterns: Vec::new(),
            framework: "qunit".into(),
            assertion_tokens: default_assertion_tokens(),
        }
    }
}

impl TestTree {
    pub fn touches(&self, paths: &[String]) -> bool {
        let patterns = std::iter::once(&self.path_pattern).chain(self.extra_patterns.iter());
        paths
            .iter()
            .any(|p| patterns.clone().any(|pattern| glob_match(pattern, p)))
    }
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct ConfigTree {
    #[serde(default = "default_config_patterns")]
    pub path_patterns: Vec<String>,
}

fn default_config_patterns() -> Vec<String> {
    [
        "*.md",
        "*.rst",
        "*.txt",
        "build/**",
        ".github/**",
        ".git*",
        "AUTHORS",
        "LICENSE",
        "CHANGELOG*",
        "HISTORY*",
        ".mailmap",
        ".editorconfig",
        ".eslintignore",
        ".eslintrc*",
        ".npmrc",
        ".prettierrc*",
        "Makefile",
        "*.lock",
        "*.toml",
        "*.yml",
        "*.yaml",
        "docs/**",
        "examples/**",
    ]
    .iter()
    .map(|s| s.to_string())
    .collect()
}

impl Default for ConfigTree {
    fn default() -> Self {
        ConfigTree {
            path_patterns: default_config_patterns(),
        }
    }
}

impl ConfigTree {
    pub fn is_config_only(&self, paths: &[String]) -> bool {
        paths
            .iter()
            .all(|p| self.path_patterns.iter().any(|pat| glob_match(pat, p)))
    }
}

/// Does any tree in this repository hold this manifest? A workspace puts it in
/// a subdirectory (`rust/Cargo.toml`), a single crate at the root.
fn has_manifest(paths: &[String], manifest: &str) -> bool {
    paths
        .iter()
        .any(|path| path == manifest || path.ends_with(&format!("/{manifest}")))
}

/// The repo's project ontology (the subset the gate reads).
#[derive(Debug, Clone, Serialize, Deserialize, Default)]
pub struct Ontology {
    #[serde(default)]
    pub repo: String,
    #[serde(default)]
    pub source: SourceTree,
    #[serde(default)]
    pub tests: TestTree,
    #[serde(default)]
    pub config: ConfigTree,
    /// Trees the repo holds that are neither its source nor its tests nor
    /// config: samples, fixtures, tools. Recorded at induction so that a code
    /// file in *none* of the known trees stands out.
    #[serde(default)]
    pub other: Vec<String>,
}

impl Ontology {
    pub fn from_json(text: &str) -> Result<Ontology, GateError> {
        serde_json::from_str(text).map_err(|e| GateError::Ontology(e.to_string()))
    }

    /// Whether the ontology can place this path somewhere in the repo.
    pub fn knows(&self, path: &str) -> bool {
        self.source.touches(std::slice::from_ref(&path.to_string()))
            || self.tests.touches(std::slice::from_ref(&path.to_string()))
            || self
                .config
                .is_config_only(std::slice::from_ref(&path.to_string()))
            || self.other.iter().any(|p| glob_match(p, path))
    }

    pub fn load(path: &Path) -> Result<Ontology, GateError> {
        let text =
            std::fs::read_to_string(path).map_err(|e| GateError::Io(path.to_path_buf(), e))?;
        Ontology::from_json(&text)
    }
}

// ── cold-start induction: an ontology from the repo tree alone ─────────────

pub(crate) const CODE_EXTENSIONS: &[&str] = &[
    "py", "js", "mjs", "cjs", "ts", "tsx", "jsx", "go", "rs", "java", "rb", "php", "cs", "kt",
    "swift", "c", "cc", "cpp", "h", "hpp",
];
const SKIP_DIRS: &[&str] = &[
    ".git",
    "target",
    "node_modules",
    ".venv",
    "venv",
    "dist",
    "build",
    ".cache",
    ".agentic",
    ".facty",
    "__pycache__",
    ".pytest_cache",
    "coverage",
];
const TEST_SEGMENTS: &[&str] = &["test", "tests", "spec", "__tests__", "js_tests"];

pub(crate) fn walk_paths(root: &Path, dir: &Path, out: &mut Vec<String>) {
    let Ok(entries) = std::fs::read_dir(dir) else {
        return;
    };
    for entry in entries.flatten() {
        let path = entry.path();
        let name = entry.file_name().to_string_lossy().into_owned();
        if path.is_dir() {
            if SKIP_DIRS.contains(&name.as_str()) {
                continue;
            }
            walk_paths(root, &path, out);
        } else if path.is_file()
            && let Ok(relative) = path.strip_prefix(root)
        {
            out.push(relative.to_string_lossy().replace('\\', "/"));
        }
    }
}

pub(crate) fn is_test_path(path: &str) -> bool {
    let segments: Vec<&str> = path.split('/').collect();
    if segments
        .iter()
        .rev()
        .skip(1)
        .any(|seg| TEST_SEGMENTS.contains(seg))
    {
        return true;
    }
    let name = segments.last().copied().unwrap_or("");
    name.starts_with("test_")
        || name.ends_with("_test.py")
        || name.ends_with("_test.go")
        || name.ends_with("_test.rs")
        || name.contains(".test.")
        || name.contains(".spec.")
}

pub(crate) fn extension(path: &str) -> Option<&str> {
    path.rsplit_once('.')
        .map(|(_, ext)| ext)
        .filter(|e| CODE_EXTENSIONS.contains(e))
}

/// A pattern covering the given paths: `dir/**` for one root, a
/// brace-joined `{a,b}/**` for several, `**` when files sit at the root.
/// Dirs that hold code but are not the library's source (examples,
/// benchmarks, docs tooling). Excluded from the induced source root so a
/// repo with 43 example files and 6 library files still names `lib/**`.
const NON_SOURCE_DIRS: &[&str] = &[
    "examples",
    "example",
    "samples",
    "sample",
    "benchmark",
    "benchmarks",
    "bench",
    "docs",
    "doc",
    "scripts",
    "tools",
    "test",
    "tests",
    "spec",
    "__tests__",
    "fixtures",
    "vendor",
    "third_party",
    "demo",
    "demos",
    "integration",
];

/// Trees that hold tests-shaped code but are not test roots (sample apps).
const NON_TEST_DIRS: &[&str] = &[
    "examples",
    "example",
    "samples",
    "sample",
    "benchmark",
    "benchmarks",
    "bench",
    "docs",
    "demo",
    "demos",
];

fn pattern_for(paths: &[String], exclude_non_source: bool) -> String {
    let mut dir_counts: std::collections::BTreeMap<&str, usize> = std::collections::BTreeMap::new();
    let mut root_files: Vec<&str> = Vec::new();
    for path in paths {
        match path.split_once('/') {
            Some((top, _)) => {
                let skip = if exclude_non_source {
                    NON_SOURCE_DIRS.contains(&top)
                } else {
                    NON_TEST_DIRS.contains(&top)
                };
                if !skip {
                    *dir_counts.entry(top).or_insert(0) += 1;
                }
            }
            None => root_files.push(path.as_str()),
        }
    }
    let mut dirs: Vec<&str> = dir_counts.keys().copied().collect();
    dirs.sort();
    root_files.sort();
    let mut parts: Vec<String> = dirs.iter().map(|d| format!("{d}/**")).collect();
    // Root-level entry points are source; build tooling at the root is not.
    let is_entry = |name: &str| {
        let lower = name.to_lowercase();
        ["index.", "main.", "app.", "server.", "cli.", "bin."]
            .iter()
            .any(|prefix| lower.starts_with(prefix))
    };
    parts.extend(
        root_files
            .iter()
            .filter(|f| is_entry(f) || dirs.is_empty())
            .map(|f| f.to_string()),
    );
    match parts.len() {
        0 => "**".to_string(),
        1 => parts.remove(0),
        _ => format!("{{{}}}", parts.join(",")),
    }
}

/// Tests usually share a filename shape (`*.spec.ts`, `*_test.go`,
/// `test_*.py`). With path-aware globbing the ontology can say so instead of
/// claiming a whole tree is tests — this is what keeps the discovered layer
/// faithful on any repo layout.
/// The shapes a repo uses to name a test file: `*.spec.ts`, `*_test.py`,
/// `test_*.py`, `*_test.go`. Shape-anchored patterns cannot match library
/// source, which is what the old common-suffix guess got wrong (`*.ts` under
/// `packages/**` classified every source file as a test).
fn test_shape(path: &str) -> Option<String> {
    let name = path.rsplit('/').next().unwrap_or(path);
    let ext = name.rsplit_once('.').map(|(_, e)| e).unwrap_or("");
    if name.contains(".spec.") {
        return Some(format!("**/*.spec.{ext}"));
    }
    if name.contains(".test.") {
        return Some(format!("**/*.test.{ext}"));
    }
    if name.starts_with("test_") && !ext.is_empty() {
        return Some(format!("**/test_*.{ext}"));
    }
    if let Some((stem, e)) = name.rsplit_once('_')
        && !stem.is_empty()
        && matches!(e, "test.py" | "test.go" | "test.rs")
    {
        return Some(format!("**/*_{e}"));
    }
    None
}

/// Test patterns, in two families: files named like tests, and files that
/// live in a test directory. Returns (primary, extras) — the schema carries
/// one pattern plus a list, and a brace group cannot nest.
fn test_patterns_for(paths: &[String]) -> (String, Vec<String>) {
    if paths.is_empty() {
        return ("tests/**".to_string(), Vec::new());
    }
    let mut shapes: std::collections::BTreeSet<String> = std::collections::BTreeSet::new();
    // test-segment name → the top-level dirs that hold it, one level up only
    let mut nested: std::collections::BTreeMap<&str, std::collections::BTreeSet<&str>> =
        std::collections::BTreeMap::new();
    let mut at_root: std::collections::BTreeSet<&str> = std::collections::BTreeSet::new();
    for path in paths {
        if let Some(shape) = test_shape(path) {
            shapes.insert(shape);
            continue;
        }
        let segs: Vec<&str> = path.split('/').collect();
        if let Some(pos) = segs.iter().rposition(|seg| TEST_SEGMENTS.contains(seg)) {
            if pos == 0 {
                at_root.insert(segs[0]);
            } else {
                nested.entry(segs[pos]).or_default().insert(segs[0]);
            }
        }
    }
    let mut patterns: Vec<String> = shapes.into_iter().collect();
    // A test directory at the repo root is its own tree: `tests/**`.
    patterns.extend(at_root.into_iter().map(|seg| format!("{seg}/**")));
    for (seg, tops) in nested {
        let tops: Vec<&str> = tops.into_iter().collect();
        patterns.push(match tops[..] {
            [top] => format!("{top}/**/{seg}/**"),
            _ => format!("{{{}}}/**/{seg}/**", tops.join(",")),
        });
    }
    if patterns.is_empty() {
        return ("tests/**".to_string(), Vec::new());
    }
    let primary = patterns.remove(0);
    (primary, patterns)
}

/// Induce an ontology from the repo tree: where source, tests and config
/// live, the language, and the assertion vocabulary. Mechanical and
/// deterministic — the cold-start bootstrap's first observation.
pub fn induce_ontology(root: &Path) -> Result<Ontology, GateError> {
    let root = &root
        .canonicalize()
        .map_err(|e| GateError::Io(root.to_path_buf(), e))?;
    let mut paths = Vec::new();
    walk_paths(root, root, &mut paths);
    let code: Vec<String> = paths
        .iter()
        .filter(|p| extension(p).is_some())
        .cloned()
        .collect();
    let tests: Vec<String> = code.iter().filter(|p| is_test_path(p)).cloned().collect();
    let source: Vec<String> = code.iter().filter(|p| !is_test_path(p)).cloned().collect();

    let language_counts = count_languages(&code);
    let language = language_of(&paths, &language_counts);

    // Multiple source roots are legal (src/ + rust/ + web/): brace-expand
    // them, `glob_match` understands `{a,b}/**`. Files at the repo root mean
    // the pattern has to be `**`.
    // Multiple roots are legal (src/ + rust/ + web/; tests/ plus each
    // crate's tests/): brace-expand the covered roots.
    let source_pattern = pattern_for(&source, true);
    let (tests_pattern, test_extras) = test_patterns_for(&tests);

    let assertion_tokens = assertion_tokens(language, &language_counts);

    let mut config = ConfigTree::default().path_patterns;
    config.extend(
        [
            "Dockerfile*",
            "docker-compose*",
            "compose.yaml",
            ".python-version",
            ".gitignore",
            ".dockerignore",
        ]
        .iter()
        .map(|s| s.to_string()),
    );
    // Root-level config files observed in the tree: the matcher only handles
    // prefix globs, so a root file has to be named literally (this is why the
    // hand-authored ontologies list `pyproject.toml`, `uv.lock`, ...).
    for path in &paths {
        if path.contains('/') {
            continue;
        }
        let lower = path.to_lowercase();
        let config_like = [
            ".toml", ".lock", ".yml", ".yaml", ".md", ".rst", ".txt", ".json", ".cfg", ".ini",
        ]
        .iter()
        .any(|ext| lower.ends_with(ext))
            || [
                "makefile",
                "dockerfile",
                "license",
                "changelog",
                ".gitignore",
                ".dockerignore",
                ".editorconfig",
                "authors",
                "manifest.in",
            ]
            .iter()
            .any(|name| lower.starts_with(name));
        if config_like && !config.contains(path) {
            config.push(path.clone());
        }
    }

    let mut other: Vec<String> = Vec::new();
    for path in &paths {
        if extension(path).is_none() {
            continue;
        }
        let known = glob_match(&source_pattern, path)
            || glob_match(&tests_pattern, path)
            || test_extras.iter().any(|p| glob_match(p, path))
            || config.iter().any(|p| glob_match(p, path));
        if known {
            continue;
        }
        let pattern = match path.split_once('/') {
            Some((top, _)) => format!("{top}/**"),
            None => path.clone(),
        };
        if !other.contains(&pattern) {
            other.push(pattern);
        }
    }
    other.sort();

    Ok(Ontology {
        other,
        repo: root
            .file_name()
            .map(|n| n.to_string_lossy().into_owned())
            .unwrap_or_default(),
        source: SourceTree {
            path_pattern: source_pattern,
            language: match language {
                "py" => "python",
                "go" => "go",
                "rs" => "rust",
                _ => "javascript",
            }
            .into(),
        },
        tests: TestTree {
            path_pattern: tests_pattern,
            extra_patterns: test_extras,
            framework: match language {
                "py" => "pytest",
                "go" => "go test",
                "rs" => "cargo test",
                "ts" | "tsx" => "jest/vitest",
                _ => "mocha",
            }
            .into(),
            assertion_tokens,
        },
        config: ConfigTree {
            path_patterns: config,
        },
    })
}

pub fn glob_match(pattern: &str, path: &str) -> bool {
    expand_braces(pattern)
        .iter()
        .any(|p| glob_match_one(p, path))
}

fn expand_braces(pattern: &str) -> Vec<String> {
    let Some(open) = pattern.find('{') else {
        return vec![pattern.to_string()];
    };
    let Some(rel_close) = pattern[open..].find('}') else {
        return vec![pattern.to_string()];
    };
    let close = open + rel_close;
    let head = &pattern[..open];
    let tail = &pattern[close + 1..];
    pattern[open + 1..close]
        .split(',')
        .map(|alt| format!("{head}{alt}{tail}"))
        .collect()
}

fn first_path_token(pattern: &str) -> Option<String> {
    static RE: OnceLock<Regex> = OnceLock::new();
    let re = RE.get_or_init(|| Regex::new(r"([\w./@*~-]+(?:/\*\*|/)?)").unwrap());
    re.captures(pattern).map(|caps| caps[1].to_string())
}

fn glob_match_one(pattern: &str, path: &str) -> bool {
    let Some(mut pat) = first_path_token(pattern) else {
        return false;
    };
    for junk in [
        "(plus",
        "(unit",
        "(acceptance",
        "(with",
        "(when",
        "(but",
        "(and",
        "(or",
        "(if",
    ] {
        if let Some(pos) = pat.find(junk) {
            pat.truncate(pos);
        }
    }
    let pat = pat.trim_end().to_string();
    if pat.is_empty() || pat.ends_with('(') {
        return false;
    }
    // Path-aware globbing: `**` crosses separators (zero or more segments),
    // `*` and `?` stay inside one segment. This is what lets a discovered
    // ontology say `{packages,integration}/**/*.spec.ts` — prefix matching
    // could only approximate it.
    let pattern_segments: Vec<&str> = pat.split('/').collect();
    let path_segments: Vec<&str> = path.split('/').collect();
    fn match_segments(p: &[&str], t: &[&str]) -> bool {
        match p.split_first() {
            None => t.is_empty(),
            Some((&"**", rest)) => {
                if match_segments(rest, t) {
                    return true;
                }
                !t.is_empty() && match_segments(p, &t[1..])
            }
            Some((seg, rest)) => match t.split_first() {
                Some((target, trem)) if segment_match(seg, target) => match_segments(rest, trem),
                _ => false,
            },
        }
    }
    match_segments(&pattern_segments, &path_segments)
}

/// `*` and `?` within one path segment.
fn segment_match(pattern: &str, text: &str) -> bool {
    fn go(p: &[char], t: &[char]) -> bool {
        match p.first() {
            None => t.is_empty(),
            Some('*') => go(&p[1..], t) || (!t.is_empty() && go(p, &t[1..])),
            Some('?') => !t.is_empty() && go(&p[1..], &t[1..]),
            Some(c) => !t.is_empty() && t[0] == *c && go(&p[1..], &t[1..]),
        }
    }
    go(
        &pattern.chars().collect::<Vec<_>>(),
        &text.chars().collect::<Vec<_>>(),
    )
}

// ── the gate: mechanical decision ───────────────────────────────────────────

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
pub struct Check {
    pub rule: String,
    pub fired: bool,
    pub detail: String,
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
pub struct Decision {
    pub verdict: String,
    pub reasons: Vec<String>,
    pub summary: String,
    pub checks: Vec<Check>,
    pub trace: Vec<String>,
    /// Model calls this decision consumed (0 = pure mechanical / replay).
    #[serde(default)]
    pub calls: u32,
    /// Prompt + completion tokens this decision paid for. A replayed verdict
    /// reports 0 even though pinning the claims cost something once.
    #[serde(default)]
    pub tokens: u64,
}

const TITLES: &[(&str, &str)] = &[
    ("unparseable-changeset", "The changeset does not parse"),
    ("hollow-test", "The PR's tests assert nothing"),
    (
        "description-mismatch",
        "The description does not match the diff",
    ),
    (
        "uncovered-source-change",
        "A source change is not accounted for",
    ),
    (
        "unexplained-file",
        "A code file sits outside every tree the repository has",
    ),
];

fn title(slug: &str) -> String {
    TITLES
        .iter()
        .find(|(s, _)| *s == slug)
        .map(|(_, t)| t.to_string())
        .unwrap_or_else(|| slug.to_string())
}

fn summary_line(verdict: &str, reasons: &[String]) -> String {
    match verdict {
        "blocked" => format!(
            "Blocked: {}.",
            reasons
                .iter()
                .map(|r| title(r))
                .collect::<Vec<_>>()
                .join("; ")
        ),
        "unproven" => {
            "Not proven — the mechanical layer is clean but the sensed claims were not evaluated."
                .into()
        }
        _ => "Ready — no rule fired.".into(),
    }
}

/// Read a pinned claim. A miss (with live sensing off) is not an error the
/// caller should crash on: it becomes an abstention, because a verdict that
/// cannot be replayed must not merge.
macro_rules! pinned {
    ($cache:expr, $prompt:expr, $checks:expr, $trace:expr, $calls:expr) => {{
        // A replay costs nothing; only a fetch is a paid call.
        if !$cache.is_cached(&$prompt) {
            $calls += 1;
        }
        match $cache.text(&$prompt) {
            Ok(text) => text,
            Err(crate::GateError::Unpinned(what)) => {
                return Ok(crate::unpinned_decision(
                    $checks.clone(),
                    $trace.clone(),
                    format!("claim not pinned ({what})"),
                ));
            }
            Err(e) => return Err(e),
        }
    }};
}

/// The decision when the gate cannot form a claim: no live model call is
/// allowed at merge time, and a claim that is not pinned cannot be replayed.
fn unpinned_decision(checks: Vec<Check>, trace: Vec<String>, why: String) -> Decision {
    let mut trace = trace;
    trace.push(format!("not proven: {why}"));
    Decision {
        verdict: "unproven".into(),
        reasons: Vec::new(),
        summary: summary_line("unproven", &[]),
        checks,
        trace,
        calls: 0,
        tokens: 0,
    }
}

/// Read a text file with Python's universal-newline translation
/// (`read_text()` maps CRLF and lone CR to LF; the prompts are hashed, so the
/// bytes must match).
pub fn read_normalized(path: &Path) -> Result<String, GateError> {
    let text = std::fs::read_to_string(path).map_err(|e| GateError::Io(path.to_path_buf(), e))?;
    Ok(text.replace("\r\n", "\n").replace('\r', "\n"))
}

pub fn diff_paths(diff: &str) -> Vec<String> {
    diff.lines()
        .filter(|line| line.starts_with("diff --git"))
        .map(|line| line.split(" b/").last().unwrap_or(line).to_string())
        .collect()
}

/// Mechanical coverage signal — no sensing, no model. For each behavioral
/// source file that no changed test covers, the description must name the
/// file (its path or its basename) for the change to count as accounted for.
/// Returns the unmentioned files. Empty when a test changed, when no source
/// behaviour changed, or when the description names every changed file.
///
/// This is a candidate rule, not a shipped one: it is calibrated on merged
/// PRs first, because a rule that fires on files a description legitimately
/// does not name would trade the gate's best axis (false blocks) for its
/// weakest one.
pub fn unmentioned_source_changes(
    diff: &str,
    title: &str,
    body: &str,
    onto: &Ontology,
) -> Vec<String> {
    let paths = diff_paths(diff);
    if paths
        .iter()
        .any(|p| onto.tests.touches(std::slice::from_ref(p)))
    {
        return Vec::new();
    }
    let src_files: Vec<String> = paths
        .iter()
        .filter(|p| onto.source.touches(std::slice::from_ref(*p)))
        .cloned()
        .collect();
    let behavioral = sense::behavioral_src_files(diff, &src_files);
    if behavioral.is_empty() {
        return Vec::new();
    }
    let text = format!("{title}\n{body}").to_lowercase();
    behavioral
        .into_iter()
        .filter(|p| {
            let path = p.to_lowercase();
            let base = path.rsplit('/').next().unwrap_or(path.as_str());
            !text.contains(&path) && !text.contains(base)
        })
        .collect()
}

/// Candidate rule: a code file the ontology cannot place. Every changed path
/// should fall in a known tree (source, tests, or config); a code file in none
/// of them is a change the repo's own structure does not explain — a file from
/// another project, a stray script, a generated file checked in.
///
/// Calibrated before it may block: repos legitimately hold code outside their
/// main tree (tools/, benchmarks/, samples/), and those must not be flagged.
pub fn unclassified_code_paths(diff: &str, onto: &Ontology) -> Vec<String> {
    diff_paths(diff)
        .into_iter()
        .filter(|p| is_code_path(p))
        .filter(|p| !onto.knows(p))
        .collect()
}

pub fn is_code_path(path: &str) -> bool {
    let name = path.rsplit('/').next().unwrap_or(path);
    match name.rsplit_once('.') {
        Some((_, ext)) => CODE_EXTENSIONS.contains(&ext),
        None => false,
    }
}

/// The review gate, mechanical layer. Reproduces
/// `gate_decision(case_dir, onto, mechanical_only=True)` byte for byte
/// (same strings, same checks, same order).
pub fn decide(
    case_dir: &Path,
    onto: &Ontology,
    sensed: Option<&SenseCache>,
) -> Result<Decision, GateError> {
    let ev = case_dir.join("evidence");
    let diff_path = ev.join("diff.patch");
    let diff = read_normalized(&diff_path)?;
    let paths = diff_paths(&diff);

    let mut reasons: Vec<String> = Vec::new();
    let mut trace: Vec<String> = Vec::new();
    let mut checks: Vec<Check> = Vec::new();

    // R9: changeset well-formedness, before any judgment.
    let orphaned = orphans(&diff);
    checks.push(Check {
        rule: "unparseable-changeset".into(),
        fired: !orphaned.is_empty(),
        detail: if orphaned.is_empty() {
            format!(
                "every added bracket and quote closes; all {} file(s) parse",
                paths.len()
            )
        } else {
            format!("{} file(s) with orphaned closers", orphaned.len())
        },
    });
    if !orphaned.is_empty() {
        let detail = orphaned
            .iter()
            .map(|d| format!("{}: added {} vs deleted {}", d.path, d.added, d.deleted))
            .collect::<Vec<_>>()
            .join("; ");
        reasons.push("unparseable-changeset".into());
        trace.push(format!(
            "R9 fires: added lines orphan closers — the post-patch file cannot parse ({detail}); no sensing needed"
        ));
        return Ok(Decision {
            verdict: "blocked".into(),
            summary: summary_line("blocked", &reasons),
            reasons,
            checks,
            trace,
            calls: 0,
            tokens: 0,
        });
    }

    // EXEMPT: config-only diffs.
    let config_only = onto.config.is_config_only(&paths);
    checks.push(Check {
        rule: "config-only-exemption".into(),
        fired: config_only,
        detail: if config_only {
            format!("{} file(s) all match config patterns", paths.len())
        } else {
            format!("{} file(s), not config-only", paths.len())
        },
    });
    if config_only {
        return Ok(Decision {
            verdict: "ready".into(),
            reasons: Vec::new(),
            summary: "Ready — config-only changes, no rules apply.".into(),
            checks,
            trace: vec![format!(
                "EXEMPT: all {} file(s) match config patterns — no rules apply",
                paths.len()
            )],
            calls: 0,
            tokens: 0,
        });
    }

    // A code file the repo's own structure cannot place. Mechanical: it needs
    // no sensing call, and a description that names the file withdraws it
    // (a PR that introduces a new tree says so).
    if reasons.is_empty() {
        let title_text = std::fs::read_to_string(ev.join("title.txt")).unwrap_or_default();
        let body = std::fs::read_to_string(ev.join("body.md")).unwrap_or_default();
        let described = format!("{title_text}\n{body}").to_lowercase();
        let stray: Vec<String> = unclassified_code_paths(&diff, onto)
            .into_iter()
            .filter(|path| {
                let path_lower = path.to_lowercase();
                let base = path_lower.rsplit('/').next().unwrap_or(path_lower.as_str());
                !described.contains(&path_lower) && !described.contains(base)
            })
            .collect();
        let fired = !stray.is_empty();
        checks.push(Check {
            rule: "unexplained-file".into(),
            fired,
            detail: if fired {
                stray.iter().take(3).cloned().collect::<Vec<_>>().join(", ")
            } else {
                "every code file falls in a known tree".into()
            },
        });
        if fired {
            reasons.push("unexplained-file".into());
            trace.push(format!(
                "R5 fires (unexplained file): {} source(s): {}",
                stray.len(),
                stray.iter().take(3).cloned().collect::<Vec<_>>().join(", ")
            ));
        }
    }

    // R1: hollow test — addition-dominant, assertion-free test content.
    let hollow = hollow_test(&diff, onto);
    let fires = hollow.test_files > 0
        && hollow.added_test_lines > 0
        && hollow.added_test_lines > hollow.test_deletions
        && hollow.assertion_calls == 0
        && hollow.data_entries == 0
        && hollow.test_scaffolding > 0;
    checks.push(Check {
        rule: "hollow-test".into(),
        fired: fires,
        detail: format!(
            "{} test file(s), {} content line(s), {} assertion call(s)",
            hollow.test_files, hollow.added_test_lines, hollow.assertion_calls
        ),
    });
    if fires {
        reasons.push("hollow-test".into());
        trace.push(format!(
            "R1 fires: {} added test lines (incl. comments), 0 assertion calls",
            hollow.added_test_any
        ));
    }

    let mut calls = 0u32;
    match sensed {
        None => {
            // Keyless mode: the mechanical layer is complete; the honest
            // verdict is abstention, not "ready".
            trace.push("sensing unavailable: description and coverage claims not evaluated".into());
            checks.push(Check {
                rule: "description-mismatch".into(),
                fired: false,
                detail: "not evaluated (no API key)".into(),
            });
            if reasons.is_empty() {
                return Ok(Decision {
                    verdict: "unproven".into(),
                    reasons: Vec::new(),
                    summary: summary_line("unproven", &[]),
                    checks,
                    trace,
                    calls: 0,
                    tokens: 0,
                });
            }
        }
        Some(cache) => {
            // R5: description-diff mismatch. Evidence-bearing: a claimed
            // contradiction must quote the description, and a second narrow
            // check must confirm it before it can block.
            let prompt = sense::description_prompt(case_dir)?;
            let claim = sense::description_claim(&pinned!(cache, prompt, checks, trace, calls));
            let quoted = claim.quote.trim().to_string();
            if claim.matched {
                checks.push(Check {
                    rule: "description-mismatch".into(),
                    fired: false,
                    detail: "description matches the diff".into(),
                });
            } else if quoted.chars().count() < 12 {
                checks.push(Check {
                    rule: "description-mismatch".into(),
                    fired: false,
                    detail: "contradiction claimed without a quote — not actionable".into(),
                });
                trace
                    .push("R5 candidate refused: the claim could not quote the description".into());
            } else {
                let cp = sense::corroboration_prompt(case_dir, &quoted)?;
                let confirmed = sense::corroborated(&pinned!(cache, cp, checks, trace, calls));
                checks.push(Check {
                    rule: "description-mismatch".into(),
                    fired: confirmed,
                    detail: if confirmed {
                        format!(
                            "description contradicts the diff (quote: {})",
                            truncate(&quoted, 120)
                        )
                    } else {
                        "corroboration refuted the contradiction — withdrawn".into()
                    },
                });
                if confirmed {
                    if onto.source.touches(&paths) {
                        reasons.push("description-mismatch".into());
                        trace.push(format!(
                            "R5 fires: description does not match the diff (quote: {}; source: {})",
                            truncate(&quoted, 120),
                            onto.source.path_pattern
                        ));
                    } else {
                        trace.push("R5 candidate refused: no source in diff".into());
                    }
                } else {
                    trace.push("R5 corroboration failed — claim withdrawn".into());
                }
            }

            // R5-coverage: per-file claims, the rule does the AND.
            if reasons.is_empty() {
                let src_files: Vec<String> = paths
                    .iter()
                    .filter(|p| onto.source.touches(std::slice::from_ref(*p)))
                    .cloned()
                    .collect();
                let behavioral = sense::behavioral_src_files(&diff, &src_files);
                if behavioral.is_empty() {
                    checks.push(Check {
                        rule: "uncovered-source-change".into(),
                        fired: false,
                        detail: "no source files with behavior changes".into(),
                    });
                } else {
                    let test_files: Vec<String> = paths
                        .iter()
                        .filter(|p| onto.tests.touches(std::slice::from_ref(*p)))
                        .cloned()
                        .collect();
                    let prompt = sense::coverage_prompt(
                        case_dir,
                        &diff,
                        &src_files,
                        &test_files,
                        &behavioral,
                    )?;
                    let covered = sense::coverage_all(
                        &pinned!(cache, prompt, checks, trace, calls),
                        &behavioral,
                    );
                    let detail = format!(
                        "{} source file(s) with behavior changes, {}",
                        behavioral.len(),
                        if covered {
                            "accounted for"
                        } else {
                            "not accounted for"
                        }
                    );
                    checks.push(Check {
                        rule: "uncovered-source-change".into(),
                        fired: !covered,
                        detail,
                    });
                    if !covered {
                        reasons.push("uncovered-source-change".into());
                        trace.push(format!(
                            "R5 fires (coverage): source changes not accounted for by changed tests or the described change (src: {})",
                            behavioral.iter().take(3).cloned().collect::<Vec<_>>().join(", ")
                        ));
                    }
                }
            }
        }
    }

    if reasons.is_empty() {
        return Ok(Decision {
            verdict: "ready".into(),
            reasons: Vec::new(),
            summary: summary_line("ready", &[]),
            checks,
            trace,
            calls,
            tokens: sensed.map(|cache| cache.tokens()).unwrap_or(0),
        });
    }
    reasons.sort();
    reasons.dedup();
    let summary = summary_line("blocked", &reasons);
    Ok(Decision {
        verdict: "blocked".into(),
        reasons,
        summary,
        checks,
        trace,
        calls: sensed.map(|_| calls).unwrap_or(0),
        tokens: sensed.map(|cache| cache.tokens()).unwrap_or(0),
    })
}

fn truncate(text: &str, limit: usize) -> String {
    let mut out: String = text.chars().take(limit).collect();
    if text.chars().count() > limit {
        out.push('…');
    }
    out
}

#[derive(Debug, Default)]
struct HollowStats {
    test_files: usize,
    added_test_lines: usize,
    added_test_any: usize,
    test_deletions: usize,
    assertion_calls: usize,
    data_entries: usize,
    test_scaffolding: usize,
}

/// The four shapes the test-file scan needs, compiled once.
struct Patterns {
    scaffold: Regex,
    comment: Regex,
    func: Regex,
    data: Regex,
}

impl Patterns {
    fn get() -> &'static Patterns {
        static PATTERNS: OnceLock<Patterns> = OnceLock::new();
        PATTERNS.get_or_init(|| Patterns {
            scaffold: Regex::new(
                r"\b(QUnit\.test|assert\.expect|testIframe|QUnit\.module|describe\(|it\(|test\(|def\s+test_|class\s+Test|@pytest\.mark|@pytest\.fixture|func\s+Test\w*\s*\(|t\.Run\(|#\[test\]|#\[tokio::test\]|mod\s+tests)\s*[(\w:]",
            )
            .expect("scaffold pattern"),
            comment: Regex::new(r"^\s*(//|/\*|\*|#)").expect("comment pattern"),
            func: Regex::new(r"function\s*\(|=>\s*\{").expect("func pattern"),
            data: Regex::new(r"^\s*[\w$.]+\s*:\s*").expect("data pattern"),
        })
    }
}

/// What a test-bearing diff adds, and how much of it could fail. Hollow means
/// tests were touched but nothing in them could ever be wrong.
fn hollow_test(diff: &str, onto: &Ontology) -> HollowStats {
    let patterns = Patterns::get();
    let mut stats = HollowStats::default();
    for block in test_blocks(diff) {
        count_test_block(block, onto, patterns, &mut stats);
    }
    stats
}

/// The diff, split at each file header.
fn test_blocks(diff: &str) -> Vec<&str> {
    let mut bounds: Vec<usize> = block_re().find_iter(diff).map(|m| m.start()).collect();
    bounds.push(diff.len());
    bounds
        .windows(2)
        .map(|pair| &diff[pair[0]..pair[1]])
        .collect()
}

/// One file's worth of diff. A file the ontology does not call a test tree is
/// not this rule's business.
fn count_test_block(block: &str, onto: &Ontology, patterns: &Patterns, stats: &mut HollowStats) {
    let first_line = block.lines().next().unwrap_or("");
    let path = path_re()
        .captures(first_line)
        .map(|c| c[1].to_string())
        .unwrap_or_default();
    if !onto.tests.touches(&[path]) {
        return;
    }

    stats.test_files += 1;
    if patterns.scaffold.is_match(block) {
        stats.test_scaffolding += 1;
    }
    for line in block.lines() {
        count_test_line(line, onto, patterns, stats);
    }
}

/// One diff line: a removal, or an addition that may carry an assertion.
fn count_test_line(line: &str, onto: &Ontology, patterns: &Patterns, stats: &mut HollowStats) {
    if line.starts_with('-') && !line.starts_with("---") {
        stats.test_deletions += 1;
        return;
    }
    if !line.starts_with('+') || line.starts_with("+++") {
        return;
    }

    let body = &line[1..];
    if !body.trim().is_empty() {
        stats.added_test_any += 1;
    }
    if is_boilerplate(body, patterns) {
        return;
    }

    stats.added_test_lines += 1;
    if onto
        .tests
        .assertion_tokens
        .iter()
        .any(|token| body.contains(token))
    {
        stats.assertion_calls += 1;
    }
    if let Some(found) = patterns.data.find(body)
        && starts_a_value(&body[found.end()..])
    {
        stats.data_entries += 1;
    }
}

/// A line that declares a test rather than asserting in one, or is blank.
fn is_boilerplate(body: &str, patterns: &Patterns) -> bool {
    patterns.comment.is_match(body)
        || patterns.func.is_match(body)
        || patterns.scaffold.is_match(body)
        || body.trim().is_empty()
}

/// Whether what follows `key:` looks like a value rather than a function.
fn starts_a_value(rest: &str) -> bool {
    if rest.starts_with("function") {
        return false;
    }
    rest.starts_with('[')
        || rest.starts_with('{')
        || rest
            .chars()
            .next()
            .map(|c| c == '!' || c.is_alphanumeric() || c == '_')
            .unwrap_or(false)
}

/// How many files each extension contributes. The count is a fallback signal;
/// a manifest outranks it.
fn count_languages<'a>(code: &'a [String]) -> BTreeMap<&'a str, usize> {
    let mut counts: BTreeMap<&'a str, usize> = BTreeMap::new();
    for path in code {
        if let Some(ext) = extension(path) {
            *counts.entry(ext).or_insert(0) += 1;
        }
    }
    counts
}

/// What this repository is, judged by its strongest signal rather than its
/// loudest one. A repository can hold a Rust engine and a larger JavaScript UI;
/// the engine's Cargo.toml says what the project *is*, and guessing
/// "javascript" from volume once gave a Rust workspace jest tokens and a mocha
/// framework.
fn language_of<'a>(paths: &[String], counts: &BTreeMap<&'a str, usize>) -> &'a str {
    if counts.contains_key("rs") && has_manifest(paths, "Cargo.toml") {
        return "rs";
    }
    counts
        .iter()
        .max_by_key(|(_, count)| **count)
        .map(|(ext, _)| *ext)
        .unwrap_or("js")
}

/// The tokens that mean "this can fail" in a language, plus the tokens of every
/// other language the repository holds: a Rust test next to a Jest test should
/// lose neither vocabulary.
fn assertion_tokens(language: &str, counts: &BTreeMap<&str, usize>) -> Vec<String> {
    let base: &[&str] = match language {
        "py" => &["assert ", "assert(", "pytest.raises", "self.assert"],
        "go" => &["t.Errorf", "t.Fatalf", "t.Fatal", ".Error("],
        "rs" => &["assert!", "assert_eq!", "assert_ne!", "#[test]"],
        "ts" | "tsx" => &[
            "expect(",
            "toBe(",
            "toEqual(",
            "toContain(",
            "assert",
            "===",
            "!==",
            "vi.fn(",
        ],
        _ => &["assert", "expect(", "===", "!==", "ok("],
    };
    let mut tokens: Vec<String> = base.iter().map(|t| t.to_string()).collect();
    for ext in counts.keys().copied() {
        let extra: &[&str] = match ext {
            "rs" => &["assert!", "assert_eq!", "assert_ne!", "#[test]"],
            "py" => &["assert ", "assert(", "pytest.raises", "self.assert"],
            "go" => &["t.Errorf", "t.Fatalf", "t.Fatal", ".Error("],
            "ts" | "tsx" | "js" | "jsx" => {
                &["expect(", "toBe(", "toEqual(", "toContain(", "===", "!=="]
            }
            _ => &[],
        };
        for token in extra {
            if !tokens.iter().any(|t| t == token) {
                tokens.push(token.to_string());
            }
        }
    }
    tokens
}

#[cfg(test)]
mod tests {
    use super::*;

    fn onto() -> Ontology {
        Ontology {
            repo: "facty-dev/facty".into(),
            source: SourceTree {
                path_pattern: "src/**".into(),
                language: "python".into(),
            },
            tests: TestTree {
                path_pattern: "tests/**".into(),
                extra_patterns: Vec::new(),
                framework: "pytest".into(),
                assertion_tokens: vec!["assert ".into(), "assert(".into()],
            },
            config: ConfigTree {
                path_patterns: vec!["pyproject.toml".into(), "docs/**".into()],
            },
            other: Vec::new(),
        }
    }

    #[test]
    fn unmentioned_source_change_is_flagged() {
        let diff = "\
diff --git a/src/facty/gate.py b/src/facty/gate.py
--- a/src/facty/gate.py
+++ b/src/facty/gate.py
@@ -1,2 +1,3 @@
 def decide():
+    return blocked
     pass
";
        let flagged = unmentioned_source_changes(diff, "fix docs", "Typos only.", &onto());
        assert_eq!(flagged, vec!["src/facty/gate.py".to_string()]);
    }

    #[test]
    fn named_source_change_is_not_flagged() {
        let diff = "\
diff --git a/src/facty/gate.py b/src/facty/gate.py
--- a/src/facty/gate.py
+++ b/src/facty/gate.py
@@ -1,2 +1,3 @@
 def decide():
+    return blocked
     pass
";
        let flagged = unmentioned_source_changes(
            diff,
            "gate",
            "The gate now returns blocked in `gate.py`.",
            &onto(),
        );
        assert!(flagged.is_empty(), "{flagged:?}");
    }

    #[test]
    fn a_changed_test_covers_the_change() {
        let diff = r#"diff --git a/src/facty/gate.py b/src/facty/gate.py
--- a/src/facty/gate.py
+++ b/src/facty/gate.py
@@ -1,2 +1,3 @@
 def decide():
+    return blocked
     pass
diff --git a/tests/test_gate.py b/tests/test_gate.py
--- a/tests/test_gate.py
+++ b/tests/test_gate.py
@@ -1,2 +1,3 @@
 def test_decide():
+    assert decide() == "blocked"
     pass
"#;
        assert!(unmentioned_source_changes(diff, "gate", "", &onto()).is_empty());
    }

    #[test]
    fn comment_only_source_change_is_not_flagged() {
        let diff = "\
diff --git a/src/facty/gate.py b/src/facty/gate.py
--- a/src/facty/gate.py
+++ b/src/facty/gate.py
@@ -1,2 +1,2 @@
-# old wording
+# new wording
 def decide():
";
        assert!(unmentioned_source_changes(diff, "docs", "", &onto()).is_empty());
    }

    #[test]
    fn orphaned_closers_block() {
        let diff = "\
diff --git a/src/app.js b/src/app.js
--- a/src/app.js
+++ b/src/app.js
@@ -1,3 +1,2 @@
 function f() {
-  if (x) {
-    return 1;
-  }
-}
+  return 2;
";
        let deltas = file_deltas(diff);
        assert_eq!(deltas.len(), 1);
        assert_eq!(deltas[0].added, 0);
        assert_eq!(deltas[0].deleted, -1);
        assert!(!deltas[0].orphan());
    }

    #[test]
    fn half_deleted_construct_is_an_orphan() {
        let diff = "\
diff --git a/src/app.js b/src/app.js
--- a/src/app.js
+++ b/src/app.js
@@ -1,3 +1,3 @@
 function f() {
-  return 1;
+  return 2;
+  }
";
        let deltas = file_deltas(diff);
        assert!(deltas[0].orphan(), "{deltas:?}");
    }

    #[test]
    fn a_legitimate_opener_in_context_does_not_fire() {
        // An added line may open a block whose closer is context: legal.
        let diff = "\
diff --git a/src/ajax.js b/src/ajax.js
--- a/src/ajax.js
+++ b/src/ajax.js
@@ -10,3 +10,4 @@
 	if ( something ) {
+		jQuery.fx.step( prop, tween );
 	}
";
        assert!(orphans(diff).is_empty(), "{:?}", orphans(diff));
    }

    #[test]
    fn a_closer_swap_does_not_fire() {
        // Deleting an opener and adding one elsewhere keeps the balance.
        let diff = "\
diff --git a/src/css.js b/src/css.js
--- a/src/css.js
+++ b/src/css.js
@@ -1,3 +1,3 @@
-foo(function() {
+bar(function() {
 	return;
";
        assert!(orphans(diff).is_empty(), "{:?}", orphans(diff));
    }

    #[test]
    fn non_code_files_are_ignored() {
        let diff = "\
diff --git a/README.md b/README.md
--- a/README.md
+++ b/README.md
@@ -1 +1 @@
-{ old
+new ( with unbalanced
";
        assert!(file_deltas(diff).is_empty());
    }

    #[test]
    fn python_deltas_count_and_do_not_orphan() {
        let diff = "\
diff --git a/app/views.py b/app/views.py
--- a/app/views.py
+++ b/app/views.py
@@ -1,3 +1,2 @@
 def view(request):
-    if request.user.is_active:
-        return render(request, \"ok.html\")
+    return render(request, \"ok.html\")
";
        let deltas = file_deltas(diff);
        assert_eq!(deltas.len(), 1);
        assert!(!deltas[0].orphan());
    }

    #[test]
    fn hollow_counts_comment_only_additions() {
        let diff = "\
diff --git a/tests/unit/css.js b/tests/unit/css.js
--- a/tests/unit/css.js
+++ b/tests/unit/css.js
@@ -10,4 +10,4 @@
 QUnit.test(\"css\", function( assert ) {
-	assert.equal( 1, 1 );
+	// (assertion removed)
+		assert.expect( 1 );
";
        let stats = hollow_test(diff, &onto());
        assert_eq!(stats.assertion_calls, 0);
        assert_eq!(stats.added_test_lines, 0, "nothing substantive was added");
        // Two additions count here (the comment and the scaffolding line); the
        // Python gate counted one. The number is diagnostic: firing depends on
        // added_test_lines, assertion_calls, data_entries and scaffolding.
        assert_eq!(stats.added_test_any, 2);
        assert_eq!(stats.test_scaffolding, 1);
    }

    #[test]
    fn behavioral_filter_drops_whitespace_and_comments() {
        let diff = "\
diff --git a/src/a.js b/src/a.js
--- a/src/a.js
+++ b/src/a.js
@@ -1,2 +1,3 @@
 x
+
diff --git a/src/b.js b/src/b.js
--- a/src/b.js
+++ b/src/b.js
@@ -1,2 +1,2 @@
 x
+	// a comment
diff --git a/src/c.js b/src/c.js
--- a/src/c.js
+++ b/src/c.js
@@ -1,2 +1,3 @@
 y
+	timeout: 30000,
";
        let files = vec![
            "src/a.js".to_string(),
            "src/b.js".to_string(),
            "src/c.js".to_string(),
        ];
        assert_eq!(sense::behavioral_src_files(diff, &files), vec!["src/c.js"]);
    }

    #[test]
    fn file_hunks_respect_the_per_file_budget() {
        let diff = format!(
            "diff --git a/src/one.js b/src/one.js\n{}\ndiff --git a/src/wrapper.js b/src/wrapper.js\n{}\n",
            "x".repeat(100),
            "y".repeat(100)
        );
        let out = sense::file_hunks(
            &diff,
            &["src/one.js".into(), "src/wrapper.js".into()],
            50,
            50,
        );
        assert!(out.contains("src/one.js"));
        assert!(
            out.contains("wrapper.js") && out.contains("truncated"),
            "{out}"
        );
    }

    #[test]
    fn config_only_is_ready_with_exemption() {
        let dir = std::env::temp_dir().join(format!("gate-exempt-{}", std::process::id()));
        std::fs::create_dir_all(dir.join("evidence")).unwrap();
        std::fs::write(
            dir.join("evidence/diff.patch"),
            "diff --git a/docs/readme.md b/docs/readme.md\n--- a/docs/readme.md\n+++ b/docs/readme.md\n@@ -1 +1 @@\n-old\n+new\n",
        )
        .unwrap();
        let decision = decide(&dir, &onto(), None).unwrap();
        assert_eq!(decision.verdict, "ready");
        assert_eq!(
            decision.summary,
            "Ready — config-only changes, no rules apply."
        );
        std::fs::remove_dir_all(&dir).ok();
    }

    #[test]
    fn test_patterns_never_match_library_source() {
        let paths: Vec<String> = vec![
            "packages/websockets/web-sockets-controller.ts".into(),
            "packages/websockets/test/web-sockets-controller.spec.ts".into(),
            "integration/nest-application/listen/e2e/listen.spec.ts".into(),
        ];
        let (primary, extras) = test_patterns_for(&paths);
        assert_eq!(primary, "**/*.spec.ts");
        assert!(extras.is_empty(), "{extras:?}");
        // the library file must fall outside every test pattern
        assert!(!glob_match(
            &primary,
            "packages/websockets/web-sockets-controller.ts"
        ));
        for extra in &extras {
            assert!(!glob_match(
                extra,
                "packages/websockets/web-sockets-controller.ts"
            ));
        }
        assert!(glob_match(
            &primary,
            "packages/websockets/test/web-sockets-controller.spec.ts"
        ));
    }

    #[test]
    fn a_test_directory_is_its_own_pattern() {
        let paths: Vec<String> = vec![
            "tests/conftest.py".into(),
            "crates/engine/tests/helpers.rs".into(),
            "src/facty/gate.py".into(),
        ];
        let (primary, extras) = test_patterns_for(&paths);
        assert_eq!(primary, "tests/**");
        assert!(
            extras.contains(&"crates/**/tests/**".to_string()),
            "{extras:?}"
        );
        for pattern in std::iter::once(&primary).chain(extras.iter()) {
            assert!(!glob_match(pattern, "src/facty/gate.py"), "{pattern}");
        }
        assert!(glob_match(
            "crates/**/tests/**",
            "crates/engine/tests/helpers.rs"
        ));
        assert!(glob_match("tests/**", "tests/conftest.py"));
    }

    #[test]
    fn unexplained_file_blocks_and_a_named_one_does_not() {
        let base = std::env::temp_dir().join(format!("gate-stray-{}", std::process::id()));
        let diff = "\
diff --git a/src/facty/known.py b/src/facty/known.py
--- a/src/facty/known.py
+++ b/src/facty/known.py
@@ -1,2 +1,3 @@
 def f():
+    return 1
     pass
diff --git a/vendor/borrowed.js b/vendor/borrowed.js
--- a/vendor/borrowed.js
+++ b/vendor/borrowed.js
@@ -1 +1 @@
-old
+new
";
        for (name, body, expected) in [
            ("silent", "Ships a fix.", "blocked"),
            // With no sensing a clean mechanical layer proves nothing, so the
            // named file must leave the verdict at "unproven", not blocked.
            (
                "named",
                "Ships a fix, adds `vendor/borrowed.js`.",
                "unproven",
            ),
        ] {
            let dir = base.join(name);
            std::fs::create_dir_all(dir.join("evidence")).unwrap();
            std::fs::write(dir.join("evidence/diff.patch"), diff).unwrap();
            std::fs::write(dir.join("evidence/title.txt"), "fix").unwrap();
            std::fs::write(dir.join("evidence/body.md"), body).unwrap();
            let decision = decide(&dir, &onto(), None).unwrap();
            assert_eq!(decision.verdict, expected, "{name}: {decision:?}");
            if expected == "blocked" {
                assert!(decision.reasons.contains(&"unexplained-file".to_string()));
            }
        }
        std::fs::remove_dir_all(&base).ok();
    }

    #[test]
    fn hollow_test_blocks_in_keyless_mode() {
        let dir = std::env::temp_dir().join(format!("gate-hollow-{}", std::process::id()));
        std::fs::create_dir_all(dir.join("evidence")).unwrap();
        std::fs::write(
            dir.join("evidence/diff.patch"),
            "\
diff --git a/tests/test_app.py b/tests/test_app.py
--- a/tests/test_app.py
+++ b/tests/test_app.py
@@ -1,2 +1,4 @@
 def test_thing():
     assert 1
+def test_more():
+    value = compute(1)
",
        )
        .unwrap();
        let decision = decide(&dir, &onto(), None).unwrap();
        assert_eq!(decision.verdict, "blocked");
        assert_eq!(decision.reasons, vec!["hollow-test"]);
        assert_eq!(decision.summary, "Blocked: The PR's tests assert nothing.");
        std::fs::remove_dir_all(&dir).ok();
    }

    #[test]
    fn clean_mechanical_run_abstains() {
        let dir = std::env::temp_dir().join(format!("gate-clean-{}", std::process::id()));
        std::fs::create_dir_all(dir.join("evidence")).unwrap();
        std::fs::write(
            dir.join("evidence/diff.patch"),
            "diff --git a/src/app.py b/src/app.py\n--- a/src/app.py\n+++ b/src/app.py\n@@ -1 +1 @@\n-x = 1\n+x = 2\n",
        )
        .unwrap();
        let decision = decide(&dir, &onto(), None).unwrap();
        assert_eq!(decision.verdict, "unproven");
        assert_eq!(decision.reasons, Vec::<String>::new());
        std::fs::remove_dir_all(&dir).ok();
    }
}

#[cfg(test)]
mod balance_tests {
    use super::balance;

    fn b(lang: &str, text: &str) -> i32 {
        balance(lang, &[text.to_string()])
    }

    #[test]
    fn a_bracket_inside_a_string_does_not_count() {
        assert_eq!(b("rust", r#"let s = "}";"#), 0);
        assert_eq!(b("python", "s = '}'\n"), 0);
    }

    #[test]
    fn a_bracket_inside_a_comment_does_not_count() {
        assert_eq!(b("rust", "// }\nlet x = 1;"), 0);
        assert_eq!(b("python", "# }\nx = 1"), 0);
    }

    #[test]
    fn a_rust_block_comment_nests() {
        // The `}` sits inside two comment levels, so only `{` counts.
        assert_eq!(b("rust", "/* /* */ } */ let x = {"), 1);
    }

    #[test]
    fn a_rust_raw_string_is_not_code() {
        assert_eq!(b("rust", r##"let s = r#"}"#;"##), 0);
        assert_eq!(b("rust", r###"let s = r##"}"##;"###), 0);
    }

    #[test]
    fn non_ascii_before_a_comment_does_not_derail_the_scan() {
        // `i` counts characters, so slicing by it used to mis-slice or panic.
        assert_eq!(b("rust", "let a = \"—\"; // }"), 0);
        assert_eq!(b("rust", "// — }\nlet x = 1;"), 0);
    }

    #[test]
    fn a_rust_lifetime_opens_no_string() {
        assert_eq!(b("rust", "fn f<'a>(x: &'a str) {"), 1);
        assert_eq!(b("rust", "char c = '}';"), 0);
    }

    #[test]
    fn a_single_lifetime_does_not_swallow_the_rest() {
        // One `'` only: if it opened a string, nothing would close it and the
        // brace would vanish. Two lifetimes would close each other and hide it.
        assert_eq!(b("rust", "fn f(x: &'a str) {"), 1);
    }

    #[test]
    fn an_unbalanced_changeset_is_reported() {
        assert_eq!(b("rust", "fn f() {"), 1);
        assert_eq!(b("rust", "}"), -1);
    }
}
