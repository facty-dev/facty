//! Proposing: a typed object the engine will judge.
//!
//! The second role a model has in facty (ADR-0026). Sensing reads evidence into
//! facts; proposing offers something the engine can accept or reject — a
//! hypothesis, a rule, a candidate slice. The difference that matters is who
//! decides: a proposal is a *claim about what to try*, and nothing here acts on
//! one. The caller validates it against the model that will hold it and keeps it
//! only if that model accepts it.
//!
//! It shares [`SenseCache`] with the sensing half on purpose. A proposal is
//! pinned to disk by prompt, so the same question about the same tree replays
//! byte for byte and costs nothing the second time — which is the property every
//! coordination framework would have had to build anyway (ADR-0026).

use serde_json::Value;

use crate::GateError;
use crate::sense::SenseCache;

/// What is being asked for, and what the answer looks like.
pub struct Proposal<'a> {
    /// One sentence: what the model is being asked to propose.
    pub ask: &'a str,
    /// An example answer. Its keys are the contract, and every one must come
    /// back in the reply.
    pub shape: Value,
    /// The evidence it answers from: the node, the tree, the ontology.
    pub input: Value,
}

/// Ask for a proposal, from the disk cache when it is pinned and from the model
/// when live sensing is enabled. A shape the reply does not satisfy is an error
/// rather than a partial answer.
///
/// One repair is allowed. A refusal names the key that was missing, which is
/// exactly the instruction the next attempt needs, and a repair is a cheaper
/// answer than a caller working around a shape it did not get. It is a *second
/// question*, cached under its own prompt, not a loop: after it, the answer is
/// refused and the caller learns why. Nothing here decides whether an answer is
/// good — the tree does that.
pub fn propose(cache: &SenseCache, proposal: &Proposal<'_>) -> Result<Value, GateError> {
    // Ask for a JSON object explicitly. A provider that honours the flag cannot
    // answer with prose wrapped around the document, and the validator below
    // stays as the belt for the providers that ignore it.
    let asked = cache.json();
    let prompt = prompt(proposal);
    // A miss or a transport failure is not repairable: there is no answer to
    // repair, and asking again would spend money to learn the same thing.
    let text = asked.text(&prompt)?;
    let reason = match parse(&text, &proposal.shape) {
        Ok(value) => return Ok(value),
        Err(reason) => reason,
    };
    let second = asked.text(&repair_prompt(&prompt, &reason))?;
    parse(&second, &proposal.shape).map_err(GateError::Sense)
}

/// The same question, with the reason the first answer was refused.
///
/// The reason names a path (`slices.source`), so the repair states what the
/// contract wanted without restating the whole example: a model that lost a key
/// does not need the evidence again, and repeating it makes the cached prompt
/// bigger than the question.
pub fn repair_prompt(prompt: &str, reason: &str) -> String {
    format!(
        "{prompt}\n\
         Your previous answer to this question was refused: {reason}\n\
         Answer again with one JSON object and nothing else, with every key the \
         example has.\n"
    )
}

/// The prompt. It states the task, the contract and the evidence, in that order,
/// and asks for nothing else: a proposal that carries commentary is a proposal
/// the caller has to parse around.
pub fn prompt(proposal: &Proposal<'_>) -> String {
    format!(
        "You propose work for a product's intent tree: the goal, the problems in \
the way, the solutions that answer them and the slices that test those solutions.\n\
\n\
What to propose: {ask}\n\
\n\
Answer with one JSON object and nothing else. Every key in this example must \
be present, with the same types; values are yours:\n\
\n\
{shape}\n\
\n\
What you have:\n\
\n\
{input}\n",
        ask = proposal.ask,
        shape = serde_json::to_string_pretty(&proposal.shape).unwrap_or_default(),
        input = serde_json::to_string_pretty(&proposal.input).unwrap_or_default(),
    )
}

/// Read the reply: strip a fenced block if the model wrapped one, parse it, and
/// check the contract.
///
/// The check is by example rather than by JSON Schema because the example is
/// what the prompt showed; a key the caller needs cannot go missing without this
/// failing and naming it. The reason is a string rather than a `GateError` so a
/// caller can put it back to the model as an instruction.
pub fn parse(text: &str, shape: &Value) -> Result<Value, String> {
    let trimmed = strip_fence(text.trim());
    let value: Value = serde_json::from_str(trimmed).map_err(|e| {
        format!(
            "the proposal is not JSON ({e}); it began {:?}",
            trimmed.chars().take(80).collect::<String>()
        )
    })?;
    let missing = missing_keys(shape, &value);
    if !missing.is_empty() {
        return Err(format!(
            "the proposal is missing {missing:?}; the shape was {shape}"
        ));
    }
    Ok(value)
}

/// Every path the example has and the reply does not, so the error can name the
/// key rather than say "invalid".
fn missing_keys(shape: &Value, value: &Value) -> Vec<String> {
    let mut missing = Vec::new();
    match (shape, value) {
        (Value::Object(want), Value::Object(got)) => {
            for (key, want) in want {
                match got.get(key) {
                    Some(got) => missing.extend(
                        missing_keys(want, got)
                            .into_iter()
                            .map(|path| format!("{key}.{path}")),
                    ),
                    None => missing.push(key.clone()),
                }
            }
        }
        // An array's example describes its items, not how many there are: one
        // item is enough to check, and none is a legitimate answer.
        (Value::Array(want), Value::Array(got)) => {
            if let (Some(want), Some(got)) = (want.first(), got.first()) {
                missing.extend(missing_keys(want, got));
            }
        }
        _ => {}
    }
    missing
}

fn strip_fence(text: &str) -> &str {
    let Some(rest) = text.strip_prefix("```") else {
        return text;
    };
    let rest = rest.split_once('\n').map(|(_, body)| body).unwrap_or(rest);
    rest.strip_suffix("```").map(str::trim_end).unwrap_or(rest)
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    fn shape() -> Value {
        json!({
            "slices": [{
                "statement": "",
                "journey": "",
                "measure": "",
                "threshold": "at-least:1",
                "source": ""
            }]
        })
    }

    /// A fenced answer is a common model habit and not a reason to fail: the
    /// JSON inside is the answer.
    #[test]
    fn a_fenced_reply_parses() {
        let text = "```json\n{\"slices\": [{\"statement\": \"a change names its slice\", \"journey\": \"a developer opens a pull request\", \"measure\": \"pull requests naming a slice\", \"threshold\": \"at-least:1\", \"source\": \"reviews:ready\"}]}\n```";
        let value = parse(text, &shape()).expect("the reply parses");
        assert_eq!(value["slices"][0]["threshold"], "at-least:1");
    }

    /// A missing key is the failure that matters: the caller would otherwise
    /// build a slice with an empty signal and find out when it evaluates.
    #[test]
    fn a_missing_key_names_the_key() {
        let text = r#"{"slices": [{"statement": "x", "journey": "y", "measure": "z", "threshold": "at-least:1"}]}"#;
        let error = parse(text, &shape()).expect_err("the reply is short a key");
        assert!(
            error.to_string().contains("slices.source"),
            "the error names the path: {error}"
        );
    }

    /// Prose around the object is not a proposal. Failing loudly here is what
    /// keeps a half-parsed answer out of the tree.
    #[test]
    fn prose_is_not_a_proposal() {
        let error =
            parse("Here are three slices I would try:", &shape()).expect_err("prose is not JSON");
        assert!(error.to_string().contains("not JSON"));
    }

    /// An empty list is an answer, not a missing one: a model that can find no
    /// falsifiable slice should say so rather than invent one.
    #[test]
    fn an_empty_list_is_accepted() {
        let value = parse(r#"{"slices": []}"#, &shape()).expect("an empty list parses");
        assert_eq!(value["slices"].as_array().map(Vec::len), Some(0));
    }

    /// A refusal names the key that was missing, and that is the instruction the
    /// next attempt needs: one repair, then the answer stands or is refused.
    #[test]
    fn a_refused_answer_is_asked_once_more() {
        let dir = std::env::temp_dir().join(format!("facty-propose-repair-{}", std::process::id()));
        std::fs::remove_dir_all(&dir).ok();
        let cache = SenseCache::new(&dir);
        let proposal = Proposal {
            ask: "propose slices for this problem",
            shape: shape(),
            input: json!({"opportunity": "OPP-2"}),
        };
        let first = r#"{"slices": [{"statement": "x", "journey": "y", "measure": "z", "threshold": "at-least:1"}]}"#;
        let repaired = r#"{"slices": [{"statement": "x", "journey": "y", "measure": "z", "threshold": "at-least:1", "source": "reviews:ready"}]}"#;
        cache.remember(&prompt(&proposal), first).unwrap();
        let reason = parse(first, &proposal.shape).expect_err("the answer is short");
        cache
            .remember(&repair_prompt(&prompt(&proposal), &reason), repaired)
            .unwrap();

        let value = propose(&cache, &proposal).expect("the repair lands");
        assert_eq!(value["slices"][0]["source"], "reviews:ready");
        std::fs::remove_dir_all(&dir).ok();
    }

    /// A question nothing has answered is not repaired: there is no answer to
    /// repair, and a second question would only spend money to say so again.
    #[test]
    fn a_miss_is_not_a_repair() {
        let dir = std::env::temp_dir().join(format!("facty-propose-miss-{}", std::process::id()));
        std::fs::remove_dir_all(&dir).ok();
        let cache = SenseCache::new(&dir);
        let proposal = Proposal {
            ask: "propose slices",
            shape: shape(),
            input: json!({}),
        };
        let error = propose(&cache, &proposal).expect_err("nothing is pinned");
        assert!(matches!(error, GateError::Unpinned(_)), "{error}");
        assert!(
            !dir.exists() || std::fs::read_dir(&dir).unwrap().count() == 0,
            "a miss writes nothing"
        );
        std::fs::remove_dir_all(&dir).ok();
    }

    /// The prompt carries the task, the contract and the evidence, in that
    /// order, because the contract is useless after the evidence.
    #[test]
    fn the_prompt_states_the_task_then_the_shape_then_the_evidence() {
        let prompt = prompt(&Proposal {
            ask: "propose slices for this problem",
            shape: shape(),
            input: json!({"opportunity": "OPP-2"}),
        });
        let ask = prompt
            .find("propose slices for this problem")
            .expect("the ask");
        let keys = prompt.find("\"slices\"").expect("the shape");
        let input = prompt.find("OPP-2").expect("the evidence");
        assert!(
            ask < keys && keys < input,
            "the order is task, shape, input"
        );
    }
}
