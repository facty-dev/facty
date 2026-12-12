//! Discovery rungs: what the harness observes about a repo before any pack
//! exists.
//!
//! The base ontology is committed (artifact shapes, the gate's generic rules,
//! glob semantics). Everything project-level — where source and tests live,
//! which frameworks are in play, which files carry the repo's own written
//! conventions — is discovered from the tree and the history. These are the
//! structured observations a sensing loop reads; the drift report keeps the
//! discovery honest as the repo evolves.

use std::collections::BTreeMap;
use std::path::Path;

use serde::Serialize;

use crate::{CODE_EXTENSIONS, GateError, Ontology, is_test_path, walk_paths};

#[derive(Debug, Clone, Serialize)]
pub struct TopLevel {
    pub name: String,
    pub code: usize,
    pub tests: usize,
}

#[derive(Debug, Clone, Serialize)]
pub struct Marker {
    pub kind: String,
    pub path: String,
}

#[derive(Debug, Clone, Serialize)]
pub struct Observation {
    pub repo: String,
    pub files: usize,
    pub code_files: usize,
    pub test_files: usize,
    pub languages: BTreeMap<String, usize>,
    pub top_level: Vec<TopLevel>,
    pub test_frameworks: Vec<String>,
    pub markers: Vec<Marker>,
    pub conventions: Vec<String>,
    pub has_git: bool,
}

const CONVENTION_FILES: &[&str] = &[
    "AGENTS.md",
    "CONTRIBUTING",
    "CONVENTIONS",
    "CODE_OF_CONDUCT",
    "SECURITY",
    "CODEOWNERS",
    "PULL_REQUEST_TEMPLATE",
    "ARCHITECTURE",
];

const MARKER_FILES: &[(&str, &str)] = &[
    ("python", "pyproject.toml"),
    ("python", "setup.py"),
    ("node", "package.json"),
    ("go", "go.mod"),
    ("rust", "Cargo.toml"),
    ("make", "Makefile"),
    ("docker", "Dockerfile"),
    ("github-actions", ".github/workflows"),
];

fn extension(path: &str) -> Option<&str> {
    path.rsplit_once('.')
        .map(|(_, ext)| ext)
        .filter(|e| CODE_EXTENSIONS.contains(e))
}

pub fn observe(root: &Path) -> Result<Observation, GateError> {
    let root = &root
        .canonicalize()
        .map_err(|e| GateError::Io(root.to_path_buf(), e))?;
    let mut paths = Vec::new();
    walk_paths(root, root, &mut paths);

    let mut languages: BTreeMap<String, usize> = BTreeMap::new();
    let mut top_level: BTreeMap<String, TopLevel> = BTreeMap::new();
    let mut code_files = 0;
    let mut test_files = 0;
    for path in &paths {
        let Some(ext) = extension(path) else { continue };
        code_files += 1;
        *languages.entry(ext.to_string()).or_insert(0) += 1;
        let top = path.split('/').next().unwrap_or(path).to_string();
        if path.contains('/') {
            let entry = top_level.entry(top.clone()).or_insert(TopLevel {
                name: top,
                code: 0,
                tests: 0,
            });
            if is_test_path(path) {
                entry.tests += 1;
                test_files += 1;
            } else {
                entry.code += 1;
            }
        }
    }

    let test_frameworks = {
        let mut frameworks = Vec::new();
        if paths.iter().any(|p| is_test_path(p) && p.ends_with(".py")) {
            frameworks.push("pytest".to_string());
        }
        if paths
            .iter()
            .any(|p| is_test_path(p) && (p.contains(".test.") || p.contains(".spec.")))
        {
            frameworks.push("mocha/jest".to_string());
        }
        if paths
            .iter()
            .any(|p| is_test_path(p) && p.ends_with("_test.go"))
        {
            frameworks.push("go test".to_string());
        }
        if paths.iter().any(|p| is_test_path(p) && p.ends_with(".rs")) {
            frameworks.push("cargo test".to_string());
        }
        frameworks
    };

    let markers: Vec<Marker> = MARKER_FILES
        .iter()
        .filter(|(_, file)| {
            paths
                .iter()
                .any(|p| p == file || p.starts_with(&format!("{file}/")))
        })
        .map(|(kind, file)| Marker {
            kind: kind.to_string(),
            path: file.to_string(),
        })
        .collect();

    let conventions: Vec<String> = paths
        .iter()
        .filter(|p| {
            let name = p.rsplit('/').next().unwrap_or(p).to_uppercase();
            CONVENTION_FILES
                .iter()
                .any(|c| name.contains(&c.to_uppercase()))
                && !is_test_path(p)
        })
        .cloned()
        .collect();

    let mut top_level: Vec<TopLevel> = top_level.into_values().collect();
    top_level.sort_by(|a, b| {
        (b.code + b.tests)
            .cmp(&(a.code + a.tests))
            .then(a.name.cmp(&b.name))
    });

    Ok(Observation {
        repo: root
            .file_name()
            .map(|n| n.to_string_lossy().into_owned())
            .unwrap_or_default(),
        files: paths.len(),
        code_files,
        test_files,
        languages,
        top_level,
        test_frameworks,
        markers,
        conventions,
        has_git: root.join(".git").exists(),
    })
}

/// How the committed ontology diverges from what the tree now shows. An
/// empty report means the discovery still describes the repo; anything else
/// is the re-discovery prompt, produced continuously as the repo evolves.
#[derive(Debug, Clone, Serialize, Default)]
pub struct Drift {
    pub unmatched_code: Vec<String>,
    pub unmatched_tests: Vec<String>,
    pub missing_literals: Vec<String>,
    pub new_top_level: Vec<String>,
}

pub fn drift(ontology: &Ontology, root: &Path) -> Result<Drift, GateError> {
    let root = &root
        .canonicalize()
        .map_err(|e| GateError::Io(root.to_path_buf(), e))?;
    let mut paths = Vec::new();
    walk_paths(root, root, &mut paths);
    let mut report = Drift::default();
    let mut top_seen: BTreeMap<&str, bool> = BTreeMap::new();
    for path in &paths {
        if extension(path).is_none() {
            continue;
        }
        classify(path, ontology, &mut report);
        if let Some((top, _)) = path.split_once('/') {
            top_seen.insert(top, true);
        }
    }
    // Every pattern the ontology carries, not just the two primary ones: a
    // test tree can be recorded as an extra pattern, and a repo's samples or
    // tools live in `other`.
    let known: Vec<&str> = std::iter::once(ontology.source.path_pattern.as_str())
        .chain(std::iter::once(ontology.tests.path_pattern.as_str()))
        .chain(ontology.tests.extra_patterns.iter().map(String::as_str))
        .chain(ontology.other.iter().map(String::as_str))
        .collect();
    for top in top_seen.keys() {
        if !known.iter().any(|pattern| names_top(pattern, top)) {
            report.new_top_level.push(top.to_string());
        }
    }
    let patterns = known.join(" ");
    for pattern in &ontology.config.path_patterns {
        if !pattern.contains('*') && !patterns.contains(pattern) && !paths.contains(pattern) {
            report.missing_literals.push(pattern.clone());
        }
    }
    report.unmatched_code.sort();
    report.unmatched_tests.sort();
    report.new_top_level.sort();
    Ok(report)
}

/// Sort one path into the report: a test the ontology does not place, or code
/// outside every tree it knows. A path that is neither changes nothing, which
/// is why there is no third arm.
fn classify(path: &String, ontology: &Ontology, report: &mut Drift) {
    if is_test_path(path) {
        if !ontology.tests.touches(std::slice::from_ref(path)) {
            report.unmatched_tests.push(path.clone());
        }
    } else if !ontology.knows(path) {
        // samples, tools and fixtures are known trees; code outside all of them
        // is what drift is about
        report.unmatched_code.push(path.clone());
    }
}

/// Whether a brace-expanded pattern names `top` as one of its roots.
fn names_top(pattern: &str, top: &str) -> bool {
    pattern
        .split(['/', '{', '}', ','])
        .any(|segment| segment == top)
}
