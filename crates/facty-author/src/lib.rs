//! The knowledge loop: bootstrap and repair a pack against the engine.
//!
//! The model proposes; the engine judges. Every attempt is validated the
//! same way the acceptance suite is — schema gate, deterministic replay,
//! expected verdict — and the failures go back to the proposer as structured
//! data. No LLM call in the validation path, and the loop stops on the
//! engine's word, not the model's.
//!
//! The proposer is a pluggable command (anything that reads the loop state
//! JSON on stdin and writes `{"pack": [...]}` on stdout), so the orchestrator
//! stays deterministic and testable without a model.

use std::io::Write;
use std::path::PathBuf;
use std::process::{Command, Stdio};

use facty_engine::{Pack, State, diagnose, run_phase};
use serde::{Deserialize, Serialize};
use serde_json::{Value, json};
use thiserror::Error;

#[derive(Debug, Error)]
pub enum AuthorError {
    #[error("{0}: {1}")]
    Io(PathBuf, #[source] std::io::Error),
    #[error("proposer failed: {0}")]
    Proposer(String),
    #[error("loop exhausted after {attempts} attempt(s): {failures:?}")]
    Exhausted {
        attempts: usize,
        failures: Vec<Failure>,
    },
    #[error("{0}")]
    Invalid(String),
}

/// One structured failure handed back to the proposer.
#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
pub struct Failure {
    pub code: String,
    pub detail: String,
}

#[derive(Debug, Clone, Default, Serialize, Deserialize)]
pub struct Expectation {
    #[serde(default)]
    pub derived: Vec<String>,
    #[serde(default)]
    pub pruned: Vec<String>,
    #[serde(default)]
    pub ranking: Vec<ExpectedRanking>,
    #[serde(default)]
    pub rec: Option<String>,
    #[serde(default)]
    pub winner: Option<String>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct ExpectedRanking {
    pub hypothesis: String,
    pub score: f64,
}

#[derive(Debug, Clone)]
pub struct LoopConfig {
    pub case: String,
    pub max_attempts: usize,
    pub log_dir: PathBuf,
}

#[derive(Debug, Clone)]
pub struct LoopOutcome {
    pub pack: Vec<Value>,
    pub attempts: usize,
}

/// Anything that can propose a pack from the loop state.
pub trait Proposer {
    fn propose(&mut self, state: &Value) -> Result<Value, String>;
}

/// A proposer that shells out: the command reads the state JSON on stdin and
/// writes `{"pack": [...]}` (or `{"error": "..."}`) on stdout.
pub struct CommandProposer {
    pub command: String,
    pub timeout_secs: u64,
}

impl Proposer for CommandProposer {
    fn propose(&mut self, state: &Value) -> Result<Value, String> {
        let mut child = Command::new("sh")
            .arg("-c")
            .arg(&self.command)
            .stdin(Stdio::piped())
            .stdout(Stdio::piped())
            .stderr(Stdio::piped())
            .spawn()
            .map_err(|e| format!("spawn proposer: {e}"))?;
        {
            let mut stdin = child.stdin.take().ok_or("proposer stdin unavailable")?;
            stdin
                .write_all(state.to_string().as_bytes())
                .map_err(|e| format!("write to proposer: {e}"))?;
        }
        let deadline =
            std::time::Instant::now() + std::time::Duration::from_secs(self.timeout_secs.max(1));
        loop {
            match child
                .try_wait()
                .map_err(|e| format!("wait for proposer: {e}"))?
            {
                Some(_) => break,
                None if std::time::Instant::now() >= deadline => {
                    let _ = child.kill();
                    let _ = child.wait();
                    return Err(format!("proposer timed out after {}s", self.timeout_secs));
                }
                None => std::thread::sleep(std::time::Duration::from_millis(100)),
            }
        }
        let output = child
            .wait_with_output()
            .map_err(|e| format!("wait for proposer: {e}"))?;
        if !output.status.success() {
            return Err(format!(
                "proposer exited {}: {}",
                output.status,
                String::from_utf8_lossy(&output.stderr).trim()
            ));
        }
        let text = String::from_utf8_lossy(&output.stdout);
        let parsed: Value = serde_json::from_str(text.trim())
            .map_err(|e| format!("proposer output is not JSON: {e}"))?;
        if let Some(error) = parsed.get("error").and_then(Value::as_str) {
            return Err(error.to_string());
        }
        Ok(parsed)
    }
}

/// Validate one pack: schema gate, then a deterministic replay against the
/// expectation. Returns the failures; empty means accepted.
pub fn validate(
    pack_docs: &[Value],
    facts: &[Value],
    expect: &Expectation,
    case: &str,
) -> Vec<Failure> {
    let mut failures = Vec::new();
    let pack = match Pack::from_docs(pack_docs) {
        Ok(pack) => pack,
        Err(error) => {
            return vec![Failure {
                code: "schema".into(),
                detail: error,
            }];
        }
    };
    let facts: Result<Vec<facty_model::Fact>, _> =
        serde_json::from_value(Value::Array(facts.to_vec()));
    let facts = match facts {
        Ok(facts) => facts,
        Err(error) => {
            return vec![Failure {
                code: "facts".into(),
                detail: error.to_string(),
            }];
        }
    };
    let mut state = State::new();
    state.insert_facts(facts);
    let result = run_phase(&pack, &mut state, case, "1");

    let derived: std::collections::BTreeSet<&str> =
        result.derived.iter().map(String::as_str).collect();
    let missing: Vec<&str> = expect
        .derived
        .iter()
        .map(String::as_str)
        .filter(|id| !derived.contains(id))
        .collect();
    if !missing.is_empty() {
        failures.push(Failure {
            code: "derived".into(),
            detail: format!("missing derived facts: {}", missing.join(", ")),
        });
    }
    let pruned: std::collections::BTreeSet<&str> = result
        .ranking
        .iter()
        .filter(|r| r.status == "pruned")
        .map(|r| r.hypothesis.as_str())
        .collect();
    let expected_pruned: std::collections::BTreeSet<&str> =
        expect.pruned.iter().map(String::as_str).collect();
    if pruned != expected_pruned {
        failures.push(Failure {
            code: "pruned".into(),
            detail: format!(
                "pruned {:?}, expected {:?}",
                pruned.iter().collect::<Vec<_>>(),
                expected_pruned.iter().collect::<Vec<_>>()
            ),
        });
    }
    for want in &expect.ranking {
        match result
            .ranking
            .iter()
            .find(|r| r.hypothesis == want.hypothesis)
        {
            Some(got) if (got.score - want.score).abs() < 0.001 => {}
            other => failures.push(Failure {
                code: "ranking".into(),
                detail: format!(
                    "{}: got {:?}, expected {:.3}",
                    want.hypothesis,
                    other.map(|r| r.score),
                    want.score
                ),
            }),
        }
    }
    if result.recommended != expect.rec {
        failures.push(Failure {
            code: "rec".into(),
            detail: format!(
                "recommended {:?}, expected {:?}",
                result.recommended, expect.rec
            ),
        });
    }
    if result.winner != expect.winner {
        failures.push(Failure {
            code: "winner".into(),
            detail: format!("winner {:?}, expected {:?}", result.winner, expect.winner),
        });
    }
    // Near-miss feedback: an unfired rule is the most likely cause of a
    // missing derivation, so name each condition's match count.
    for diagnosis in diagnose(&pack, &state) {
        if diagnosis.fired {
            continue;
        }
        let detail = diagnosis
            .conditions
            .iter()
            .map(|c| {
                format!(
                    "cond[{}] {}/{} matched {} fact(s)",
                    c.index, c.subject, c.predicate, c.matched
                )
            })
            .collect::<Vec<_>>()
            .join("; ");
        failures.push(Failure {
            code: "near-miss".into(),
            detail: format!("rule {} never fired: {detail}", diagnosis.rule),
        });
    }
    failures
}

/// Run the loop: validate, hand failures to the proposer, repeat.
pub fn run_loop(
    initial: Vec<Value>,
    facts: Vec<Value>,
    expect: &Expectation,
    config: &LoopConfig,
    proposer: &mut dyn Proposer,
) -> Result<LoopOutcome, AuthorError> {
    std::fs::create_dir_all(&config.log_dir)
        .map_err(|e| AuthorError::Io(config.log_dir.clone(), e))?;
    let mut pack = initial;
    let mut last_failures: Vec<Failure> = Vec::new();
    for attempt in 1..=config.max_attempts {
        let failures = validate(&pack, &facts, expect, &config.case);
        let state = json!({
            "attempt": attempt,
            "max_attempts": config.max_attempts,
            "case": config.case,
            "pack": pack,
            "facts": facts,
            "expect": expect,
            "failures": failures,
            "accepted": failures.is_empty(),
        });
        let log_path = config.log_dir.join(format!("attempt-{attempt:02}.json"));
        std::fs::write(&log_path, serde_json::to_string_pretty(&state).unwrap())
            .map_err(|e| AuthorError::Io(log_path.clone(), e))?;
        if failures.is_empty() {
            return Ok(LoopOutcome {
                pack,
                attempts: attempt,
            });
        }
        last_failures = failures.clone();
        if attempt == config.max_attempts {
            break;
        }
        match proposer.propose(&state) {
            Ok(reply) => {
                let Some(next) = reply.get("pack").and_then(Value::as_array).cloned() else {
                    return Err(AuthorError::Proposer("reply has no `pack` array".into()));
                };
                pack = next;
            }
            Err(error) => {
                // The proposer's own failure is feedback too: keep the pack
                // and let the next round show it the error.
                let mut with_error = state.clone();
                with_error["failures"] = json!([{
                    "code": "proposer",
                    "detail": error,
                }]);
                let path = config
                    .log_dir
                    .join(format!("attempt-{attempt:02}-proposer.json"));
                std::fs::write(&path, serde_json::to_string_pretty(&with_error).unwrap())
                    .map_err(|e| AuthorError::Io(path.clone(), e))?;
            }
        }
    }
    Err(AuthorError::Exhausted {
        attempts: config.max_attempts,
        failures: last_failures,
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    fn fact(id: &str, subject: &str, predicate: &str, value: Value) -> Value {
        let mut doc = json!({
            "id": id, "subject": subject, "predicate": predicate, "confidence": 1.0,
        });
        match value {
            Value::Bool(b) => doc["valueBool"] = json!(b),
            Value::String(s) => doc["valueString"] = json!(s),
            other => doc["valueNum"] = other,
        }
        doc
    }

    fn rule(id: &str, when: Value, derived_id: &str) -> Value {
        json!({
            "@type": "Rule", "id": id,
            "when": when,
            "then": [{
                "op": "derive",
                "fact": {"@type": "FactTemplate", "id": derived_id,
                         "subject": "b", "predicate": "q", "valueBool": true}
            }]
        })
    }

    struct ScriptedProposer {
        replies: Vec<Value>,
        index: usize,
    }

    impl Proposer for ScriptedProposer {
        fn propose(&mut self, _state: &Value) -> Result<Value, String> {
            let reply = self.replies.get(self.index).cloned().unwrap_or(json!({}));
            self.index += 1;
            Ok(reply)
        }
    }

    /// A config whose log directory is unique per test. The tests run in
    /// parallel and each writes `attempt-01.json`; a shared directory let one
    /// test read another's log, which failed in CI and passed locally by
    /// ordering luck.
    fn config(name: &str) -> LoopConfig {
        let log_dir =
            std::env::temp_dir().join(format!("facty-author-{}-{name}", std::process::id()));
        std::fs::create_dir_all(&log_dir).ok();
        LoopConfig {
            case: "demo".into(),
            max_attempts: 4,
            log_dir,
        }
    }

    #[test]
    fn repairs_a_missing_rule_from_structured_failures() {
        let facts = vec![fact("f1", "a", "p", json!(true))];
        let broken = vec![json!({"@type": "Hypothesis", "id": "H1", "prior": 0.5})];
        let repaired_rule = rule(
            "r1",
            json!([{"subject": "a", "predicate": "p", "valueBool": true}]),
            "d1",
        );
        let expectation = Expectation {
            derived: vec!["d1".into()],
            winner: Some("H1".into()),
            ..Default::default()
        };
        let mut proposer = ScriptedProposer {
            replies: vec![json!({"pack": [broken[0].clone(), repaired_rule]})],
            index: 0,
        };
        let outcome = run_loop(
            broken,
            facts,
            &expectation,
            &config("repairs"),
            &mut proposer,
        )
        .unwrap();
        assert_eq!(outcome.attempts, 2);
        assert!(outcome.pack.iter().any(|d| d["id"] == "r1"));
        let log =
            std::fs::read_to_string(config("repairs").log_dir.join("attempt-01.json")).unwrap();
        assert!(log.contains("\"derived\""));
    }

    #[test]
    fn budget_exhaustion_reports_the_failures() {
        let facts = vec![fact("f1", "a", "p", json!(true))];
        let broken = vec![json!({"@type": "Hypothesis", "id": "H1"})];
        let expectation = Expectation {
            derived: vec!["d1".into()],
            ..Default::default()
        };
        let mut proposer = ScriptedProposer {
            replies: vec![
                json!({"pack": broken.clone()}),
                json!({"pack": broken.clone()}),
            ],
            index: 0,
        };
        let error = run_loop(
            broken,
            facts,
            &expectation,
            &LoopConfig {
                max_attempts: 2,
                ..config("shell")
            },
            &mut proposer,
        )
        .unwrap_err();
        assert!(matches!(error, AuthorError::Exhausted { attempts: 2, .. }));
    }

    #[test]
    fn schema_errors_are_failures_not_crashes() {
        let failures = validate(
            &[json!({"@type": "Rule"})],
            &[],
            &Expectation::default(),
            "demo",
        );
        assert_eq!(failures[0].code, "schema");
    }

    #[test]
    fn a_proposer_shell_failure_is_feedback() {
        let facts = vec![fact("f1", "a", "p", json!(true))];
        let broken = vec![json!({"@type": "Hypothesis", "id": "H1"})];
        let expectation = Expectation {
            derived: vec!["d1".into()],
            ..Default::default()
        };
        let mut proposer = CommandProposer {
            command: "exit 3".into(),
            timeout_secs: 5,
        };
        let error = run_loop(
            broken,
            facts,
            &expectation,
            &LoopConfig {
                max_attempts: 2,
                ..config("shell")
            },
            &mut proposer,
        )
        .unwrap_err();
        assert!(matches!(error, AuthorError::Exhausted { .. }));
        let log = std::fs::read_to_string(config("shell").log_dir.join("attempt-01-proposer.json"))
            .unwrap();
        assert!(log.contains("proposer exited"));
    }
}
