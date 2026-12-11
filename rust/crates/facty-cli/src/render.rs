//! The human surface: what a run means, in sentences.
//!
//! Everything here is a pure function of `(pack, state, result)`, so the words
//! are as replayable as the verdict — two runs over one set of artifacts print
//! the same text. Nothing in this module decides anything; it renders decisions
//! the engine already made.
//!
//! The audience is a person who does not read rule sheets. That is why each
//! conclusion carries `label` and `because` from the rule that produced it,
//! and why an outstanding question says what it would settle rather than which
//! variables it binds.

use facty_engine::{Pack, RunResult, State, narrative};
use facty_model::Question;

fn statement(pack: &Pack, id: &str) -> String {
    pack.hypotheses
        .iter()
        .find(|hypothesis| hypothesis.id == id)
        .and_then(|hypothesis| hypothesis.statement.clone())
        .unwrap_or_else(|| id.to_string())
}

/// The verdict, the chain that produced it, and what is still worth asking.
pub fn why(pack: &Pack, state: &State, result: &RunResult) -> String {
    let mut out = vec![format!(
        "Case {}, phase {}",
        result.verdict.case, result.verdict.phase
    )];

    match &result.winner {
        Some(winner) => out.push(format!("Verdict: {}", statement(pack, winner))),
        None => {
            let alive = result
                .ranking
                .iter()
                .filter(|row| row.status == "open")
                .count();
            out.push(format!(
                "Undecided — {alive} explanation(s) still fit the evidence."
            ));
        }
    }

    // The winner is the headline already; listing it again with its own score
    // makes a long statement read twice. What is left to say is what the
    // evidence ruled out.
    let others: Vec<_> = result
        .ranking
        .iter()
        .filter(|row| Some(&row.hypothesis) != result.winner.as_ref())
        .collect();
    if !others.is_empty() {
        out.push(String::new());
        out.push(if result.winner.is_some() {
            "What the evidence ruled out".to_string()
        } else {
            "How the explanations rank".to_string()
        });
        for row in others {
            let eliminated = if row.status == "open" {
                ""
            } else {
                " (eliminated)"
            };
            out.push(format!(
                "  {:.3}  {}{eliminated}",
                row.score,
                statement(pack, &row.hypothesis)
            ));
        }
    }

    let lines = narrative(pack, state);
    if !lines.is_empty() {
        out.push(String::new());
        out.push("What the evidence establishes".into());
        for (index, line) in lines.iter().enumerate() {
            out.push(format!("  {}. {}", index + 1, line.statement));
            if let Some(because) = &line.because {
                out.push(format!("     because {because}"));
            }
            if !line.premises.is_empty() {
                out.push(format!("     from {}", line.premises.join("; ")));
            }
        }
    }

    out.push(String::new());
    out.push("Worth asking next".into());
    if result.questions.is_empty() {
        out.push("  Nothing: no known question would narrow what is left.".into());
    } else {
        for question in &result.questions {
            out.push(format!("  - {}", describe_question(question)));
        }
    }

    out.join("\n") + "\n"
}

fn describe_question(question: &Question) -> String {
    let mut line = question.text.clone();
    if line.is_empty() {
        line = question.id.clone();
    }
    let mut notes: Vec<String> = Vec::new();
    if question.mandatory {
        notes.push("required".into());
    }
    if !question.slot.is_empty() {
        notes.push(format!("fills {}", question.slot));
    }
    if !question.discriminates.is_empty() {
        notes.push(format!(
            "splits {} explanation(s)",
            question.discriminates.len()
        ));
    }
    if notes.is_empty() {
        line
    } else {
        format!("{line}  ({})", notes.join("; "))
    }
}

/// Why a rule never fired: per rule, how many facts matched each of its
/// conditions. "No derivation" is not a diagnosis; "condition 2 matched
/// nothing" is.
pub fn diagnose(pack: &Pack, state: &State) -> String {
    let diagnoses = facty_engine::diagnose(pack, state);
    let silent: Vec<_> = diagnoses.iter().filter(|rule| !rule.fired).collect();

    let mut out = vec![format!(
        "{} rule(s): {} fired, {} did not.",
        diagnoses.len(),
        diagnoses.len() - silent.len(),
        silent.len()
    )];

    if silent.is_empty() {
        out.push(String::new());
        out.push("Every rule found at least one fact per condition.".into());
        return out.join("\n") + "\n";
    }

    out.push(String::new());
    out.push("Rules that did not fire".into());
    for rule in silent {
        let label = pack
            .rules
            .iter()
            .find(|candidate| candidate.id == rule.rule)
            .and_then(|candidate| candidate.label.clone())
            .unwrap_or_else(|| rule.rule.clone());
        out.push(format!("  {} — {label}", rule.rule));
        for condition in &rule.conditions {
            let verdict = if condition.matched == 0 {
                "nothing matched".to_string()
            } else {
                format!("{} fact(s) matched", condition.matched)
            };
            out.push(format!(
                "     condition {}: {} {} — {verdict}",
                condition.index + 1,
                condition.subject,
                condition.predicate
            ));
        }
    }
    out.join("\n") + "\n"
}
