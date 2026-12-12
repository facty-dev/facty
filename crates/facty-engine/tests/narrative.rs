//! The human surface of a run: a narrative in causal order, and a question
//! list that shrinks as evidence arrives.
//!
//! Both are pure functions of (pack, state), so the tests assert ordering and
//! prose rather than a render function's formatting choices — and the same
//! artifacts produce the same words on every run.

use facty_engine::{Pack, State, narrative, run_phase};
use facty_model::Fact;
use serde_json::json;

fn fact(id: &str, subject: &str, predicate: &str, value: &str) -> Fact {
    serde_json::from_value(json!({
        "id": id,
        "type": "Fact",
        "subject": subject,
        "predicate": predicate,
        "valueString": value,
    }))
    .expect("fact")
}

fn state_with(facts: Vec<Fact>) -> State {
    let mut state = State::new();
    state.insert_facts(facts);
    state
}

/// Evidence → `overdue` → `escalate`, with both rules carrying prose.
fn chain_pack() -> Pack {
    let docs = json!([
        {
            "@type": "Rule",
            "id": "r1",
            "label": "The invoice is overdue.",
            "because": "the due date has passed and the balance is still open",
            "when": [
                {"@type": "Condition", "subject": "invoice:1042", "predicate": "dueDate", "var": "d"}
            ],
            "then": [
                {"@type": "Action", "op": "derive", "fact": {
                    "@type": "FactTemplate", "id": "d1",
                    "subject": "invoice:1042", "predicate": "overdue"
                }}
            ]
        },
        {
            "@type": "Rule",
            "id": "r2",
            "label": "The invoice is escalated for collection.",
            "when": [
                {"@type": "Condition", "subject": "invoice:1042", "predicate": "overdue", "var": "o"}
            ],
            "then": [
                {"@type": "Action", "op": "derive", "fact": {
                    "@type": "FactTemplate", "id": "d2",
                    "subject": "invoice:1042", "predicate": "escalated"
                }}
            ]
        }
    ]);
    Pack::from_docs(docs.as_array().unwrap()).expect("pack")
}

#[test]
fn the_narrative_lists_a_premise_before_the_conclusion_that_rests_on_it() {
    let pack = chain_pack();
    let mut state = state_with(vec![fact("f1", "invoice:1042", "dueDate", "2026-11-01")]);
    run_phase(&pack, &mut state, "invoice-1042", "1");

    let lines = narrative(&pack, &state);
    let rules: Vec<&str> = lines.iter().map(|line| line.rule.as_str()).collect();
    assert_eq!(rules, ["r1", "r2"], "causal order, not map order");

    assert_eq!(lines[0].statement, "The invoice is overdue.");
    assert_eq!(
        lines[0].because.as_deref(),
        Some("the due date has passed and the balance is still open")
    );
    assert_eq!(
        lines[0].premises,
        ["invoice:1042 dueDate 2026-11-01"],
        "a premise reads as subject, predicate, value"
    );

    // A rule with no prose still says something a person can follow.
    assert_eq!(
        lines[1].statement,
        "The invoice is escalated for collection."
    );
    assert_eq!(lines[1].premises, ["invoice:1042 overdue"]);
}

#[test]
fn the_narrative_is_identical_across_runs() {
    let pack = chain_pack();
    let mut runs = Vec::new();
    for _ in 0..2 {
        let mut state = state_with(vec![fact("f1", "invoice:1042", "dueDate", "2026-11-01")]);
        run_phase(&pack, &mut state, "invoice-1042", "1");
        runs.push(serde_json::to_string(&narrative(&pack, &state)).expect("json"));
    }
    assert_eq!(runs[0], runs[1]);
}

/// A rule with no conditions always fires, which is how a pack opens its
/// questionnaire: the rule raises the question, the slot decides when it closes.
fn question_pack() -> Pack {
    let docs = json!([
        {
            "@type": "Rule",
            "id": "ask",
            "when": [],
            "then": [
                {"@type": "Action", "op": "open", "question": {
                    "@type": "Question", "id": "q-notice", "text": "When was the notice sent?",
                    "slot": "noticeDate", "mandatory": true,
                    "discriminates": ["h-timely", "h-late"]
                }}
            ]
        },
        {"@type": "Hypothesis", "id": "h-timely", "statement": "the notice was timely", "status": "open"},
        {"@type": "Hypothesis", "id": "h-late", "statement": "the notice was late", "status": "open"}
    ]);
    Pack::from_docs(docs.as_array().unwrap()).expect("pack")
}

#[test]
fn a_question_is_outstanding_until_its_slot_is_filled() {
    let pack = question_pack();

    let mut open = state_with(vec![]);
    let run = run_phase(&pack, &mut open, "c", "1");
    assert_eq!(run.verdict.questions, ["q-notice"], "asked while empty");

    let mut answered = state_with(vec![fact("f2", "notice:1", "noticeDate", "2026-11-12")]);
    let run = run_phase(&pack, &mut answered, "c", "1");
    assert!(
        run.verdict.questions.is_empty(),
        "a filled slot retires the question: {:?}",
        run.verdict.questions
    );
    assert_eq!(
        answered.open_questions["q-notice"].status.as_deref(),
        Some("answered")
    );
}

#[test]
fn a_question_goes_moot_when_every_hypothesis_it_split_is_gone() {
    let docs = json!([
        {
            "@type": "Rule",
            "id": "ask",
            "when": [],
            "then": [
                {"@type": "Action", "op": "open", "question": {
                    "@type": "Question", "id": "q-notice", "text": "When was the notice sent?",
                    "slot": "noticeDate", "mandatory": false,
                    "discriminates": ["h-timely"]
                }}
            ]
        },
        {"@type": "Hypothesis", "id": "h-timely", "statement": "the notice was timely", "status": "open"},
        {"@type": "Constraint", "id": "c1", "type": "eliminate", "hypothesis": "h-timely",
         "when": [{"@type": "Condition", "subject": "case:1", "predicate": "lateFiling", "var": "l"}],
         "reason": "the filing is already late"}
    ]);
    let pack = Pack::from_docs(docs.as_array().unwrap()).expect("pack");

    let mut state = state_with(vec![fact("f3", "case:1", "lateFiling", "yes")]);
    let run = run_phase(&pack, &mut state, "c", "1");
    assert_eq!(
        state.open_questions["q-notice"].status.as_deref(),
        Some("moot"),
        "nothing left to split"
    );
    assert!(run.verdict.questions.is_empty());
}
