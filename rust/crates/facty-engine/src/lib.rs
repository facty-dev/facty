//! The deterministic engine: chain → prune → rank → verdict.
//!
//! The Rust cleanroom of `src/facty/{engine,rules}.py`: same semantics over
//! the same artifacts, but the facts live in per-run in-memory indexes —
//! there is no query engine and no resident state. Pure functions over the
//! committed documents: no LLM, no clock, no randomness, so the same
//! artifacts in produce the same verdict out.

use std::collections::{BTreeMap, BTreeSet};

use facty_model::{
    Action, Condition, Constraint, Derivation, Fact, FactTemplate, Hypothesis, Question, Ranking,
    Rule, Verdict, W_CLAIMS, W_PRIOR, W_SUPPORT,
};
use serde_json::Value;
use sha1::{Digest, Sha1};

/// The knowledge base: the pack documents a run reads.
#[derive(Debug, Clone, Default)]
pub struct Pack {
    pub rules: Vec<Rule>,
    pub hypotheses: Vec<Hypothesis>,
    pub constraints: Vec<Constraint>,
    pub questions: Vec<Question>,
}

impl Pack {
    /// Build a pack from bundle documents, ignoring artifact types the
    /// engine does not read (Goal, Snippet, Pipeline, …).
    pub fn from_docs(docs: &[Value]) -> Result<Pack, String> {
        let mut pack = Pack::default();
        for doc in docs {
            match facty_model::doc_type(doc) {
                Some("Rule") => pack.rules.push(
                    serde_json::from_value::<Rule>(doc.clone())
                        .map_err(|e| format!("invalid Rule document: {e}"))?,
                ),
                Some("Hypothesis") => pack.hypotheses.push(
                    serde_json::from_value::<Hypothesis>(doc.clone())
                        .map_err(|e| format!("invalid Hypothesis document: {e}"))?,
                ),
                Some("Constraint") => pack.constraints.push(
                    serde_json::from_value::<Constraint>(doc.clone())
                        .map_err(|e| format!("invalid Constraint document: {e}"))?,
                ),
                Some("Question") => pack.questions.push(
                    serde_json::from_value::<Question>(doc.clone())
                        .map_err(|e| format!("invalid Question document: {e}"))?,
                ),
                _ => {}
            }
        }
        // The comparison DSL is a closed vocabulary (rules.py's CMP_OPS):
        // reject anything else at the schema gate instead of silently
        // treating an unknown operator as no-match.
        const CMP_OPS: [&str; 4] = ["lt", "le", "gt", "ge"];
        let check = |owner: &str, conditions: &[Condition]| -> Result<(), String> {
            for c in conditions {
                if let Some(op) = &c.cmp
                    && !CMP_OPS.contains(&op.as_str())
                {
                    return Err(format!(
                        "{owner}: unknown cmp operator {op:?} — use lt|le|gt|ge"
                    ));
                }
            }
            Ok(())
        };
        for rule in &pack.rules {
            check(&format!("Rule {}", rule.id), &rule.when)?;
        }
        for hypothesis in &pack.hypotheses {
            check(&format!("Hypothesis {}", hypothesis.id), &hypothesis.claims)?;
        }
        for constraint in &pack.constraints {
            check(&format!("Constraint {}", constraint.id), &constraint.when)?;
        }
        pack.rules.sort_by(|a, b| a.id.cmp(&b.id));
        pack.hypotheses.sort_by(|a, b| a.id.cmp(&b.id));
        pack.constraints.sort_by(|a, b| a.id.cmp(&b.id));
        pack.questions.sort_by(|a, b| a.id.cmp(&b.id));
        Ok(pack)
    }
}

/// The run state: committed documents plus what this run derived.
#[derive(Debug, Clone, Default)]
pub struct State {
    pub facts: BTreeMap<String, Fact>,
    pub derivations: BTreeMap<String, Derivation>,
    pub open_questions: BTreeMap<String, Question>,
    pub raises: BTreeSet<String>,
}

impl State {
    pub fn new() -> State {
        State::default()
    }

    pub fn insert_facts(&mut self, facts: Vec<Fact>) {
        for fact in facts {
            self.facts.insert(fact.id.clone(), fact);
        }
    }
}

/// A completed deterministic pass.
#[derive(Debug, Clone)]
pub struct RunResult {
    pub verdict: Verdict,
    pub ranking: Vec<Ranking>,
    pub derived: Vec<String>,
    pub events: Vec<String>,
    pub recommended: Option<String>,
    pub winner: Option<String>,
    /// The questions still worth asking, in the order they should be asked:
    /// what still splits the surviving hypotheses, then priority, then id.
    pub questions: Vec<Question>,
}

// ── condition matching (the in-process replacement for the WOQL compiler) ───

fn field_value(values: &facty_model::Values, field: &str) -> Option<Value> {
    match field {
        "valueString" => values.value_string.clone().map(Value::String),
        "valueBool" => values.value_bool.map(Value::Bool),
        "valueNum" => values
            .value_num
            .and_then(serde_json::Number::from_f64)
            .map(Value::Number),
        _ => None,
    }
}

/// Numeric, boolean or lexicographic comparison, mirroring the WOQL
/// Less/Lte/Greater/Gte bindings.
fn compare(op: &str, left: &Value, right: &Value) -> bool {
    let ord = match (left, right) {
        (Value::Number(a), Value::Number(b)) => a.as_f64().partial_cmp(&b.as_f64()),
        (Value::String(a), Value::String(b)) => Some(a.cmp(b)),
        (Value::Bool(a), Value::Bool(b)) => Some(a.cmp(b)),
        _ => return false,
    };
    match (op, ord) {
        (_, None) => false,
        ("lt", Some(o)) => o.is_lt(),
        ("le", Some(o)) => o.is_le(),
        ("gt", Some(o)) => o.is_gt(),
        ("ge", Some(o)) => o.is_ge(),
        _ => false,
    }
}

fn suffix_for(value: &Value) -> Option<&'static str> {
    match value {
        Value::String(_) => Some("valueString"),
        Value::Bool(_) => Some("valueBool"),
        Value::Number(_) => Some("valueNum"),
        _ => None,
    }
}

/// Does one condition hold for one fact? `facts` is needed for
/// fact-to-fact comparisons (`compareTo*`).
pub fn condition_matches(cond: &Condition, fact: &Fact, facts: &BTreeMap<String, Fact>) -> bool {
    if fact.subject != cond.subject || fact.predicate != cond.predicate {
        return false;
    }
    let Some(op) = &cond.cmp else {
        // Normal condition: bind-any when `var` is present, else typed equality.
        if cond.var.is_some() {
            return true;
        }
        return match cond.values.value() {
            Some(want) => fact.values.value().as_ref() == Some(&want),
            None => false,
        };
    };
    // Comparison condition. The value field is the literal's field, or the
    // explicit valueField when comparing against another fact.
    let (field, literal) = match &cond.compare_to_subject {
        Some(_) => (
            cond.value_field
                .clone()
                .unwrap_or_else(|| "valueNum".into()),
            None,
        ),
        None => match cond.values.value() {
            Some(lit) => match suffix_for(&lit) {
                Some(field) => (field.to_string(), Some(lit)),
                None => return false,
            },
            None => return false,
        },
    };
    let Some(left) = field_value(&fact.values, &field) else {
        return false;
    };
    match literal {
        Some(right) => compare(op, &left, &right),
        None => {
            let (Some(subject), Some(predicate)) =
                (&cond.compare_to_subject, &cond.compare_to_predicate)
            else {
                return false;
            };
            facts.values().any(|other| {
                other.subject == *subject
                    && other.predicate == *predicate
                    && field_value(&other.values, &field)
                        .map(|right| compare(op, &left, &right))
                        .unwrap_or(false)
            })
        }
    }
}

/// Existence of any matching fact (the constraint/claim query shape).
pub fn exists(facts: &BTreeMap<String, Fact>, cond: &Condition) -> bool {
    facts
        .values()
        .any(|fact| condition_matches(cond, fact, facts))
}

// ── forward chaining ────────────────────────────────────────────────────────

fn candidate_ids(cond: &Condition, facts: &BTreeMap<String, Fact>) -> Vec<String> {
    facts
        .values()
        .filter(|fact| condition_matches(cond, fact, facts))
        .map(|fact| fact.id.clone())
        .collect()
}

fn derivation_id(rule_id: &str, premises: &[String]) -> String {
    let mut sorted = premises.to_vec();
    sorted.sort();
    let mut hasher = Sha1::new();
    hasher.update(format!("{rule_id}:{}", sorted.join(",")).as_bytes());
    let digest = hasher.finalize();
    let hex: String = digest.iter().map(|b| format!("{b:02x}")).collect();
    format!("der-{}", &hex[..12])
}

fn fact_from_template(template: &FactTemplate, rule_id: &str) -> Fact {
    Fact {
        id: template.id.clone(),
        kind: Some(template.kind.clone().unwrap_or_else(|| "derived".into())),
        subject: template.subject.clone(),
        predicate: template.predicate.clone(),
        values: template.values.clone(),
        confidence: Some(template.confidence.unwrap_or(1.0)),
        source: Some(format!("rule:{rule_id}")),
        observed_at: None,
    }
}

/// One combination of premises: the cartesian product of each condition's
/// candidate facts.
///
/// Conditions are independent existence patterns — each row binds one fact per
/// condition — so the match set is their product. Cross-condition variables are
/// not unified; a `var` means "bind any".
fn expand_matches(rule: &Rule, facts: &BTreeMap<String, Fact>) -> Vec<Vec<String>> {
    let mut combos: Vec<Vec<String>> = vec![Vec::new()];
    for cond in &rule.when {
        let ids = candidate_ids(cond, facts);
        if ids.is_empty() {
            return Vec::new();
        }
        let mut next = Vec::with_capacity(combos.len() * ids.len());
        for combo in &combos {
            for id in &ids {
                let mut extended = combo.clone();
                extended.push(id.clone());
                next.push(extended);
            }
        }
        combos = next;
    }
    combos
}

/// What a round produced, threaded through the dispatcher so a rule's effects
/// are recorded in one place.
#[derive(Default)]
struct Effects {
    derived: Vec<String>,
    events: Vec<String>,
    changed: bool,
}

/// Apply one action of a firing rule. `changed` is what advances the fixpoint:
/// only a new fact counts, because re-deriving the same fact is a no-op.
fn apply_action(
    action: &Action,
    rule: &Rule,
    premises: &[String],
    state: &mut State,
    effects: &mut Effects,
) {
    match action.op.as_str() {
        "derive" => {
            let Some(template) = &action.fact else {
                return;
            };
            if state.facts.contains_key(&template.id) {
                return;
            }
            state
                .facts
                .insert(template.id.clone(), fact_from_template(template, &rule.id));
            let did = derivation_id(&rule.id, premises);
            if !state.derivations.contains_key(&did) {
                state.derivations.insert(
                    did.clone(),
                    Derivation {
                        id: did,
                        fact: template.id.clone(),
                        rule: rule.id.clone(),
                        via: premises.to_vec(),
                    },
                );
            }
            effects.derived.push(template.id.clone());
            effects.changed = true;
        }
        "raise" => {
            effects.events.push(format!(
                "raise {} by {}",
                action.hypotheses.join(","),
                rule.id
            ));
        }
        "open" => {
            let Some(question) = &action.question else {
                return;
            };
            let open = Question {
                id: question.id.clone(),
                text: question.text.clone(),
                slot: question.slot.clone(),
                mandatory: question.mandatory,
                priority: Some(question.priority.unwrap_or(99)),
                status: Some("open".into()),
                raised_by: question
                    .raised_by
                    .clone()
                    .or_else(|| Some(format!("rule:{}", rule.id))),
                discriminates: question.discriminates.clone(),
            };
            state.open_questions.insert(open.id.clone(), open);
            effects
                .events
                .push(format!("open {} by {}", question.id, rule.id));
        }
        _ => {}
    }
}

fn forward_chain(pack: &Pack, state: &mut State) -> (Vec<String>, Vec<String>) {
    let mut effects = Effects::default();
    let mut rounds = 0;
    loop {
        effects.changed = false;
        rounds += 1;
        if rounds > 1_000 {
            break; // safety valve; a valid pack converges far sooner
        }
        for rule in &pack.rules {
            for premises in expand_matches(rule, &state.facts) {
                for action in &rule.then {
                    apply_action(action, rule, &premises, state, &mut effects);
                }
            }
        }
        if !effects.changed {
            break;
        }
    }
    (effects.derived, effects.events)
}

/// Near-miss diagnostics: for every rule that never fired, how many facts
/// matched each of its conditions. This is the feedback an authoring loop
/// needs — "missing d3" says nothing; "cond 1 matched 0 facts" says why.
#[derive(Debug, Clone, serde::Serialize)]
pub struct ConditionDiagnosis {
    pub index: usize,
    pub subject: String,
    pub predicate: String,
    pub matched: usize,
}

#[derive(Debug, Clone, serde::Serialize)]
pub struct RuleDiagnosis {
    pub rule: String,
    pub fired: bool,
    pub conditions: Vec<ConditionDiagnosis>,
}

pub fn diagnose(pack: &Pack, state: &State) -> Vec<RuleDiagnosis> {
    pack.rules
        .iter()
        .map(|rule| {
            let conditions: Vec<ConditionDiagnosis> = rule
                .when
                .iter()
                .enumerate()
                .map(|(index, cond)| ConditionDiagnosis {
                    index,
                    subject: cond.subject.clone(),
                    predicate: cond.predicate.clone(),
                    matched: candidate_ids(cond, &state.facts).len(),
                })
                .collect();
            // A rule fires when its conditions all match at least one fact —
            // including rules whose actions are only `raise`/`open`, which
            // produce no derivation to look for.
            let fired = conditions.iter().all(|c| c.matched > 0);
            RuleDiagnosis {
                rule: rule.id.clone(),
                fired,
                conditions,
            }
        })
        .collect()
}

// ── constraints ─────────────────────────────────────────────────────────────

fn hypothesis_field(hypothesis: &Hypothesis, field: &str) -> Option<Value> {
    match field {
        "prior" => hypothesis
            .prior
            .and_then(serde_json::Number::from_f64)
            .map(Value::Number),
        "support" => hypothesis
            .support
            .and_then(serde_json::Number::from_f64)
            .map(Value::Number),
        "killer" => hypothesis.killer.clone().map(Value::String),
        "horse_fate" => hypothesis.horse_fate.clone().map(Value::String),
        "mechanism" => hypothesis.mechanism.clone().map(Value::String),
        "status" => hypothesis.status.clone().map(Value::String),
        _ => None,
    }
}

fn apply_constraints(
    pack: &Pack,
    state: &State,
) -> (Vec<Hypothesis>, BTreeMap<String, f64>, Vec<String>) {
    let mut hyps: Vec<Hypothesis> = pack
        .hypotheses
        .iter()
        .map(|h| Hypothesis {
            status: Some("open".into()),
            support: None,
            pruned_by: None,
            ..h.clone()
        })
        .collect();
    let mut support: BTreeMap<String, f64> = hyps.iter().map(|h| (h.id.clone(), 0.0)).collect();
    let mut events: Vec<String> = Vec::new();
    for constraint in &pack.constraints {
        let Some(hypothesis) = hyps.iter_mut().find(|h| h.id == constraint.hypothesis) else {
            continue;
        };
        if hypothesis.status.as_deref() == Some("pruned") {
            continue;
        }
        let hit = constraint.when.iter().all(|c| exists(&state.facts, c));
        if !hit {
            continue;
        }
        match constraint.kind.as_str() {
            "eliminate" => {
                hypothesis.status = Some("pruned".into());
                hypothesis.pruned_by = Some(constraint.id.clone());
                events.push(format!("pruned {} by {}", hypothesis.id, constraint.id));
            }
            "support" => {
                if let Some(field) = &constraint.field
                    && hypothesis_field(hypothesis, field) != constraint.values.value()
                {
                    continue;
                }
                let count = support.entry(hypothesis.id.clone()).or_insert(0.0);
                *count += 1.0;
                hypothesis.support = Some(*count);
                events.push(format!("support {} by {}", hypothesis.id, constraint.id));
            }
            _ => {}
        }
    }
    (hyps, support, events)
}

// ── ranking + verdict ───────────────────────────────────────────────────────

fn round6(x: f64) -> f64 {
    (x * 1_000_000.0).round() / 1_000_000.0
}

fn rank(state: &State, hyps: &[Hypothesis], support: &BTreeMap<String, f64>) -> Vec<Ranking> {
    let mut ranking: Vec<Ranking> = hyps
        .iter()
        .map(|h| {
            let sup = *support.get(&h.id).unwrap_or(&0.0);
            let prior = h.prior.unwrap_or(0.0);
            if h.status.as_deref() == Some("pruned") {
                return Ranking {
                    hypothesis: h.id.clone(),
                    status: "pruned".into(),
                    score: 0.0,
                    claims_proven: 0.0,
                    support: sup,
                    prior,
                };
            }
            let proven = h
                .claims
                .iter()
                .filter(|claim| exists(&state.facts, claim))
                .count();
            let ratio = if h.claims.is_empty() {
                0.0
            } else {
                proven as f64 / h.claims.len() as f64
            };
            let score = W_CLAIMS * ratio + W_SUPPORT * sup.min(3.0) / 3.0 + W_PRIOR * prior;
            Ranking {
                hypothesis: h.id.clone(),
                status: "open".into(),
                score,
                claims_proven: ratio,
                support: sup,
                prior,
            }
        })
        .collect();
    ranking.sort_by(|a, b| {
        b.score
            .partial_cmp(&a.score)
            .unwrap_or(std::cmp::Ordering::Equal)
            .then_with(|| a.hypothesis.cmp(&b.hypothesis))
    });
    ranking
}

/// Slot filling, the way a questionnaire engine does it: the outstanding list
/// is a function of working memory, not a queue that only grows.
///
/// A question is **answered** once a fact carries its slot's predicate, and
/// **moot** once every hypothesis it was meant to discriminate has been
/// eliminated. Both are recomputed on every pass, so answering one question can
/// retire several others and the next question is whatever now splits the
/// survivors.
fn settle_questions(state: &mut State, alive: &BTreeSet<String>) {
    let State {
        facts,
        open_questions,
        ..
    } = state;
    for question in open_questions.values_mut() {
        if !matches!(question.status.as_deref(), None | Some("open")) {
            continue;
        }
        if !question.slot.is_empty() && facts.values().any(|fact| fact.predicate == question.slot) {
            question.status = Some("answered".into());
        } else if !question.discriminates.is_empty()
            && !question
                .discriminates
                .iter()
                .any(|hypothesis| alive.contains(hypothesis))
        {
            question.status = Some("moot".into());
        }
    }
}

/// One line of the human-readable trace: a rule, what it concluded, why, and
/// the facts it rested on.
#[derive(Debug, Clone, PartialEq, serde::Serialize)]
pub struct Explanation {
    pub rule: String,
    pub statement: String,
    pub because: Option<String>,
    pub premises: Vec<String>,
}

/// The derivation graph in causal order, in prose a person can read without
/// knowing what a rule sheet looks like.
///
/// Order is dependency depth, then derivation id: a conclusion always appears
/// after the premises it rests on, and two runs over the same artifacts produce
/// the same list.
pub fn narrative(pack: &Pack, state: &State) -> Vec<Explanation> {
    let mut memo: BTreeMap<String, usize> = BTreeMap::new();
    let mut entries: Vec<(usize, String, Explanation)> = Vec::new();
    for (id, derivation) in &state.derivations {
        let depth = derivation_depth(&derivation.fact, state, &mut memo, &mut BTreeSet::new());
        let rule = pack.rules.iter().find(|rule| rule.id == derivation.rule);
        let statement = rule
            .and_then(|rule| rule.label.clone())
            .unwrap_or_else(|| format!("rule {}", derivation.rule));
        let premises = derivation
            .via
            .iter()
            .filter_map(|premise| state.facts.get(premise).map(describe_fact))
            .collect();
        entries.push((
            depth,
            id.clone(),
            Explanation {
                rule: derivation.rule.clone(),
                statement,
                because: rule.and_then(|rule| rule.because.clone()),
                premises,
            },
        ));
    }
    entries.sort_by(|a, b| a.0.cmp(&b.0).then_with(|| a.1.cmp(&b.1)));
    entries.into_iter().map(|(_, _, line)| line).collect()
}

/// How far a fact sits from the raw evidence: evidence is 0, a conclusion
/// resting on evidence is 1, and so on. A cycle returns 0 rather than looping.
fn derivation_depth(
    fact_id: &str,
    state: &State,
    memo: &mut BTreeMap<String, usize>,
    seen: &mut BTreeSet<String>,
) -> usize {
    if let Some(depth) = memo.get(fact_id) {
        return *depth;
    }
    if !seen.insert(fact_id.to_string()) {
        return 0;
    }
    let depth = state
        .derivations
        .values()
        .find(|derivation| derivation.fact == fact_id)
        .map(|derivation| {
            1 + derivation
                .via
                .iter()
                .map(|premise| derivation_depth(premise, state, memo, seen))
                .max()
                .unwrap_or(0)
        })
        .unwrap_or(0);
    seen.remove(fact_id);
    memo.insert(fact_id.to_string(), depth);
    depth
}

/// A fact as a person reads it: subject, predicate, value.
pub fn describe_fact(fact: &Fact) -> String {
    match fact.values.value() {
        Some(value) => format!(
            "{} {} {}",
            fact.subject,
            fact.predicate,
            render_value(&value)
        ),
        None => format!("{} {}", fact.subject, fact.predicate),
    }
}

fn render_value(value: &Value) -> String {
    match value {
        Value::String(text) => text.clone(),
        Value::Bool(flag) => flag.to_string(),
        Value::Number(number) => number.to_string(),
        other => other.to_string(),
    }
}

fn rank_questions(state: &State, alive: &BTreeSet<String>) -> Vec<Question> {
    let mut questions: Vec<(usize, Question)> = state
        .open_questions
        .values()
        .filter(|q| q.status.as_deref() == Some("open"))
        .map(|q| {
            let alive_disc = q
                .discriminates
                .iter()
                .filter(|id| alive.contains(*id))
                .count();
            (alive_disc, q.clone())
        })
        .collect();
    questions.sort_by(|(a_disc, a), (b_disc, b)| {
        b_disc
            .cmp(a_disc)
            .then_with(|| a.priority.unwrap_or(99).cmp(&b.priority.unwrap_or(99)))
            .then_with(|| a.id.cmp(&b.id))
    });
    questions.into_iter().map(|(_, q)| q).collect()
}

/// One deterministic pass: chain → prune → rank → questions → verdict.
pub fn run_phase(pack: &Pack, state: &mut State, case: &str, phase: &str) -> RunResult {
    let (derived, raise_events) = forward_chain(pack, state);
    let (hyps, support, constraint_events) = apply_constraints(pack, state);
    for event in &raise_events {
        state.raises.insert(event.clone());
    }
    let ranking = rank(state, &hyps, &support);
    let alive: BTreeSet<String> = ranking
        .iter()
        .filter(|r| r.status == "open")
        .map(|r| r.hypothesis.clone())
        .collect();
    settle_questions(state, &alive);
    let questions = rank_questions(state, &alive);
    let recommended = questions.first().map(|q| q.id.clone());
    let winner = if alive.len() == 1 {
        Some(ranking[0].hypothesis.clone())
    } else {
        None
    };

    // The trace is a pure function of state: lineage ids, then prune events,
    // then raise/open events — the same grouping the Python engine emits.
    let mut trace: Vec<String> = state.derivations.keys().cloned().collect();
    let mut pruned_events: Vec<String> = constraint_events
        .iter()
        .filter(|e| e.starts_with("pruned "))
        .cloned()
        .collect();
    pruned_events.sort();
    pruned_events.dedup();
    trace.extend(pruned_events);
    trace.extend(state.raises.iter().cloned());

    let verdict = Verdict {
        id: format!("verdict-{case}-{phase}"),
        case: case.to_string(),
        phase: phase.to_string(),
        winner: winner.clone(),
        ranking: ranking
            .iter()
            .map(|r| Ranking {
                score: round6(r.score),
                claims_proven: round6(r.claims_proven),
                support: round6(r.support),
                prior: round6(r.prior),
                ..r.clone()
            })
            .collect(),
        questions: questions.iter().map(|q| q.id.clone()).collect(),
        recommended_test: recommended.clone(),
        trace,
    };
    RunResult {
        verdict,
        ranking,
        derived,
        events: constraint_events,
        recommended,
        winner,
        questions,
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    fn pack_from(docs: Value) -> Pack {
        let docs: Vec<Value> = serde_json::from_value(docs).unwrap();
        Pack::from_docs(&docs).unwrap()
    }

    fn state_from(facts: Value) -> State {
        let facts: Vec<Fact> = serde_json::from_value(facts).unwrap();
        let mut state = State::new();
        state.insert_facts(facts);
        state
    }

    #[test]
    fn chains_to_fixpoint_with_stable_derivation_ids() {
        let pack = pack_from(json!([
            {
                "@type": "Rule", "id": "r1",
                "when": [{"subject": "a", "predicate": "p", "valueBool": true}],
                "then": [{"op": "derive", "fact": {
                    "@type": "FactTemplate", "id": "d1", "subject": "b",
                    "predicate": "q", "valueBool": true, "confidence": 0.8}}]
            },
            {
                "@type": "Rule", "id": "r2",
                "when": [{"subject": "b", "predicate": "q", "valueBool": true}],
                "then": [{"op": "derive", "fact": {
                    "@type": "FactTemplate", "id": "d2", "subject": "c",
                    "predicate": "r", "valueBool": true}}]
            }
        ]));
        let mut state = state_from(json!([
            {"id": "f1", "subject": "a", "predicate": "p", "valueBool": true,
             "confidence": 1.0, "source": "test"}
        ]));
        let first = run_phase(&pack, &mut state, "case", "1");
        assert!(first.derived.contains(&"d1".to_string()));
        assert!(first.derived.contains(&"d2".to_string()));
        // deterministic derivation id: same rule + same premises → same id
        let did = derivation_id("r1", &["f1".to_string()]);
        assert!(state.derivations.contains_key(&did));
        // replaying the phase changes nothing (idempotent)
        let second = run_phase(&pack, &mut state, "case", "1");
        assert!(second.derived.is_empty());
        assert_eq!(first.ranking, second.ranking);
    }

    #[test]
    fn constraints_prune_and_support() {
        let pack = pack_from(json!([
            {"@type": "Hypothesis", "id": "H1", "prior": 0.5, "claims": [],
             "mechanism": "staged"},
            {"@type": "Hypothesis", "id": "H2", "prior": 0.2, "claims": []},
            {"@type": "Constraint", "id": "c1", "type": "eliminate",
             "hypothesis": "H1",
             "when": [{"subject": "s", "predicate": "ruledOut", "valueBool": true}]},
            {"@type": "Constraint", "id": "c2", "type": "support",
             "hypothesis": "H2", "field": "mechanism", "valueString": "staged",
             "when": [{"subject": "s", "predicate": "flag", "valueBool": true}]}
        ]));
        let mut state = state_from(json!([
            {"id": "f1", "subject": "s", "predicate": "ruledOut", "valueBool": true,
             "confidence": 1.0},
            {"id": "f2", "subject": "s", "predicate": "flag", "valueBool": true,
             "confidence": 1.0}
        ]));
        let result = run_phase(&pack, &mut state, "case", "1");
        let by_id: BTreeMap<_, _> = result
            .ranking
            .iter()
            .map(|r| (r.hypothesis.clone(), r))
            .collect();
        assert_eq!(by_id["H1"].status, "pruned");
        assert_eq!(by_id["H1"].score, 0.0);
        assert_eq!(by_id["H2"].support, 0.0); // field filter: mechanism is None, not "staged"
        assert_eq!(result.winner.as_deref(), Some("H2"));
    }

    #[test]
    fn comparisons_work_against_literals_and_other_facts() {
        let pack = pack_from(json!([
            {"@type": "Rule", "id": "r-small",
             "when": [{"subject": "invoice", "predicate": "amount", "cmp": "lt",
                       "valueNum": 20000}],
             "then": [{"op": "derive", "fact": {
                 "@type": "FactTemplate", "id": "d-small", "subject": "invoice",
                 "predicate": "belowLimit", "valueBool": true}}]},
            {"@type": "Rule", "id": "r-above",
             "when": [{"subject": "invoice", "predicate": "amount", "cmp": "gt",
                       "compareToSubject": "limit", "compareToPredicate": "value",
                       "valueField": "valueNum"}],
             "then": [{"op": "derive", "fact": {
                 "@type": "FactTemplate", "id": "d-above", "subject": "invoice",
                 "predicate": "aboveLimit", "valueBool": true}}]}
        ]));
        let mut state = state_from(json!([
            {"id": "f1", "subject": "invoice", "predicate": "amount",
             "valueNum": 18500, "confidence": 1.0},
            {"id": "f2", "subject": "limit", "predicate": "value",
             "valueNum": 20000, "confidence": 1.0}
        ]));
        let result = run_phase(&pack, &mut state, "case", "1");
        assert!(result.derived.contains(&"d-small".to_string()));
        assert!(!result.derived.contains(&"d-above".to_string()));
    }

    #[test]
    fn raise_only_rules_count_as_fired_when_their_conditions_match() {
        let pack = pack_from(json!([{
            "@type": "Rule", "id": "r-open",
            "when": [{"subject": "matter", "predicate": "intake", "valueBool": true}],
            "then": [{"op": "raise", "hypotheses": ["H1"]}]
        }]));
        let mut state = state_from(json!([
            {"id": "f1", "subject": "matter", "predicate": "intake", "valueBool": true,
             "confidence": 1.0}
        ]));
        run_phase(&pack, &mut state, "case", "1");
        let diagnosis = diagnose(&pack, &state);
        assert!(diagnosis[0].fired, "{diagnosis:?}");
        assert_eq!(diagnosis[0].conditions[0].matched, 1);
    }

    #[test]
    fn unknown_cmp_operators_are_schema_errors() {
        let pack = json!([{
            "@type": "Rule", "id": "r",
            "when": [{"subject": "a", "predicate": "p", "cmp": "<=",
                      "compareToSubject": "b", "compareToPredicate": "q"}],
            "then": []
        }]);
        let error =
            Pack::from_docs(&serde_json::from_value::<Vec<Value>>(pack).unwrap()).unwrap_err();
        assert!(error.contains("unknown cmp operator"), "{error}");
    }

    #[test]
    fn existence_conditions_bind_any_value() {
        let cond: Condition = serde_json::from_value(json!({
            "subject": "claim", "predicate": "claimId", "var": "c"
        }))
        .unwrap();
        let state = state_from(json!([
            {"id": "f1", "subject": "claim", "predicate": "claimId",
             "valueString": "CL-1", "confidence": 1.0}
        ]));
        assert!(exists(&state.facts, &cond));
    }
}
