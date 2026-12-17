//! The slices a solution would be broken into: asked once, judged by the tree.
//!
//! This is the one question facty asks a model on its own behalf rather than
//! shelling out to an agent (ADR-0026). A slice has a contract the tree can
//! check — a statement that can fail, a journey a person walks, a measure, a
//! threshold and an artifact to read the value from — so the tree can refuse a
//! proposal before it reaches anybody. What the model adds is the part a form
//! cannot: options a person did not think of.
//!
//! It lives here rather than in a surface because two surfaces ask it: the
//! command line (`facty strategy propose-slices`) and the dashboard's job. They
//! must ask the same question, and the same tree must judge the answer, or a
//! person and a page would disagree about what the model said.
//!
//! Nothing here writes. A proposal is a claim about what to try, printed with
//! the reason each refused one was refused, and a person decides what lands.

use serde::{Deserialize, Serialize};

use crate::GateError;
use crate::propose::{Proposal, propose};
use crate::sense::SenseCache;
use facty_model::ost::{Opportunity, OstTree, Solution};

/// One proposal the tree accepted, as data rather than as a sentence.
#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
pub struct Accepted {
    pub statement: String,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub journey: Option<String>,
    /// What the signal counts, in words — the piece an accepted proposal needs
    /// to be re-added by a form rather than retyped.
    pub measure: String,
    /// The threshold in the words the tree parses, so a caller can re-add it.
    pub passes_when: String,
    pub source: String,
}

/// One proposal the tree refused, and why. The reason is the tree's own words.
#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
pub struct Refused {
    pub statement: String,
    pub reason: String,
}

/// What the tree did with a proposal. Typed, because the next caller is a
/// program: the CLI prints it, a page renders it, and an MCP tool returns it.
#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
pub struct Judged {
    pub solution: String,
    pub accepted: Vec<Accepted>,
    pub refused: Vec<Refused>,
    /// Always false. A field rather than a comment, so a caller cannot mistake
    /// a proposal for a change to the tree.
    pub wrote: bool,
}

/// Why a proposal could not be asked for or could not be judged.
#[derive(Debug)]
pub enum SliceError {
    /// The solution, or the problem it answers, is not in this tree.
    Missing(String),
    /// The call itself failed: not pinned, no key, an error from the provider.
    Sense(GateError),
}

impl std::fmt::Display for SliceError {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            SliceError::Missing(reason) => write!(f, "{reason}"),
            SliceError::Sense(error) => write!(f, "{error}"),
        }
    }
}

impl std::error::Error for SliceError {}

impl From<GateError> for SliceError {
    fn from(error: GateError) -> SliceError {
        SliceError::Sense(error)
    }
}

/// Ask for slices at a solution and judge them against the tree it sits in.
///
/// The solution and its problem are looked up first, because a question about a node
/// that does not exist is not worth a model call: the tree answers that one for
/// free.
pub fn ask(cache: &SenseCache, tree: &OstTree, solution: &str) -> Result<Judged, SliceError> {
    let solution_node = tree
        .solutions
        .iter()
        .find(|s| s.id == solution)
        .ok_or_else(|| SliceError::Missing(format!("{solution} is not a solution in this tree")))?;
    let opportunity = tree
        .opportunities
        .iter()
        .find(|o| o.id == solution_node.opportunity)
        .ok_or_else(|| {
            SliceError::Missing(format!(
                "{solution} answers {}, which is not in this tree",
                solution_node.opportunity
            ))
        })?;
    let answer = propose(cache, &proposal(tree, solution_node, opportunity))?;
    Ok(judge(tree, solution, &answer))
}

/// The question and the shape, so a test can state what the model was asked
/// without keeping a copy of the prompt in two places.
pub fn proposal<'a>(
    tree: &'a OstTree,
    solution_node: &'a Solution,
    opportunity: &'a Opportunity,
) -> Proposal<'a> {
    Proposal {
        ask: "propose up to three vertical slices that would test this solution, each \
              falsifiable by one happy path a person walks",
        shape: serde_json::json!({
            "slices": [{
                "statement": "the hypothesis, in one sentence that could be shown false",
                "journey": "what a person does, in their words, from start to result",
                "measure": "what the signal counts, in words",
                "threshold": "at least 1",
                "source": "the committed artifact that carries the value, such as reviews:ready",
            }]
        }),
        input: serde_json::json!({
            "goal": {
                "statement": tree.goal.statement,
                "measure": tree.goal.measure,
            },
            "problem": opportunity.statement,
            "solution": {
                "statement": solution_node.statement,
                "changes": solution_node.bet,
            },
            "slices_that_already_exist": tree
                .slices_for(&solution_node.id)
                .map(|e| e.statement.clone())
                .collect::<Vec<String>>(),
        }),
    }
}

/// Ask the tree what it thinks of every proposed slice.
///
/// Each candidate is tried on a copy, so a refusal is a refusal and not a
/// half-written tree: the same `add_slice` a person's form calls is the
/// judge, which is why the page and the terminal cannot disagree about what is
/// acceptable.
pub fn judge(tree: &OstTree, solution: &str, answer: &serde_json::Value) -> Judged {
    let mut judged = Judged {
        solution: solution.to_string(),
        accepted: Vec::new(),
        refused: Vec::new(),
        wrote: false,
    };
    let empty = Vec::new();
    for item in answer["slices"].as_array().unwrap_or(&empty) {
        let statement = item["statement"].as_str().unwrap_or_default().trim();
        let journey = item["journey"].as_str().map(str::to_string);
        let measure = item["measure"].as_str().unwrap_or_default().trim();
        let source = item["source"].as_str().unwrap_or_default().trim();
        let threshold = item["threshold"].as_str().unwrap_or_default().trim();

        // Build the signal the way a person would have to, then try the add on a
        // copy: the tree is the judge and a refusal changes nothing.
        let verdict = OstTree::parse_threshold(threshold).and_then(|parsed| {
            let signal = facty_model::ost::PassSignal {
                measure: measure.to_string(),
                threshold: parsed,
                source: source.to_string(),
            };
            let mut copy = tree.clone();
            copy.add_slice(solution, statement, journey.clone(), signal)
                .map(|_| ())
        });

        match verdict {
            Ok(()) => judged.accepted.push(Accepted {
                statement: statement.to_string(),
                journey,
                measure: measure.to_string(),
                passes_when: threshold.to_string(),
                source: source.to_string(),
            }),
            Err(reason) => judged.refused.push(Refused {
                statement: statement.to_string(),
                reason,
            }),
        }
    }
    judged
}

/// What a person reads: the count, then each slice as the sentence it is.
pub fn as_prose(judged: &Judged) -> String {
    if judged.accepted.is_empty() && judged.refused.is_empty() {
        return "The model proposed nothing it could state as a slice. That is an answer: this solution may need a sharper problem first.".to_string();
    }
    let mut out = vec![format!(
        "{} slice(s) the tree would accept, {} it would not. Nothing was written.",
        judged.accepted.len(),
        judged.refused.len()
    )];
    for accepted in &judged.accepted {
        out.push(format!("  {}", accepted.statement));
        if let Some(journey) = accepted.journey.as_deref() {
            out.push(format!("    a person walks: {journey}"));
        }
        out.push(format!(
            "    passes when {}, read from {}",
            accepted.passes_when, accepted.source
        ));
    }
    for refused in &judged.refused {
        out.push(format!("  refused: {}", refused.statement));
        out.push(format!("    {}", refused.reason));
    }
    out.join("\n")
}

#[cfg(test)]
mod tests {
    use super::*;
    use facty_model::ost::{Goal, GoalStatus, OpportunityStatus};

    fn tree() -> OstTree {
        let mut tree = OstTree {
            goal: Goal {
                id: "GOAL-1".into(),
                statement: "a person can review a pull request".into(),
                measure: Some("reviews merged".into()),
                horizon: None,
                status: GoalStatus::Active,
                evidence: Vec::new(),
            },
            ..OstTree::default()
        };
        let problem = tree
            .add_opportunity("review takes too long", None, OpportunityStatus::Supported)
            .expect("a problem");
        tree.add_solution(&problem, "show the change and its evidence together", None)
            .expect("a solution");
        tree
    }

    fn answer() -> serde_json::Value {
        serde_json::json!({
            "slices": [
                {
                    "statement": "a reviewer sees the verdict before the diff",
                    "journey": "a reviewer opens a pull request and reads why it was judged ready",
                    "measure": "reviews read before the diff",
                    "threshold": "at least 1",
                    "source": "reviews:ready"
                },
                {
                    "statement": "",
                    "journey": "",
                    "measure": "",
                    "threshold": "at least 1",
                    "source": ""
                }
            ]
        })
    }

    /// The tree is the judge: one candidate is accepted and the one with no
    /// statement is refused in the tree's own words. Nothing is written.
    #[test]
    fn the_tree_accepts_one_and_refuses_the_other() {
        let judged = judge(&tree(), "SOL-1", &answer());
        assert_eq!(judged.accepted.len(), 1);
        assert_eq!(judged.refused.len(), 1);
        assert!(!judged.wrote);
        assert!(
            judged.refused[0]
                .reason
                .to_lowercase()
                .contains("hypothesis")
        );
    }

    /// A question about a solution that is not in the tree costs nothing: the tree
    /// answers before a model is asked.
    #[test]
    fn an_unknown_bet_is_refused_without_a_call() {
        let dir = std::env::temp_dir().join(format!("facty-slices-{}", std::process::id()));
        let cache = SenseCache::new(&dir);
        let error = ask(&cache, &tree(), "SOL-9").expect_err("SOL-9 is not a solution");
        assert!(error.to_string().contains("not a solution"), "{error}");
    }

    /// The threshold wording the tree parses is what a caller gets back, so a
    /// page can re-add exactly what was proposed.
    #[test]
    fn an_accepted_slice_carries_the_signal_to_re_add_it() {
        let judged = judge(&tree(), "SOL-1", &answer());
        let accepted = &judged.accepted[0];
        assert_eq!(accepted.passes_when, "at least 1");
        assert!(OstTree::parse_threshold(&accepted.passes_when).is_ok());
        assert_eq!(accepted.source, "reviews:ready");
        assert!(OstTree::parse_threshold("whenever").is_err());
    }
}
