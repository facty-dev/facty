//! Questions: what the gate could not read, put to a person who can.
//!
//! A claim whose falsifier nobody evaluated is `unproven`, and `unproven` is a refusal
//! to pretend rather than an answer. The step it needs is a *question* — one claim, one
//! audience, and a stated answer — and the states it moves through are the lifecycle
//! ADR-0031 leaves undefined:
//!
//! ```text
//!   open ──▶ asked ──▶ answered
//!              │  ├──▶ declined   (a person said no, and said why)
//!              │  └──▶ superseded (a later decision asked again)
//!              └─────▶ expired    (nobody came)
//! ```
//!
//! The answer is the point. A gate that can only say "I could not read this" is a
//! linter with good manners; a gate where a person can settle the claim and be *named
//! for it* is the loop the architecture is built around. So an answer becomes a fact
//! with a source, and the next decision reads it the same way it reads a measurement.

use serde::{Deserialize, Serialize};

use crate::Decision;
use crate::judgment::Kind;
use crate::reasons;
use facty_model::{Fact, Values};

/// Where a question is in its life.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, Default)]
#[serde(rename_all = "lowercase")]
pub enum Status {
    /// Raised, not yet put to anybody: it sits in the inbox unread.
    #[default]
    Open,
    /// Somebody has been told it is theirs.
    Asked,
    /// Answered, and the answer is a fact.
    Answered,
    /// A person said it cannot be answered, and said why. Visible, not missing.
    Declined,
    /// A later decision raised the same question again, so this one is history.
    Superseded,
    /// Nobody came. A question that expired is not a pass.
    Expired,
}

impl Status {
    pub fn name(self) -> &'static str {
        match self {
            Status::Open => "open",
            Status::Asked => "asked",
            Status::Answered => "answered",
            Status::Declined => "declined",
            Status::Superseded => "superseded",
            Status::Expired => "expired",
        }
    }

    /// Whether this question still wants a person. An answered or declined question is
    /// settled: it stays on the page and stops appearing in the queue.
    pub fn wants_a_person(self) -> bool {
        matches!(self, Status::Open | Status::Asked)
    }
}

/// One claim the gate could not settle, put to a person.
///
/// `id` is derived from the claim and the case, so the same question about the same
/// change is one question: asking again is a `superseded` link rather than a duplicate.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct Question {
    pub id: String,
    /// The claim slug the question is about, which is what the answer settles.
    pub claim: String,
    /// The claim in the words a person reads, from the reason registry.
    pub text: String,
    /// What would settle it, in evidence terms — the same falsifier the analysis names.
    pub falsifier: String,
    pub status: Status,
    /// Who or what raised it: `gate`, the model, a person.
    pub raised_by: String,
    pub at: String,
    /// The answer, when there is one, and who gave it. `None` while open.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub answer: Option<Answer>,
    /// Why a person declined. Required for a decline, which is what makes it visible
    /// rather than a silence.
    #[serde(default, skip_serializing_if = "String::is_empty")]
    pub declined_because: String,
}

/// What a person said, and that it was them.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct Answer {
    /// Whether the claim held: `true` means the condition was satisfied.
    pub held: bool,
    /// What they said, in their own words, ideally with the evidence for it.
    pub because: String,
    pub by: String,
    pub at: String,
}

impl Question {
    /// A question the gate raised for a claim it could not evaluate.
    pub fn raised(claim: &str, at: &str) -> Question {
        Question {
            id: format!("q:{}", slug(claim)),
            claim: claim.to_string(),
            text: reasons::condition(claim).to_string(),
            falsifier: reasons::falsifier(claim).to_string(),
            status: Status::Open,
            raised_by: "gate".into(),
            at: at.to_string(),
            answer: None,
            declined_because: String::new(),
        }
    }

    /// The question as a person reads it: the claim, and what would settle it.
    pub fn sentence(&self) -> String {
        format!(
            "Could you settle whether {}? It would take {}.",
            lower_first(&self.text),
            self.falsifier
        )
    }

    /// Whether a person can still do anything about it.
    pub fn wants_a_person(&self) -> bool {
        self.status.wants_a_person()
    }

    /// Take the answer, which settles the question and becomes a fact.
    ///
    /// A decline is a different state and not an empty answer: "nobody could check" is a
    /// result a reader needs, and hiding it behind an absent field is how a queue grows
    /// a hole nobody can see.
    pub fn answered(mut self, held: bool, because: &str, by: &str, at: &str) -> Question {
        self.status = Status::Answered;
        self.answer = Some(Answer {
            held,
            because: because.to_string(),
            by: by.to_string(),
            at: at.to_string(),
        });
        self
    }

    pub fn declined(mut self, because: &str, at: &str) -> Question {
        self.status = Status::Declined;
        self.declined_because = because.to_string();
        self.at = at.to_string();
        self
    }

    /// The question as a fact, once somebody answered it.
    ///
    /// This is what the next decision reads: `settles(claim)` with the answer, a source
    /// that names the person, and `confidence` 1.0 because a person said it rather than
    /// a model guessing it. A declined question produces no fact, which is the point —
    /// a decline settles nothing.
    pub fn fact(&self) -> Option<Fact> {
        let answer = self.answer.as_ref()?;
        if self.status != Status::Answered {
            return None;
        }
        Some(Fact {
            id: format!("answer:{}", slug(&self.claim)),
            kind: Some("answer".into()),
            subject: self.claim.clone(),
            predicate: "settles".into(),
            values: Values {
                value_bool: Some(answer.held),
                value_string: Some(if answer.because.is_empty() {
                    format!("answered by {}", answer.by)
                } else {
                    format!("answered by {}: {}", answer.by, answer.because)
                }),
                ..Default::default()
            },
            confidence: Some(1.0),
            source: Some(format!("answered by {}", answer.by)),
            observed_at: Some(answer.at.clone()),
        })
    }
}

/// The questions this decision leaves behind.
///
/// A claim nobody evaluated is a question, and so is a richness finding: both say the
/// same thing — the evidence could not carry the claim — and both need a person. A
/// claim that held asks nothing, because there is nothing left to ask.
pub fn raised_by(decision: &Decision, at: &str) -> Vec<Question> {
    let mut out: Vec<Question> = decision
        .issues
        .iter()
        .filter(|issue| issue.outcome == "not evaluated")
        .map(|issue| {
            let slug = claim_of(&issue.claim);
            Question::raised(&slug, at)
        })
        .collect();
    for finding in &decision.findings {
        if finding.kind != Kind::Richness || finding.claim.is_empty() {
            continue;
        }
        out.push(Question::raised(&finding.claim, at));
    }
    out.sort_by(|a, b| a.id.cmp(&b.id));
    out.dedup_by(|a, b| a.id == b.id);
    out
}

/// The slug behind a claim's prose. A question names the claim by its slug so an answer
/// keyed on one decision settles the same claim in the next.
fn claim_of(claim: &str) -> String {
    for slug in crate::claim_slugs() {
        if reasons::condition(slug) == claim {
            return slug.to_string();
        }
    }
    claim.to_string()
}

/// A slug from a claim name: lowercase, and only what a filename can hold.
fn slug(claim: &str) -> String {
    claim
        .chars()
        .map(|c| match c {
            'a'..='z' | '0'..='9' | '-' => c,
            'A'..='Z' => c.to_ascii_lowercase(),
            _ => '-',
        })
        .collect::<String>()
        .trim_matches('-')
        .to_string()
}

fn lower_first(text: &str) -> String {
    let mut chars = text.chars();
    match chars.next() {
        Some(first) => first.to_lowercase().chain(chars).collect(),
        None => String::new(),
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::{Check, Decision};

    fn unevaluated(claim: &str) -> Decision {
        Decision {
            checks: vec![Check {
                rule: claim.into(),
                fired: false,
                detail: "no API key, so the description was not read".into(),
                evaluated: false,
            }],
            ..Default::default()
        }
    }

    fn decided(mut decision: Decision) -> Decision {
        decision.fill_sections(
            &crate::judgment::DispositionPolicy::default(),
            Default::default(),
        );
        decision
    }

    /// A claim nobody evaluated raises one question, and the question says what would
    /// settle it — the registry's falsifier, not prose invented here.
    #[test]
    fn an_unevaluated_claim_raises_one_question_that_names_its_evidence() {
        let decision = decided(unevaluated("description-mismatch"));
        let questions = raised_by(&decision, "2026-12-15T06:00:00Z");
        assert_eq!(questions.len(), 1, "{questions:?}");
        let question = &questions[0];
        assert_eq!(question.claim, "description-mismatch");
        assert_eq!(question.status, Status::Open);
        assert!(question.text.contains("Description matches the diff"));
        assert!(
            question
                .falsifier
                .contains("a description that says what the diff does"),
            "{}",
            question.falsifier
        );
        assert!(question.sentence().contains("Could you settle"));
        assert!(question.wants_a_person());
    }

    /// A claim that held asks nothing: there is nothing left to ask.
    #[test]
    fn a_settled_claim_raises_no_question() {
        let mut decision = unevaluated("description-mismatch");
        decision.checks[0].evaluated = true;
        decision.checks[0].detail = "description matches the diff".into();
        let decision = decided(decision);
        assert!(raised_by(&decision, "2026-12-15T06:00:00Z").is_empty());
    }

    /// An answer is a fact with a source that names the person, and it is what the next
    /// decision reads.
    #[test]
    fn an_answer_becomes_a_fact_that_names_who_gave_it() {
        let question = Question::raised("description-mismatch", "2026-12-15T06:00:00Z").answered(
            true,
            "the body says which files change",
            "chart",
            "2026-12-15T07:00:00Z",
        );
        let fact = question.fact().expect("an answered question is a fact");
        assert_eq!(fact.subject, "description-mismatch");
        assert_eq!(fact.predicate, "settles");
        assert_eq!(fact.values.value_bool, Some(true));
        assert_eq!(fact.source.as_deref(), Some("answered by chart"));
        assert_eq!(question.status, Status::Answered);
        assert!(!question.wants_a_person());
    }

    /// A decline says so, with a reason, and produces no fact: it settles nothing.
    #[test]
    fn a_declined_question_is_visible_and_settles_nothing() {
        let question = Question::raised("description-mismatch", "2026-12-15T06:00:00Z").declined(
            "the diff is generated, nobody wrote a description",
            "2026-12-15T07:00:00Z",
        );
        assert_eq!(question.status, Status::Declined);
        assert_eq!(question.status.name(), "declined");
        assert!(question.declined_because.contains("generated"));
        assert!(question.fact().is_none(), "a decline is not an answer");
        assert!(!question.wants_a_person());
    }
}
