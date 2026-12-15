//! The ontology: what shape a repository is, induced from its tree alone.
//!
//! Nothing here reads the model or the store. Induction is mechanical, so two
//! runs over the same tree produce the same bytes, and a path the ontology does
//! not know is a finding rather than a guess.
//!
//! A document states what it knows and nothing more. The defaults are empty
//! strings and empty lists on purpose: a missing `source` means "nothing said
//! where the source lives", never "a JavaScript project in `src/`". An ontology
//! that guessed would make a repository look known, and `problems()` is how a
//! document says what it is missing instead.

use std::collections::BTreeMap;
use std::path::Path;
use std::sync::OnceLock;

use regex::Regex;
use serde::{Deserialize, Serialize};

use crate::{GateError, SourceTree};

/// The version of the document's shape.
///
/// One field, so a reader can tell a document written for an older shape from one
/// written for this one. It is not the pack's version: a bundle carries the
/// version of the *pack*, and this carries the version of the *language*.
pub(crate) fn default_version() -> String {
    "1".into()
}

impl SourceTree {
    pub fn touches(&self, paths: &[String]) -> bool {
        !self.path_pattern.is_empty() && paths.iter().any(|p| glob_match(&self.path_pattern, p))
    }
}

#[derive(Debug, Clone, Serialize, Deserialize, Default)]
pub struct TestTree {
    #[serde(default)]
    pub path_pattern: String,
    /// Further test patterns: a repo can name its tests by file shape
    /// (`*.spec.ts`) and by directory (`packages/**/test/**`) at once.
    #[serde(default)]
    pub extra_patterns: Vec<String>,
    /// The runner, named: `cargo test`, `pytest`, `mocha`. The command that runs
    /// it is `build.test_command`, and `problems()` says so when the two disagree.
    #[serde(default)]
    pub framework: String,
    /// What a line of a test that checks something looks like in this language.
    /// Empty means the document did not say, and a test that asserts nothing is
    /// then a claim the gate cannot make.
    #[serde(default)]
    pub assertion_tokens: Vec<String>,
}

impl TestTree {
    /// Whether any changed path sits in a test tree. A document that names no
    /// pattern claims no tests, so nothing touches it.
    pub fn touches(&self, paths: &[String]) -> bool {
        let patterns: Vec<&String> = std::iter::once(&self.path_pattern)
            .chain(self.extra_patterns.iter())
            .filter(|pattern| !pattern.is_empty())
            .collect();
        paths
            .iter()
            .any(|path| patterns.iter().any(|pattern| glob_match(pattern, path)))
    }
}

#[derive(Debug, Clone, Serialize, Deserialize, Default)]
pub struct ConfigTree {
    /// What is not code and not a test. Empty means the document names nothing,
    /// and a change to a file no tree claims is then a finding rather than a
    /// pass — which is the point of naming them.
    #[serde(default)]
    pub path_patterns: Vec<String>,
}

impl ConfigTree {
    /// Whether every changed path is one this repository calls config. A
    /// document that names no config patterns calls nothing config, so an empty
    /// change is config-only and any real change is not.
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
///
/// A field that is absent is a field nobody stated. Nothing here defaults to a
/// guess about the language, and `problems()` says what a document is missing
/// rather than filling it in.
#[derive(Debug, Clone, Serialize, Deserialize, Default)]
pub struct Ontology {
    /// The version of this document's shape. Not the pack's version: a bundle
    /// carries the version of the pack, and this carries the version of the
    /// language the document is written in.
    #[serde(default = "default_version")]
    pub version: String,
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
    /// What this repository has decided a finding of each kind obliges:
    /// `note`/`soft`/`richness` mapped to `nothing`, `comment`, `ask` or
    /// `withhold`. A rule establishes a finding; this decides what follows
    /// (REASONING-SYSTEM §4.8), which is what keeps a growing rule set from
    /// quietly blocking more work.
    ///
    /// Empty is the documented default, not a missing decision: the defaults are
    /// hard withholds, richness asks, soft comments, and a note needs no order.
    /// `hard` cannot be moved — a falsified invariant is not a risk appetite.
    #[serde(default, skip_serializing_if = "BTreeMap::is_empty")]
    pub dispositions: BTreeMap<String, String>,
    /// The layers this document is a projection of (ADR-0030).
    ///
    /// Authoritative when present: the flat fields above are then the resolved view
    /// over the layers that may judge, and `resolved()` is the one place that
    /// computes it. A version 1 document has none, and loads as the single base
    /// layer it always was.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub layers: Vec<Layer>,
}

/// Who wrote a layer, which decides whether it may judge.
///
/// The three are not interchangeable. A signed bundle is the ground; a person's edit
/// is an authority; a sensor's reading is a claim until somebody accepts it.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Serialize, Deserialize, Default)]
#[serde(rename_all = "lowercase")]
pub enum From {
    /// The signed bundle. Always the base of the stack.
    #[default]
    Base,
    /// A sensor or a model, reading an input source.
    Sensed,
    /// A person, editing the artifact.
    Stated,
}

impl From {
    /// How specific this provenance is, and therefore how late it applies. The order
    /// is total, which is what lets a contradiction be reported rather than resolved
    /// by luck.
    fn rank(self) -> u8 {
        match self {
            From::Base => 0,
            From::Sensed => 1,
            From::Stated => 2,
        }
    }
}

/// Where a layer is in the ratchet: proposed, ratified, retired.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, Default)]
#[serde(rename_all = "lowercase")]
pub enum Status {
    /// Read, reported, and never used to judge (ADR-0030 §3).
    Proposed,
    /// In force. A ratification records who.
    #[default]
    Ratified,
    /// Was in force, no longer is, and is never deleted: a verdict that relied on it
    /// must still be able to explain itself.
    Retired,
}

/// Where a layer came from, so a reader can check the claim it makes.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, Default)]
pub struct Provenance {
    #[serde(default)]
    pub from: From,
    /// The input source it was read from: a path, a manifest, a config file.
    #[serde(default, skip_serializing_if = "String::is_empty")]
    pub source: String,
    /// What read it — a tool and its version, not a model's opinion of itself.
    #[serde(default, skip_serializing_if = "String::is_empty")]
    pub sensor: String,
    /// When it was read. Absent is honest for a hand-written layer.
    #[serde(default, skip_serializing_if = "String::is_empty")]
    pub at: String,
    /// Who ratified it. Required the moment a sensed layer is ratified.
    #[serde(default, skip_serializing_if = "String::is_empty")]
    pub by: String,
}

/// What a layer says. Every field is optional, and absent means the layer says
/// nothing about it rather than saying it is empty.
#[derive(Debug, Clone, Serialize, Deserialize, Default)]
pub struct Statements {
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub source: Option<SourceTree>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub tests: Option<TestTree>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub config: Option<ConfigTree>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub other: Option<Vec<String>>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub build: Option<Build>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub priors: Option<Vec<Prior>>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub exemptions: Option<Vec<Exemption>>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub dispositions: Option<BTreeMap<String, String>>,
}

impl Statements {
    /// Each field this layer states, as a name and a canonical value, so two layers
    /// can be compared without eight hand-written comparisons per pair.
    pub fn stated(&self) -> Vec<(&'static str, serde_json::Value)> {
        let encode = |value: Option<serde_json::Value>| value;
        let pairs: [(&'static str, Option<serde_json::Value>); 8] = [
            (
                "source",
                encode(
                    self.source
                        .as_ref()
                        .and_then(|v| serde_json::to_value(v).ok()),
                ),
            ),
            (
                "tests",
                encode(
                    self.tests
                        .as_ref()
                        .and_then(|v| serde_json::to_value(v).ok()),
                ),
            ),
            (
                "config",
                encode(
                    self.config
                        .as_ref()
                        .and_then(|v| serde_json::to_value(v).ok()),
                ),
            ),
            (
                "other",
                encode(
                    self.other
                        .as_ref()
                        .and_then(|v| serde_json::to_value(v).ok()),
                ),
            ),
            (
                "build",
                encode(
                    self.build
                        .as_ref()
                        .and_then(|v| serde_json::to_value(v).ok()),
                ),
            ),
            (
                "priors",
                encode(
                    self.priors
                        .as_ref()
                        .and_then(|v| serde_json::to_value(v).ok()),
                ),
            ),
            (
                "exemptions",
                encode(
                    self.exemptions
                        .as_ref()
                        .and_then(|v| serde_json::to_value(v).ok()),
                ),
            ),
            (
                "dispositions",
                encode(
                    self.dispositions
                        .as_ref()
                        .and_then(|v| serde_json::to_value(v).ok()),
                ),
            ),
        ];
        pairs
            .into_iter()
            .filter_map(|(name, value)| value.map(|value| (name, value)))
            .collect()
    }
}

/// One unit of the knowledge base, with the provenance a reader needs to judge it.
#[derive(Debug, Clone, Serialize, Deserialize, Default)]
pub struct Layer {
    pub name: String,
    /// `shape`, `conventions`, `priors`, `measures` or `exemptions`. Named rather than
    /// typed so a document can carry a kind this build does not read yet.
    #[serde(default)]
    pub kind: String,
    #[serde(default)]
    pub provenance: Provenance,
    #[serde(default)]
    pub status: Status,
    #[serde(default)]
    pub statements: Statements,
}

impl Layer {
    /// Whether this layer is in force. One rule, and it is `status`: a base layer is
    /// written `ratified` like any other, so nothing judges by accident.
    pub fn judges(&self) -> bool {
        self.status == Status::Ratified
    }
}

impl Ontology {
    /// This document as a layer: what `adopt` writes when it proposes conventions
    /// rather than asserting them.
    ///
    /// The statements are copied, not referenced, because a layer is a record of what
    /// was sensed at one moment and the document it came from may change.
    pub fn as_layer(&self, name: &str, kind: &str, provenance: Provenance) -> Layer {
        Layer {
            name: name.to_string(),
            kind: kind.to_string(),
            provenance,
            status: Status::Proposed,
            statements: Statements {
                source: (!self.source.path_pattern.is_empty()).then(|| self.source.clone()),
                tests: (!self.tests.path_pattern.is_empty()).then(|| self.tests.clone()),
                config: (!self.config.path_patterns.is_empty()).then(|| self.config.clone()),
                other: Some(self.other.clone()).filter(|other| !other.is_empty()),
                build: Some(self.build.clone()),
                priors: (!self.priors.is_empty()).then(|| self.priors.clone()),
                exemptions: (!self.exemptions.is_empty()).then(|| self.exemptions.clone()),
                dispositions: (!self.dispositions.is_empty()).then(|| self.dispositions.clone()),
            },
        }
    }

    /// The view the engine judges with: this document, overlaid by every layer that is
    /// in force, in specificity order (ADR-0030 §2).
    ///
    /// The one place resolution happens. A document with no layers is its own
    /// resolved view, which is what makes a version 1 ontology load as the single
    /// base layer it always was.
    pub fn resolved(&self) -> Ontology {
        if self.layers.is_empty() {
            return self.clone();
        }
        let mut view = Ontology {
            layers: Vec::new(),
            ..self.clone()
        };
        let mut judges: Vec<&Layer> = self.layers.iter().filter(|layer| layer.judges()).collect();
        // Total and deterministic: the provenance rank, then the name. Two layers of
        // the same rank and name cannot exist, because `problems()` says so.
        judges.sort_by_key(|layer| (layer.provenance.from.rank(), layer.name.clone()));
        for layer in judges {
            view.apply(&layer.statements);
        }
        view
    }

    /// Overlay one layer's statements. A field the layer does not state is left alone:
    /// silence from a layer is not an assertion that the value is empty.
    fn apply(&mut self, statements: &Statements) {
        if let Some(source) = &statements.source {
            self.source = source.clone();
        }
        if let Some(tests) = &statements.tests {
            self.tests = tests.clone();
        }
        if let Some(config) = &statements.config {
            self.config = config.clone();
        }
        if let Some(other) = &statements.other {
            self.other = other.clone();
        }
        if let Some(build) = &statements.build {
            self.build = build.clone();
        }
        if let Some(priors) = &statements.priors {
            self.priors = priors.clone();
        }
        if let Some(exemptions) = &statements.exemptions {
            self.exemptions = exemptions.clone();
        }
        if let Some(dispositions) = &statements.dispositions {
            self.dispositions = dispositions.clone();
        }
    }

    /// The disposition policy this document states, or the documented default.
    pub fn disposition_policy(&self) -> crate::judgment::DispositionPolicy {
        crate::judgment::DispositionPolicy::from_pairs(
            self.dispositions
                .iter()
                .map(|(kind, disposition)| (kind.as_str(), disposition.as_str())),
        )
    }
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
    /// What this document is missing or states inconsistently, in the words a
    /// person fixing it needs.
    ///
    /// Soundness, in one place: a pattern that cannot match, a rate with no
    /// sample behind it, an exemption that scopes nothing, and a runner that
    /// disagrees with the command that runs it. An empty list means the document
    /// says what it knows and nothing it says contradicts itself — not that it
    /// knows everything.
    pub fn problems(&self) -> Vec<Issue> {
        // The resolved view, then the stack behind it. A document whose conventions
        // live in a ratified layer has them, and checking the raw fields would report
        // a layered document as empty — the exact opposite of what it says.
        let mut issues = self.resolved().document_problems();
        issues.extend(self.layer_issues());
        issues
    }

    /// What is wrong with this document read as one flat statement of conventions.
    ///
    /// `problems()` is the whole question; this is the half that reads a single view.
    fn document_problems(&self) -> Vec<Issue> {
        let mut issues = Vec::new();
        let mut flag = |field: &str, detail: String| {
            issues.push(Issue {
                field: field.to_string(),
                detail,
            })
        };

        for (kind, disposition) in &self.dispositions {
            if !matches!(kind.as_str(), "hard" | "soft" | "richness" | "note") {
                flag(
                    "dispositions",
                    format!(
                        "`{kind}` is not a finding kind: the kinds are hard, soft, richness and note"
                    ),
                );
            }
            if !matches!(
                disposition.as_str(),
                "withhold" | "ask" | "comment" | "nothing"
            ) {
                flag(
                    "dispositions",
                    format!(
                        "`{disposition}` is not a disposition: they are withhold, ask, comment and nothing"
                    ),
                );
            }
        }
        if self.repo.trim().is_empty() {
            flag(
                "repo",
                "nothing says which repository these conventions are for".into(),
            );
        }
        if self.source.path_pattern.trim().is_empty() {
            flag(
                "source",
                "nothing says where the source lives, so no change can be called a source change"
                    .into(),
            );
        }
        if self.tests.path_pattern.trim().is_empty() {
            flag(
                "tests",
                "nothing says where the tests live, so no change can be called a test change"
                    .into(),
            );
        }
        if self.tests.framework.trim().is_empty() {
            flag(
                "tests.framework",
                "no runner is named, and the command that runs the tests is what a loop executes"
                    .into(),
            );
        }
        if self.tests.assertion_tokens.is_empty() {
            flag(
                "tests.assertion_tokens",
                "no assertion spelling is named, so a test that asserts nothing cannot be \
                 distinguished from one that does"
                    .into(),
            );
        }

        // A runner and a command that disagree mean one of them is wrong, and the
        // loop will execute the command.
        if let Some(command) = self.build.test_command.as_deref()
            && !self.tests.framework.trim().is_empty()
            && !command
                .to_ascii_lowercase()
                .contains(&self.tests.framework.to_ascii_lowercase())
        {
            flag(
                "build.test_command",
                format!(
                    "the command {command:?} does not run {}, which is the runner the document names",
                    self.tests.framework
                ),
            );
        }

        for (index, prior) in self.priors.iter().enumerate() {
            prior.problems(index, &mut issues);
        }

        for (index, exemption) in self.exemptions.iter().enumerate() {
            exemption.problems(index, &mut issues);
        }

        self.duplicate_problems(&mut issues);

        issues
    }

    /// Cohesion: the same exemption stated twice is a document that grew by
    /// copy-paste, and one of the copies is stale.
    fn duplicate_problems(&self, issues: &mut Vec<Issue>) {
        let mut seen: std::collections::BTreeSet<&str> = std::collections::BTreeSet::new();
        for exemption in &self.exemptions {
            let claim = exemption.claim.trim();
            if !claim.is_empty() && !seen.insert(claim) {
                push(
                    issues,
                    "exemptions",
                    "the same exemption is stated twice; one of them is stale",
                );
            }
        }
    }

    /// Whether the document says enough to judge a change: the two trees and the
    /// runner. An ontology that does not is still readable, and a caller that
    /// judges anyway should say it is guessing.
    pub fn knows_the_shape(&self) -> bool {
        !self.source.path_pattern.trim().is_empty()
            && !self.tests.path_pattern.trim().is_empty()
            && !self.tests.framework.trim().is_empty()
    }
}

/// What the layer stack says about itself (ADR-0030 §5).
///
/// Split from `problems()` because it asks a different question: the rest of that
/// function reads one resolved document, and this reads the stack of claims behind it.
impl Ontology {
    fn layer_issues(&self) -> Vec<Issue> {
        let mut issues = self.layer_names();
        for layer in &self.layers {
            issues.extend(layer_issues_of(layer));
        }
        if !self.layers.is_empty() && !self.layers.iter().any(Layer::judges) {
            issues.push(issue(
                "layers",
                "no layer is in force, so nothing judges: a proposed layer is reported, never used",
            ));
        }
        issues.extend(self.contradictions());
        issues
    }

    /// Two layers called the same thing, or one called nothing: either way a trace
    /// cannot say which layer judged.
    fn layer_names(&self) -> Vec<Issue> {
        let mut seen: Vec<&str> = Vec::new();
        let mut issues = Vec::new();
        for layer in &self.layers {
            if layer.name.trim().is_empty() {
                issues.push(issue(
                    "layers",
                    "a layer has no name, so nothing can cite it",
                ));
            } else if seen.contains(&layer.name.as_str()) {
                issues.push(issue(
                    "layers",
                    format!(
                        "two layers are called `{}`, so a trace cannot say which judged",
                        layer.name
                    ),
                ));
            } else {
                seen.push(&layer.name);
            }
        }
        issues
    }

    /// Committed layers of the same provenance that state one field differently. A
    /// stated layer beating a sensed one is the order working; two of a kind is a
    /// contradiction a person has to settle.
    fn contradictions(&self) -> Vec<Issue> {
        let judges: Vec<&Layer> = self.layers.iter().filter(|layer| layer.judges()).collect();
        let mut issues = Vec::new();
        for (index, first) in judges.iter().enumerate() {
            for second in judges.iter().skip(index + 1) {
                if first.provenance.from == second.provenance.from {
                    issues.extend(disagreements(first, second));
                }
            }
        }
        issues
    }
}

/// Where two layers of one provenance state the same field and differ.
fn disagreements(first: &Layer, second: &Layer) -> Vec<Issue> {
    let theirs = second.statements.stated();
    first
        .statements
        .stated()
        .into_iter()
        .filter_map(|(field, value)| {
            let (_, other) = theirs.iter().find(|(name, _)| *name == field)?;
            (other != &value).then(|| {
                issue(
                    "layers",
                    format!(
                        "`{}` and `{}` both state `{field}` and disagree, and both are {} layers",
                        first.name,
                        second.name,
                        match first.provenance.from {
                            From::Base => "base",
                            From::Sensed => "sensed",
                            From::Stated => "stated",
                        }
                    ),
                )
            })
        })
        .collect()
}

/// What one layer has to say for itself before it may act.
fn layer_issues_of(layer: &Layer) -> Vec<Issue> {
    let mut issues = Vec::new();
    if !matches!(
        layer.kind.as_str(),
        "shape" | "conventions" | "priors" | "measures" | "exemptions"
    ) {
        issues.push(issue(
            "layers",
            format!(
                "`{}` is not a layer kind: they are shape, conventions, priors, measures and exemptions",
                layer.kind
            ),
        ));
    }
    let sensed = layer.provenance.from == From::Sensed;
    if sensed && layer.provenance.source.trim().is_empty() {
        issues.push(issue(
            "layers",
            format!(
                "the sensed layer `{}` does not name the source it was sensed from, so a reader cannot check it",
                layer.name
            ),
        ));
    }
    if sensed && layer.judges() && layer.provenance.by.trim().is_empty() {
        issues.push(issue(
            "layers",
            format!(
                "the sensed layer `{}` is in force and nobody ratified it: a ratification records who",
                layer.name
            ),
        ));
    }
    if layer.judges() && layer.statements.stated().is_empty() {
        issues.push(issue(
            "layers",
            format!(
                "the layer `{}` is in force and states nothing, so it is a ratification of nothing",
                layer.name
            ),
        ));
    }
    issues
}

fn issue(field: &str, detail: impl Into<String>) -> Issue {
    Issue {
        field: field.to_string(),
        detail: detail.into(),
    }
}

/// One thing wrong with an ontology document: the field, and what to do about it.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct Issue {
    pub field: String,
    pub detail: String,
}

/// Record one issue. A free function rather than a closure so each section of
/// `problems()` can live in its own method without threading a `&mut` closure
/// through them.
fn push(issues: &mut Vec<Issue>, field: &str, detail: &str) {
    issues.push(Issue {
        field: field.to_string(),
        detail: detail.to_string(),
    });
}

impl Prior {
    /// Whether this prior is something a reader can check: a claim, a rate in
    /// range, a sample behind the rate, and a source.
    fn problems(&self, index: usize, issues: &mut Vec<Issue>) {
        let at = format!("priors[{index}]");
        if self.claim.trim().is_empty() {
            push(issues, &at, "a prior with no claim states nothing");
        }
        if let Some(rate) = self.rate
            && !(0.0..=1.0).contains(&rate)
        {
            push(
                issues,
                &at,
                &format!("a rate of {rate} is not between 0 and 1"),
            );
        }
        if self.rate.is_some() && self.sample.unwrap_or(0) == 0 {
            push(
                issues,
                &at,
                "a rate with no sample behind it reads as measured when it is not",
            );
        }
        if self.source.trim().is_empty() {
            push(issues, &at, "a prior with no source cannot be checked");
        }
    }
}

impl Exemption {
    /// Whether this exemption can explain anything: a claim, and paths that could
    /// be matched.
    fn problems(&self, index: usize, issues: &mut Vec<Issue>) {
        let at = format!("exemptions[{index}]");
        if self.claim.trim().is_empty() {
            push(issues, &at, "an exemption with no claim states nothing");
        }
        if self.scope.paths.is_empty() {
            push(
                issues,
                &at,
                "an exemption with no scope explains no change: name the paths it covers",
            );
        }
        for path in &self.scope.paths {
            if path.trim().is_empty() || path.contains(char::is_whitespace) {
                push(
                    issues,
                    &at,
                    &format!("{path:?} is not a path pattern: it would match nothing"),
                );
            }
        }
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
        version: default_version(),
        // Induction proposes conventions; what a finding obliges is a decision, and
        // it enters through a person's edit.
        dispositions: BTreeMap::new(),
        // Induction produces a flat document, which resolves as one layer. A caller
        // that wants it as a proposed layer wraps it (`Ontology::as_layer`).
        layers: Vec::new(),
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

    /// A document that states nothing says so. It does not become a JavaScript
    /// project with QUnit tests because the shape had a default for those.
    #[test]
    fn a_document_that_states_nothing_is_told_what_it_is_missing() {
        let empty = Ontology::default();
        assert!(!empty.knows_the_shape(), "nothing here can judge a change");
        let fields: Vec<String> = empty.problems().into_iter().map(|i| i.field).collect();
        for expected in [
            "repo",
            "source",
            "tests",
            "tests.framework",
            "tests.assertion_tokens",
        ] {
            assert!(fields.contains(&expected.to_string()), "{fields:?}");
        }
        assert!(
            !empty.source.touches(&["src/lib.rs".to_string()]),
            "an unstated source tree claims no path"
        );
        assert!(
            !empty.tests.touches(&["tests/a.rs".to_string()]),
            "an unstated test tree claims no path"
        );
    }

    /// A document that says what it knows, and contradicts nothing, has no
    /// problems — the check is about the document, not about the repository.
    #[test]
    fn a_sound_document_has_no_problems() {
        let onto = Ontology::from_json(
            r#"{"version":"1","repo":"facty-dev/facty",
                "source":{"path_pattern":"crates/**","language":"rust"},
                "tests":{"path_pattern":"crates/**/tests/**","framework":"cargo test",
                         "assertion_tokens":["assert!"]},
                "config":{"path_patterns":["docs/**","*.md"]},
                "build":{"test_command":"cargo test --offline"},
                "priors":[{"claim":"source changes add tests","rate":0.9,"sample":10,
                           "source":"merge-history"}],
                "exemptions":[{"claim":"docs-only changes are merged without tests",
                               "scope":{"paths":["docs/**","*.md"]},
                               "source":"PR #7529"}]}"#,
        )
        .expect("a document");
        assert!(onto.knows_the_shape());
        assert_eq!(onto.problems(), Vec::new(), "{:?}", onto.problems());
        assert_eq!(onto.version, "1");
    }

    /// The three inconsistencies worth naming: a rate with nothing behind it, a
    /// runner the command does not run, and a scope that would match nothing.
    #[test]
    fn calibration_and_registration_disagreements_are_named() {
        let onto = Ontology::from_json(
            r#"{"repo":"o/r","source":{"path_pattern":"src/**"},
                "tests":{"path_pattern":"tests/**","framework":"pytest",
                         "assertion_tokens":["assert "]},
                "build":{"test_command":"make check"},
                "priors":[{"claim":"x","rate":1.4,"sample":0,"source":""}],
                "exemptions":[{"claim":"docs only","scope":{"paths":["docs and notes"]},
                               "source":"PR #1"}]}"#,
        )
        .expect("a document");
        let said: String = onto
            .problems()
            .iter()
            .map(|issue| format!("{}: {}", issue.field, issue.detail))
            .collect::<Vec<_>>()
            .join("\n");
        assert!(said.contains("priors[0]"), "{said}");
        assert!(said.contains("is not between 0 and 1"), "{said}");
        assert!(said.contains("no sample"), "{said}");
        assert!(said.contains("does not run pytest"), "{said}");
        assert!(said.contains("would match nothing"), "{said}");
    }
}

/// One thing the repository holds that the ontology does not claim.
///
/// Induction answers "what shape is this repository". This is the other half:
/// "what does the induction see that the committed document does not say". It
/// is a proposal, never an edit — a claim that changes what judges every change
/// is a person's to accept, and it is accepted as its own signed change.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct OntologyClaim {
    /// The field of the document the claim would change, as in `source` or `config`.
    pub field: &'static str,
    /// The claim, in the words a person reads.
    pub says: String,
    /// The paths the claim is about, for matching against a changeset.
    pub covers: Vec<String>,
}

/// The claims the induction makes that the committed ontology does not.
pub fn claims_missing(current: &Ontology, induced: &Ontology) -> Vec<OntologyClaim> {
    let mut claims = Vec::new();

    let source = induced.source.path_pattern.trim();
    if !source.is_empty() && source != current.source.path_pattern.trim() {
        claims.push(OntologyClaim {
            field: "source",
            says: format!(
                "the code lives in `{source}`, not `{}`",
                current.source.path_pattern.trim()
            ),
            covers: vec![source.to_string()],
        });
    }
    let language = induced.source.language.trim();
    if !language.is_empty() && language != current.source.language.trim() {
        claims.push(OntologyClaim {
            field: "source",
            says: format!("the source is written in {language}"),
            covers: Vec::new(),
        });
    }
    let tests = induced.tests.path_pattern.trim();
    if !tests.is_empty() && tests != current.tests.path_pattern.trim() {
        claims.push(OntologyClaim {
            field: "tests",
            says: format!(
                "the tests live in `{tests}`, not `{}`",
                current.tests.path_pattern.trim()
            ),
            covers: vec![tests.to_string()],
        });
    }
    let runner = induced.tests.framework.trim();
    if !runner.is_empty() && runner != current.tests.framework.trim() {
        claims.push(OntologyClaim {
            field: "tests",
            says: format!("the tests run with `{runner}`"),
            covers: Vec::new(),
        });
    }
    let unstated: Vec<&String> = induced
        .tests
        .assertion_tokens
        .iter()
        .filter(|token| !current.tests.assertion_tokens.contains(token))
        .collect();
    if !unstated.is_empty() {
        claims.push(OntologyClaim {
            field: "tests",
            says: format!(
                "an assertion in this repository looks like {}",
                unstated
                    .iter()
                    .map(|token| format!("`{token}`"))
                    .collect::<Vec<_>>()
                    .join(", ")
            ),
            covers: Vec::new(),
        });
    }
    // A claim is missing only when no existing claim already covers it: `.git*`
    // covers `.gitignore`, and a proposal that repeats what the document says is
    // noise a person has to read and dismiss.
    let covered = |pattern: &String| {
        current
            .config
            .path_patterns
            .iter()
            .any(|have| glob_match(have, pattern))
    };
    for pattern in &induced.config.path_patterns {
        if !covered(pattern) {
            claims.push(OntologyClaim {
                field: "config",
                says: format!("`{pattern}` is not code, and no claim says so"),
                covers: vec![pattern.clone()],
            });
        }
    }
    for pattern in &induced.other {
        let named = current.other.iter().any(|have| glob_match(have, pattern));
        if !named {
            claims.push(OntologyClaim {
                field: "other",
                says: format!("`{pattern}` is a tree this repository holds, and no claim names it"),
                covers: vec![pattern.clone()],
            });
        }
    }
    claims
}

#[cfg(test)]
mod claim_tests {
    use super::*;

    fn base() -> Ontology {
        Ontology {
            version: "1".into(),
            repo: "scratch".into(),
            source: SourceTree {
                path_pattern: "src/**".into(),
                language: "rust".into(),
            },
            tests: TestTree {
                path_pattern: "tests/**".into(),
                extra_patterns: Vec::new(),
                framework: "cargo test".into(),
                assertion_tokens: vec!["assert!".into()],
            },
            config: ConfigTree {
                path_patterns: vec!["*.md".into()],
            },
            ..Ontology::default()
        }
    }

    #[test]
    fn a_repository_that_grew_a_tree_gets_a_claim_about_it() {
        let mut induced = base();
        induced.config.path_patterns.push("deploy/**".into());
        induced.tests.assertion_tokens.push(".assert_see(".into());

        let claims = claims_missing(&base(), &induced);

        assert!(
            claims
                .iter()
                .any(|claim| claim.field == "config" && claim.says.contains("deploy/**")),
            "{claims:?}"
        );
        assert!(
            claims
                .iter()
                .any(|claim| claim.says.contains(".assert_see(")),
            "an assertion spelling the document does not list is a claim: {claims:?}"
        );
        let config = claims
            .iter()
            .find(|claim| claim.field == "config")
            .expect("a claim about the tree");
        assert_eq!(config.covers.first().map(String::as_str), Some("deploy/**"));
    }

    #[test]
    fn a_document_that_already_says_it_gets_no_claims() {
        let claims = claims_missing(&base(), &base());
        assert!(claims.is_empty(), "{claims:?}");
    }
}
