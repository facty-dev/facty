//! Deterministic sensing: an external analyzer as a subprocess, its JSON
//! parsed into the artifact model.
//!
//! `sense.rs` is the probabilistic half — a model reads evidence and the
//! engine gates the result. This module is the mechanical half: a parser
//! counts, nothing is inferred, and confidence is 1.0 because a program
//! produced the value. Facts from here and facts from a model land in the same
//! `Vec<Fact>`, so a rule cannot tell them apart except by `confidence` and
//! `source`, which is the point: the engine reasons over evidence whatever
//! produced it.
//!
//! Rules for everything in this file:
//!
//! - **No clock.** `observedAt` stays empty so two runs over the same tree
//!   produce byte-identical facts.
//! - **No guessing.** A parse that does not match the documented shape yields
//!   no facts and an error, never a default. A sensor that cannot read the
//!   tree must not report it clean — `analyze unrun-tests` in the reference
//!   tool refuses for exactly this reason, and the refusal is the behaviour
//!   worth copying.
//! - **Repo-relative subjects.** Absolute paths would make an artifact
//!   machine-specific, so the analysed root is stripped from every subject.
//! - **A census fact per run.** Absence of a violation fact means "counted and
//!   inside the threshold"; absence of the census fact means the sensor never
//!   ran. Without the census the two look identical to a rule.

use std::path::{Path, PathBuf};
use std::process::Command;

use facty_model::{Fact, Values};

use crate::GateError;

/// The analyzer binary, plus the version string its facts cite.
///
/// `FACTY_PMAT_BIN` overrides the lookup so a pinned release can be used
/// without touching `PATH`.
pub struct Pmat {
    pub bin: PathBuf,
    version: Option<String>,
}

impl Default for Pmat {
    fn default() -> Self {
        Self::from_env()
    }
}

impl Pmat {
    pub fn from_env() -> Self {
        let bin = std::env::var_os("FACTY_PMAT_BIN")
            .map(PathBuf::from)
            .unwrap_or_else(|| PathBuf::from("pmat"));
        let mut pmat = Self {
            bin: resolve_bin(bin),
            version: None,
        };
        pmat.version = pmat.probe_version();
        pmat
    }

    pub fn with_bin(bin: impl Into<PathBuf>) -> Self {
        let mut pmat = Self {
            bin: resolve_bin(bin.into()),
            version: None,
        };
        pmat.version = pmat.probe_version();
        pmat
    }

    /// `Some(version)` when the binary answers `--version`.
    fn probe_version(&self) -> Option<String> {
        let out = Command::new(&self.bin).arg("--version").output().ok()?;
        if !out.status.success() {
            return None;
        }
        let text = String::from_utf8_lossy(&out.stdout);
        // "pmat 3.47.1\ncommit: …" — the first line is the version.
        text.lines()
            .next()
            .map(|l| l.trim().to_string())
            .filter(|l| !l.is_empty())
    }

    pub fn available(&self) -> bool {
        self.version.is_some()
    }

    /// The `source` string every fact from this run cites.
    fn source(&self, analyzer: &str) -> String {
        match &self.version {
            Some(v) => format!("{v} {analyzer}"),
            None => format!("pmat unknown {analyzer}"),
        }
    }

    fn run(&self, args: &[&str], cwd: &Path) -> Result<String, GateError> {
        let out = Command::new(&self.bin)
            .args(args)
            .current_dir(cwd)
            .output()
            .map_err(|e| {
                GateError::Sense(format!("{} is not runnable: {e}", self.bin.display()))
            })?;
        if !out.status.success() {
            let err = String::from_utf8_lossy(&out.stderr);
            return Err(GateError::Sense(format!(
                "{} {} failed: {}",
                self.bin.display(),
                args.join(" "),
                err.trim()
            )));
        }
        Ok(String::from_utf8_lossy(&out.stdout).into_owned())
    }

    /// Function complexity over `root`, as facts.
    ///
    /// Only violations are facts. The thresholds are the analyzer's, so this
    /// answers "what is over the line", not "what regressed" — a rule that
    /// blocks on these must be regression-shaped, or it blocks existing code
    /// the repository already merged.
    pub fn complexity_facts(&self, root: &Path) -> Result<Vec<Fact>, GateError> {
        let text = self.run(
            &[
                "analyze",
                "complexity",
                "--format",
                "json",
                "--top-files",
                "1000",
            ],
            root,
        )?;
        facts_from_complexity(root, &text, &self.source("complexity"))
    }

    /// Self-admitted debt comments under `root`, as facts.
    ///
    /// The analyzer's census is carried into the facts: files it declined to
    /// read become `unread_files`, so a rule can see that the absence of a
    /// debt fact over a tree is not proof the tree is clean.
    pub fn satd_facts(&self, root: &Path) -> Result<Vec<Fact>, GateError> {
        let text = self.run(&["analyze", "satd", "--format", "json"], root)?;
        facts_from_satd(root, &text, &self.source("satd"))
    }
}

/// Complexity JSON to facts. Split from the subprocess so the mapping is
/// testable against a captured fixture, with no binary installed.
pub fn facts_from_complexity(
    root: &Path,
    text: &str,
    source: &str,
) -> Result<Vec<Fact>, GateError> {
    let value = slice_json(text)?;
    let mut facts = Vec::new();

    if let Some(summary) = value.get("summary") {
        facts.push(census_fact(
            "analysed_files",
            summary.get("total_files").and_then(|v| v.as_f64()),
            source,
        ));
    }

    let Some(violations) = value.get("violations").and_then(|v| v.as_array()) else {
        return Err(GateError::Sense(
            "complexity output has no `violations` array".into(),
        ));
    };
    for violation in violations {
        let Some(predicate) = complexity_predicate(violation) else {
            continue; // a rule this build does not know: ignore, never guess
        };
        let file = violation.get("file").and_then(|v| v.as_str());
        let function = violation.get("function").and_then(|v| v.as_str());
        let (Some(file), Some(function)) = (file, function) else {
            continue;
        };
        let Some(value_num) = violation.get("value").and_then(|v| v.as_f64()) else {
            continue;
        };
        let subject = format!("{}#{function}", relative(root, file));
        facts.push(Fact {
            id: fact_id("complexity", &subject, predicate),
            kind: Some("complexity".into()),
            subject,
            predicate: predicate.into(),
            values: Values {
                value_num: Some(value_num),
                ..Default::default()
            },
            confidence: Some(1.0),
            source: Some(source.to_string()),
            observed_at: None,
        });
    }
    Ok(facts)
}

/// SATD JSON to facts, census included.
pub fn facts_from_satd(root: &Path, text: &str, source: &str) -> Result<Vec<Fact>, GateError> {
    let value = slice_json(text)?;
    let mut facts = Vec::new();

    let analysed = value.get("files_analyzed").and_then(|v| v.as_f64());
    facts.push(census_fact("analysed_files", analysed, source));
    if let Some(unread) = value
        .get("files_not_read")
        .and_then(|v| v.get("total"))
        .and_then(|v| v.as_f64())
    {
        facts.push(census_fact("unread_files", Some(unread), source));
    }

    let Some(violations) = value.get("violations").and_then(|v| v.as_array()) else {
        return Err(GateError::Sense(
            "satd output has no `violations` array".into(),
        ));
    };
    for violation in violations {
        let Some(file) = violation.get("file").and_then(|v| v.as_str()) else {
            continue;
        };
        let line = violation.get("line").and_then(|v| v.as_u64()).unwrap_or(0);
        let kind = violation
            .get("type")
            .and_then(|v| v.as_str())
            .unwrap_or("Debt");
        let subject = format!("{}:{line}", relative(root, file));
        facts.push(Fact {
            id: fact_id("debt-comment", &subject, "debt"),
            kind: Some("debt-comment".into()),
            subject,
            predicate: "debt".into(),
            values: Values {
                value_string: Some(kind.to_string()),
                ..Default::default()
            },
            confidence: Some(1.0),
            source: Some(source.to_string()),
            observed_at: None,
        });
    }
    Ok(facts)
}

/// A relative path with a directory component breaks the moment the analyzer
/// runs in another directory: `Command` resolves it against `current_dir`, so
/// `./bin/pmat` becomes `<analyzed-dir>/bin/pmat`. Pin it to an absolute path
/// once, at construction. A bare name such as `pmat` is left alone, because it
/// is a `PATH` lookup rather than a file beside the caller.
fn resolve_bin(bin: PathBuf) -> PathBuf {
    if bin.is_relative()
        && bin.components().count() > 1
        && let Ok(absolute) = std::fs::canonicalize(&bin)
    {
        return absolute;
    }
    bin
}

/// Both analyzers, in a stable order.
pub fn facts(pmat: &Pmat, root: &Path) -> Result<Vec<Fact>, GateError> {
    let mut all = pmat.complexity_facts(root)?;
    all.extend(pmat.satd_facts(root)?);
    Ok(all)
}

fn census_fact(predicate: &str, value: Option<f64>, source: &str) -> Fact {
    Fact {
        id: fact_id("sensor-census", "pmat", predicate),
        kind: Some("sensor-census".into()),
        subject: "pmat".into(),
        predicate: predicate.into(),
        values: Values {
            value_num: value,
            ..Default::default()
        },
        confidence: Some(1.0),
        source: Some(source.to_string()),
        observed_at: None,
    }
}

fn complexity_predicate(violation: &serde_json::Value) -> Option<&'static str> {
    match violation.get("rule").and_then(|v| v.as_str())? {
        "cyclomatic-complexity" => Some("cyclomatic"),
        "cognitive-complexity" => Some("cognitive"),
        _ => None,
    }
}

/// A stable id: the same evidence always produces the same key.
fn fact_id(kind: &str, subject: &str, predicate: &str) -> String {
    format!("pmat:{kind}:{subject}:{predicate}")
}

/// The subject's path with the analysed root removed.
///
/// The analyzer reports paths relative to the directory it ran in, and that
/// directory is the root we gave it, so a leading `./` is the normal case. An
/// absolute path is the other: both forms are reduced to the same repo-relative
/// subject so a fact does not depend on how the caller spelled the root.
fn relative(root: &Path, file: &str) -> String {
    let stripped = file.strip_prefix("./").unwrap_or(file).to_string();
    let candidates = [std::fs::canonicalize(root).ok(), Some(root.to_path_buf())];
    for candidate in candidates.into_iter().flatten() {
        if let Ok(rest) = Path::new(&stripped).strip_prefix(&candidate) {
            return rest.to_string_lossy().into_owned();
        }
    }
    stripped
}

/// The analyzer prints log lines before its JSON; the first `{` starts the
/// document and the last `}` ends it.
pub fn slice_json(text: &str) -> Result<serde_json::Value, GateError> {
    let start = text
        .find('{')
        .ok_or_else(|| GateError::Sense("analyzer produced no JSON object".into()))?;
    let end = text
        .rfind('}')
        .ok_or_else(|| GateError::Sense("analyzer produced no JSON object".into()))?;
    if end < start {
        return Err(GateError::Sense("analyzer JSON is truncated".into()));
    }
    serde_json::from_str(&text[start..=end])
        .map_err(|e| GateError::Sense(format!("analyzer JSON did not parse: {e}")))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn log_lines_before_the_json_are_ignored() {
        let text = "⏰ Analysis timeout set to 300 seconds\n{\"summary\": {\"total_files\": 3}}\n";
        let value = slice_json(text).expect("json");
        assert_eq!(value["summary"]["total_files"], 3);
    }

    #[test]
    fn output_without_json_is_an_error_not_a_default() {
        let err = slice_json("no json here").expect_err("must fail");
        assert!(format!("{err}").contains("no JSON object"));
    }

    #[test]
    fn subjects_are_repo_relative() {
        let root = Path::new("/tmp/spike-root");
        assert_eq!(relative(root, "/tmp/spike-root/src/a.py"), "src/a.py");
        // The analyzer runs with cwd = root, so it reports `./`-relative paths.
        assert_eq!(relative(root, "./src/a.py"), "src/a.py");
        assert_eq!(relative(root, "src/a.py"), "src/a.py");
    }

    #[test]
    fn a_relative_binary_path_is_pinned_so_a_directory_change_cannot_break_it() {
        // `./Cargo.toml` exists wherever `cargo test` runs a unit test.
        let pinned = resolve_bin(PathBuf::from("./Cargo.toml"));
        assert!(pinned.is_absolute(), "{}", pinned.display());
        // A bare name stays a PATH lookup.
        assert_eq!(resolve_bin(PathBuf::from("pmat")), PathBuf::from("pmat"));
    }

    #[test]
    fn ids_are_stable_across_runs() {
        assert_eq!(
            fact_id("complexity", "src/a.py#f", "cyclomatic"),
            fact_id("complexity", "src/a.py#f", "cyclomatic")
        );
    }
}
