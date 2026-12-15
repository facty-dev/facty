//! The judgment document: the ten sections a person reads, and its renderings.
//!
//! [ADR-0035] settles the shape — named sections, each answering a question a
//! reader will ask, and an order that says what follows from the conclusion. The
//! sections are derived here, once, from what the gate already computed, so the
//! pull-request comment and the command line cannot disagree about what was
//! decided: neither of them composes its own prose, they format the same
//! `Section`s.
//!
//! Nothing here reads a clock, calls a model or touches the disk. The document is
//! a pure function of the verdict, which is what lets a replay reproduce it.
//!
//! [ADR-0035]: ../../../docs/adr/0035-the-verdict-reads-as-a-judgment.md

use std::collections::BTreeMap;

use serde::{Deserialize, Serialize};

use crate::reasons;
use crate::{Check, Decision};

/// One fact the decision rests on, as a sentence, with the source it came from.
///
/// A finding is a *fact*, not a conclusion: it cites the fact id so the trace can
/// resolve it, and it carries the source so the credibility section has something
/// to weigh.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, Default)]
pub struct Finding {
    /// The id of the fact this rests on. Empty when the decision was formed with
    /// no materialised facts, as an abstention is.
    pub fact: String,
    /// The fact as a sentence: *2 assertion calls are added*.
    pub statement: String,
    /// Who observed it — `diff`, `pmat 2.4`, a model's reading.
    pub source: String,
}

/// One claim the decision had to settle, stated positively.
///
/// The claim is the condition that should hold (*tests have real assertions*),
/// not the failure it guards against, because a person reading a verdict wants to
/// know what was checked. `outcome` is `held`, `did not hold` or `not evaluated`.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, Default)]
pub struct Issue {
    pub claim: String,
    pub outcome: String,
}

/// The reasoning on one issue: the test applied, and what the evidence did.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, Default)]
pub struct Analysis {
    /// The index of the issue this addresses.
    pub issue: usize,
    /// The rule under test, by its stable slug.
    pub rule: String,
    /// What evidence would have retired the claim. Named, so a reader can say
    /// what would change the verdict rather than only what it was.
    pub falsifier: String,
    /// `fired`, `did not fire` or `not evaluated`.
    pub result: String,
    /// What was counted, when anything was.
    pub evidence: String,
}

/// One source the decision believed, its class and any discount applied.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, Default)]
pub struct Credibility {
    pub source: String,
    /// `direct`, `corroborated`, `expert`, `custom` or `hearsay` (ADR-0034).
    pub class: String,
    /// Whether an independent source said the same thing.
    pub corroborated: bool,
    /// Why the source was discounted, if it was: `age`, `single source`.
    pub discount: String,
}

/// A settled work product cited with the weight it was given.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, Default)]
pub struct Authority {
    pub work: String,
    /// How it was settled — `merged`, `rejected`, `superseded`.
    pub settled: String,
    pub class: String,
    pub discount: String,
}

/// One element of the order: a licensed action, derived and not performed.
///
/// The engine concludes these; an executor outside it performs them (ADR-0036).
/// `idempotency_key` is empty until a caller binds one, which is what lets the
/// same set be handed to an executor twice.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, Default)]
pub struct OrderElement {
    pub verb: String,
    /// What the verb applies to, as `owner/repo#number`. Empty until bound: the
    /// gate judges a changeset and does not know the forge it came from.
    pub target: String,
    /// Arguments the verb needs that are not the document itself.
    #[serde(default, skip_serializing_if = "BTreeMap::is_empty")]
    pub params: BTreeMap<String, String>,
    /// Why this element follows from the conclusion.
    pub reason: String,
    /// The layer that licenses the verb (ADR-0036 §7). A pack may license a
    /// comment; only a policy may license a merge.
    pub licence: String,
    /// `sha256(decision, verb, target)`, filled when the target is bound.
    #[serde(rename = "idempotencyKey", default)]
    pub idempotency_key: String,
}

/// What the decision cost to reach.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, Default)]
pub struct Costs {
    pub calls: u32,
    pub tokens: u64,
}

/// One section of the document: what a reader is asked to read, and the lines
/// that answer it.
///
/// Both renderings format these, so the two surfaces cannot say different things.
/// An empty section still appears, with `empty` as its answer — a reader should
/// never have to tell "nothing here" from "we forgot" (ADR-0035 §6).
pub struct Section {
    /// ADR-0035's name for the section, which the projection keys on.
    pub key: &'static str,
    /// What a reader sees.
    pub heading: &'static str,
    /// One entry per line, already phrased and free of markup.
    pub lines: Vec<String>,
    /// The sentence printed when there is nothing to say.
    pub empty: &'static str,
}

/// The ten sections, in the order a judgment reads.
pub const SECTIONS: [(&str, &str); 10] = [
    ("summary", "Summary"),
    ("findings", "What I found"),
    ("issues", "What I had to decide"),
    ("analysis", "The reasoning"),
    ("credibility", "What I believed"),
    ("authorities", "What came before"),
    ("verdict", "The verdict"),
    ("order", "What follows"),
    ("costs", "What it cost"),
    ("trace", "The trace"),
];

/// The sentence an empty section carries. A claim nobody evaluated is not a pass,
/// so the findings and analysis sections say so in those words rather than
/// leaving a blank (ADR-0035 §6).
const NOTHING_FOUND: &str =
    "No fact was materialised for this change, so there is nothing to report.";
const NO_CLAIM: &str = "No claim applied to this change.";
const NO_REASONING: &str = "No claim needed reasoning.";
const NO_SOURCE: &str = "No source was weighed, because nothing was found.";
const NONE_CITED: &str = "none cited";
const NOTHING_FOLLOWS: &str = "Nothing follows: no action was derived.";
const NO_TRACE: &str = "The trace is empty, which means the decision was formed without one.";

impl Decision {
    /// What this decision cost. `calls` and `tokens` are the machine record — they
    /// are what a review store written before the sections existed already holds —
    /// and this groups them the way the document presents them.
    pub fn costs(&self) -> Costs {
        Costs {
            calls: self.calls,
            tokens: self.tokens,
        }
    }

    /// Derive every section from what the decision already knows.
    ///
    /// The one place the document is composed. Called once, when the verdict is
    /// formed, so the sections and the machine fields (`reasons`, `checks`) are
    /// the same data seen twice and cannot drift. `facts` are the mechanical
    /// facts the decision was formed over; an abstention passes none.
    pub fn fill_sections(&mut self, facts: &[facty_model::Fact]) {
        self.findings = facts
            .iter()
            .filter(|fact| fact.values.value_num != Some(0.0))
            .map(|fact| Finding {
                fact: fact.id.clone(),
                statement: sentence(&fact.predicate, fact.values.value_num),
                source: fact.source.clone().unwrap_or_default(),
            })
            .collect();
        self.issues = self.checks.iter().filter_map(issue).collect();
        self.analysis = self
            .checks
            .iter()
            .filter(|check| crate::claim_slugs().contains(&check.rule.as_str()))
            .enumerate()
            .map(|(issue, check)| Analysis {
                issue,
                rule: check.rule.clone(),
                falsifier: reasons::falsifier(&check.rule).to_string(),
                result: match (check.evaluated, check.fired) {
                    (false, _) => "not evaluated".into(),
                    (true, true) => "fired".into(),
                    (true, false) => "did not fire".into(),
                },
                evidence: check.detail.clone(),
            })
            .collect();
        self.credibility = credibility(facts);
        self.authorities = Vec::new();
        self.order = order_for(&self.verdict, &self.reasons);
        if self.summary.is_empty() {
            self.summary = summarise(&self.verdict, &self.reasons);
        }
    }

    /// The document as sections, ready for either rendering.
    pub fn sections(&self) -> Vec<Section> {
        vec![
            Section {
                key: "summary",
                heading: SECTIONS[0].1,
                lines: non_empty(&self.summary),
                empty: "The decision carries no summary.",
            },
            Section {
                key: "findings",
                heading: SECTIONS[1].1,
                lines: self
                    .findings
                    .iter()
                    .map(|f| format!("{} ({})", f.statement, f.source))
                    .collect(),
                empty: NOTHING_FOUND,
            },
            Section {
                key: "issues",
                heading: SECTIONS[2].1,
                lines: self
                    .issues
                    .iter()
                    .map(|i| format!("{} — {}", i.claim, i.outcome))
                    .collect(),
                empty: NO_CLAIM,
            },
            Section {
                key: "analysis",
                heading: SECTIONS[3].1,
                lines: self
                    .analysis
                    .iter()
                    .map(|a| {
                        // The issue column already says whether the claim held, so
                        // this says what was counted and what would have changed it:
                        // the evidence, then the falsifier, and never the outcome
                        // twice.
                        let observed = match a.evidence.is_empty() {
                            true => a.result.clone(),
                            false => a.evidence.clone(),
                        };
                        format!(
                            "{} — {}. It would have been retired by {}.",
                            reasons::condition(&a.rule),
                            observed,
                            a.falsifier
                        )
                    })
                    .collect(),
                empty: NO_REASONING,
            },
            Section {
                key: "credibility",
                heading: SECTIONS[4].1,
                lines: self
                    .credibility
                    .iter()
                    .map(|c| {
                        let corroboration = if c.corroborated {
                            "corroborated"
                        } else {
                            "not corroborated"
                        };
                        let discount = if c.discount.is_empty() {
                            String::new()
                        } else {
                            format!(", discounted for {}", c.discount)
                        };
                        format!("{} — {}, {}{}", c.source, c.class, corroboration, discount)
                    })
                    .collect(),
                empty: NO_SOURCE,
            },
            Section {
                key: "authorities",
                heading: SECTIONS[5].1,
                lines: self
                    .authorities
                    .iter()
                    .map(|a| {
                        let discount = if a.discount.is_empty() {
                            String::new()
                        } else {
                            format!(", discounted for {}", a.discount)
                        };
                        format!("{} ({}, {}{})", a.work, a.settled, a.class, discount)
                    })
                    .collect(),
                empty: NONE_CITED,
            },
            Section {
                key: "verdict",
                heading: SECTIONS[6].1,
                lines: verdict_lines(self),
                empty: "The decision reached no verdict.",
            },
            Section {
                key: "order",
                heading: SECTIONS[7].1,
                lines: self
                    .order
                    .iter()
                    .map(|o| match o.target.is_empty() {
                        true => format!("{}: {}", o.verb, o.reason),
                        false => format!("{} on {}: {}", o.verb, o.target, o.reason),
                    })
                    .collect(),
                empty: NOTHING_FOLLOWS,
            },
            Section {
                key: "costs",
                heading: SECTIONS[8].1,
                lines: cost_lines(self.costs()),
                empty: "The decision recorded no cost.",
            },
            Section {
                key: "trace",
                heading: SECTIONS[9].1,
                lines: self.trace.clone(),
                empty: NO_TRACE,
            },
        ]
    }
}

/// Fill the target on every element of the order, and the key that makes the
/// element idempotent for it.
///
/// Binding is not derivation: the gate judges a changeset and has no business
/// knowing which forge asked. The caller that does names the target, and the key
/// is derived from the verb and the target so judging the same pull request twice
/// produces one element an executor performs once (ADR-0036 §6).
pub fn bind_target(decision: &mut Decision, target: &str) {
    for element in &mut decision.order {
        element.target = target.to_string();
        element.idempotency_key = sha256_hex(format!("{}|{}", element.verb, target).as_bytes());
    }
}

/// The pull-request comment: the same sections, formatted for a reader who has a
/// merge button in front of them.
///
/// `footer` is context the caller has and the document does not — where the review
/// record is — appended as a small line. It is never part of a section, because a
/// section says what was decided and the footer says where to find it.
pub fn render_comment(decision: &Decision, footer: Option<&str>) -> String {
    let mut out = String::new();
    for (nth, section) in decision.sections().iter().enumerate() {
        out.push_str(&format!("## {} {}\n\n", nth + 1, section.heading));
        let body = section_body(section);
        if section.key == "trace" {
            out.push_str("<details><summary>Full trace</summary>\n\n");
            out.push_str(&body);
            out.push_str("\n</details>\n\n");
        } else {
            out.push_str(&body);
            out.push_str("\n\n");
        }
    }
    if let Some(footer) = footer {
        out.push_str(&format!("\n<sub>{footer}</sub>\n"));
    }
    out
}

/// The command-line rendering: the same sections, unadorned, so a terminal and a
/// pull request cannot tell different stories.
pub fn render_plain(decision: &Decision) -> String {
    let mut out = String::new();
    for (nth, section) in decision.sections().iter().enumerate() {
        out.push_str(&format!("{} {}\n", nth + 1, section.heading));
        out.push_str(&format!("{}\n\n", section_body(section)));
    }
    out.trim_end().to_string() + "\n"
}

/// The body of one section: its lines as bullets, or its empty sentence.
fn section_body(section: &Section) -> String {
    if section.lines.is_empty() {
        return section.empty.to_string();
    }
    section
        .lines
        .iter()
        .map(|line| format!("- {line}"))
        .collect::<Vec<_>>()
        .join("\n")
}

/// A digest, hex, so an idempotency key is the same string on every run and in
/// every process. Nothing reads it back — it is only ever compared.
fn sha256_hex(bytes: &[u8]) -> String {
    use sha2::{Digest, Sha256};
    let mut hasher = Sha256::new();
    hasher.update(bytes);
    hasher
        .finalize()
        .iter()
        .map(|byte| format!("{byte:02x}"))
        .collect()
}

fn non_empty(text: &str) -> Vec<String> {
    if text.is_empty() {
        Vec::new()
    } else {
        vec![text.to_string()]
    }
}

/// The claim as an issue, stated positively and with what became of it.
///
/// A check that is not a claim — the config-only exemption — is not an issue: it
/// says no claim applied rather than that one was settled.
fn issue(check: &Check) -> Option<Issue> {
    if !crate::claim_slugs().contains(&check.rule.as_str()) {
        return None;
    }
    Some(Issue {
        claim: reasons::condition(&check.rule).to_string(),
        outcome: match (check.evaluated, check.fired) {
            (false, _) => "not evaluated",
            (true, false) => "held",
            (true, true) => "did not hold",
        }
        .into(),
    })
}

/// The sources the decision read, weighed. One row per source, because the
/// credibility section answers "which sources did I believe", not "how many".
///
/// Every source is `direct` here: a mechanical fact is the thing itself, and the
/// evidence classes that discriminate between sources arrive with the credibility
/// work, not before it. A decision that read nothing weighs nothing.
fn credibility(facts: &[facty_model::Fact]) -> Vec<Credibility> {
    let mut seen: Vec<&str> = Vec::new();
    for fact in facts {
        if let Some(source) = fact.source.as_deref()
            && !source.is_empty()
            && !seen.contains(&source)
        {
            seen.push(source);
        }
    }
    seen.into_iter()
        .map(|source| Credibility {
            source: source.to_string(),
            class: "direct".into(),
            corroborated: false,
            discount: String::new(),
        })
        .collect()
}

/// What follows from the verdict, as licensed actions.
///
/// Stage 0 derives two verbs, and derives them from the verdict alone: the gate
/// already knows what it decided, and the action set must not be a second
/// opinion. Nothing is performed here — an executor outside the engine does that
/// (ADR-0036 §1).
fn order_for(verdict: &str, reasons: &[String]) -> Vec<OrderElement> {
    let licence = "pack:review-gate".to_string();
    let comment_reason = match verdict {
        "blocked" => format!(
            "{} claim(s) did not hold; the comment names the evidence and the remedy",
            reasons.len()
        ),
        "unproven" => {
            "a claim was never evaluated, so the comment says what could not be read".to_string()
        }
        _ => "no claim fired; the comment records what was checked".to_string(),
    };
    let mut order = vec![OrderElement {
        verb: "comment".into(),
        reason: comment_reason,
        licence: licence.clone(),
        ..Default::default()
    }];
    // A pack may always conclude that a merge is recommended; only a policy layer
    // may license the merge itself, and that is not a pack's to grant.
    if verdict != "blocked" && verdict != "unproven" {
        order.push(OrderElement {
            verb: "recommend_merge".into(),
            reason: "no claim fired, so the change is eligible to merge under the policy in force"
                .into(),
            licence,
            ..Default::default()
        });
    }
    order
}

/// The verdict stated plainly, and the grounds a reader needs to act on it.
fn verdict_lines(decision: &Decision) -> Vec<String> {
    let mut lines = vec![match decision.verdict.as_str() {
        "blocked" => format!(
            "Block — {} claim(s) did not hold. Merging is withheld until they do.",
            decision.reasons.len()
        ),
        "unproven" => {
            "Not proven — a claim was never evaluated. Merging is withheld until it is.".to_string()
        }
        _ => {
            "Pass — every claim held or was explained. The change is eligible to merge.".to_string()
        }
    }];
    // A block obliges something: the claim, the evidence (in the analysis), and
    // what would change it. A reader who is told no is owed the way to yes.
    for slug in &decision.reasons {
        lines.push(format!(
            "{} — the remedy: {}",
            reasons::condition(slug),
            reasons::remedy(slug)
        ));
    }
    // An exemption explains the verdict; it never forms one, and saying so in the
    // verdict is what keeps it from reading as a reason to pass.
    for explanation in &decision.explanations {
        let seen = match explanation.source.is_empty() {
            true => String::new(),
            false => format!(" — seen in {}", explanation.source),
        };
        lines.push(format!(
            "This repository lets a change like this through: {}{seen}. It explains the verdict; it does not decide it.",
            explanation.claim
        ));
    }
    lines
}

/// What the decision cost, in the words a reviewer reads.
fn cost_lines(costs: Costs) -> Vec<String> {
    let mut lines = vec![match costs.calls {
        0 => "No model call: every claim was settled mechanically.".to_string(),
        1 => format!(
            "One claim was read from the model ({} tokens), and is pinned so the same change replays.",
            costs.tokens
        ),
        n => format!(
            "{n} claims were read from the model ({} tokens), and are pinned so the same change replays.",
            costs.tokens
        ),
    }];
    if costs.calls > 0 {
        lines.push(format!(
            "Model spend: {} call(s), {} token(s).",
            costs.calls, costs.tokens
        ));
    }
    lines
}

/// The headline a reader sees before the sections: what happened, in a sentence.
///
/// Composed here rather than at the call site so the summary and the sections are
/// one document. A caller with something more specific to say — a config-only
/// change, where no claim applied at all — sets its own and this is not used.
pub fn summarise(verdict: &str, reasons: &[String]) -> String {
    match verdict {
        "blocked" => format!(
            "Block — {} claim(s) did not hold: {}. The reasoning below names the evidence and what would change it.",
            reasons.len(),
            reasons
                .iter()
                .map(|slug| reasons::title(slug))
                .collect::<Vec<_>>()
                .join("; ")
        ),
        "unproven" => "Not proven — the mechanical claims were settled, but a claim that needs a reading was never evaluated. Nothing merges on an unevaluated claim.".into(),
        _ => "Pass — no claim fired, and every source named below was believed. The change is eligible to merge under the policy in force.".into(),
    }
}

/// One mechanical fact as a sentence. The triple is already a sentence when the
/// predicate is a measure — *sense.rs post() scores 12 cyclomatic* — and a
/// counting fact needs the phrasing that goes with its noun.
fn sentence(predicate: &str, value: Option<f64>) -> String {
    let n = value.unwrap_or(0.0);
    match predicate {
        "test_files" => format!("{n} test file(s) are touched"),
        "test_scaffolding" => format!("{n} test declaration(s) are present"),
        "test_deletions" => format!("{n} line(s) are removed from tests"),
        "added_test_any" => format!("{n} line(s) are added to tests, comments included"),
        "added_test_lines" => format!("{n} line(s) of test content are added"),
        "assertion_calls" => format!("{n} assertion call(s) are added"),
        "data_entries" => format!("{n} data entr(y/ies) are added"),
        "unparseable_clauses" => format!("{n} file(s) have orphaned closers"),
        other => format!("{other} = {n}"),
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use facty_model::{Fact, Values};

    fn fact(predicate: &str, value: f64) -> Fact {
        Fact {
            id: format!("diff:changeset:{predicate}"),
            kind: Some("changeset".into()),
            subject: "changeset".into(),
            predicate: predicate.into(),
            values: Values {
                value_num: Some(value),
                ..Default::default()
            },
            confidence: Some(1.0),
            source: Some("diff".into()),
            observed_at: None,
        }
    }

    fn check(rule: &str, fired: bool, evaluated: bool, detail: &str) -> Check {
        Check {
            rule: rule.into(),
            fired,
            evaluated,
            detail: detail.into(),
        }
    }

    fn decision(verdict: &str, checks: Vec<Check>, reasons: Vec<String>) -> Decision {
        let mut decision = Decision {
            verdict: verdict.into(),
            reasons,
            checks,
            ..Default::default()
        };
        let facts = vec![fact("assertion_calls", 2.0)];
        decision.fill_sections(&facts);
        decision
    }

    #[test]
    fn a_decision_carries_all_ten_sections_even_when_they_are_empty() {
        let decision = decision("ready", Vec::new(), Vec::new());
        let sections = decision.sections();
        assert_eq!(sections.len(), 10);
        let keys: Vec<&str> = sections.iter().map(|s| s.key).collect();
        let expected: Vec<&str> = SECTIONS.iter().map(|(key, _)| *key).collect();
        assert_eq!(keys, expected, "the document is the ten sections, in order");
        // An empty section says it is empty rather than going missing.
        let authorities = sections.iter().find(|s| s.key == "authorities").unwrap();
        assert!(authorities.lines.is_empty());
        assert_eq!(authorities.empty, "none cited");
    }

    #[test]
    fn a_held_claim_reads_as_a_positive_statement_and_names_its_falsifier() {
        let decision = decision(
            "ready",
            vec![check("hollow-test", false, true, "1 test file(s)")],
            Vec::new(),
        );
        assert_eq!(decision.issues.len(), 1);
        assert_eq!(decision.issues[0].claim, "Tests have real assertions");
        assert_eq!(decision.issues[0].outcome, "held");
        assert_eq!(decision.analysis[0].result, "did not fire");
        assert!(decision.analysis[0].falsifier.contains("assertion"));
    }

    #[test]
    fn an_unevaluated_claim_is_not_a_pass() {
        let decision = decision(
            "unproven",
            vec![check("description-mismatch", false, false, "not evaluated")],
            Vec::new(),
        );
        assert_eq!(decision.issues[0].outcome, "not evaluated");
        assert_eq!(decision.analysis[0].result, "not evaluated");
        // and the order withholds the merge
        let verbs: Vec<&str> = decision.order.iter().map(|o| o.verb.as_str()).collect();
        assert_eq!(verbs, vec!["comment"]);
    }

    #[test]
    fn a_pass_recommends_a_merge_and_a_block_does_not() {
        let pass = decision("ready", Vec::new(), Vec::new());
        assert_eq!(
            pass.order
                .iter()
                .map(|o| o.verb.as_str())
                .collect::<Vec<_>>(),
            vec!["comment", "recommend_merge"]
        );
        let block = decision(
            "blocked",
            vec![check("hollow-test", true, true, "0 assertion call(s)")],
            vec!["hollow-test".into()],
        );
        assert_eq!(
            block
                .order
                .iter()
                .map(|o| o.verb.as_str())
                .collect::<Vec<_>>(),
            vec!["comment"],
            "a pack may recommend a merge, never conclude one, and never on a failed claim"
        );
    }

    #[test]
    fn a_finding_cites_its_fact_and_the_source_it_came_from() {
        let decision = decision("ready", Vec::new(), Vec::new());
        assert_eq!(decision.findings[0].fact, "diff:changeset:assertion_calls");
        assert_eq!(decision.findings[0].source, "diff");
        assert!(
            decision.findings[0]
                .statement
                .contains("2 assertion call(s)")
        );
        // and the source is weighed, once, however many findings rest on it
        assert_eq!(decision.credibility.len(), 1);
        assert_eq!(decision.credibility[0].source, "diff");
        assert_eq!(decision.credibility[0].class, "direct");
    }

    #[test]
    fn binding_a_target_makes_an_element_idempotent_for_it() {
        let mut decision = decision("ready", Vec::new(), Vec::new());
        bind_target(&mut decision, "facty-dev/facty#51");
        assert_eq!(decision.order[0].target, "facty-dev/facty#51");
        assert_eq!(decision.order[0].idempotency_key.len(), 64);
        assert!(
            decision
                .order
                .iter()
                .all(|element| !element.idempotency_key.is_empty())
        );
    }
}
