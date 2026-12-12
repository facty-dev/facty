//! The ontology: what shape a repository is, induced from its tree alone.
//!
//! Nothing here reads the model or the store. Induction is mechanical, so two
//! runs over the same tree produce the same bytes, and a path the ontology does
//! not know is a finding rather than a guess.

use std::collections::BTreeMap;
use std::path::Path;
use std::sync::OnceLock;

use regex::Regex;
use serde::{Deserialize, Serialize};

use crate::{GateError, SourceTree};

pub(crate) fn default_source_pattern() -> String {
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

pub(crate) fn default_test_pattern() -> String {
    "test/unit/**/*.js".into()
}

pub(crate) fn default_assertion_tokens() -> Vec<String> {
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

pub(crate) fn default_config_patterns() -> Vec<String> {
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
pub(crate) fn has_manifest(paths: &[String], manifest: &str) -> bool {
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
    /// How the repository builds and runs itself, as commands.
    #[serde(default)]
    pub build: Build,
    /// The habits the induction calibrated, each with its evidence.
    #[serde(default)]
    pub priors: Vec<Prior>,
    /// Changes this repository lets through that the general rule would stop.
    #[serde(default)]
    pub exemptions: Vec<Exemption>,
}

/// How this repository builds and tests itself.
///
/// Two commands rather than a paragraph: a person reads the paragraph, but a
/// runner has to execute something, and the induction observed the command.
#[derive(Debug, Clone, Serialize, Deserialize, Default, PartialEq)]
pub struct Build {
    #[serde(
        default,
        alias = "build_command",
        skip_serializing_if = "Option::is_none"
    )]
    pub command: Option<String>,
    #[serde(
        default,
        alias = "test_command",
        skip_serializing_if = "Option::is_none"
    )]
    pub test_command: Option<String>,
}

/// One habit the induction observed, with the sample behind it.
///
/// This is the ontology's abductive half: a claim, a rate, and where the rate
/// came from. The field names shorten the Python-era spelling (`convention`,
/// `observed_rate`, `sample_size`) and read it back through aliases, so the
/// documents induction already wrote stay readable.
#[derive(Debug, Clone, Serialize, Deserialize, Default, PartialEq)]
pub struct Prior {
    #[serde(alias = "convention")]
    pub claim: String,
    /// How often it held in the sample, 0.0 to 1.0. Absent when the sample was
    /// too small to state one.
    #[serde(
        default,
        alias = "observed_rate",
        skip_serializing_if = "Option::is_none"
    )]
    pub rate: Option<f64>,
    #[serde(
        default,
        alias = "sample_size",
        skip_serializing_if = "Option::is_none"
    )]
    pub sample: Option<u64>,
    /// Where the rate came from: merge history, a pull request, a document.
    #[serde(default)]
    pub source: String,
}

/// A change this repository lets through, with the case that shows it.
#[derive(Debug, Clone, Serialize, Deserialize, Default, PartialEq)]
pub struct Exemption {
    #[serde(default, alias = "condition")]
    pub claim: String,
    /// What the condition covers. Empty means the document states a condition
    /// without saying what it scopes, and an unscoped condition explains
    /// nothing — it cannot say which change it is about.
    #[serde(default)]
    pub scope: Scope,
    /// The pull request or merge-history entry that shows the exemption in use.
    #[serde(default)]
    pub source: String,
}

/// Globs over changed paths.
#[derive(Debug, Clone, Serialize, Deserialize, Default, PartialEq)]
pub struct Scope {
    #[serde(default)]
    pub paths: Vec<String>,
}

impl Exemption {
    /// Whether this exemption covers a change touching exactly these paths.
    ///
    /// Covers means *every* changed path falls inside the scope: "docs-only
    /// changes are merged without tests" is only true of a change that touches
    /// nothing but docs. An unscoped condition, and an empty change, cover
    /// nothing.
    ///
    /// Returns the sentence a reviewer reads, which is the whole of what an
    /// exemption does — it explains, and the verdict stays the rules'.
    pub fn explains(&self, paths: &[String]) -> Option<crate::Explanation> {
        if paths.is_empty() || self.scope.paths.is_empty() {
            return None;
        }
        if !paths
            .iter()
            .all(|path| self.scope.paths.iter().any(|glob| glob_match(glob, path)))
        {
            return None;
        }
        Some(crate::Explanation {
            claim: self.claim.clone(),
            source: self.source.clone(),
        })
    }
}

impl Ontology {
    /// What the repository already knows about a change touching these paths.
    ///
    /// Ordered by the document, not by the rate: a reader compares two sentences
    /// about the same change, and the first one written is the one somebody
    /// reasoned about.
    pub fn explanations(&self, paths: &[String]) -> Vec<crate::Explanation> {
        self.exemptions
            .iter()
            .filter_map(|exemption| exemption.explains(paths))
            .collect()
    }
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

pub(crate) fn pattern_for(paths: &[String], exclude_non_source: bool) -> String {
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
pub(crate) fn test_shape(path: &str) -> Option<String> {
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
pub(crate) fn test_patterns_for(paths: &[String]) -> (String, Vec<String>) {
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

    let config = config_patterns(&paths);
    let other = other_patterns(
        &paths,
        &source_pattern,
        &tests_pattern,
        &test_extras,
        &config,
    );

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
        // Induction states the shape. Habits and exemptions come from merge
        // history, which this pass does not read; they arrive through the
        // documented shape rather than being guessed here.
        build: Build::default(),
        priors: Vec::new(),
        exemptions: Vec::new(),
    })
}

pub fn glob_match(pattern: &str, path: &str) -> bool {
    expand_braces(pattern)
        .iter()
        .any(|p| glob_match_one(p, path))
}

pub(crate) fn expand_braces(pattern: &str) -> Vec<String> {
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

pub(crate) fn first_path_token(pattern: &str) -> Option<String> {
    static RE: OnceLock<Regex> = OnceLock::new();
    let re = RE.get_or_init(|| Regex::new(r"([\w./@*~-]+(?:/\*\*|/)?)").unwrap());
    re.captures(pattern).map(|caps| caps[1].to_string())
}

pub(crate) fn glob_match_one(pattern: &str, path: &str) -> bool {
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
pub(crate) fn segment_match(pattern: &str, text: &str) -> bool {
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
/// How many files each extension contributes. The count is a fallback signal;
/// a manifest outranks it.
pub(crate) fn count_languages<'a>(code: &'a [String]) -> BTreeMap<&'a str, usize> {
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
pub(crate) fn language_of<'a>(paths: &[String], counts: &BTreeMap<&'a str, usize>) -> &'a str {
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
pub(crate) fn assertion_tokens(language: &str, counts: &BTreeMap<&str, usize>) -> Vec<String> {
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

/// The config patterns this tree needs. The matcher only handles prefix globs,
/// so a root-level file has to be named literally, which is why the
/// hand-authored ontologies list `pyproject.toml`, `uv.lock`, and so on.
fn config_patterns(paths: &[String]) -> Vec<String> {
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
    for path in paths {
        if !path.contains('/') && is_root_config(path) && !config.contains(path) {
            config.push(path.clone());
        }
    }
    config
}

/// Whether a root-level file is configuration by extension or by name.
fn is_root_config(path: &str) -> bool {
    let lower = path.to_lowercase();
    let by_extension = [
        ".toml", ".lock", ".yml", ".yaml", ".md", ".rst", ".txt", ".json", ".cfg", ".ini",
    ]
    .iter()
    .any(|ext| lower.ends_with(ext));
    let by_name = [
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
    by_extension || by_name
}

/// The trees this ontology does not know about, recorded by their top directory
/// so drift can name them without listing every file. A path matching any known
/// pattern is somebody else's business.
fn other_patterns(
    paths: &[String],
    source: &str,
    tests: &str,
    extras: &[String],
    config: &[String],
) -> Vec<String> {
    let mut other: Vec<String> = Vec::new();
    for path in paths {
        if extension(path).is_none() {
            continue;
        }
        let known = glob_match(source, path)
            || glob_match(tests, path)
            || extras.iter().any(|p| glob_match(p, path))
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
    other
}

#[cfg(test)]
mod explained_tests {
    use super::*;

    fn exemption(json: serde_json::Value) -> Exemption {
        serde_json::from_value(json).expect("the documented shape")
    }

    fn changes(paths: &[&str]) -> Vec<String> {
        paths.iter().map(|p| p.to_string()).collect()
    }

    /// Covers means *every* changed path is in scope: a docs-only exemption is
    /// only about a change that touches nothing but docs.
    #[test]
    fn an_exemption_covers_all_of_a_change_or_none_of_it() {
        let docs = exemption(serde_json::json!({
            "claim": "docs-only changes are merged without tests",
            "scope": {"paths": ["docs/**", "*.md"]},
            "source": "PR #7529 (Readme.md only)"
        }));

        assert!(docs.explains(&changes(&["README.md"])).is_some());
        assert!(
            docs.explains(&changes(&["docs/a.md", "README.md"]))
                .is_some()
        );
        assert!(
            docs.explains(&changes(&["README.md", "src/lib.rs"]))
                .is_none(),
            "a change that also touches source is not docs-only"
        );
        assert!(docs.explains(&changes(&[])).is_none(), "nothing changed");
    }

    /// A condition with no scope explains nothing: it cannot say which change it
    /// is about. That is the state the Python-era documents are in.
    #[test]
    fn an_unscoped_condition_explains_nothing() {
        let prose = exemption(serde_json::json!({
            "condition": "docs-only changes are merged without tests",
            "source": "PR #7529"
        }));
        assert_eq!(prose.claim, "docs-only changes are merged without tests");
        assert!(prose.scope.paths.is_empty());
        assert!(prose.explains(&changes(&["README.md"])).is_none());
    }

    /// The documents induction already wrote stay readable: the Python-era
    /// spellings are aliases, and the calibrated half survives the read.
    #[test]
    fn the_documents_induction_wrote_keep_their_priors() {
        let dir = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("../../.facty/ontologies");
        let mut read = 0;
        for entry in std::fs::read_dir(&dir)
            .expect("the induced documents")
            .flatten()
        {
            let text = std::fs::read_to_string(entry.path()).expect("read");
            let onto = Ontology::from_json(&text)
                .unwrap_or_else(|e| panic!("{}: {e}", entry.path().display()));
            if onto.priors.is_empty() && onto.exemptions.is_empty() {
                continue;
            }
            read += 1;
            let prior = &onto.priors[0];
            assert!(
                !prior.claim.is_empty(),
                "{}: a claim",
                entry.path().display()
            );
            assert!(
                prior.rate.is_some() || prior.sample.is_none(),
                "{}: a rate travels with a sample",
                entry.path().display()
            );
        }
        assert!(read >= 1, "at least one induced document has priors");
    }
}
