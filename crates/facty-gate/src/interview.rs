//! The interviews, as slots rather than scripts.
//!
//! Most people who are asked to write an opportunity solution tree have never
//! heard of one, and a blank form is the worst possible help. This holds the
//! questions each interview asks and decides which one is next — the same chain
//! the CLI conducts at a terminal, the dashboard renders as screens and a
//! harness asks through a session's question tool.
//!
//! The table is a vocabulary; the chain is symbolic (AGENTS.md rule 13). One
//! fact says which slots the artifact states and which are open, one rule per
//! question says that an open slot whose prerequisites are answered raises that
//! question, and the engine decides. Adding a question is adding a row, and a
//! question that branches on an answer is a condition rather than an `if`.
//!
//! Diverge then converge, three times: many problems, one worth working on;
//! many bets, one to try; many slices, one to run first. That is the same
//! divergence and convergence the slice ladder names, one level up.

use facty_model::ost::OstTree;
use facty_model::{Action, Condition, Fact, Rule, Values};

use crate::Ontology;

/// One question in the interview: the slot it fills, what must be known first,
/// and why it is asked.
///
/// This is docassemble's shape, borrowed: a question is not a step in a script,
/// it is a dependency on a slot. The order is derived — ask the first question
/// whose prerequisites are answered and whose slot is still empty — so nothing
/// asks for something the tree already states, and a completed interview is a
/// set of slots rather than a finished form.
#[derive(Debug, Clone, Copy)]
pub struct Question {
    /// The stage, in the words the surfaces use.
    pub stage: &'static str,
    /// The slot the answer fills, as in `goal.measure`.
    pub slot: &'static str,
    /// What the question says.
    pub asks: &'static str,
    /// Why it is asked, for the person who wonders.
    pub why: &'static str,
    /// Slots that must already be answered.
    pub requires: &'static [&'static str],
}

/// The interview, as questions rather than a script.
///
/// Order matters only for ties; the dependency is what decides. `problem`, `bet`
/// and `slice` repeat until the person stops, which is why the table names a
/// slot rather than a count.
pub const QUESTIONS: &[Question] = &[
    Question {
        stage: "outcome",
        slot: "goal.statement",
        asks: "What outcome does this project serve, in one sentence?",
        why: "Everything else in the tree is there because it moves this.",
        requires: &[],
    },
    Question {
        stage: "outcome",
        slot: "goal.measure",
        asks: "How would you recognise that outcome?",
        why: "A goal with no measure cannot be missed, and an engine cannot say whether you got there.",
        requires: &["goal.statement"],
    },
    Question {
        stage: "problems",
        slot: "problem",
        asks: "What is in the way, in the words of whoever has it?",
        why: "A solution with no problem behind it is a feature nobody asked for. Name as many as you can; you choose one next.",
        requires: &["goal.statement"],
    },
    Question {
        stage: "pick-problem",
        slot: "chosen.problem",
        asks: "Which problem will you work on first?",
        why: "You cannot work on all of them at once. Pick the one that costs the most, or the one you can learn the most from.",
        requires: &["problem"],
    },
    Question {
        stage: "bets",
        slot: "bet",
        asks: "What could you do about it?",
        why: "More than one, so the first idea is not the only one. A bet says what you would do and what you expect it to change.",
        requires: &["chosen.problem"],
    },
    Question {
        stage: "pick-bet",
        slot: "chosen.bet",
        asks: "Which bet will you try?",
        why: "The one you would defend in a review: cheap enough to run, and wrong in a way you would notice.",
        requires: &["bet"],
    },
    Question {
        stage: "slices",
        slot: "slice.statement",
        asks: "What would you test first?",
        why: "The smallest thing a person can walk through and judge.",
        requires: &["chosen.bet"],
    },
    Question {
        stage: "slices",
        slot: "slice.signal",
        asks: "What would let that slice fail? Measure, threshold and where the value is read from.",
        why: "A slice whose signal cannot fail is a demo. `reviews:blocked` or `json:<path>#/<pointer>`.",
        requires: &["slice.statement"],
    },
];

/// The slots the tree already fills, by the same names the table uses.
pub fn known(tree: &OstTree) -> Vec<&'static str> {
    let mut known = Vec::new();
    if !tree.goal.statement.trim().is_empty() {
        known.push("goal.statement");
    }
    if tree
        .goal
        .measure
        .as_deref()
        .is_some_and(|measure| !measure.trim().is_empty())
    {
        known.push("goal.measure");
    }
    if !tree.opportunities.is_empty() {
        known.push("problem");
    }
    if !tree.solutions.is_empty() {
        known.push("chosen.problem");
        known.push("bet");
    }
    if !tree.experiments.is_empty() {
        known.push("chosen.bet");
        known.push("slice.statement");
    }
    if tree
        .experiments
        .iter()
        .any(|experiment| !experiment.pass_signal.source.trim().is_empty())
    {
        known.push("slice.signal");
    }
    known
}

/// The first question whose prerequisites are answered and whose slot is empty,
/// decided by the engine.
///
/// The table is a vocabulary; the chain is symbolic. One fact says which slots
/// the artifact states and which are open, and one rule per question says that
/// an open slot whose prerequisites are answered makes a question. The engine
/// forward-chains them and ranks what it opened, so the first question it
/// returns is the next one to ask. Nothing here scans: adding a question is
/// adding a row, and a question that branches on an answer is a condition.
pub fn first_unanswered(table: &[Question], answered: &[&'static str]) -> Option<Question> {
    let mut pack = facty_engine::Pack::default();
    let mut state = facty_engine::State::new();
    let mut facts = Vec::new();

    for slot in answered {
        facts.push(slot_fact(&format!("answered:{slot}")));
    }
    for (index, question) in table.iter().enumerate() {
        if answered.contains(&question.slot) {
            continue;
        }
        facts.push(slot_fact(&format!("open:{}", question.slot)));
        let mut when = vec![slot_condition(format!("open:{}", question.slot))];
        for required in question.requires {
            when.push(slot_condition(format!("answered:{required}")));
        }
        pack.rules.push(Rule {
            id: format!("ask-{}", question.slot.replace('.', "-")),
            version: None,
            pack: None,
            when,
            then: vec![Action {
                op: "open".into(),
                fact: None,
                hypotheses: Vec::new(),
                question: Some(facty_model::Question {
                    id: question.slot.to_string(),
                    text: question.asks.to_string(),
                    slot: question.slot.to_string(),
                    mandatory: true,
                    // Lower is asked first, and the table's order is the order.
                    priority: Some(index as u32),
                    status: None,
                    raised_by: None,
                    discriminates: Vec::new(),
                }),
            }],
            label: None,
            because: Some(question.why.to_string()),
        });
    }

    state.insert_facts(facts);
    let run = facty_engine::run_phase(&pack, &mut state, "interview", "ask");
    run.questions
        .first()
        .and_then(|asked| table.iter().find(|question| question.slot == asked.slot))
        .copied()
}

/// One `slot` fact: `<open|answered>:<slot>` under the subject the interview
/// asks about.
fn slot_fact(value: &str) -> Fact {
    Fact {
        id: value.to_string(),
        kind: None,
        subject: "artifact".into(),
        predicate: "slot".into(),
        values: Values {
            value_string: Some(value.to_string()),
            value_bool: None,
            value_num: None,
        },
        confidence: None,
        source: None,
        observed_at: None,
    }
}

fn slot_condition(value: String) -> Condition {
    Condition {
        subject: "artifact".into(),
        predicate: "slot".into(),
        values: Values {
            value_string: Some(value),
            value_bool: None,
            value_num: None,
        },
        var: None,
        cmp: None,
        compare_to_subject: None,
        compare_to_predicate: None,
        value_field: None,
    }
}

/// The interviews a harness may run. Each is a table of slots over a different
/// source: the tree, the ontology, a review, a slice. The chain is the same.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Kind {
    /// State the tree: outcome, problems, bets, slices.
    Ost,
    /// State the shape of a repository: source, tests, runner, assertions, what is exempt.
    Ontology,
}

impl Kind {
    pub fn parse(name: &str) -> Option<Kind> {
        match name.trim().to_ascii_lowercase().as_str() {
            "ost" | "tree" | "strategy" => Some(Kind::Ost),
            "ontology" | "shape" => Some(Kind::Ontology),
            _ => None,
        }
    }

    pub fn name(self) -> &'static str {
        match self {
            Kind::Ost => "ost",
            Kind::Ontology => "ontology",
        }
    }
}

/// The ontology interview: the claims a document needs before it can judge
/// anything. Induction fills most of them; this asks the ones only a person can
/// state, and names what an unstated slot costs.
pub const ONTOLOGY_QUESTIONS: &[Question] = &[
    Question {
        stage: "source",
        slot: "source.paths",
        asks: "Which paths hold the code?",
        why: "A change outside every source claim is never judged for coverage, and one inside it is.",
        requires: &[],
    },
    Question {
        stage: "source",
        slot: "source.language",
        asks: "What language is that code written in?",
        why: "The assertion spellings and the test runner are derived from it, and a wrong guess reads a real test as silence.",
        requires: &["source.paths"],
    },
    Question {
        stage: "tests",
        slot: "tests.paths",
        asks: "Where do the tests live?",
        why: "Coverage is decided by the tests a change touches; a test tree nobody names is a test nobody counts.",
        requires: &["source.paths"],
    },
    Question {
        stage: "tests",
        slot: "tests.runner",
        asks: "What command runs them?",
        why: "The loop's own check runs the repository's command, not one of ours.",
        requires: &["tests.paths"],
    },
    Question {
        stage: "tests",
        slot: "tests.assertions",
        asks: "What does an assertion look like in this repository?",
        why: "A test with no spelling the document knows reads as hollow, which is the most expensive false block there is.",
        requires: &["tests.paths"],
    },
];

/// Which ontology slots the document already fills.
pub fn known_ontology(onto: &Ontology) -> Vec<&'static str> {
    let mut known = Vec::new();
    if !onto.source.path_pattern.trim().is_empty() {
        known.push("source.paths");
    }
    if !onto.source.language.trim().is_empty() {
        known.push("source.language");
    }
    if !onto.tests.path_pattern.trim().is_empty() {
        known.push("tests.paths");
    }
    if !onto.tests.framework.trim().is_empty() {
        known.push("tests.runner");
    }
    if !onto
        .tests
        .assertion_tokens
        .iter()
        .all(|token| token.trim().is_empty())
    {
        known.push("tests.assertions");
    }
    // Exemptions are not a slot here on purpose: a repository may have none,
    // and "none" is indistinguishable from "not asked" in the document. The
    // proposal flow (`facty ontology scope`, then an edit) is where an exemption
    // is stated, with the pull request that shows it in use.
    let _ = &onto.exemptions;
    known
}

/// The next question the tree asks, for any surface holding a loaded tree.
pub fn next_ost(tree: &OstTree) -> Option<Question> {
    first_unanswered(QUESTIONS, &known(tree))
}

/// The next question the ontology asks, for any surface holding a loaded
/// document.
pub fn next_ontology(ontology: &Ontology) -> Option<Question> {
    first_unanswered(ONTOLOGY_QUESTIONS, &known_ontology(ontology))
}
