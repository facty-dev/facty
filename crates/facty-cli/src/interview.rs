//! The OST interview: a spiral through outcome, problems, bets and slices.
//!
//! Most people who are asked to write an opportunity solution tree have never
//! heard of one, and a blank form is the worst possible help. This asks the
//! questions a good discovery interview asks, in the order the thinking goes —
//! widen, then choose, at each layer — and writes the tree as it goes, so an
//! interview that stops halfway leaves a valid tree rather than a transcript.
//!
//! Diverge then converge, three times: many problems, one worth working on;
//! many bets, one to try; many slices, one to run first. That is the same
//! divergence/convergence the slice ladder names, one level up.

use std::io::{BufRead, Write};
use std::path::Path;

use facty_model::ost::{OpportunityStatus, OstTree, PassSignal};
use facty_store::strategy::StrategyStore;

/// One question at a time, in the words a person answers in.
struct Ask<'a> {
    input: std::io::StdinLock<'a>,
    out: std::io::Stdout,
}

impl<'a> Ask<'a> {
    fn new(input: std::io::StdinLock<'a>) -> Self {
        Ask {
            input,
            out: std::io::stdout(),
        }
    }

    fn say(&mut self, line: &str) {
        let _ = writeln!(self.out, "{line}");
        let _ = self.out.flush();
    }

    /// An answer, or nothing at the end of input. A blank answer is nothing:
    /// at a diverge step that ends the list, at a converge step it repeats the
    /// question rather than guessing.
    fn line(&mut self) -> Option<String> {
        let mut buffer = String::new();
        match self.input.read_line(&mut buffer) {
            Ok(0) => None,
            Ok(_) => {
                let said = buffer.trim().to_string();
                (!said.is_empty()).then_some(said)
            }
            Err(_) => None,
        }
    }

    fn needed(&mut self, question: &str) -> Option<String> {
        self.say(question);
        self.line()
    }

    fn pick(&mut self, choices: &[(String, String)]) -> Option<usize> {
        for (index, (id, statement)) in choices.iter().enumerate() {
            self.say(&format!("  {}. {}  {}", index + 1, id, statement));
        }
        loop {
            self.say("Which one, by number?");
            let said = self.line()?;
            if let Ok(number) = said.parse::<usize>()
                && number >= 1
                && number <= choices.len()
            {
                return Some(number - 1);
            }
            self.say("That number is not one of the choices.");
        }
    }
}

/// Conduct the interview, writing each layer as it is settled.
pub fn run(root: &Path) -> Result<String, String> {
    let store = StrategyStore::open(root);
    let existing = store.load().map_err(|e| e.to_string())?.unwrap_or_default();
    let stdin = std::io::stdin();
    let mut ask = Ask::new(stdin.lock());

    ask.say("This asks the questions a discovery interview asks, and writes the tree as you go.");
    ask.say("At any list, leave the answer empty when you are done adding.");

    // Layer 0: the outcome. One per tree, so an existing one stands.
    if existing.goal.statement.trim().is_empty() {
        let statement = ask
            .needed("In one sentence, what outcome does this project serve?")
            .ok_or("the interview stopped before it had an outcome")?;
        let measure = ask.line();
        let horizon = ask.line();
        store
            .edit(|tree| tree.set_goal(&statement, measure, horizon))
            .map_err(|e| e.to_string())?;
        ask.say("Stated the outcome.");
    } else {
        ask.say(&format!("The outcome stands: {}", existing.goal.statement));
    }

    // Layer 1, diverge: every problem in the way, in the words of whoever has it.
    ask.say("");
    ask.say("Now the problems in the way — one per line, in the words of whoever has them.");
    let mut problems: Vec<(String, String)> = Vec::new();
    loop {
        ask.say("What is in the way? (empty to stop)");
        let Some(statement) = ask.line() else { break };
        let id = store
            .edit(|tree| tree.add_opportunity(&statement, None, OpportunityStatus::Unproven))
            .map_err(|e| e.to_string())?;
        ask.say(&format!("  {id}"));
        problems.push((id, statement));
    }
    if problems.is_empty() {
        // Nothing new: work with the problems already in the tree.
        problems = existing
            .opportunities
            .iter()
            .map(|opportunity| (opportunity.id.clone(), opportunity.statement.clone()))
            .collect();
    }
    if problems.is_empty() {
        return Err("a tree needs at least one problem before it can bet on one".into());
    }

    // Layer 1, converge: one problem is worth working on now.
    let chosen = ask
        .pick(&problems)
        .ok_or("the interview stopped before a problem was chosen")?;
    let (problem_id, problem_statement) = problems[chosen].clone();
    ask.say(&format!("Working on {problem_id}: {problem_statement}"));

    // Layer 2, diverge then converge: the bets, and the one to try.
    ask.say("");
    ask.say(
        "Now the bets: what could you do about it? More than one, so the first is not the only.",
    );
    let mut bets: Vec<(String, String)> = Vec::new();
    loop {
        ask.say("What could you do? (empty to stop)");
        let Some(statement) = ask.line() else { break };
        ask.say("What does it bet will change? (empty for none)");
        let bet = ask.line();
        let id = store
            .edit(|tree| tree.add_solution(&problem_id, &statement, bet))
            .map_err(|e| e.to_string())?;
        ask.say(&format!("  {id}"));
        bets.push((id, statement));
    }
    if bets.is_empty() {
        return Err("a problem with no bet is a wish; add at least one".into());
    }
    let chosen = ask
        .pick(&bets)
        .ok_or("the interview stopped before a bet was chosen")?;
    let (solution_id, solution_statement) = bets[chosen].clone();
    ask.say(&format!("Trying {solution_id}: {solution_statement}"));

    // Layer 3: the slices, each with the signal that can fail it.
    ask.say("");
    ask.say("Now the slices: the smallest thing a person can walk through and judge.");
    let mut slices = 0;
    loop {
        ask.say("What would you test first? (empty to stop)");
        let Some(statement) = ask.line() else { break };
        let journey = ask.line();
        let measure = ask
            .needed("What is being measured?")
            .ok_or("the interview stopped before the slice had a measure")?;
        let threshold = ask
            .needed("Passes when? (as in `at most 0`, `at least 0.8`)")
            .ok_or("the interview stopped before the slice had a threshold")?;
        let source = ask
            .needed("Where is that read from? (`reviews:blocked` or `json:report.json#/misses`)")
            .ok_or("the interview stopped before the slice had a source")?;
        let signal = PassSignal {
            measure,
            threshold: OstTree::parse_threshold(&threshold)?,
            source,
        };
        let id = store
            .edit(|tree| tree.add_experiment(&solution_id, &statement, journey, signal))
            .map_err(|e| e.to_string())?;
        ask.say(&format!("  {id}"));
        slices += 1;
    }

    Ok(format!(
        "The tree is stated: {problem_id}, {solution_id}, and {slices} slice(s). `facty strategy tree` reads it back."
    ))
}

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
pub fn known(tree: &facty_model::ost::OstTree) -> Vec<&'static str> {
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

/// The first question whose prerequisites are answered and whose slot is empty.
///
/// Forward chaining over slots: one pass in table order is enough because a
/// question may only depend on slots that sit above it. The interview is over
/// when no question qualifies, which is what "the goal is satisfied" means here.
pub fn first_unanswered(tree: &facty_model::ost::OstTree) -> Option<Question> {
    let answered = known(tree);
    QUESTIONS
        .iter()
        .find(|question| {
            !answered.contains(&question.slot)
                && question
                    .requires
                    .iter()
                    .all(|required| answered.contains(required))
        })
        .copied()
}

/// The next thing to ask, as one line of JSON, for a harness to conduct the
/// interview with.
///
/// The command is deterministic and read-only: it says which layer is unstated
/// and what exists, and the person supplies the words. A model may ask the
/// question and hand the answer to the create operation that fits; it never
/// decides what the answer is.
pub fn next(root: &Path) -> Result<String, String> {
    let tree = StrategyStore::open(root)
        .load()
        .map_err(|e| e.to_string())?
        .unwrap_or_default();
    let Some(question) = first_unanswered(&tree) else {
        return serde_json::to_string_pretty(&serde_json::json!({
            "@type": "InterviewQuestion",
            "stage": "done",
            "question": "Every slot the tree needs is answered: read it back with `facty strategy tree`.",
            "slots": known(&tree),
        }))
        .map_err(|e| e.to_string());
    };
    let mut said = serde_json::json!({
        "@type": "InterviewQuestion",
        "kind": "ost",
        "header": question.stage,
        "stage": question.stage,
        "slot": question.slot,
        "question": question.asks,
        // What a session's question tool shows under the prompt: the reason,
        // and what the artifact already states.
        "context": format!("{} Already answered: {}.", question.why, known(&tree).join(", ")),
        "why": question.why,
        "answered": known(&tree),
    });
    // A choice is a list of options, so the question tool can offer them as
    // options rather than asking a person to type an id from memory.
    if question.slot == "chosen.problem" {
        let options: Vec<serde_json::Value> = tree
            .opportunities
            .iter()
            .map(|opportunity| {
                serde_json::json!({
                    "label": opportunity.statement,
                    "description": opportunity.id,
                    "recommended": false,
                    "recommended_unset": true,
                })
            })
            .collect();
        said["options"] = serde_json::Value::Array(options);
    }
    if question.slot == "chosen.bet" {
        let options: Vec<serde_json::Value> = tree
            .solutions
            .iter()
            .map(|solution| {
                serde_json::json!({
                    "label": solution.statement,
                    "description": solution.id,
                })
            })
            .collect();
        said["options"] = serde_json::Value::Array(options);
    }
    // The two layers that repeat say which list they extend.
    if question.slot == "bet" {
        said["problem"] = serde_json::json!(tree.opportunities.first().map(|o| o.id.clone()));
    }
    if question.slot == "slice.statement" {
        said["solution"] = serde_json::json!(tree.solutions.last().map(|s| s.id.clone()));
    }
    serde_json::to_string_pretty(&said).map_err(|e| e.to_string())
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
pub fn known_ontology(onto: &facty_gate::Ontology) -> Vec<&'static str> {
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

/// Read the ontology a checkout is judged by, for the ontology interview.
pub fn ontology_of(root: &Path) -> Result<facty_gate::Ontology, String> {
    let path = root.join(".facty/ontology.json");
    let text = std::fs::read_to_string(&path).map_err(|e| {
        format!(
            "{} is not readable: {e}. Run `facty adopt` first.",
            path.display()
        )
    })?;
    serde_json::from_str(&text).map_err(|e| format!("{} is not an ontology: {e}", path.display()))
}

/// The first unstated slot of one interview.
pub fn first_unasked(kind: Kind, root: &Path) -> Result<Option<Question>, String> {
    let (table, answered): (&[Question], Vec<&'static str>) = match kind {
        Kind::Ost => {
            let tree = StrategyStore::open(root)
                .load()
                .map_err(|e| e.to_string())?
                .unwrap_or_default();
            let answered = known(&tree);
            (QUESTIONS, answered)
        }
        Kind::Ontology => {
            let onto = ontology_of(root)?;
            let answered = known_ontology(&onto);
            (ONTOLOGY_QUESTIONS, answered)
        }
    };
    Ok(table
        .iter()
        .find(|question| {
            !answered.contains(&question.slot)
                && question
                    .requires
                    .iter()
                    .all(|required| answered.contains(required))
        })
        .copied())
}

/// The next question of one interview, as JSON for a harness.
pub fn next_of(kind: Kind, root: &Path) -> Result<String, String> {
    // The tree's feed carries options for the two choices, so it has one
    // builder rather than two that could drift.
    if kind == Kind::Ost {
        return next(root);
    }
    let Some(question) = first_unasked(kind, root)? else {
        return serde_json::to_string_pretty(&serde_json::json!({
            "@type": "InterviewQuestion",
            "kind": kind.name(),
            "stage": "done",
            "question": "Every slot this interview asks for is answered.",
        }))
        .map_err(|e| e.to_string());
    };
    serde_json::to_string_pretty(&serde_json::json!({
        "@type": "InterviewQuestion",
        "kind": kind.name(),
        "stage": question.stage,
        "slot": question.slot,
        "question": question.asks,
        "why": question.why,
    }))
    .map_err(|e| e.to_string())
}
