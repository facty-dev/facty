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
//! many solutions, one to try; many slices, one to run first. That is the same
//! divergence and convergence the slice ladder names, one level up.

use std::collections::{BTreeMap, BTreeSet};
use std::path::{Path, PathBuf};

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
/// Order matters only for ties; the dependency is what decides. `problem`, `solution`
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
        stage: "solutions",
        slot: "solution",
        asks: "What could you do about it?",
        why: "More than one, so the first idea is not the only one. A solution says what you would do and what you expect it to change.",
        requires: &["chosen.problem"],
    },
    Question {
        stage: "pick-solution",
        slot: "chosen.solution",
        asks: "Which solution will you try?",
        why: "The one you would defend in a review: cheap enough to run, and wrong in a way you would notice.",
        requires: &["solution"],
    },
    Question {
        stage: "slices",
        slot: "slice.statement",
        asks: "What would you test first?",
        why: "The smallest thing a person can walk through and judge.",
        requires: &["chosen.solution"],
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
        known.push("solution");
    }
    if !tree.slices.is_empty() {
        known.push("chosen.solution");
        known.push("slice.statement");
    }
    if tree
        .slices
        .iter()
        .any(|slice| !slice.pass_signal.source.trim().is_empty())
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
    /// State the tree: outcome, problems, solutions, slices.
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
    // What the document does not know yet. Asked after the shape above, because
    // these questions are about exceptions to it, and answered into the record
    // until the exemption can be written whole.
    Question {
        stage: "extend",
        slot: "extension.exemption.claim",
        asks: "Which change does this repository let through that the general rule would stop?",
        why: "An exemption is a condition the gate stops blocking on, so it is stated by a person and named in the trace. Answer `none` when there is nothing to add.",
        requires: &[],
    },
    Question {
        stage: "extend",
        slot: "extension.exemption.scope",
        asks: "Which changed paths does that condition cover?",
        why: "An exemption with no scope explains no change. The paths are what the gate matches a changeset against.",
        requires: &["extension.exemption.claim"],
    },
    Question {
        stage: "extend",
        slot: "extension.exemption.source",
        asks: "Which pull request or commit shows it in use?",
        why: "The trace names where an exemption was seen. Answer `none` when nothing shows it yet, and the exemption is written without one.",
        requires: &["extension.exemption.scope"],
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
    // The document cannot close a question about what it lacks. `onto.exemptions`
    // is read by the gate, never by this table: "no exemption" and "never asked"
    // are the same state in the document, which is what the record is for.
    let _ = &onto.exemptions;
    known
}

/// What one person answered that the document does not carry.
///
/// Some questions have no field to land in. "Which change does this repository
/// let through that the rule would stop?" is answered by an exemption or by
/// *none*, and the document cannot tell `none` from *not asked* — an empty list
/// is what both look like. This record keeps such an answer, so an interview can
/// close a slot without inventing a field for it, and a `none` is a decision a
/// later reader can see rather than an absence.
///
/// The file is `.facty/interviews/<kind>.json`, beside the artifacts it is
/// about. It holds answers only: an answer that belongs in the document is
/// written there by the surface that collected it, and cleared from here.
#[derive(Debug, Clone, PartialEq, serde::Serialize, serde::Deserialize)]
pub struct Answers {
    #[serde(rename = "@type", default = "answers_type")]
    pub doc_type: String,
    #[serde(default)]
    pub kind: String,
    /// The answers a person gave, by slot.
    #[serde(default)]
    pub said: BTreeMap<String, String>,
    /// The slots a person closed with `none`: asked, and there is nothing to say.
    #[serde(default)]
    pub none: BTreeSet<String>,
}

fn answers_type() -> String {
    "InterviewAnswers".into()
}

impl Default for Answers {
    fn default() -> Answers {
        Answers {
            doc_type: answers_type(),
            kind: String::new(),
            said: BTreeMap::new(),
            none: BTreeSet::new(),
        }
    }
}

impl Answers {
    /// An empty record for one interview.
    pub fn of(kind: &str) -> Answers {
        Answers {
            kind: kind.to_string(),
            ..Answers::default()
        }
    }

    /// Where the record lives: `.facty/interviews/<kind>.json`.
    pub fn path(root: &Path, kind: &str) -> PathBuf {
        root.join(".facty/interviews").join(format!("{kind}.json"))
    }

    /// The record, or an empty one. A record that will not parse is an error
    /// rather than an empty start: it holds answers somebody gave.
    pub fn load(root: &Path, kind: &str) -> Result<Answers, String> {
        let path = Answers::path(root, kind);
        match std::fs::read_to_string(&path) {
            Ok(text) => serde_json::from_str(&text)
                .map_err(|e| format!("{} is not an interview record: {e}", path.display())),
            Err(error) if error.kind() == std::io::ErrorKind::NotFound => Ok(Answers::of(kind)),
            Err(error) => Err(format!("{} is not readable: {error}", path.display())),
        }
    }

    pub fn save(&self, root: &Path) -> Result<(), String> {
        let path = Answers::path(root, &self.kind);
        if let Some(dir) = path.parent() {
            std::fs::create_dir_all(dir)
                .map_err(|e| format!("{} is not writable: {e}", dir.display()))?;
        }
        let text = serde_json::to_string_pretty(self).map_err(|e| e.to_string())?;
        std::fs::write(&path, format!("{text}\n"))
            .map_err(|e| format!("{} is not writable: {e}", path.display()))
    }

    /// Whether this slot is closed: answered here, or answered with `none`.
    pub fn states(&self, slot: &str) -> bool {
        self.said.contains_key(slot) || self.none.contains(slot)
    }

    pub fn said(&self, slot: &str) -> Option<&str> {
        self.said.get(slot).map(String::as_str)
    }

    pub fn set(&mut self, slot: &str, answer: &str) {
        self.none.remove(slot);
        self.said.insert(slot.to_string(), answer.to_string());
    }

    pub fn set_none(&mut self, slot: &str) {
        self.said.remove(slot);
        self.none.insert(slot.to_string());
    }

    pub fn clear(&mut self, slots: &[&str]) {
        for slot in slots {
            self.said.remove(*slot);
            self.none.remove(*slot);
        }
    }
}

/// Which ontology slots are closed: what the document states, plus what the
/// record holds.
pub fn known_ontology_with(onto: &Ontology, answers: &Answers) -> Vec<&'static str> {
    let mut known = known_ontology(onto);
    for question in ONTOLOGY_QUESTIONS {
        if answers.states(question.slot) {
            known.push(question.slot);
        }
    }
    known
}

/// The next question the tree asks, for any surface holding a loaded tree.
pub fn next_ost(tree: &OstTree) -> Option<Question> {
    first_unanswered(QUESTIONS, &known(tree))
}

/// The next question the ontology asks: what the document states, and what the
/// person already answered.
pub fn next_ontology(ontology: &Ontology, answers: &Answers) -> Option<Question> {
    first_unanswered(ONTOLOGY_QUESTIONS, &known_ontology_with(ontology, answers))
}
