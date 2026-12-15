//! Retrieval as a prior, and the trap it must not fall into (ADR-0033).
//!
//! A nearest-neighbour query over settled work produces a *vote*: of the ten closest
//! settled work products, seven reached the same verdict. That has a denominator, which
//! is what makes it admissible where a model's probability is not (ADR-0031). What it
//! does not have is authority — it orders questions, and it may never retire a
//! hypothesis, which only direct evidence does (ADR-0034).
//!
//! Three refusals keep the door shut, and each is a line a real implementation gets
//! wrong:
//!
//! - **a set that contains the case under judgement.** An argument may not cite
//!   itself, and the nearest neighbour of a work product is usually a near-duplicate of
//!   it;
//! - **a neighbour that is not settled, or that was settled by a model.** Otherwise the
//!   model's earlier guesses are retrieved as though they were evidence, and repetition
//!   manufactures the certainty that a probability could not;
//! - **a rate whose sample is not the set.** A rate over ten neighbours that only lists
//!   four is a different number wearing the same name.
//!
//! Nothing here reads a database, calls a model or looks at a clock: the retrieval
//! happens when the index is built, and this module judges what it produced. That is
//! what keeps the verdict replayable — a replay re-runs the query, not the judgement.

use serde::{Deserialize, Serialize};

use facty_model::{Fact, Values};

/// The predicate a prior travels under, and the only one a decision may read as a
/// resemblance. `settled_prior` carries a rate; a similarity carries nothing legal.
pub const PREDICATE: &str = "settled_prior";

/// Predicates that are a distance or a similarity, and therefore never a rate. Named
/// so the refusal can say which one was offered rather than "not allowed".
const RESEMBLANCE: [&str; 8] = [
    "similarity",
    "distance",
    "cosine",
    "score",
    "confidence",
    "probability",
    "likeness",
    "resemblance",
];

/// Who settled a neighbour, which decides whether it may label anything.
///
/// The words are the column values on the retrieval side, and the only one that is
/// refused outright is [`SettledBy::model_name`] — a model's own assertion.
pub const SETTLERS: [&str; 4] = ["merge", "person", "run", "model"];

/// One settled work product in a neighbour set.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct Neighbour {
    /// The work product's reference, `owner/repo#number`. Never the subject's own.
    pub work: String,
    /// The outcome it was settled with: `merged`, `blocked`, `unproven`, `closed`.
    pub outcome: String,
    /// Who settled it, from [`SETTLERS`].
    pub settled_by: String,
    /// How close it was, as the index reported. Kept for the reader, never compared.
    pub distance: f64,
}

/// The neighbours a query returned, with what produced them.
///
/// `method` and `index` are provenance, not decoration: they are the two things that
/// have to be in a cache key for a replay to mean anything (ADR-0033 §5), and the two
/// things a reader needs to know how much the number is worth.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct NeighbourSet {
    /// The work product under judgement, excluded from its own neighbour set.
    pub subject: String,
    /// The embedding model, as `knn@mistral-embed-2026-11`.
    pub method: String,
    /// The corpus snapshot: `sha256:…` over the settled rows the index was built from.
    pub index: String,
    /// How many neighbours were asked for.
    pub k: u32,
    pub neighbours: Vec<Neighbour>,
}

/// Why a resemblance may not be used.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub enum Refusal {
    /// The set contains the work product it is meant to inform.
    CitesItself(String),
    /// Fewer neighbours came back than were asked for, so the sample would be a lie.
    ShortSample { asked: u32, got: usize },
    /// A neighbour nobody settled cannot label anything.
    Unsettled(String),
    /// A neighbour settled by a model is the model agreeing with itself.
    Assertion(String),
    /// A number that is not a rate, offered where a rate is required.
    NotARate { predicate: String, why: String },
}

impl Refusal {
    /// The sentence a person reads. Every refusal says what was wrong *and* what the
    /// legal shape is, because a refusal that only says no is a bug report with no
    /// owner.
    pub fn saying(&self) -> String {
        match self {
            Refusal::CitesItself(subject) => format!(
                "{subject} is in its own neighbour set: a resemblance may not cite the thing it \
                 is meant to inform. Exclude the subject from the query."
            ),
            Refusal::ShortSample { asked, got } => format!(
                "{got} of {asked} neighbours came back, so the rate would claim a sample it does \
                 not have. Record the set with its real size, or re-run the query."
            ),
            Refusal::Unsettled(work) => format!(
                "{work} has no outcome, so it may inform retrieval and may not label a \
                 neighbour. Drop it from the set, or settle it first."
            ),
            Refusal::Assertion(work) => format!(
                "{work} was settled by a model, which is the model agreeing with itself. Only a \
                 merge, a person or a finished run may settle a neighbour."
            ),
            Refusal::NotARate { predicate, why } => format!(
                "`{predicate}` is not a rate: {why}. A rule compares a count or a rate with a \
                 declared sample (ADR-0033 §2), and a similarity is neither."
            ),
        }
    }
}

/// What a neighbour set amounts to: the outcome the neighbourhood mostly reached, with
/// the sample it reached it over.
#[derive(Debug, Clone, PartialEq, Serialize)]
pub struct Prior {
    /// The modal outcome, chosen deterministically: most votes, then the alphabetically
    /// first, so two runs over the same set cannot disagree.
    pub outcome: String,
    /// `votes / k`, which is why the sample is `k` and not a separate concept.
    pub rate: f64,
    /// How many neighbours were in the set.
    pub sample: u32,
    /// The runner-up, when there was one. A close split is worth saying out loud.
    pub runner_up: Option<String>,
}

/// The prior a neighbour set supports, or why it cannot support one.
pub fn prior(set: &NeighbourSet) -> Result<Prior, Refusal> {
    if set.neighbours.iter().any(|n| n.work == set.subject) {
        return Err(Refusal::CitesItself(set.subject.clone()));
    }
    if let Some(model) = set.neighbours.iter().find(|n| n.settled_by == "model") {
        return Err(Refusal::Assertion(model.work.clone()));
    }
    if let Some(unsettled) = set.neighbours.iter().find(|n| n.outcome.is_empty()) {
        return Err(Refusal::Unsettled(unsettled.work.clone()));
    }
    if set.neighbours.len() != set.k as usize {
        return Err(Refusal::ShortSample {
            asked: set.k,
            got: set.neighbours.len(),
        });
    }
    if set.k == 0 {
        return Err(Refusal::ShortSample { asked: 0, got: 0 });
    }

    let mut counts: Vec<(String, usize)> = Vec::new();
    for neighbour in &set.neighbours {
        match counts
            .iter_mut()
            .find(|(outcome, _)| *outcome == neighbour.outcome)
        {
            Some((_, count)) => *count += 1,
            None => counts.push((neighbour.outcome.clone(), 1)),
        }
    }
    // Most votes first, then the alphabetically first outcome. A tie is not broken in
    // favour of a pass: it is broken by a rule a reader can check.
    counts.sort_by(|a, b| b.1.cmp(&a.1).then_with(|| a.0.cmp(&b.0)));
    let (outcome, votes) = counts.first().cloned().unwrap_or_default();
    let runner_up = counts.get(1).map(|(outcome, _)| outcome.clone());

    Ok(Prior {
        rate: votes as f64 / set.k as f64,
        outcome,
        sample: set.k,
        runner_up,
    })
}

/// The fact a prior enters a decision as.
///
/// The rate is a number with a sample, a method and a corpus snapshot — which is the
/// whole of what makes it legal where a model's probability is not. It is `direct`
/// evidence for ordering and never for eliminating: nothing in this module marks it
/// otherwise, and [`crate::judgment::Class::may_eliminate`] answers that question
/// everywhere.
pub fn fact(set: &NeighbourSet, prior: &Prior) -> Fact {
    Fact {
        id: format!("knn:prior:{}", set.subject),
        kind: Some("prior".into()),
        subject: set.subject.clone(),
        predicate: PREDICATE.into(),
        values: Values {
            value_num: Some(prior.rate),
            ..Values::default()
        },
        confidence: Some(1.0),
        source: Some(format!(
            "{} k={} index={}",
            set.method, prior.sample, set.index
        )),
        observed_at: None,
    }
}

/// Split incoming facts into the ones that may be read as a rate and the ones that
/// claimed a resemblance and were refused.
///
/// Called once, where the facts enter a decision, so a rule cannot reach a score even by
/// accident: what is returned in the first vector is the whole of what the rules see.
/// Only a *prior-shaped* fact is judged — a predicate that is the prior's own or that
/// names a distance — because every other fact is somebody else's vocabulary.
pub fn admit(facts: Vec<Fact>) -> (Vec<Fact>, Vec<(String, Refusal)>) {
    let mut kept = Vec::with_capacity(facts.len());
    let mut refused = Vec::new();
    for fact in facts {
        if !shaped(&fact.predicate) {
            kept.push(fact);
            continue;
        }
        match validate(&fact) {
            Ok(()) => kept.push(fact),
            Err(refusal) => refused.push((fact.id, refusal)),
        }
    }
    (kept, refused)
}

/// Whether a predicate is one a resemblance would arrive under.
fn shaped(predicate: &str) -> bool {
    let lower = predicate.to_ascii_lowercase();
    lower == PREDICATE || RESEMBLANCE.iter().any(|word| lower.contains(word))
}

/// Whether a fact may be read as a rate.
///
/// This is the guard the whole stage exists for: a rule may compare `settled_prior`,
/// and a rule that compares a similarity is refused here rather than discouraged in
/// review. A rate also has to name its sample and its index, because a number without
/// a reference class is the thing ADR-0031 forbids.
pub fn validate(fact: &Fact) -> Result<(), Refusal> {
    let lower = fact.predicate.to_ascii_lowercase();
    if RESEMBLANCE.iter().any(|word| lower.contains(word)) {
        return Err(Refusal::NotARate {
            predicate: fact.predicate.clone(),
            why: "it is a distance or a similarity, and those order results rather than decide \
                  anything"
                .into(),
        });
    }
    if fact.predicate != PREDICATE {
        return Err(Refusal::NotARate {
            predicate: fact.predicate.clone(),
            why: format!("a resemblance enters a decision only as `{PREDICATE}`"),
        });
    }
    let Some(value) = fact.values.value_num else {
        return Err(Refusal::NotARate {
            predicate: fact.predicate.clone(),
            why: "a rate is a number, and this carries none".into(),
        });
    };
    if !(0.0..=1.0).contains(&value) {
        return Err(Refusal::NotARate {
            predicate: fact.predicate.clone(),
            why: format!("{value} is outside 0..1, so it is not a rate"),
        });
    }
    let source = fact.source.as_deref().unwrap_or_default();
    if !source.contains("k=") || !source.contains("index=") {
        return Err(Refusal::NotARate {
            predicate: fact.predicate.clone(),
            why: "it names no sample and no corpus snapshot, so a reader cannot say what it is a \
                  rate over"
                .into(),
        });
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    fn set(neighbours: Vec<(&str, &str, &str)>) -> NeighbourSet {
        NeighbourSet {
            subject: "facty-dev/facty#60".into(),
            method: "knn@mistral-embed-2026-11".into(),
            index: "sha256:abc".into(),
            k: neighbours.len() as u32,
            neighbours: neighbours
                .into_iter()
                .map(|(work, outcome, settled_by)| Neighbour {
                    work: work.into(),
                    outcome: outcome.into(),
                    settled_by: settled_by.into(),
                    distance: 0.1,
                })
                .collect(),
        }
    }

    /// The example the roadmap gives: ten nearest settled cases, seven sharing a
    /// verdict, the prior recorded with its sample.
    #[test]
    fn a_neighbourhood_reports_its_rate_and_its_sample() {
        let mut neighbours = vec![("o/r#1", "merged", "merge"); 7];
        neighbours.extend(vec![("o/r#2", "blocked", "merge"); 3]);
        let prior = prior(&set(neighbours)).expect("the set is legal");
        assert_eq!(prior.outcome, "merged");
        assert_eq!(prior.sample, 10);
        assert!((prior.rate - 0.7).abs() < 1e-9, "{}", prior.rate);
        assert_eq!(prior.runner_up.as_deref(), Some("blocked"));
    }

    /// An argument may not cite itself: the nearest neighbour of a work product is
    /// usually a near-duplicate of it.
    #[test]
    fn a_set_containing_the_subject_is_refused() {
        let refused = prior(&set(vec![
            ("o/r#1", "merged", "merge"),
            ("facty-dev/facty#60", "merged", "merge"),
        ]))
        .expect_err("a set that cites itself");
        assert_eq!(refused, Refusal::CitesItself("facty-dev/facty#60".into()));
        assert!(refused.saying().contains("may not cite the thing"));
    }

    /// A neighbour a model settled is the model agreeing with itself, and repetition is
    /// not evidence.
    #[test]
    fn a_neighbour_settled_by_a_model_is_refused() {
        let refused = prior(&set(vec![
            ("o/r#1", "merged", "merge"),
            ("o/r#2", "blocked", "model"),
        ]))
        .expect_err("a model assertion");
        assert_eq!(refused, Refusal::Assertion("o/r#2".into()));
    }

    #[test]
    fn a_neighbour_with_no_outcome_is_refused() {
        let refused = prior(&set(vec![("o/r#1", "", "person")])).expect_err("unsettled");
        assert_eq!(refused, Refusal::Unsettled("o/r#1".into()));
    }

    /// A rate over ten that lists four is a different number with the same name.
    #[test]
    fn a_short_sample_is_refused() {
        let mut legal = set(vec![("o/r#1", "merged", "merge")]);
        legal.k = 10;
        let refused = prior(&legal).expect_err("four of ten");
        assert_eq!(refused, Refusal::ShortSample { asked: 10, got: 1 });
    }

    /// A tie is broken by a rule a reader can check, not in favour of a pass.
    #[test]
    fn a_tie_is_broken_alphabetically_and_the_rate_says_half() {
        let prior = prior(&set(vec![
            ("o/r#1", "merged", "merge"),
            ("o/r#2", "blocked", "merge"),
        ]))
        .expect("a legal set");
        assert_eq!(prior.outcome, "blocked", "alphabetically first");
        assert!((prior.rate - 0.5).abs() < 1e-9);
        assert_eq!(prior.runner_up.as_deref(), Some("merged"));
    }

    /// The fact the prior enters as carries its sample and its snapshot, and validates.
    #[test]
    fn a_prior_becomes_a_fact_that_names_its_sample() {
        let set = set(vec![
            ("o/r#1", "merged", "merge"),
            ("o/r#2", "merged", "merge"),
        ]);
        let prior = prior(&set).unwrap();
        let fact = fact(&set, &prior);
        assert_eq!(fact.predicate, "settled_prior");
        assert_eq!(fact.values.value_num, Some(1.0));
        assert_eq!(fact.confidence, Some(1.0), "a count is not a guess");
        let source = fact.source.clone().expect("provenance");
        assert!(source.contains("k=2"), "{source}");
        assert!(source.contains("index=sha256:abc"), "{source}");
        assert_eq!(fact.observed_at, None, "a replay must be identical");
        validate(&fact).expect("a well-formed prior");
    }

    /// The guard: a rule may compare a rate, and never a similarity.
    #[test]
    fn a_similarity_is_not_a_rate() {
        let set = set(vec![("o/r#1", "merged", "merge")]);
        let prior = prior(&set).unwrap();
        for predicate in ["cosine_similarity", "distance", "score", "confidence"] {
            let mut fact = fact(&set, &prior);
            fact.predicate = predicate.into();
            let refused = validate(&fact).expect_err(predicate);
            assert!(
                refused.saying().contains("is not a rate"),
                "{}: {}",
                predicate,
                refused.saying()
            );
        }
    }

    /// What a rule sees has already been through the guard: a score is dropped from the
    /// facts and named, rather than being available to a comparison nobody wrote on
    /// purpose.
    #[test]
    fn a_score_is_dropped_before_the_rules_see_it() {
        let set = set(vec![("o/r#1", "merged", "merge")]);
        let legal = fact(&set, &prior(&set).unwrap());
        let mut score = legal.clone();
        score.id = "knn:score:o/r#9".into();
        score.predicate = "cosine_similarity".into();
        let mut unrelated = legal.clone();
        unrelated.id = "counts:1".into();
        unrelated.predicate = "counts".into();

        let (kept, refused) = admit(vec![legal.clone(), score, unrelated]);
        assert_eq!(kept.len(), 2, "the prior and the unrelated fact survive");
        assert!(kept.iter().any(|fact| fact.id == "counts:1"));
        assert_eq!(refused.len(), 1);
        assert_eq!(refused[0].0, "knn:score:o/r#9");
        assert!(refused[0].1.saying().contains("is not a rate"));
    }

    /// A rate that names no sample is the number ADR-0031 forbids, whatever its
    /// predicate.
    #[test]
    fn a_rate_with_no_sample_or_snapshot_is_refused() {
        let set = set(vec![("o/r#1", "merged", "merge")]);
        let prior = prior(&set).unwrap();

        let mut no_sample = fact(&set, &prior);
        no_sample.source = Some("knn@model".into());
        let refused = validate(&no_sample).expect_err("no sample");
        assert!(refused.saying().contains("names no sample"));

        let mut out_of_range = fact(&set, &prior);
        out_of_range.values.value_num = Some(7.0);
        assert!(validate(&out_of_range).is_err(), "7 is not a rate");
    }
}
