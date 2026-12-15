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

pub mod index;
pub mod interview;
pub mod judgment;
pub mod observe;
pub mod order;
pub mod pmat;
pub mod prior;
pub mod propose;
pub mod questions;
pub mod reasons;
pub mod rules;
pub mod scope;
pub mod sense;
pub mod slices;
pub use observe::{Drift, Observation, drift, observe};
pub use sense::SenseCache;

mod diff;
mod facts;
mod ontology;

pub use diff::Touched;
pub(crate) use diff::{balance, touched_lines};
pub use facts::facts_from_diff;
pub(crate) use ontology::*;
pub use ontology::{
    Build, ConfigTree, Exemption, From, Issue, Layer, Ontology, OntologyClaim, Prior, Provenance,
    Scope, Statements, Status, TestTree, claims_missing, glob_match, induce_ontology,
};

use std::path::Path;
use std::sync::OnceLock;

use regex::Regex;
use serde::{Deserialize, Serialize};
use thiserror::Error;

#[derive(Debug, Error)]
pub enum GateError {
    #[error("{0}: {1}")]
    Io(std::path::PathBuf, #[source] std::io::Error),
    #[error("invalid index: {0}")]
    Index(String),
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
pub(crate) const OPEN: &str = "([{";
pub(crate) const CLOSE: &str = ")]}";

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

// ── ontology: the repo's structure (path patterns) ──────────────────────────

#[derive(Debug, Clone, Serialize, Deserialize, Default)]
pub struct SourceTree {
    /// Where the library's code lives. Empty means the document did not say,
    /// and a change to a file no tree claims is then a finding.
    #[serde(default)]
    pub path_pattern: String,
    #[serde(default)]
    pub language: String,
}

// ── the gate: mechanical decision ───────────────────────────────────────────

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
pub struct Check {
    pub rule: String,
    pub fired: bool,
    pub detail: String,
    /// Whether the falsifier was actually looked at. A check that was never
    /// evaluated is not a pass: it fires nothing and settles nothing, and the
    /// document says `not evaluated` in the issue's own column. Defaults to true
    /// so a check recorded before this existed still reads as one that ran.
    #[serde(default = "evaluated_by_default")]
    pub evaluated: bool,
}

fn evaluated_by_default() -> bool {
    true
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Default)]
pub struct Decision {
    #[serde(default)]
    pub verdict: String,
    /// The claim slugs that did not hold. This is the machine index — a label, a
    /// benchmark code, a projection row read it — and it is not what a person
    /// reads any more: the sections below are the document (ADR-0035).
    #[serde(default)]
    pub reasons: Vec<String>,
    #[serde(default)]
    pub summary: String,
    /// What was found, fact by fact, each citing the fact it rests on.
    #[serde(default)]
    pub findings: Vec<judgment::Finding>,
    /// What had to be decided, each claim stated positively.
    #[serde(default)]
    pub issues: Vec<judgment::Issue>,
    /// For each issue, the test applied and what the evidence did.
    #[serde(default)]
    pub analysis: Vec<judgment::Analysis>,
    /// Which sources were believed, and why.
    #[serde(default)]
    pub credibility: Vec<judgment::Credibility>,
    /// What settled before, and the weight it was given.
    #[serde(default)]
    pub authorities: Vec<judgment::Authority>,
    #[serde(default)]
    pub checks: Vec<Check>,
    /// What follows from the verdict: licensed actions the engine derived and
    /// never performed.
    #[serde(default)]
    pub order: Vec<judgment::OrderElement>,
    #[serde(default)]
    pub trace: Vec<String>,
    /// Model calls this decision consumed (0 = pure mechanical / replay).
    #[serde(default)]
    pub calls: u32,
    /// Prompt + completion tokens this decision paid for. A replayed verdict
    /// reports 0 even though pinning the claims cost something once.
    #[serde(default)]
    pub tokens: u64,
    /// What the repository's own induction says about a change like this one:
    /// an exemption that covers it, in the words the induction wrote and with
    /// the case that shows it.
    ///
    /// It explains and does not decide. The verdict is still the rules', the
    /// field is empty when no exemption covers the change, and it is skipped
    /// when serialized so a decision with nothing to explain is byte-identical
    /// to one written before this existed.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub explanations: Vec<Explanation>,
}

/// One sentence a reviewer reads: a habit of this repository, and the case that
/// shows it in use.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct Explanation {
    pub claim: String,
    /// The pull request or merge-history entry behind the claim. Empty when the
    /// induction recorded the habit without a case.
    pub source: String,
}

/// Read a pinned claim. A miss (with live sensing off) is not an error the
/// caller should crash on: it becomes an abstention, because a verdict that
/// cannot be replayed must not merge.
macro_rules! pinned {
    ($cache:expr, $prompt:expr, $claim:expr, $checks:expr, $trace:expr, $calls:expr) => {{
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
                    $claim,
                    format!("not pinned ({what})"),
                ));
            }
            Err(e) => return Err(e),
        }
    }};
}

/// The decision when the gate cannot form a claim: no live model call is
/// allowed at merge time, and a claim that is not pinned cannot be replayed.
fn unpinned_decision(
    mut checks: Vec<Check>,
    mut trace: Vec<String>,
    claim: &str,
    why: String,
) -> Decision {
    trace.push(format!("not proven: {why}"));
    // The claim that could not be read is recorded as one that was never
    // evaluated, which is what makes the verdict `unproven` rather than `ready`:
    // an abstention is a richness finding, not the absence of one.
    checks.push(Check {
        rule: claim.to_string(),
        fired: false,
        detail: why,
        evaluated: false,
    });
    let mut decision = Decision {
        checks,
        trace,
        ..Default::default()
    };
    // An abstention has no facts: it is the decision not to form one.
    decision.fill_sections(
        &judgment::DispositionPolicy::default(),
        judgment::Derived::default(),
    );
    decision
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
/// One claim the gate can make about a changeset, and what would falsify it.
///
/// A claim is a hypothesis: "this patch is hollow", "this source change is
/// unaccounted for". The gate's job is not to hunt for reasons and stop at the
/// first one — it is to eliminate the claims that do not hold and report the
/// ones that survive. Which claims need the sensed layer is visible in the
/// code: the mechanical ones are settled in `decide`, the others in
/// `finish_sensed`, and a claim the sensing never reached stays unevaluated.
struct Claim {
    reason: &'static str,
}

const CLAIMS: &[Claim] = &[
    Claim {
        reason: "unparseable-changeset",
    },
    Claim {
        reason: "unexplained-file",
    },
    Claim {
        reason: "hollow-test",
    },
    Claim {
        reason: "description-mismatch",
    },
    Claim {
        reason: "uncovered-source-change",
    },
];

fn claim(reason: &str) -> &'static Claim {
    CLAIMS
        .iter()
        .find(|c| c.reason == reason)
        .expect("every claim is declared once")
}

/// Every claim the gate can raise, by slug.
///
/// The judgment document needs it to tell an issue — a claim that was settled —
/// from a check that is not a claim at all, such as the config-only exemption.
/// Exposed rather than copied so the two cannot disagree about what a claim is.
pub(crate) fn claim_slugs() -> Vec<&'static str> {
    CLAIMS.iter().map(|claim| claim.reason).collect()
}

/// What the run has established: the checks it performed, the trail it leaves,
/// and the claims still standing.
#[derive(Default)]
struct Ledger {
    checks: Vec<Check>,
    trace: Vec<String>,
    surviving: Vec<String>,
    calls: u32,
    /// What the repository's induction says about this change. It rides along
    /// with the decision so a reviewer reads it beside the verdict, and it
    /// never enters the surviving claims: an explanation is not a reason to
    /// pass.
    explanations: Vec<Explanation>,
    /// Findings a rule established over the index, which the document composes as
    /// evidence it did not gather itself.
    cited: Vec<judgment::Finding>,
    /// Settled work products the change re-touches, and the weight each is given.
    authorities: Vec<judgment::Authority>,
    /// The facts a reader would want as notes: the patch's own counts, and never the
    /// index's thousands.
    notes: Vec<facty_model::Fact>,
    /// Answers a person gave to the questions an earlier run raised. A claim nobody
    /// could read is a claim somebody can vouch for, and that voucher is evidence.
    answers: Vec<facty_model::Fact>,
}

impl Ledger {
    fn check(&mut self, rule: &str, fired: bool, detail: impl Into<String>) {
        self.checks.push(Check {
            rule: rule.into(),
            fired,
            detail: detail.into(),
            evaluated: true,
        });
    }

    /// A claim whose falsifier was never looked at. It fires nothing and settles
    /// nothing, which is the difference between a pass and an abstention.
    fn unevaluated(&mut self, rule: &str, why: impl Into<String>) {
        self.checks.push(Check {
            rule: rule.into(),
            fired: false,
            detail: why.into(),
            evaluated: false,
        });
    }

    fn note(&mut self, line: impl Into<String>) {
        self.trace.push(line.into());
    }

    /// The evidence that would have retired this claim was present.
    fn eliminated(&mut self) {}

    /// Nothing retired it, so it stands and blocks.
    fn survives(&mut self, claim: &Claim) {
        if !self.surviving.iter().any(|r| r == claim.reason) {
            self.surviving.push(claim.reason.to_string());
        }
    }

    /// The document, once the claims have been settled. The verdict is not an
    /// argument: it is what the findings oblige under the policy in force.
    /// A claim the gate could not read, settled by somebody who did.
    ///
    /// The answer replaces the check rather than decorating it: the claim is evaluated
    /// now, it held or it did not, and the detail names who said so. That is the whole
    /// point of the inbox — `unproven` is a refusal to pretend, and a person can end it.
    fn settle_answered(&mut self, answers: &[facty_model::Fact]) {
        for check in self.checks.iter_mut().filter(|check| !check.evaluated) {
            let Some(answer) = answers
                .iter()
                .find(|fact| fact.predicate == "settles" && fact.subject == check.rule)
            else {
                continue;
            };
            let held = answer.values.value_bool.unwrap_or(false);
            let said = answer
                .values
                .value_string
                .clone()
                .unwrap_or_else(|| "answered".into());
            check.evaluated = true;
            check.fired = !held;
            check.detail = format!("{said} — settled by an answer, not by a reading");
            self.trace
                .push(format!("{} was settled by an answer: {said}", check.rule));
        }
    }

    fn decision(&mut self, policy: &judgment::DispositionPolicy) -> Decision {
        // Before the checks leave the ledger: an answer changes one of them, and a
        // check already moved into the document is a check nobody can settle.
        let answers = std::mem::take(&mut self.answers);
        self.settle_answered(&answers);
        let mut decision = Decision {
            checks: std::mem::take(&mut self.checks),
            trace: std::mem::take(&mut self.trace),
            calls: self.calls,
            tokens: 0,
            explanations: std::mem::take(&mut self.explanations),
            ..Default::default()
        };
        let notes = std::mem::take(&mut self.notes);
        let cited = std::mem::take(&mut self.cited);
        let authorities = std::mem::take(&mut self.authorities);
        decision.fill_sections(
            policy,
            judgment::Derived {
                facts: &notes,
                cited: &cited,
                authorities: &authorities,
            },
        );
        decision
    }
}

/// A counted fact from the mechanical layer, or zero when it was never sensed.
fn quantity(facts: &[facty_model::Fact], predicate: &str) -> f64 {
    facts
        .iter()
        .find(|f| f.predicate == predicate)
        .and_then(|f| f.values.value_num)
        .unwrap_or(0.0)
}

/// The falsifier for `hollow-test`: test content was added without a single
/// assertion call or data entry, and scaffolding proves a test was declared.
fn hollow_test_survives(facts: &[facty_model::Fact]) -> bool {
    let added = quantity(facts, "added_test_lines");
    quantity(facts, "test_files") > 0.0
        && added > 0.0
        && added > quantity(facts, "test_deletions")
        && quantity(facts, "assertion_calls") == 0.0
        && quantity(facts, "data_entries") == 0.0
        && quantity(facts, "test_scaffolding") > 0.0
}

/// The verdict for a changeset: which claims survive the evidence, and why.
///
/// Every claim is evaluated once. A claim is eliminated when the fact that would
/// falsify it is present, and stands when it is not. A claim whose falsifier
/// could not be sensed stays unevaluated, which is what makes `unproven` a
/// first-class verdict rather than a special case.
///
/// Rule 13 asks why this is not a pack the engine runs. Because the operator is
/// missing, not because the judgement is different in kind: a claim here is about
/// *sets of paths* — "no source change is explained by a test change", "every
/// code file falls in a known tree" — and a condition can compare one value, not
/// match a glob or say "none". So the facts are materialised first (`facts.rs`),
/// each claim names its falsifier, one pass eliminates the falsified, and the
/// survivors are the verdict. When conditions learn membership, this becomes a
/// pack without changing what it means.
pub fn decide(
    case_dir: &Path,
    onto: &Ontology,
    sensed: Option<&SenseCache>,
    sensed_elsewhere: &[facty_model::Fact],
) -> Result<Decision, GateError> {
    let ev = case_dir.join("evidence");
    let diff_path = ev.join("diff.patch");
    let diff = read_normalized(&diff_path)?;
    let paths = diff_paths(&diff);
    // Judge with the view, not the document: a proposed layer is reported and never
    // used, so it cannot change a verdict (ADR-0030 §3).
    let onto = &onto.resolved();
    let mut facts = facts_from_diff(&diff, onto);
    // Facts a caller measured elsewhere — complexity over the tree, the index from
    // stage 4 on — join the ones the patch carries. The gate never runs an analyzer
    // itself: a verdict is a function of its inputs, and spawning one here would
    // make it a function of the machine.
    facts.extend_from_slice(sensed_elsewhere);
    facts.sort_by(|a, b| a.predicate.cmp(&b.predicate));
    facts.dedup_by(|a, b| a.id == b.id);
    // A resemblance may not be read as evidence (ADR-0033 §2). A prior-shaped fact is
    // judged here, once, and one that offers a distance is dropped before any rule can
    // compare it. Dropping it silently would be worse than refusing it, so the trace
    // names it: a fact the gate would not read is a fact its sender needs to know about.
    let (facts, refused) = prior::admit(facts);
    let mut refused = refused;
    let policy = onto.disposition_policy();
    // What a rule can establish over the index the caller built. No index means no
    // findings from this layer: "we did not look" is not "there is nothing there".
    let cited = rules::findings(&diff, sensed_elsewhere, onto);
    let authorities = rules::authorities(&diff, sensed_elsewhere);
    let answers: Vec<facty_model::Fact> = sensed_elsewhere
        .iter()
        .filter(|fact| fact.predicate == "settles")
        .cloned()
        .collect();
    let mut ledger = Ledger {
        cited,
        authorities,
        answers,
        notes: facts_from_diff(&diff, onto),
        ..Default::default()
    };
    for (id, refusal) in refused.drain(..) {
        ledger.note(format!("{id}: {}", refusal.saying()));
    }

    // What this repository already knows about a change like this one. An
    // exemption that covers every changed path explains the verdict; it does not
    // form one, so it is recorded beside the claims rather than among them. The
    // sentence goes in the trace too, so a reader of the existing surfaces sees
    // it without a template of their own.
    for explanation in onto.explanations(&paths) {
        ledger.note(format!(
            "this repository lets a change like this through: {}",
            explanation.claim
        ));
        if !explanation.source.is_empty() {
            ledger.note(format!("  seen in: {}", explanation.source));
        }
        ledger.explanations.push(explanation);
    }

    // R9 outranks every other claim: an unparseable patch is not judged at all,
    // so it settles the run before any sensing is spent.
    let orphaned = orphans(&diff);
    let fires = !orphaned.is_empty();
    ledger.check(
        claim("unparseable-changeset").reason,
        fires,
        if fires {
            format!("{} file(s) with orphaned closers", orphaned.len())
        } else {
            format!(
                "every added bracket and quote closes; all {} file(s) parse",
                paths.len()
            )
        },
    );
    if fires {
        let detail = orphaned
            .iter()
            .map(|d| format!("{}: added {} vs deleted {}", d.path, d.added, d.deleted))
            .collect::<Vec<_>>()
            .join("; ");
        ledger.survives(claim("unparseable-changeset"));
        ledger.note(format!(
            "R9 fires: added lines orphan closers — the post-patch file cannot parse ({detail}); no sensing needed"
        ));
        return Ok(ledger.decision(&policy));
    }
    ledger.eliminated();

    // Not a claim: an exemption says no claim applies at all.
    let config_only = onto.config.is_config_only(&paths);
    ledger.check(
        "config-only-exemption",
        config_only,
        if config_only {
            format!("{} file(s) all match config patterns", paths.len())
        } else {
            format!("{} file(s), not config-only", paths.len())
        },
    );
    if config_only {
        ledger.note(format!(
            "EXEMPT: all {} file(s) match config patterns — no rules apply",
            paths.len()
        ));
        let mut decision = ledger.decision(&policy);
        decision.summary = "Ready — config-only changes, no rules apply.".into();
        return Ok(decision);
    }

    // A code file the repo's own structure cannot place. Mechanical: a
    // description that names the file withdraws the claim.
    let title_text = std::fs::read_to_string(ev.join("title.txt")).unwrap_or_default();
    let body = std::fs::read_to_string(ev.join("body.md")).unwrap_or_default();
    let described = format!("{title_text}\n{body}").to_lowercase();
    let unexplained: Vec<String> = unclassified_code_paths(&diff, onto)
        .into_iter()
        .filter(|path| {
            let path_lower = path.to_lowercase();
            let base = path_lower.rsplit('/').next().unwrap_or(path_lower.as_str());
            !described.contains(&path_lower) && !described.contains(base)
        })
        .collect();
    ledger.check(
        claim("unexplained-file").reason,
        !unexplained.is_empty(),
        if unexplained.is_empty() {
            "every code file falls in a known tree".into()
        } else {
            unexplained
                .iter()
                .take(3)
                .cloned()
                .collect::<Vec<_>>()
                .join(", ")
        },
    );
    if unexplained.is_empty() {
        ledger.eliminated();
    } else {
        ledger.survives(claim("unexplained-file"));
        ledger.note(format!(
            "R5 fires (unexplained file): {} source(s): {}",
            unexplained.len(),
            unexplained
                .iter()
                .take(3)
                .cloned()
                .collect::<Vec<_>>()
                .join(", ")
        ));
    }

    // R1: hollow test — addition-dominant, assertion-free test content.
    let fires = hollow_test_survives(&facts);
    ledger.check(
        claim("hollow-test").reason,
        fires,
        format!(
            "{} test file(s), {} content line(s), {} assertion call(s)",
            quantity(&facts, "test_files"),
            quantity(&facts, "added_test_lines"),
            quantity(&facts, "assertion_calls")
        ),
    );
    if fires {
        ledger.survives(claim("hollow-test"));
        ledger.note(format!(
            "R1 fires: {} added test lines (incl. comments), 0 assertion calls",
            quantity(&facts, "added_test_any")
        ));
    } else {
        ledger.eliminated();
    }

    match sensed {
        // Keyless: the mechanical claims are settled, the sensed ones are not.
        // Abstention is the honest verdict, not "ready" — but only when nothing
        // mechanical already stands.
        None => {
            ledger.note("sensing unavailable: description and coverage claims not evaluated");
            ledger.unevaluated(
                claim("description-mismatch").reason,
                "no API key, so the description was not read",
            );
            if ledger.surviving.is_empty() {
                let mut decision = ledger.decision(&policy);
                decision.calls = 0;
                decision.tokens = 0;
                return Ok(decision);
            }
        }
        Some(cache) => {
            let judged = Judged {
                paths: &paths,
                diff: &diff,
            };
            return finish_sensed(case_dir, onto, judged, cache, ledger, &policy);
        }
    }

    let mut decision = ledger.decision(&policy);
    decision.tokens = sensed.map(|cache| cache.tokens()).unwrap_or(0);
    Ok(decision)
}

/// What is being judged: the paths the changeset touches, the patch itself, and the
/// facts materialised over it.
///
/// One argument rather than three, because they are one thing — the evidence — and a
/// function that takes three of them separately has lost the word for what they are.
struct Judged<'a> {
    paths: &'a [String],
    diff: &'a str,
}

/// The sensed half of the run: the two claims whose falsifiers need the model.
///
/// Kept in one function because `pinned!` bails out by returning a whole
/// `Decision` — an abstention, when a claim is not pinned — so it can only be
/// used where the return type is a decision.
fn finish_sensed(
    case_dir: &Path,
    onto: &Ontology,
    judged: Judged<'_>,
    cache: &SenseCache,
    mut ledger: Ledger,
    policy: &judgment::DispositionPolicy,
) -> Result<Decision, GateError> {
    let Judged { paths, diff } = judged;
    // R5: a claimed contradiction must quote the description, and a second
    // narrow check must confirm it before it can block.
    let prompt = sense::description_prompt(case_dir)?;
    let answer = sense::description_claim(&pinned!(
        cache,
        prompt,
        claim("description-mismatch").reason,
        ledger.checks,
        ledger.trace,
        ledger.calls
    ));
    let quoted = answer.quote.trim().to_string();

    if answer.matched {
        ledger.check(
            claim("description-mismatch").reason,
            false,
            "description matches the diff",
        );
    } else if quoted.chars().count() < 12 {
        ledger.check(
            claim("description-mismatch").reason,
            false,
            "contradiction claimed without a quote — not actionable",
        );
        ledger.note("R5 candidate refused: the claim could not quote the description");
    } else {
        let corroboration = sense::corroboration_prompt(case_dir, &quoted)?;
        let confirmed = sense::corroborated(&pinned!(
            cache,
            corroboration,
            claim("description-mismatch").reason,
            ledger.checks,
            ledger.trace,
            ledger.calls
        ));
        ledger.check(
            claim("description-mismatch").reason,
            confirmed,
            if confirmed {
                format!(
                    "description contradicts the diff (quote: {})",
                    truncate(&quoted, 120)
                )
            } else {
                "corroboration refuted the contradiction — withdrawn".into()
            },
        );
        if confirmed {
            if onto.source.touches(paths) {
                ledger.survives(claim("description-mismatch"));
                ledger.note(format!(
                    "R5 fires: description does not match the diff (quote: {}; source: {})",
                    truncate(&quoted, 120),
                    onto.source.path_pattern
                ));
            } else {
                ledger.note("R5 candidate refused: no source in diff");
            }
        } else {
            ledger.note("R5 corroboration failed — claim withdrawn");
        }
    }

    // R5-coverage: per-file claims, the rule does the AND. Only worth asking
    // when nothing more specific already stands.
    // Coverage is only asked when nothing more specific already stands; the
    // original contract leaves it out of the ledger entirely in that case.
    if ledger.surviving.is_empty() {
        let src_files: Vec<String> = paths
            .iter()
            .filter(|p| onto.source.touches(std::slice::from_ref(*p)))
            .cloned()
            .collect();
        let behavioral = sense::behavioral_src_files(diff, &src_files);
        if behavioral.is_empty() {
            ledger.check(
                claim("uncovered-source-change").reason,
                false,
                "no source files with behavior changes",
            );
        } else {
            let test_files: Vec<String> = paths
                .iter()
                .filter(|p| onto.tests.touches(std::slice::from_ref(*p)))
                .cloned()
                .collect();
            // A file that carries its own tests covers itself, and that is
            // decidable from the diff: an assertion added inside the file. The
            // model is asked about what is left, so a large changeset does not
            // lose its inline tests to a prompt's context window.
            let covered_here = sense::self_covered(diff, &behavioral, &onto.tests.assertion_tokens);
            let remaining: Vec<String> = behavioral
                .iter()
                .filter(|path| !covered_here.contains(path))
                .cloned()
                .collect();
            if remaining.is_empty() {
                ledger.check(
                    claim("uncovered-source-change").reason,
                    false,
                    format!(
                        "{} source file(s) with behaviour changes, each adding its own assertion",
                        behavioral.len()
                    ),
                );
            } else {
                let prompt =
                    sense::coverage_prompt(case_dir, diff, &src_files, &test_files, &remaining)?;
                let covered = sense::coverage_all(
                    &pinned!(
                        cache,
                        prompt,
                        claim("uncovered-source-change").reason,
                        ledger.checks,
                        ledger.trace,
                        ledger.calls
                    ),
                    &remaining,
                );
                ledger.check(
                    claim("uncovered-source-change").reason,
                    !covered,
                    format!(
                        "{} source file(s) with behavior changes, {}",
                        behavioral.len(),
                        if covered {
                            "accounted for"
                        } else {
                            "not accounted for"
                        }
                    ),
                );
                if !covered {
                    ledger.survives(claim("uncovered-source-change"));
                    ledger.note(format!(
                    "R5 fires (coverage): source changes not accounted for by changed tests or the described change (src: {})",
                    remaining
                        .iter()
                        .take(3)
                        .cloned()
                        .collect::<Vec<_>>()
                        .join(", ")
                ));
                }
            }
        }
    }

    let mut decision = ledger.decision(policy);
    decision.tokens = cache.tokens();
    Ok(decision)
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
            // Two things kept `#[test]` from ever matching. A diff puts `+`
            // before the attribute, and there is no word boundary between two
            // non-word characters, so `\b#` could not match. And the line
            // after the attribute also starts with `+`, so the trailing
            // character class saw a `+` where it wanted a name. Both are
            // allowed for here.
            scaffold: Regex::new(
                r"(?:\b(QUnit\.test|assert\.expect|testIframe|QUnit\.module|describe\(|it\(|test\(|def\s+test_|class\s+Test|@pytest\.mark|@pytest\.fixture|func\s+Test\w*\s*\(|t\.Run\(|mod\s+tests)|#\[(?:tokio::)?test\])\s*\+?\s*[(\w:]",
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
            ..Ontology::default()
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
    fn a_rust_test_attribute_counts_as_scaffolding() {
        // The attribute is how a Rust test is declared. In a diff it follows a
        // `+`, so a word boundary before `#` cannot match — which is why the
        // scaffold pattern needs the attribute branch outside the `\b`.
        let diff = "\
diff --git a/tests/greet_more.rs b/tests/greet_more.rs
--- /dev/null
+++ b/tests/greet_more.rs
@@ -0,0 +1,3 @@
+#[test]
+fn greeting_is_fine() {
+}
";
        let stats = hollow_test(diff, &onto());
        assert_eq!(stats.test_files, 1);
        assert_eq!(stats.assertion_calls, 0);
        assert!(stats.added_test_lines > 0, "the declaration is content");
        assert_eq!(
            stats.test_scaffolding, 1,
            "a declared test that asserts nothing is the shape this rule exists for"
        );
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
        let decision = decide(&dir, &onto(), None, &[]).unwrap();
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
            let decision = decide(&dir, &onto(), None, &[]).unwrap();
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
        let decision = decide(&dir, &onto(), None, &[]).unwrap();
        assert_eq!(decision.verdict, "blocked");
        assert_eq!(decision.reasons, vec!["hollow-test"]);
        // The summary names the claim that did not hold, in the words the registry
        // gives it, rather than the machine slug.
        assert!(
            decision
                .summary
                .starts_with("Block — 1 claim(s) did not hold:"),
            "{}",
            decision.summary
        );
        assert!(
            decision.summary.contains("tests assert nothing"),
            "{}",
            decision.summary
        );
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
        let decision = decide(&dir, &onto(), None, &[]).unwrap();
        assert_eq!(decision.verdict, "unproven");
        assert_eq!(decision.reasons, Vec::<String>::new());
        std::fs::remove_dir_all(&dir).ok();
    }

    /// An exemption explains and never decides: the same change is judged the
    /// same way with and without one, and the sentence a reviewer reads rides
    /// beside the verdict rather than among its reasons.
    #[test]
    fn an_exemption_explains_the_verdict_and_does_not_form_it() {
        let dir = std::env::temp_dir().join(format!("gate-explain-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(dir.join("evidence")).unwrap();
        std::fs::write(
            dir.join("evidence/diff.patch"),
            "diff --git a/README.md b/README.md\n--- a/README.md\n+++ b/README.md\n@@ -1 +1 @@\n-hi\n+hello\n",
        )
        .unwrap();
        std::fs::write(dir.join("evidence/title.txt"), "docs: fix a typo\n").unwrap();
        std::fs::write(dir.join("evidence/body.md"), "Fix a typo in the readme.\n").unwrap();

        let mut onto = onto();
        onto.config.path_patterns = vec!["*.md".into()];
        let plain = decide(&dir, &onto, None, &[]).expect("a decision");

        onto.exemptions = vec![
            serde_json::from_value(serde_json::json!({
                "claim": "docs-only changes are merged without tests",
                "scope": {"paths": ["*.md"]},
                "source": "PR #7529 (Readme.md only)"
            }))
            .expect("the documented shape"),
        ];
        let explained = decide(&dir, &onto, None, &[]).expect("a decision");

        assert_eq!(
            plain.verdict, explained.verdict,
            "an explanation is not a verdict"
        );
        assert_eq!(plain.reasons, explained.reasons);
        assert_eq!(explained.explanations.len(), 1);
        assert!(explained.explanations[0].claim.contains("docs-only"));
        assert_eq!(
            explained.explanations[0].source,
            "PR #7529 (Readme.md only)"
        );
        assert!(
            explained
                .trace
                .iter()
                .any(|line| line.contains("lets a change like this through")),
            "{:?}",
            explained.trace
        );

        // Nothing to explain is absent from the document, so every decision
        // pinned before this field existed still serializes as it did.
        let json = serde_json::to_string(&plain).expect("json");
        assert!(!json.contains("explanations"), "{json}");

        std::fs::remove_dir_all(&dir).ok();
    }
}
