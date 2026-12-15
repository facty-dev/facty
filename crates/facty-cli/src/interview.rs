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

pub use facty_gate::interview::{
    Answers, Kind, QUESTIONS, Question, first_unanswered, known, next_ontology, next_ost,
};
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

/// Which operation writes each slot of the tree's interview.
///
/// The tree's answers do not go through `--answer`: each is an operation under
/// `facty strategy` with its own validation, and intent enters from a person there
/// (`docs/INTERVIEWS.md`). So the feed says which operation a harness calls next, and
/// the refusal for `--answer` names the same thing. One table, two readers, so the
/// answer and the question cannot disagree about where an answer goes.
///
/// A `chosen.*` slot names the operation that expresses the choice: picking a problem is
/// not a write, it is the id the next bet is created against.
pub const ANSWER_WITH: &[(&str, &[&str])] = &[
    ("goal.statement", &["strategy", "goal-create"]),
    ("goal.measure", &["strategy", "goal-create"]),
    ("problem", &["strategy", "opportunity-create"]),
    ("chosen.problem", &["strategy", "solution-create"]),
    ("bet", &["strategy", "solution-create"]),
    ("chosen.bet", &["strategy", "experiment-create"]),
    ("slice.statement", &["strategy", "experiment-create"]),
    ("slice.signal", &["strategy", "experiment-create"]),
];

/// The operation that writes one slot, or `None` for a slot the table does not know.
pub fn writes(slot: &str) -> Option<&'static [&'static str]> {
    ANSWER_WITH
        .iter()
        .find(|(name, _)| *name == slot)
        .map(|(_, path)| *path)
}

/// The same fact as a sentence, for the one place a person hits it: `--answer` on a tree
/// slot. Naming the operation is the difference between a refusal and a dead end.
pub fn writes_sentence(slot: &str) -> String {
    match writes(slot) {
        Some(path) => format!(
            "`{slot}` is written by `facty {}`, which validates it on the way in. Run that, or read `facty interview --next` and follow the `answer_with` field it carries.",
            path.join(" ")
        ),
        None => format!("`{slot}` is not a slot this interview asks for."),
    }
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
    let answered = known(&tree);
    let Some(question) = first_unanswered(QUESTIONS, &answered) else {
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
    // Which operation writes the answer, so a harness needs no doc to conduct this.
    if let Some(path) = writes(question.slot) {
        said["answer_with"] = serde_json::json!({
            "operation": path.join(" "),
            "cli": format!("facty {}", path.join(" ")),
        });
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

/// Write the document a checkout is judged by.
fn write_ontology(root: &Path, onto: &facty_gate::Ontology) -> Result<(), String> {
    let dir = root.join(".facty");
    std::fs::create_dir_all(&dir).map_err(|e| format!("{} is not writable: {e}", dir.display()))?;
    let text = serde_json::to_string_pretty(onto).map_err(|e| e.to_string())?;
    let path = dir.join("ontology.json");
    std::fs::write(&path, format!("{text}\n"))
        .map_err(|e| format!("{} is not writable: {e}", path.display()))
}

/// The ontology, or the empty document when the checkout has not adopted one.
///
/// The empty document is read from `{}` rather than built by `Default` so the
/// serde defaults apply: a document with no version is not a version-one
/// document, it is a document that cannot say what it is.
fn ontology_to_extend(root: &Path) -> Result<facty_gate::Ontology, String> {
    let path = root.join(".facty/ontology.json");
    match std::fs::read_to_string(&path) {
        Ok(text) => serde_json::from_str(&text)
            .map_err(|e| format!("{} is not an ontology: {e}", path.display())),
        Err(error) if error.kind() == std::io::ErrorKind::NotFound => {
            facty_gate::Ontology::from_json("{}").map_err(|e| e.to_string())
        }
        Err(error) => Err(format!("{} is not readable: {error}", path.display())),
    }
}

/// A list typed as one answer: commas or spaces, with `{a,b}` kept whole.
///
/// A brace set is one glob that matches either alternative. Splitting inside it
/// would turn one claim into two patterns that each match less.
fn split_paths(said: &str) -> Vec<String> {
    let mut out = Vec::new();
    let mut current = String::new();
    let mut depth = 0usize;
    for character in said.chars() {
        match character {
            '{' => {
                depth += 1;
                current.push(character);
            }
            '}' => {
                depth = depth.saturating_sub(1);
                current.push(character);
            }
            ',' | ' ' | '\t' if depth == 0 => {
                if !current.trim().is_empty() {
                    out.push(current.trim().to_string());
                }
                current.clear();
            }
            _ => current.push(character),
        }
    }
    if !current.trim().is_empty() {
        out.push(current.trim().to_string());
    }
    out
}

/// The three slots one exemption is stated in, in the order they are asked.
const EXEMPTION: [&str; 3] = [
    "extension.exemption.claim",
    "extension.exemption.scope",
    "extension.exemption.source",
];

/// Hand one answer to the interview that asked for it.
///
/// The shape slots write the document. The exemption slots have nowhere to land
/// until the exemption is whole, so they accumulate in the record, and the
/// exemption is written — with the record cleared — when the last one arrives.
pub fn answer_ontology(root: &Path, slot: &str, value: &str) -> Result<String, String> {
    let value = value.trim();
    if EXEMPTION.contains(&slot) {
        let mut answers = Answers::load(root, Kind::Ontology.name())?;
        return hold_exemption(root, &mut answers, slot, value);
    }
    answer_shape(root, slot, value)
}

/// The shape of the repository: the five slots the gate reads a changeset
/// against. Each lands in the document, and `problems()` says if it contradicts
/// something already stated.
fn answer_shape(root: &Path, slot: &str, value: &str) -> Result<String, String> {
    let mut onto = ontology_to_extend(root)?;
    match slot {
        "source.paths" => onto.source.path_pattern = value.to_string(),
        "source.language" => onto.source.language = value.to_string(),
        "tests.paths" => onto.tests.path_pattern = value.to_string(),
        "tests.runner" => onto.tests.framework = value.to_string(),
        "tests.assertions" => onto.tests.assertion_tokens = split_paths(value),
        other => {
            return Err(format!(
                "`{other}` is not a slot this interview writes. The tree's answers go through `facty strategy`, and the ontology's through `facty interview --kind ontology`."
            ));
        }
    }
    write_ontology(root, &onto)?;
    Ok(format!("Recorded `{slot}` in `.facty/ontology.json`."))
}

/// One of the three answers an exemption is stated in.
///
/// Two of them are held: a claim with no scope is not an exemption, and writing
/// half of one would put a claim in the document that explains nothing. When the
/// third arrives the exemption is written and the record cleared, which is what
/// makes the question come back — the interview keeps asking what the repository
/// lets through until the person says `none`.
fn hold_exemption(
    root: &Path,
    answers: &mut Answers,
    slot: &str,
    value: &str,
) -> Result<String, String> {
    let none = value.eq_ignore_ascii_case("none");
    if none && slot == EXEMPTION[0] {
        for wanted in EXEMPTION {
            answers.set_none(wanted);
        }
        answers.save(root)?;
        return Ok(
            "Recorded: this repository lets nothing through that the rule would stop.".into(),
        );
    }
    if none && slot == EXEMPTION[1] {
        return Err(
            "an exemption with no scope explains nothing: name the paths it covers, or answer `none` to the claim to say there is none"
                .into(),
        );
    }
    match (none, value.is_empty()) {
        (true, _) => answers.set_none(slot),
        (false, true) => {
            return Err(
                "an answer cannot be empty: say `none` when there is nothing to add".into(),
            );
        }
        (false, false) => {
            answers.set(slot, value);
            // A scope or a source after `none` means there is one after all: the
            // claim is open again, and the chain asks for it.
            if slot != EXEMPTION[0] {
                answers.none.remove(EXEMPTION[0]);
            }
        }
    }
    let missing: Vec<&str> = EXEMPTION
        .iter()
        .copied()
        .filter(|wanted| !answers.states(wanted))
        .collect();
    if !missing.is_empty() {
        answers.save(root)?;
        return Ok(format!("Recorded. Still to state: {}.", missing.join(", ")));
    }
    write_whole_exemption(root, answers)?;
    Ok("Wrote the exemption. Answer the question again if there is another, or `none`.".into())
}

/// The three answers are in: write the exemption, or refuse it with the reason
/// the document gives. The record is cleared only when the write succeeded.
fn write_whole_exemption(root: &Path, answers: &mut Answers) -> Result<(), String> {
    let exemption = facty_gate::Exemption {
        claim: answers.said(EXEMPTION[0]).unwrap_or_default().to_string(),
        scope: facty_gate::Scope {
            paths: split_paths(answers.said(EXEMPTION[1]).unwrap_or_default()),
        },
        source: answers.said(EXEMPTION[2]).unwrap_or_default().to_string(),
    };
    let mut onto = ontology_to_extend(root)?;
    onto.exemptions.push(exemption);
    let at = onto.exemptions.len() - 1;
    let refused = onto
        .problems()
        .into_iter()
        .find(|issue| issue.field == format!("exemptions[{at}]"));
    if let Some(issue) = refused {
        return Err(format!("that exemption was not written: {}", issue.detail));
    }
    write_ontology(root, &onto)?;
    answers.clear(&EXEMPTION);
    answers.save(root)
}

/// Conduct the ontology interview at a terminal: ask, write, ask again.
///
/// The order is the chain's, so a document that is already stated is not asked
/// about again, and a refused answer is asked again rather than dropped.
pub fn run_ontology(root: &Path) -> Result<String, String> {
    let stdin = std::io::stdin();
    let mut ask = Ask::new(stdin.lock());
    ask.say("This asks what the gate cannot observe: the shape of the repository, and what it lets through.");
    ask.say("Answer `none` where there is nothing to add.");
    loop {
        let Some(question) = first_unasked(Kind::Ontology, root)? else {
            return Ok(
                "Every slot this interview asks for is answered. `facty ontology drift` reports where the tree has moved since."
                    .to_string(),
            );
        };
        let Some(said) = ask.needed(question.asks) else {
            return Err("the interview stopped before every question was answered".into());
        };
        match answer_ontology(root, question.slot, &said) {
            Ok(message) => ask.say(&message),
            Err(reason) => ask.say(&format!("That answer was not taken: {reason}")),
        }
    }
}

/// The first unstated slot of one interview.
///
/// The table and the chain live in `facty_gate::interview` so the dashboard
/// asks the same next question this does; this only decides which artifact to
/// read.
pub fn first_unasked(kind: Kind, root: &Path) -> Result<Option<Question>, String> {
    match kind {
        Kind::Ost => {
            let tree = StrategyStore::open(root)
                .load()
                .map_err(|e| e.to_string())?
                .unwrap_or_default();
            Ok(next_ost(&tree))
        }
        Kind::Ontology => {
            let onto = ontology_of(root)?;
            let answers = Answers::load(root, Kind::Ontology.name())?;
            Ok(next_ontology(&onto, &answers))
        }
    }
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
