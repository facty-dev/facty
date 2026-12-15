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

/// What a finding is, which is what decides what may follow from it.
///
/// A rule establishes a finding; a policy decides the disposition (§4.8). Keeping
/// the two apart is what lets a rule set grow without quietly blocking more work:
/// adding a rule adds a finding, and the consequence is somebody's decision.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Serialize, Deserialize, Default)]
#[serde(rename_all = "lowercase")]
pub enum Kind {
    /// A falsifier on a stated invariant fired. This is the one that must hold.
    Hard,
    /// A risk observation with no invariant behind it.
    Soft,
    /// The evidence could not carry the claim: ask for what is missing.
    Richness,
    /// Something a reviewer would want to know. No consequence at all.
    #[default]
    Note,
}

impl Kind {
    pub fn name(self) -> &'static str {
        match self {
            Kind::Hard => "hard",
            Kind::Soft => "soft",
            Kind::Richness => "richness",
            Kind::Note => "note",
        }
    }

    /// The kind a stored name means.
    ///
    /// A name that is not one of the four is a `note`, which is the kind with no
    /// consequence: a finding a reader does not recognise must not be able to
    /// withhold anything. Nothing writes an unknown name — [`Kind::name`] is the
    /// only writer — so this is a guard against a row edited by hand, not a path
    /// the gate takes.
    pub fn named(name: &str) -> Kind {
        match name {
            "hard" => Kind::Hard,
            "soft" => Kind::Soft,
            "richness" => Kind::Richness,
            _ => Kind::Note,
        }
    }
}

/// What a finding obliges the decision to do.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum Disposition {
    /// Withhold the merge, and name the remedy.
    Withhold,
    /// Ask for the evidence, and say `unproven` until it arrives.
    Ask,
    /// Say it, and let the merge stand.
    Comment,
    /// Render it, and let nothing follow.
    Nothing,
}

impl Disposition {
    pub fn name(self) -> &'static str {
        match self {
            Disposition::Withhold => "withhold",
            Disposition::Ask => "ask",
            Disposition::Comment => "comment",
            Disposition::Nothing => "nothing",
        }
    }

    fn from_name(name: &str) -> Option<Disposition> {
        match name {
            "withhold" => Some(Disposition::Withhold),
            "ask" => Some(Disposition::Ask),
            "comment" => Some(Disposition::Comment),
            "nothing" => Some(Disposition::Nothing),
            _ => None,
        }
    }
}

/// The default disposition of each kind, and a repository's departures from it.
///
/// The defaults are §4.8's table: a hard finding withholds, a richness finding
/// asks, a soft one is said out loud, and a note needs no order. A repository may
/// move `soft` and `richness` — that is a policy about its own risk appetite — but
/// nothing may move `hard`, which is what keeps "must hold" meaning something.
#[derive(Debug, Clone, Default)]
pub struct DispositionPolicy {
    overrides: BTreeMap<Kind, Disposition>,
}

impl DispositionPolicy {
    /// Read a repository's policy, ignoring nothing: an unknown kind or an unknown
    /// disposition is a validation error at load, not a silent default. `problems()`
    /// reports the same pairs, so a document cannot load and be wrong at once.
    pub fn from_pairs<'a>(pairs: impl Iterator<Item = (&'a str, &'a str)>) -> Self {
        let mut overrides = BTreeMap::new();
        for (kind, disposition) in pairs {
            let kind = match kind {
                "hard" => Kind::Hard,
                "soft" => Kind::Soft,
                "richness" => Kind::Richness,
                "note" => Kind::Note,
                other => {
                    debug_assert!(false, "unknown finding kind in policy: {other}");
                    continue;
                }
            };
            match Disposition::from_name(disposition) {
                Some(disposition) => {
                    overrides.insert(kind, disposition);
                }
                None => debug_assert!(false, "unknown disposition in policy: {disposition}"),
            }
        }
        Self { overrides }
    }

    /// What this kind obliges. A `hard` finding withholds whatever the policy says:
    /// the one rule a repository cannot talk itself out of.
    pub fn disposition(&self, kind: Kind) -> Disposition {
        if kind == Kind::Hard {
            return Disposition::Withhold;
        }
        self.overrides.get(&kind).copied().unwrap_or(match kind {
            Kind::Hard => Disposition::Withhold,
            Kind::Richness => Disposition::Ask,
            Kind::Soft => Disposition::Comment,
            Kind::Note => Disposition::Nothing,
        })
    }
}

/// One thing the decision found, and the claim it bears on.
///
/// A finding is a *fact*, not a conclusion: it cites the fact id so the trace can
/// resolve it, it names the claim it addresses so a reader can see what it is
/// evidence for, and it carries the source so the credibility section has
/// something to weigh.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, Default)]
pub struct Finding {
    /// The id of the fact this rests on. Empty for a finding the check itself
    /// produced, which has no counted fact behind it.
    pub fact: String,
    /// The rule slug this finding bears on. Empty for a counted observation that
    /// bears on no claim: a note.
    #[serde(default)]
    pub claim: String,
    /// What was found, in a sentence.
    pub statement: String,
    /// What kind of finding it is, which decides what follows.
    #[serde(default)]
    pub kind: Kind,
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

/// What kind of evidence a source is, from the strongest to the weakest admitted.
///
/// The classes exist because a similarity score and a compiler's output are not the
/// same kind of thing, and a document that prints both as a number invites a reader to
/// add them (ADR-0034). The weights are *ordering*: they rank survivors, and they may
/// never eliminate one — only a fired falsifier does that.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum Class {
    /// The thing itself: a counted fact, a compiler's answer, a test that ran.
    Direct,
    /// Independently confirmed by a second source.
    Corroborated,
    /// A reading by a competent reader — a model's or a person's — of the thing.
    Expert,
    /// What this repository has already settled on the same code path.
    Custom,
    /// Something someone said about the work, which may open a question and nothing else.
    Hearsay,
}

impl Class {
    pub fn name(self) -> &'static str {
        match self {
            Class::Direct => "direct",
            Class::Corroborated => "corroborated",
            Class::Expert => "expert",
            Class::Custom => "custom",
            Class::Hearsay => "hearsay",
        }
    }

    /// What the class is worth when survivors are ordered. A weight is never an
    /// argument that a claim held: it decides which true thing is said first, and a
    /// rule that compares one is rejected.
    pub fn weight(self) -> f64 {
        match self {
            Class::Direct => 1.0,
            Class::Corroborated => 0.85,
            Class::Expert => 0.7,
            Class::Custom => 0.6,
            Class::Hearsay => 0.2,
        }
    }

    /// Whether this class may eliminate a hypothesis. Only the strongest one may:
    /// everything else orders, prompts a question, or is ignored.
    pub fn may_eliminate(self) -> bool {
        self == Class::Direct
    }

    /// The class a stored name means, or `None` when the name is not one of the
    /// five. `None` rather than a default, because a document that names a class
    /// nobody declared is a document to fix: [`Class::name`] is the only writer, so
    /// an unknown name came from a hand edit.
    pub fn named(name: &str) -> Option<Class> {
        match name {
            "direct" => Some(Class::Direct),
            "corroborated" => Some(Class::Corroborated),
            "expert" => Some(Class::Expert),
            "custom" => Some(Class::Custom),
            "hearsay" => Some(Class::Hearsay),
            _ => None,
        }
    }
}

/// What a caller brings to the document.
///
/// The document composes one view of the evidence; it does not gather it. Whatever a
/// caller established — the patch's own counts, what a rule concluded over the index,
/// the settled work the change touches — arrives here, and nothing else does.
#[derive(Debug, Clone, Copy, Default)]
pub struct Derived<'a> {
    /// The patch's own counts, for the findings a reader wants as context.
    pub facts: &'a [facty_model::Fact],
    /// Findings a rule established over the index.
    pub cited: &'a [Finding],
    /// Settled work products the decision cites, with the weight it gave them.
    pub authorities: &'a [Authority],
}

/// A settled work product cited with the weight it was given.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, Default)]
pub struct Authority {
    pub work: String,
    /// How it was settled — `merged`, `blocked`, `superseded`.
    pub settled: String,
    pub class: String,
    /// How old the precedent is, in days, when the caller could tell. Age is what a
    /// precedent is discounted for, so it is stated rather than folded into prose.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub age_days: Option<u32>,
    /// Why it was discounted, if it was: `age`, or whatever the caller weighed.
    pub discount: String,
}

impl Authority {
    /// Whether this precedent is old enough to be read as history rather than as
    /// current practice. Thirty days is a declared number, not a hidden one.
    pub const STALE_AFTER_DAYS: u32 = 30;

    pub fn is_stale(&self) -> bool {
        self.age_days
            .is_some_and(|days| days > Self::STALE_AFTER_DAYS)
    }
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
    /// The question this section answers, in ADR-0035 §1's own words.
    ///
    /// Carried here rather than in each surface because it is part of what the
    /// document *is*: a page can show it to a first-time reader, and a comment does
    /// not need to, without either of them deciding what the section is for.
    pub question: &'static str,
    /// One entry per line, already phrased and free of markup.
    pub lines: Vec<Line>,
    /// The sentence printed when there is nothing to say.
    pub empty: &'static str,
}

/// How a line came out, so a surface may show it at a glance.
///
/// The text says it too — *— did not hold* — and this is the same fact in a form a
/// page can colour and a comment can ignore. It is a hint, never extra prose: a
/// surface that renders only `text` is still telling the truth.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, Default)]
#[serde(rename_all = "lowercase")]
pub enum Tone {
    #[default]
    Plain,
    /// A claim that held.
    Held,
    /// A claim or a falsifier that did not.
    Failed,
    /// Evidence nobody could read: `unproven`, not a pass.
    Unopened,
    /// Worth knowing, with no consequence.
    Note,
}

/// One line of a section.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct Line {
    pub text: String,
    #[serde(default, skip_serializing_if = "is_plain")]
    pub tone: Tone,
}

/// A count and its noun, agreeing. `1 claim`, `2 claims`.
///
/// The document is read by people, and `claim(s)` is a hedge that exists because the
/// writer could not be bothered; it is the sort of thing that makes a page read like a
/// log line. Irregular nouns are passed in already spelled (`files`), regular ones take
/// the default.
pub fn count(n: usize, one: &str, many: &str) -> String {
    match n {
        1 => format!("1 {one}"),
        n => format!("{n} {many}"),
    }
}

fn is_plain(tone: &Tone) -> bool {
    *tone == Tone::Plain
}

impl Line {
    fn plain(text: String) -> Line {
        Line {
            text,
            tone: Tone::Plain,
        }
    }

    fn toned(text: String, tone: Tone) -> Line {
        Line { text, tone }
    }
}

/// The ten sections, in the order a judgment reads: the key, the heading, and the
/// question a reader arrives with.
pub const SECTIONS: [(&str, &str, &str); 10] = [
    ("summary", "Summary", "What happened, and what was decided"),
    ("findings", "What I found", "The facts, one by one"),
    (
        "issues",
        "What I had to decide",
        "The claims that had to hold",
    ),
    (
        "analysis",
        "The reasoning",
        "For each claim, the test applied and what the evidence did",
    ),
    (
        "credibility",
        "What I believed",
        "Which sources were believed, and why",
    ),
    (
        "authorities",
        "What came before",
        "Settled work products, and the weight each was given",
    ),
    (
        "verdict",
        "The verdict",
        "The conclusion, and what it obliges",
    ),
    (
        "order",
        "What follows",
        "The actions the conclusion licensed",
    ),
    ("costs", "What it cost", "What reaching the decision spent"),
    ("trace", "The trace", "The derivation behind each finding"),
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
    /// formed, so the sections and the machine fields (`reasons`, `checks`) are the
    /// same data seen twice and cannot drift. The verdict is not passed in: it is
    /// what the findings oblige, through the policy, which is the separation §4.8
    /// asks for. `facts` are the mechanical facts the decision was formed over; an
    /// abstention passes none.
    pub fn fill_sections(&mut self, policy: &DispositionPolicy, derived: Derived<'_>) {
        let Derived {
            facts,
            cited,
            authorities,
        } = derived;
        self.findings = findings_from(&self.checks, facts);
        // Findings a rule established over the index, cited as they stand: this
        // function composes the document, and it does not second-guess evidence it
        // did not gather.
        self.findings.extend_from_slice(cited);
        // Grouped by what they oblige, then in the order they were found: a reader
        // meets what blocked, then what is at risk, then what could not be read, and
        // the counts last.
        self.findings.sort_by_key(|finding| rank(finding.kind));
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
        self.credibility = credibility(facts, cited, authorities);
        // A settled work product is cited with the weight it was given, never woven
        // into the reasoning: that is what keeps "custom is the weakest admitted class"
        // visible to a reader instead of a hidden constant.
        self.authorities = authorities.to_vec();
        // The verdict is what the findings oblige, and the reasons are the claims
        // that did not hold. Neither is a caller's opinion.
        self.verdict = verdict_of(&self.findings, policy).to_string();
        self.reasons = failed_claims(&self.findings);
        self.order = order_for(&self.verdict, &self.reasons);
        self.summary = summarise(&self.verdict, &self.reasons);
    }

    /// Whether this record was written before the document had sections.
    ///
    /// A verdict recorded before ADR-0035 carries `checks` and `reasons` and nothing
    /// else. A surface that opens one should show the argument, not a blank page.
    pub fn has_no_sections(&self) -> bool {
        self.findings.is_empty()
            && self.issues.is_empty()
            && self.analysis.is_empty()
            && self.order.is_empty()
    }

    /// Fill the sections of a record that predates them.
    ///
    /// The verdict, the reasons and the summary are left exactly as recorded: a page
    /// may present a decision it did not make, and it may not re-decide one. Only the
    /// rendering of what was already decided is derived here.
    pub fn derive_sections(&mut self, policy: &DispositionPolicy) {
        let recorded = (
            self.verdict.clone(),
            self.reasons.clone(),
            self.summary.clone(),
        );
        // No facts: a record that predates the sections never carried them, and
        // inventing findings would be inventing evidence.
        self.fill_sections(policy, Derived::default());
        self.verdict = recorded.0;
        self.reasons = recorded.1;
        self.summary = recorded.2;
        self.order = order_for(&self.verdict, &self.reasons);
    }

    /// The document as sections, ready for either rendering.
    pub fn sections(&self) -> Vec<Section> {
        vec![
            Section {
                key: "summary",
                heading: SECTIONS[0].1,
                question: SECTIONS[0].2,
                lines: non_empty(&self.summary),
                empty: "The decision carries no summary.",
            },
            Section {
                key: "findings",
                heading: SECTIONS[1].1,
                question: SECTIONS[1].2,
                // A note names its source because the sentence alone does not say
                // who counted it. A finding about a claim does not need to: the
                // claim is the subject, and the analysis says where it came from.
                lines: self
                    .findings
                    .iter()
                    .map(|finding| {
                        let text = match finding.kind {
                            Kind::Note => format!("{} ({})", finding.statement, finding.source),
                            _ => format!("{} — {}", finding.statement, outcome_word(finding.kind)),
                        };
                        Line::toned(text, tone_of(finding.kind))
                    })
                    .collect(),
                empty: NOTHING_FOUND,
            },
            Section {
                key: "issues",
                heading: SECTIONS[2].1,
                question: SECTIONS[2].2,
                lines: self
                    .issues
                    .iter()
                    .map(|issue| {
                        let text = format!("{} — {}", issue.claim, issue.outcome);
                        Line::toned(text, tone_of_outcome(&issue.outcome))
                    })
                    .collect(),
                empty: NO_CLAIM,
            },
            Section {
                key: "analysis",
                heading: SECTIONS[3].1,
                question: SECTIONS[3].2,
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
                        let text = format!(
                            "{} — {}. It would have been retired by {}.",
                            claim_of(&a.rule),
                            observed,
                            a.falsifier
                        );
                        Line::toned(text, tone_of_analysis(&a.result))
                    })
                    .collect(),
                empty: NO_REASONING,
            },
            Section {
                key: "credibility",
                heading: SECTIONS[4].1,
                question: SECTIONS[4].2,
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
                        Line::plain(format!(
                            "{} — {}, {}{}",
                            c.source, c.class, corroboration, discount
                        ))
                    })
                    .collect(),
                empty: NO_SOURCE,
            },
            Section {
                key: "authorities",
                heading: SECTIONS[5].1,
                question: SECTIONS[5].2,
                lines: self
                    .authorities
                    .iter()
                    .map(|a| {
                        let age = match a.age_days {
                            Some(days) => format!(", {days} days old"),
                            None => String::new(),
                        };
                        let discount = if a.discount.is_empty() {
                            String::new()
                        } else {
                            format!(", discounted for {}", a.discount)
                        };
                        Line::plain(format!(
                            "{} ({}, {}{age}{discount})",
                            a.work, a.settled, a.class
                        ))
                    })
                    .collect(),
                empty: NONE_CITED,
            },
            Section {
                key: "verdict",
                heading: SECTIONS[6].1,
                question: SECTIONS[6].2,
                lines: verdict_lines(self),
                empty: "The decision reached no verdict.",
            },
            Section {
                key: "order",
                heading: SECTIONS[7].1,
                question: SECTIONS[7].2,
                lines: self
                    .order
                    .iter()
                    .map(|o| {
                        let text = match o.target.is_empty() {
                            true => format!("{}: {}", o.verb, o.reason),
                            false => format!("{} on {}: {}", o.verb, o.target, o.reason),
                        };
                        Line::plain(text)
                    })
                    .collect(),
                empty: NOTHING_FOLLOWS,
            },
            Section {
                key: "costs",
                heading: SECTIONS[8].1,
                question: SECTIONS[8].2,
                lines: cost_lines(self.costs()),
                empty: "The decision recorded no cost.",
            },
            Section {
                key: "trace",
                heading: SECTIONS[9].1,
                question: SECTIONS[9].2,
                lines: self
                    .trace
                    .iter()
                    .map(|line| Line::plain(line.clone()))
                    .collect(),
                empty: NO_TRACE,
            },
        ]
    }
}

/// What the decision found: the claims that did not hold, the claims that could not
/// be read, and the counted facts a reviewer would want to know.
///
/// A claim that held is not a finding — it is an issue, and `issues` carries it.
/// What appears here is what there is to say.
fn findings_from(checks: &[Check], facts: &[facty_model::Fact]) -> Vec<Finding> {
    let mut findings: Vec<Finding> = checks
        .iter()
        .filter(|check| crate::claim_slugs().contains(&check.rule.as_str()))
        .filter_map(|check| {
            // The claim, then what became of it, then what was counted. A reader
            // scanning "what I found" must see which line is the one that blocked.
            let statement = match check.detail.trim().is_empty() {
                true => claim_of(&check.rule),
                false => format!("{}: {}", claim_of(&check.rule), check.detail),
            };
            match (check.evaluated, check.fired) {
                (true, true) => Some(Finding {
                    claim: check.rule.clone(),
                    statement,
                    kind: Kind::Hard,
                    source: "diff".into(),
                    ..Default::default()
                }),
                // A claim the gate could not read asks for the evidence; it does
                // not refuse and it does not pass.
                (false, _) => Some(Finding {
                    claim: check.rule.clone(),
                    statement,
                    kind: Kind::Richness,
                    source: "gate".into(),
                    ..Default::default()
                }),
                (true, false) => None,
            }
        })
        .collect();
    findings.extend(
        facts
            .iter()
            .filter(|fact| fact.values.value_num != Some(0.0))
            .map(|fact| Finding {
                fact: fact.id.clone(),
                claim: String::new(),
                statement: sentence(&fact.predicate, fact.values.value_num),
                kind: Kind::Note,
                source: fact.source.clone().unwrap_or_default(),
            }),
    );
    findings
}

/// The claims that did not hold, in the order the registry knows them.
fn failed_claims(findings: &[Finding]) -> Vec<String> {
    let mut reasons: Vec<String> = findings
        .iter()
        .filter(|finding| finding.kind == Kind::Hard && !finding.claim.is_empty())
        .map(|finding| finding.claim.clone())
        .collect();
    reasons.sort();
    reasons.dedup();
    reasons
}

/// What the findings oblige, which is the whole of §4.8 in one function.
///
/// A withholding finding decides it alone. An asking one makes the decision
/// `unproven` unless something worse already holds. A comment and a note change
/// nothing about whether the change may merge.
pub fn verdict_of(findings: &[Finding], policy: &DispositionPolicy) -> &'static str {
    let mut ask = false;
    for finding in findings {
        match policy.disposition(finding.kind) {
            Disposition::Withhold => return "blocked",
            Disposition::Ask => ask = true,
            Disposition::Comment | Disposition::Nothing => {}
        }
    }
    if ask { "unproven" } else { "ready" }
}

/// The one layer in force today.
///
/// A pack's licence travels with its rules, which is why the capability to comment
/// on a pull request is in the pack rather than in a policy: speaking is how the gate
/// speaks. The name is fixed until a signed bundle states its own (stage 3), and
/// naming it here rather than at each call site is what keeps the string from
/// drifting into three spellings.
pub const PACK_LICENCE: &str = "pack:review-gate";

/// Every layer whose licence an order may claim, for the executor to check against.
///
/// One, until layers carry provenance and status. A caller that holds more says so;
/// the executor is written for the set, not for the one.
pub fn licences() -> Vec<String> {
    vec![PACK_LICENCE.to_string()]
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
        .map(|line| format!("- {}", line.text))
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

/// How urgently a kind of finding asks to be read.
fn rank(kind: Kind) -> u8 {
    match kind {
        Kind::Hard => 0,
        Kind::Soft => 1,
        Kind::Richness => 2,
        Kind::Note => 3,
    }
}

/// The tone a finding of this kind wears.
fn tone_of(kind: Kind) -> Tone {
    match kind {
        Kind::Hard => Tone::Failed,
        Kind::Soft => Tone::Note,
        Kind::Richness => Tone::Unopened,
        Kind::Note => Tone::Plain,
    }
}

fn tone_of_outcome(outcome: &str) -> Tone {
    match outcome {
        "held" => Tone::Held,
        "did not hold" => Tone::Failed,
        "not evaluated" => Tone::Unopened,
        _ => Tone::Plain,
    }
}

fn tone_of_analysis(result: &str) -> Tone {
    match result {
        "did not fire" => Tone::Held,
        "fired" => Tone::Failed,
        "not evaluated" => Tone::Unopened,
        _ => Tone::Plain,
    }
}

fn tone_of_verdict(verdict: &str) -> Tone {
    match verdict {
        "blocked" => Tone::Failed,
        "unproven" => Tone::Unopened,
        _ => Tone::Held,
    }
}

/// The registry's plain-language condition for a rule, or a name for one the registry
/// does not know.
///
/// `reasons::condition` returns the slug unchanged for an unknown key, which is how a
/// missing registry entry stays visible. It must not become the sentence a person
/// reads, so an unregistered check is named as one and the slug is a parenthetical
/// trace key (AGENTS.md rule 10).
fn claim_of(slug: &str) -> String {
    let said = reasons::condition(slug);
    match said == slug {
        true => format!("An unregistered check ({slug})"),
        false => said.to_string(),
    }
}

/// What a finding of this kind says happened, in words a reader already has.
fn outcome_word(kind: Kind) -> &'static str {
    match kind {
        Kind::Hard => "did not hold",
        Kind::Soft => "worth knowing",
        Kind::Richness => "not established",
        Kind::Note => "",
    }
}

fn non_empty(text: &str) -> Vec<Line> {
    if text.is_empty() {
        Vec::new()
    } else {
        vec![Line::plain(text.to_string())]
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
        claim: claim_of(&check.rule),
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
fn credibility(
    facts: &[facty_model::Fact],
    cited: &[Finding],
    authorities: &[Authority],
) -> Vec<Credibility> {
    let mut seen: Vec<String> = Vec::new();
    let sources = facts
        .iter()
        .filter_map(|fact| fact.source.as_deref())
        // A finding the index established rests on the index, and that source is
        // weighed like any other.
        .chain(cited.iter().map(|finding| finding.source.as_str()));
    for source in sources {
        // The two rows above speak for these, with their own class.
        if matches!(source, "index" | "history") {
            continue;
        }
        if !source.is_empty() && !seen.iter().any(|seen| seen == source) {
            seen.push(source.to_string());
        }
    }
    // The index and history are sources of their own, and they are not the same kind:
    // a parsed structure is the thing itself, and a settled verdict is custom. Weighing
    // them both as `direct` would be the flattening the classes exist to prevent.
    let mut rows: Vec<Credibility> = Vec::new();
    if cited.iter().any(|finding| finding.source == "index") {
        rows.push(Credibility {
            source: "index".into(),
            class: Class::Direct.name().into(),
            corroborated: false,
            discount: String::new(),
        });
    }
    if !authorities.is_empty() {
        rows.push(Credibility {
            source: "settled history".into(),
            class: Class::Custom.name().into(),
            corroborated: authorities.len() > 1,
            discount: match authorities.iter().any(Authority::is_stale) {
                true => "age".into(),
                false => String::new(),
            },
        });
    }
    rows.extend(seen.into_iter().map(|source| Credibility {
        source,
        class: "direct".into(),
        corroborated: false,
        discount: String::new(),
    }));
    rows
}

/// What follows from the verdict, as licensed actions.
///
/// Stage 0 derives two verbs, and derives them from the verdict alone: the gate
/// already knows what it decided, and the action set must not be a second
/// opinion. Nothing is performed here — an executor outside the engine does that
/// (ADR-0036 §1).
fn order_for(verdict: &str, reasons: &[String]) -> Vec<OrderElement> {
    let licence = PACK_LICENCE.to_string();
    let comment_reason = match verdict {
        "blocked" => format!(
            "{} did not hold; the comment names the evidence and the remedy",
            count(reasons.len(), "claim", "claims")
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
    // The label is how the review queue says what a verdict was without a reader
    // opening the comment. A pack may set one: speaking to the pull request is how
    // the gate speaks.
    order.push(OrderElement {
        verb: "add_label".into(),
        params: [("label".to_string(), format!("facty:{verdict}"))]
            .into_iter()
            .collect(),
        reason: format!(
            "so the review queue shows the verdict `{verdict}` without opening the comment"
        ),
        licence: licence.clone(),
        ..Default::default()
    });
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
fn verdict_lines(decision: &Decision) -> Vec<Line> {
    let mut lines = vec![Line::toned(
        match decision.verdict.as_str() {
            "blocked" => format!(
                "Block — {}. Merging is withheld until every claim holds.",
                count(
                    decision.reasons.len(),
                    "claim did not hold",
                    "claims did not hold"
                )
            ),
            "unproven" => {
                "Not proven — a claim was never evaluated. Merging is withheld until it is."
                    .to_string()
            }
            _ => "Pass — every claim held or was explained. The change is eligible to merge."
                .to_string(),
        },
        tone_of_verdict(&decision.verdict),
    )];
    // A block obliges something: the claim, the evidence (in the analysis), and
    // what would change it. A reader who is told no is owed the way to yes.
    for slug in &decision.reasons {
        lines.push(Line::toned(
            format!("{} — the remedy: {}", claim_of(slug), reasons::remedy(slug)),
            Tone::Failed,
        ));
    }
    // An exemption explains the verdict; it never forms one, and saying so in the
    // verdict is what keeps it from reading as a reason to pass.
    for explanation in &decision.explanations {
        let seen = match explanation.source.is_empty() {
            true => String::new(),
            false => format!(" — seen in {}", explanation.source),
        };
        lines.push(Line::plain(format!(
            "This repository lets a change like this through: {}{seen}. It explains the verdict; it does not decide it.",
            explanation.claim
        )));
    }
    lines
}

/// What the decision cost, in the words a reviewer reads.
fn cost_lines(costs: Costs) -> Vec<Line> {
    let mut lines = vec![Line::plain(match costs.calls {
        0 => "No model call: every claim was settled mechanically.".to_string(),
        1 => format!(
            "One claim was read from the model ({} tokens), and is pinned so the same change replays.",
            costs.tokens
        ),
        n => format!(
            "{n} claims were read from the model ({} tokens), and are pinned so the same change replays.",
            costs.tokens
        ),
    })];
    if costs.calls > 0 {
        lines.push(Line::plain(format!(
            "Model spend: {} call(s), {} token(s).",
            costs.calls, costs.tokens
        )));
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
            "Block — {}: {}. The reasoning below names the evidence and what would change it.",
            count(reasons.len(), "claim did not hold", "claims did not hold"),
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

    /// A decision with its sections filled the way the gate fills them. No verdict
    /// and no reasons are passed: they are what the findings oblige, not an input.
    fn decision(checks: Vec<Check>) -> Decision {
        let mut decision = Decision {
            checks,
            ..Default::default()
        };
        let facts = vec![fact("assertion_calls", 2.0)];
        decision.fill_sections(
            &DispositionPolicy::default(),
            Derived {
                facts: &facts,
                cited: &[],
                authorities: &[],
            },
        );
        decision
    }

    #[test]
    fn a_decision_carries_all_ten_sections_even_when_they_are_empty() {
        let decision = decision(Vec::new());
        let sections = decision.sections();
        assert_eq!(sections.len(), 10);
        let keys: Vec<&str> = sections.iter().map(|s| s.key).collect();
        let expected: Vec<&str> = SECTIONS.iter().map(|(key, _, _)| *key).collect();
        assert_eq!(keys, expected, "the document is the ten sections, in order");
        // An empty section says it is empty rather than going missing.
        let authorities = sections.iter().find(|s| s.key == "authorities").unwrap();
        assert!(authorities.lines.is_empty());
        assert_eq!(authorities.empty, "none cited");
    }

    #[test]
    fn a_held_claim_reads_as_a_positive_statement_and_names_its_falsifier() {
        let decision = decision(vec![check("hollow-test", false, true, "1 test file(s)")]);
        assert_eq!(decision.issues.len(), 1);
        assert_eq!(decision.issues[0].claim, "Tests have real assertions");
        assert_eq!(decision.issues[0].outcome, "held");
        assert_eq!(decision.analysis[0].result, "did not fire");
        assert!(decision.analysis[0].falsifier.contains("assertion"));
    }

    #[test]
    fn an_unevaluated_claim_is_not_a_pass() {
        let decision = decision(vec![check(
            "description-mismatch",
            false,
            false,
            "not evaluated",
        )]);
        assert_eq!(decision.issues[0].outcome, "not evaluated");
        assert_eq!(decision.analysis[0].result, "not evaluated");
        // and the order withholds the merge
        assert!(
            !decision
                .order
                .iter()
                .any(|element| element.verb == "recommend_merge"),
            "an unevaluated claim recommends nothing"
        );
    }

    #[test]
    fn a_pass_recommends_a_merge_and_a_block_does_not() {
        let pass = decision(Vec::new());
        // Comment first, then the label, then the statement: the record is on the
        // pull request before anything else says it is, which is the ordering
        // ADR-0036 §5 declares and the executor is handed in that order.
        assert_eq!(
            pass.order
                .iter()
                .map(|o| o.verb.as_str())
                .collect::<Vec<_>>(),
            vec!["comment", "add_label", "recommend_merge"]
        );
        let block = decision(vec![check(
            "hollow-test",
            true,
            true,
            "0 assertion call(s)",
        )]);
        let verbs: Vec<&str> = block.order.iter().map(|o| o.verb.as_str()).collect();
        assert_eq!(
            verbs,
            vec!["comment", "add_label"],
            "a pack may recommend a merge, never conclude one, and never on a failed claim"
        );
    }

    #[test]
    fn a_finding_cites_its_fact_and_the_source_it_came_from() {
        let decision = decision(Vec::new());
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

    /// The exit criterion for stage 1, at the level of the mechanism: the verdict
    /// is a function of the findings, so removing the one that fired changes it.
    /// If this can pass with the finding gone, dispositions are decoration.
    #[test]
    fn removing_the_hard_finding_changes_the_verdict() {
        let hollow = check("hollow-test", true, true, "0 assertion call(s)");
        let clean = check("hollow-test", false, true, "2 assertion call(s)");

        let mut with = Decision {
            checks: vec![hollow],
            ..Default::default()
        };
        with.fill_sections(
            &DispositionPolicy::default(),
            Derived {
                facts: &[],
                cited: &[],
                authorities: &[],
            },
        );
        assert_eq!(with.verdict, "blocked");
        assert_eq!(with.reasons, vec!["hollow-test"]);

        let mut without = Decision {
            checks: vec![clean],
            ..Default::default()
        };
        without.fill_sections(
            &DispositionPolicy::default(),
            Derived {
                facts: &[],
                cited: &[],
                authorities: &[],
            },
        );
        assert_eq!(
            without.verdict, "ready",
            "the same decision without the finding passes"
        );
        assert!(without.reasons.is_empty());
    }

    /// A repository may lower the temperature on its own risk appetite. It may not
    /// talk itself out of a falsified invariant.
    #[test]
    fn a_policy_cannot_move_a_hard_finding() {
        let policy = DispositionPolicy::from_pairs(std::iter::once(("hard", "nothing")));
        assert_eq!(
            policy.disposition(Kind::Hard),
            Disposition::Withhold,
            "hard withholds whatever the document says"
        );
        let mut decision = Decision {
            checks: vec![check("hollow-test", true, true, "0 assertion call(s)")],
            ..Default::default()
        };
        decision.fill_sections(
            &policy,
            Derived {
                facts: &[],
                cited: &[],
                authorities: &[],
            },
        );
        assert_eq!(decision.verdict, "blocked");
    }

    /// A soft finding is a risk observation. By default it is said out loud and the
    /// merge stands; a repository that does not want it said can say so.
    #[test]
    fn a_soft_finding_comments_by_default_and_the_merge_stands() {
        let findings = vec![Finding {
            statement: "the change touches a hot path".into(),
            kind: Kind::Soft,
            ..Default::default()
        }];
        let default = DispositionPolicy::default();
        assert_eq!(default.disposition(Kind::Soft), Disposition::Comment);
        assert_eq!(verdict_of(&findings, &default), "ready");

        let quiet = DispositionPolicy::from_pairs(std::iter::once(("soft", "nothing")));
        assert_eq!(quiet.disposition(Kind::Soft), Disposition::Nothing);
        assert_eq!(verdict_of(&findings, &quiet), "ready");
    }

    /// The evidence could not carry the claim, so the decision asks for it. This is
    /// `unproven`: not a pass, not a refusal.
    #[test]
    fn a_richness_finding_asks_rather_than_refuses() {
        let findings = vec![Finding {
            statement: "Description matches the diff — no API key".into(),
            kind: Kind::Richness,
            ..Default::default()
        }];
        assert_eq!(
            verdict_of(&findings, &DispositionPolicy::default()),
            "unproven"
        );
    }

    /// A note never decides anything, and it is still rendered: a passing verdict
    /// explains the shape of the change rather than saying only that nothing fired.
    #[test]
    fn a_note_is_rendered_and_decides_nothing() {
        let mut decision = Decision::default();
        let facts = vec![fact("assertion_calls", 2.0)];
        decision.fill_sections(
            &DispositionPolicy::default(),
            Derived {
                facts: &facts,
                cited: &[],
                authorities: &[],
            },
        );
        assert_eq!(decision.verdict, "ready");
        assert_eq!(decision.findings.len(), 1);
        assert_eq!(decision.findings[0].kind, Kind::Note);
        let comment = render_comment(&decision, None);
        assert!(
            comment.contains("2 assertion call(s) are added"),
            "a note a reviewer would want to know:{comment}"
        );
    }

    #[test]
    fn binding_a_target_makes_an_element_idempotent_for_it() {
        let mut decision = decision(Vec::new());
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
