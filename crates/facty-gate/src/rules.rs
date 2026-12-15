//! Rules over the index: what the facts say about a change (§4.6).
//!
//! These read the facts the index produced and nothing else — no file is opened here,
//! and no model is asked. That is the point of materialising the index: a rule about
//! "is this tested" is a query over `defines`, `span`, `imports`, `uses` and `test`,
//! and it can be replayed from the facts alone.
//!
//! The rules are Rust functions for now rather than pack documents. ADR-0027 wants
//! rules as data, and the vocabulary that needs is ADR-0029's atoms with variables
//! across them; until the matcher lands (stage 6) these are written where a rule set
//! would be loaded from, with the same shape: a claim, its falsifier, and the evidence
//! that decides it.
//!
//! **What they may not do is conclude from silence.** A rule that says "nothing tests
//! this" has to know the index could see what it is missing, so the richness rules run
//! first and an absence claim inherits their answer (§4.7).

use std::collections::{BTreeMap, BTreeSet};

use facty_model::Fact;

use crate::judgment::{Authority, Class, Finding, Kind};
use crate::{Ontology, Touched, touched_lines};

/// What a symbol is, for the purposes of a blast radius: a `mod` is a file, not a
/// thing a reader reviews.
const REVIEWABLE: &[&str] = &["fn", "method", "struct", "enum", "trait"];

/// The index is only worth concluding from once it has parsed something.
const REACHED_BY_MANY: usize = 3;

/// Every finding the index supports for this change.
///
/// `facts` are the index's own facts, census included (`Index::with_census`). An
/// empty slice means no index was built, and then nothing here fires: "we did not
/// look" is not "there is nothing there".
pub fn findings(diff: &str, facts: &[Fact], onto: &Ontology) -> Vec<Finding> {
    // History needs no index: a settled verdict is a fact about the repository whether
    // or not this run looked at the tree.
    let mut findings = history_findings(diff, facts);
    if !ran(facts) {
        return findings;
    }
    findings.extend(coverage_findings(facts));
    // An absence claim over a partial index is `unproven`, so it is not made at all:
    // the richness finding says why, and the verdict follows from it.
    if unread(facts) > 0 {
        return findings;
    }
    let touched = touched_lines(diff);
    findings.extend(untested(&touched, facts, onto));
    findings.extend(blast_radius(&touched, facts));
    findings.extend(unmoored(diff, facts, onto));
    findings
}

/// The settled work this change re-touches, with the age it is being read against.
///
/// Settled work arrives as facts (`settled`, `verdict`, `touches`, `age_days`) so this
/// needs no store and no clock: the caller that has both states them. A precedent is
/// `custom`, the weakest class admitted, and it is cited rather than woven into the
/// reasoning — a reader has to be able to see that a merge went against one.
pub fn authorities(diff: &str, facts: &[Fact]) -> Vec<Authority> {
    let changed = changed_paths(diff);
    let mut out: Vec<Authority> = settled(facts)
        .into_iter()
        .filter(|work| work.paths.iter().any(|path| changed.contains(path)))
        .map(|work| Authority {
            work: work.id.clone(),
            settled: work.verdict.clone(),
            class: Class::Custom.name().into(),
            // Age is stated, not hidden: a precedent that decided a verdict a year ago
            // is a different thing from one that decided it last week.
            age_days: work.age_days,
            discount: match work.age_days {
                Some(days) if days > Authority::STALE_AFTER_DAYS => "age".into(),
                _ => String::new(),
            },
        })
        .collect();
    out.sort_by(|a, b| a.work.cmp(&b.work));
    out.dedup_by(|a, b| a.work == b.work);
    out
}

/// A change that re-touches code an earlier verdict refused.
///
/// The finding is a claim about the repository, not about this patch: the earlier
/// refusal may have been about a different defect entirely. So it is `soft`, it names
/// the precedent, and it asks the person to say what changed.
fn history_findings(diff: &str, facts: &[Fact]) -> Vec<Finding> {
    let changed = changed_paths(diff);
    let mut out = Vec::new();
    for work in settled(facts) {
        if work.verdict != "blocked" {
            continue;
        }
        let Some(path) = work.paths.iter().find(|path| changed.contains(path)) else {
            continue;
        };
        out.push(Finding {
            claim: "contradicts-settled".into(),
            kind: Kind::Soft,
            statement: format!(
                "{} was refused on {path}, and this change touches it again: say what is different, or align with that decision",
                work.id
            ),
            source: "history".into(),
            ..Default::default()
        });
    }
    out.sort_by(|a, b| a.statement.cmp(&b.statement));
    out
}

/// One settled work product, as the history facts describe it.
struct Settled {
    id: String,
    verdict: String,
    paths: Vec<String>,
    age_days: Option<u32>,
}

/// The settled work the facts describe, grouped by the work product.
fn settled(facts: &[Fact]) -> Vec<Settled> {
    let mut out: Vec<Settled> = Vec::new();
    for fact in facts {
        if !matches!(
            fact.predicate.as_str(),
            "settled" | "verdict" | "touches" | "age_days"
        ) {
            continue;
        }
        let index = match out.iter().position(|work| work.id == fact.subject) {
            Some(index) => index,
            None => {
                out.push(Settled {
                    id: fact.subject.clone(),
                    verdict: "settled".into(),
                    paths: Vec::new(),
                    age_days: None,
                });
                out.len() - 1
            }
        };
        match fact.predicate.as_str() {
            "settled" | "verdict" => {
                out[index].verdict = value(fact).unwrap_or("settled").to_string();
            }
            "touches" => {
                if let Some(path) = value(fact) {
                    out[index].paths.push(path.to_string());
                }
            }
            _ => out[index].age_days = fact.values.value_num.map(|days| days as u32),
        }
    }
    out
}

/// The paths a patch changes, by name.
fn changed_paths(diff: &str) -> Vec<String> {
    touched_lines(diff)
        .into_iter()
        .map(|file| file.path)
        .collect()
}

/// Whether an index was built at all.
fn ran(facts: &[Fact]) -> bool {
    count(facts, "files") > 0
}

fn unread(facts: &[Fact]) -> usize {
    count(facts, "unread")
}

/// The index is only as good as what it read, and a rule that concludes from absence
/// has to say so before anything else does.
fn coverage_findings(facts: &[Fact]) -> Vec<Finding> {
    let mut findings = Vec::new();
    let missing = unread(facts);
    if missing > 0 {
        findings.push(Finding {
            claim: "partial-index".into(),
            kind: Kind::Richness,
            statement: format!(
                "{missing} file(s) could not be read, so nothing can be concluded from what the \
                 index does not contain"
            ),
            source: "index".into(),
            ..Default::default()
        });
    }
    // A repository with no suite is not a repository whose changes are tested. The
    // difference between "the tests pass" and "there are no tests" is the difference
    // between a pass and `unproven`, so it is a richness finding, not a block.
    let tests = facts.iter().filter(|fact| fact.predicate == "test").count();
    if tests == 0 {
        findings.push(Finding {
            claim: "no-suite".into(),
            kind: Kind::Richness,
            statement: format!(
                "no test file was indexed among {} file(s), so whether this change is tested is \
                 unknown rather than false",
                count(facts, "files")
            ),
            source: "index".into(),
            ..Default::default()
        });
    }
    findings
}

/// A changed symbol no test reaches, and the test that used to.
///
/// The reach comes from an import edge, not from a name looking similar: a test
/// exercises a symbol when it imports the module that defines it, or names the package
/// it belongs to. A name match would fire on `render` in one crate and `render` in
/// another, which is the parochial version of this rule that the stage exists to avoid.
fn untested(touched: &[Touched], facts: &[Fact], onto: &Ontology) -> Vec<Finding> {
    let mut findings = Vec::new();
    for subject in touched_symbols(touched, facts) {
        let Some((path, _)) = split_subject(&subject) else {
            continue;
        };
        if onto.tests.touches(std::slice::from_ref(&path)) || reaches_test(&path, facts) {
            continue;
        }
        findings.push(Finding {
            claim: "untested-change".into(),
            kind: Kind::Soft,
            statement: format!(
                "{subject} changed, and no test reaches it: nothing imports {path} or names the \
                 package it belongs to"
            ),
            source: "index".into(),
            ..Default::default()
        });
    }
    findings
}

/// A test that was deleted, and the code it used to reach.
///
/// The only evidence of what a deleted file imported is the lines the patch removed,
/// so this rule reads them. That is narrow on purpose: it says what the patch took
/// away, and never guesses at what a file might have done.
fn unmoored(diff: &str, facts: &[Fact], onto: &Ontology) -> Vec<Finding> {
    let mut findings = Vec::new();
    for (deleted, used) in deleted_test_uses(diff, onto) {
        for provider in used {
            for subject in provided(&provider, facts) {
                findings.push(Finding {
                    claim: "untested-change".into(),
                    kind: Kind::Soft,
                    statement: format!(
                        "{subject} lost its test: {deleted} was deleted, and it reached this code \
                         through `{provider}`"
                    ),
                    source: "diff".into(),
                    ..Default::default()
                });
            }
        }
    }
    findings
}

/// A change to a symbol many files import is a change a reader cannot review alone.
fn blast_radius(touched: &[Touched], facts: &[Fact]) -> Vec<Finding> {
    let importers = importers(facts);
    let mut findings = Vec::new();
    for subject in touched_symbols(touched, facts) {
        let Some((path, _)) = split_subject(&subject) else {
            continue;
        };
        let count = importers.get(&path).map(Vec::len).unwrap_or(0);
        if count < REACHED_BY_MANY {
            continue;
        }
        findings.push(Finding {
            claim: "blast-radius".into(),
            kind: Kind::Soft,
            statement: format!(
                "{subject} changed, and {count} file(s) import {path}: this needs a reader who \
                 knows the callers"
            ),
            source: "index".into(),
            ..Default::default()
        });
    }
    findings
}

/// Symbols whose span a patch's added lines fall inside, as `(path, subject)`.
fn touched_symbols(touched: &[Touched], facts: &[Fact]) -> Vec<String> {
    let kinds: BTreeMap<&str, &str> = facts
        .iter()
        .filter(|fact| fact.predicate == "kind")
        .filter_map(|fact| Some((fact.subject.as_str(), value(fact)?)))
        .collect();
    let mut out = Vec::new();
    for file in touched {
        for fact in facts.iter().filter(|fact| fact.predicate == "span") {
            let Some((path, symbol)) = split_subject(&fact.subject) else {
                continue;
            };
            if path != file.path {
                continue;
            }
            let Some((start, end)) = span(fact) else {
                continue;
            };
            if !file.touches(start, end) {
                continue;
            }
            match kinds.get(fact.subject.as_str()) {
                Some(kind) if REVIEWABLE.contains(kind) => out.push(format!("{path}#{symbol}")),
                _ => {}
            }
        }
    }
    out.sort();
    out.dedup();
    out
}

/// Whether any test file reaches `path`, by an import edge or by naming its package.
fn reaches_test(path: &str, facts: &[Fact]) -> bool {
    let tests: BTreeSet<&str> = facts
        .iter()
        .filter(|fact| fact.predicate == "test")
        .map(|fact| fact.subject.as_str())
        .collect();
    let package = package_of(path, facts);
    facts.iter().any(|fact| {
        if !tests.contains(fact.subject.as_str()) {
            return false;
        }
        match fact.predicate.as_str() {
            "imports" => value(fact) == Some(path),
            "uses" => package.is_some() && value(fact) == package,
            _ => false,
        }
    })
}

/// Files that import each path.
fn importers(facts: &[Fact]) -> BTreeMap<String, Vec<String>> {
    let mut out: BTreeMap<String, Vec<String>> = BTreeMap::new();
    for fact in facts.iter().filter(|fact| fact.predicate == "imports") {
        if let Some(target) = value(fact) {
            out.entry(target.to_string())
                .or_default()
                .push(fact.subject.clone());
        }
    }
    out
}

/// The package a file belongs to, as the index recorded it.
fn package_of<'a>(path: &str, facts: &'a [Fact]) -> Option<&'a str> {
    facts
        .iter()
        .find(|fact| fact.predicate == "package" && fact.subject == path)
        .and_then(value)
}

/// Everything provided by a name a deleted test imported: the file it names, or every
/// file in the package it names.
fn provided(provider: &str, facts: &[Fact]) -> Vec<String> {
    let mut out = Vec::new();
    // `crate::a::b` names a module path; `facty_gate` names a package.
    let by_file = facts
        .iter()
        .any(|fact| fact.predicate == "defines" && fact.subject == provider);
    if by_file {
        for fact in facts
            .iter()
            .filter(|fact| fact.predicate == "defines" && fact.subject == provider)
        {
            if let Some(symbol) = value(fact) {
                out.push(format!("{provider}#{symbol}"));
            }
        }
        return out;
    }
    for fact in facts.iter().filter(|fact| fact.predicate == "package") {
        if value(fact) == Some(provider) {
            for symbol in facts
                .iter()
                .filter(|other| other.predicate == "defines" && other.subject == fact.subject)
            {
                if let Some(name) = value(symbol) {
                    out.push(format!("{}#{name}", fact.subject));
                }
            }
        }
    }
    out
}

/// The module names a deleted test file imported, taken from the lines the patch
/// removed. Only files under the ontology's test tree count: deleting a source file is
/// a different finding.
fn deleted_test_uses(diff: &str, onto: &Ontology) -> Vec<(String, Vec<String>)> {
    let mut out = Vec::new();
    let mut current: Option<(String, Vec<String>)> = None;
    for line in diff.lines() {
        if line.starts_with("diff --git") {
            if let Some(entry) = current.take() {
                out.push(entry);
            }
            let path = line.split(" b/").last().unwrap_or(line).to_string();
            current = Some((path, Vec::new()));
            continue;
        }
        let Some((path, used)) = current.as_mut() else {
            continue;
        };
        let Some(rest) = line.strip_prefix('-') else {
            continue;
        };
        if line.starts_with("---") {
            continue;
        }
        let Some(names) = use_names(rest) else {
            continue;
        };
        if onto.tests.touches(std::slice::from_ref(path)) {
            used.extend(names);
        }
    }
    if let Some(entry) = current {
        out.push(entry);
    }
    out.into_iter()
        .filter(|(_, used)| !used.is_empty())
        .map(|(path, mut used)| {
            used.sort();
            used.dedup();
            (path, used)
        })
        .collect()
}

/// The module or package a `use` line names, as the index spells it: `crate::a::b`
/// becomes a path when the index has one, and a bare package stays a package.
fn use_names(line: &str) -> Option<Vec<String>> {
    let rest = line.trim().strip_prefix("use ")?;
    let tree = rest.split(';').next().unwrap_or(rest).trim();
    let tree = tree.split(" as ").next().unwrap_or(tree).trim();
    let mut names = Vec::new();
    for item in tree.split(',') {
        let item = item.trim().trim_end_matches("::*").trim();
        let item = item.split('{').next().unwrap_or(item).trim();
        if item.is_empty() {
            continue;
        }
        let mut segments: Vec<&str> = item.split("::").collect();
        // `crate::a::b` names a file `a/b.rs`; `facty_gate::x` names the package.
        if matches!(segments.first(), Some(&"crate" | &"self" | &"super")) {
            segments.retain(|segment| !matches!(*segment, "crate" | "self" | "super"));
        }
        if let Some(name) = segments.first() {
            names.push(name.to_string());
        }
    }
    Some(names)
}

/// `path#symbol` as its two halves.
fn split_subject(subject: &str) -> Option<(String, String)> {
    let (path, symbol) = subject.rsplit_once('#')?;
    Some((path.to_string(), symbol.to_string()))
}

fn span(fact: &Fact) -> Option<(u32, u32)> {
    let (start, end) = value(fact)?.split_once('-')?;
    Some((start.parse().ok()?, end.parse().ok()?))
}

fn value(fact: &Fact) -> Option<&str> {
    fact.values.value_string.as_deref()
}

fn count(facts: &[Fact], predicate: &str) -> usize {
    facts
        .iter()
        .find(|fact| fact.predicate == predicate)
        .and_then(|fact| fact.values.value_num)
        .unwrap_or(0.0) as usize
}

#[cfg(test)]
mod tests {
    use super::*;
    use facty_model::Values;

    fn text(predicate: &str, subject: &str, value: &str) -> Fact {
        Fact {
            id: format!("index:{predicate}:{subject}->{value}"),
            kind: Some("index".into()),
            subject: subject.into(),
            predicate: predicate.into(),
            values: Values {
                value_string: Some(value.into()),
                ..Default::default()
            },
            confidence: Some(1.0),
            source: Some("syn 3".into()),
            observed_at: None,
        }
    }

    fn number(predicate: &str, value: usize) -> Fact {
        Fact {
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
        }
    }

    fn sphere() -> Ontology {
        let mut onto = Ontology::default();
        onto.tests.path_pattern = "crates/**/tests/**".into();
        onto
    }

    /// An index that never ran says nothing. "We did not look" is not "there is
    /// nothing there", and a rule that confused them would pass every change.
    #[test]
    fn no_index_means_no_finding() {
        let findings = findings(
            "diff --git a/src/lib.rs b/src/lib.rs\n@@ -1,1 +1,2 @@\n+x\n",
            &[],
            &sphere(),
        );
        assert!(findings.is_empty());
    }

    /// A repository with no suite is `unproven`, not blocked: the difference between
    /// "the tests pass" and "there are no tests" is the whole point of the rule.
    #[test]
    fn a_repository_with_no_tests_is_richness_not_a_block() {
        let facts = vec![number("files", 3), number("parsed", 3)];
        let findings = findings("", &facts, &sphere());
        assert_eq!(findings.len(), 1);
        assert_eq!(findings[0].claim, "no-suite");
        assert_eq!(findings[0].kind, Kind::Richness);
    }

    /// Where the index could not read a file, nothing is concluded from the files it
    /// could: the richness finding stands in for the answer.
    #[test]
    fn a_partial_index_concludes_nothing_from_absence() {
        let facts = vec![
            number("files", 3),
            number("parsed", 2),
            number("unread", 1),
            text("test", "tests/it.rs", "true"),
        ];
        let findings = findings("", &facts, &sphere());
        assert_eq!(findings.len(), 1);
        assert_eq!(findings[0].claim, "partial-index");
        assert_eq!(findings[0].kind, Kind::Richness);
    }

    /// The exit's first sentence: the finding cites the symbol and the claim.
    #[test]
    fn a_changed_symbol_no_test_reaches_is_cited_by_name() {
        let facts = index(vec![
            number("files", 2),
            text("package", "src/lib.rs", "demo"),
            text("defines", "src/lib.rs", "build"),
            text("kind", "src/lib.rs#build", "fn"),
            text("span", "src/lib.rs#build", "3-6"),
        ]);
        let diff = "diff --git a/src/lib.rs b/src/lib.rs\n@@ -3,1 +3,2 @@\n+    let x = 1;\n";
        let findings = findings(diff, &facts, &sphere());
        let untested = findings
            .iter()
            .find(|finding| finding.claim == "untested-change")
            .unwrap_or_else(|| panic!("{findings:?}"));
        assert_eq!(untested.kind, Kind::Soft);
        assert!(
            untested.statement.contains("src/lib.rs#build"),
            "{}",
            untested.statement
        );
        assert!(
            untested.statement.contains("no test reaches"),
            "{}",
            untested.statement
        );
    }

    /// A test that reaches the module silences the rule — through an import edge, not
    /// because a name looks similar.
    #[test]
    fn a_test_that_imports_the_module_reaches_it() {
        let facts = index(vec![
            number("files", 3),
            text("package", "src/lib.rs", "demo"),
            text("defines", "src/lib.rs", "build"),
            text("kind", "src/lib.rs#build", "fn"),
            text("span", "src/lib.rs#build", "3-6"),
            text("test", "tests/it.rs", "true"),
            text("imports", "tests/it.rs", "src/lib.rs"),
        ]);
        let diff = "diff --git a/src/lib.rs b/src/lib.rs\n@@ -3,1 +3,2 @@\n+    let x = 1;\n";
        let findings = findings(diff, &facts, &sphere());
        assert!(
            !findings
                .iter()
                .any(|finding| finding.claim == "untested-change"),
            "{findings:?}"
        );
    }

    /// The exit's second sentence, second half: a deleted test is named, and the code
    /// it used to reach is what lost its cover.
    #[test]
    fn a_deleted_test_is_named_with_the_code_it_used_to_reach() {
        let facts = index(vec![
            number("files", 2),
            text("package", "src/lib.rs", "demo"),
            text("defines", "src/lib.rs", "build"),
            text("kind", "src/lib.rs#build", "fn"),
            text("span", "src/lib.rs#build", "3-6"),
            text("test", "crates/demo/tests/gone.rs", "true"),
        ]);
        // The test tree is `crates/**/tests/**`, so the deleted file has to live there:
        // a path the ontology does not call a test is a deleted source file, which is a
        // different finding.
        let diff = "diff --git a/crates/demo/tests/gone.rs b/crates/demo/tests/gone.rs\n\
                    --- a/crates/demo/tests/gone.rs\n\
                    +++ b/crates/demo/tests/gone.rs\n\
                    @@ -1,2 +0,0 @@\n\
                    -use demo::build;\n\
                    -#[test]\n";
        let findings = findings(diff, &facts, &sphere());
        let lost = findings
            .iter()
            .find(|finding| finding.statement.contains("lost its test"))
            .unwrap_or_else(|| panic!("{findings:?}"));
        assert!(
            lost.statement.contains("crates/demo/tests/gone.rs"),
            "{}",
            lost.statement
        );
        assert!(
            lost.statement.contains("through `demo`"),
            "the edge is the package it imported: {}",
            lost.statement
        );
    }

    /// A change to something many files import asks for a reader who knows them.
    #[test]
    fn a_widely_imported_symbol_has_a_blast_radius() {
        let mut facts = vec![
            number("files", 4),
            text("package", "src/lib.rs", "demo"),
            text("defines", "src/lib.rs", "build"),
            text("kind", "src/lib.rs#build", "fn"),
            text("span", "src/lib.rs#build", "3-6"),
            text("test", "tests/it.rs", "true"),
            text("imports", "tests/it.rs", "src/lib.rs"),
        ];
        for caller in ["src/a.rs", "src/b.rs", "src/c.rs"] {
            facts.push(text("imports", caller, "src/lib.rs"));
        }
        let diff = "diff --git a/src/lib.rs b/src/lib.rs\n@@ -3,1 +3,2 @@\n+    let x = 1;\n";
        let findings = findings(diff, &facts, &sphere());
        let radius = findings
            .iter()
            .find(|finding| finding.claim == "blast-radius")
            .unwrap_or_else(|| panic!("{findings:?}"));
        assert!(
            radius.statement.contains("4 file(s) import src/lib.rs"),
            "the test counts too: {}",
            radius.statement
        );
    }

    /// A `mod` is a file, not a symbol a reader reviews, so changing its line is not a
    /// blast radius of its own.
    #[test]
    fn a_module_declaration_is_not_a_reviewable_symbol() {
        let facts = index(vec![
            number("files", 2),
            text("defines", "src/lib.rs", "util"),
            text("kind", "src/lib.rs#util", "mod"),
            text("span", "src/lib.rs#util", "1-1"),
        ]);
        let diff =
            "diff --git a/src/lib.rs b/src/lib.rs\n@@ -1,1 +1,1 @@\n-mod util;\n+mod util2;\n";
        let findings = findings(diff, &facts, &sphere());
        assert!(
            !findings
                .iter()
                .any(|finding| finding.claim == "untested-change"),
            "{findings:?}"
        );
    }

    fn index(mut facts: Vec<Fact>) -> Vec<Fact> {
        facts.sort_by(|a, b| a.predicate.cmp(&b.predicate));
        facts
    }
}
