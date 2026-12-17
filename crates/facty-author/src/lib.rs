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
use std::path::{Path, PathBuf};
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
    #[error(
        "the loop stopped making progress after {attempts} attempt(s); it kept hitting `{signature}`"
    )]
    Stalled { attempts: usize, signature: String },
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

/// Two identical failure sets in a row is a stuck proposer, not a hard case.
pub const DEFAULT_MAX_STALLED: usize = 2;

#[derive(Debug, Clone)]
pub struct LoopConfig {
    pub case: String,
    pub max_attempts: usize,
    /// Consecutive rounds with an unchanged failure set before the loop stops.
    /// Zero disables the guard and leaves only `max_attempts`.
    pub max_stalled: usize,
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
    let mut progress = Progress::default();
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
        write_log(
            &config.log_dir.join(format!("attempt-{attempt:02}.json")),
            &state,
        )?;
        if failures.is_empty() {
            return Ok(LoopOutcome {
                pack,
                attempts: attempt,
            });
        }
        // A proposer that keeps returning a pack with the same failures is not
        // making progress, and one more round buys another model call for the
        // same answer. Stop and name the failure it kept hitting.
        let signature = signature(&failures);
        if progress.exceeds(config.max_stalled, &signature) {
            return Err(AuthorError::Stalled {
                attempts: attempt,
                signature,
            });
        }

        last_failures = failures;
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
                write_log(
                    &config
                        .log_dir
                        .join(format!("attempt-{attempt:02}-proposer.json")),
                    &with_error,
                )?;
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
    /// The log directories this process has already cleared, by name.
    static CLEARED: std::sync::Mutex<std::collections::BTreeSet<String>> =
        std::sync::Mutex::new(std::collections::BTreeSet::new());

    fn config(name: &str) -> LoopConfig {
        let log_dir =
            std::env::temp_dir().join(format!("facty-author-{}-{name}", std::process::id()));
        // A pid is recycled, so a directory from a dead run can be this run's:
        // its `attempt-01-proposer.json` then answers an assertion about this
        // run's proposer. The first call for a name clears the directory and the
        // later ones keep it, because a test reads its logs through a second
        // `config(..)` call and must not delete what it is about to read.
        {
            let mut cleared = CLEARED
                .lock()
                .unwrap_or_else(std::sync::PoisonError::into_inner);
            if cleared.insert(name.to_string()) {
                let _ = std::fs::remove_dir_all(&log_dir);
            }
        }
        std::fs::create_dir_all(&log_dir).ok();
        LoopConfig {
            case: "demo".into(),
            max_attempts: 4,
            max_stalled: DEFAULT_MAX_STALLED,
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
    fn a_proposer_that_repeats_itself_stops_before_the_budget() {
        let facts = vec![fact("f1", "a", "p", json!(true))];
        let broken = vec![json!({"@type": "Hypothesis", "id": "H1"})];
        let expectation = Expectation {
            derived: vec!["d1".into()],
            ..Default::default()
        };
        let mut proposer = ScriptedProposer {
            replies: vec![json!({"pack": broken.clone()})],
            index: 0,
        };
        // Four attempts allowed, but one repeated failure set is enough: the
        // second round would buy nothing the first did not.
        let error = run_loop(
            broken,
            facts,
            &expectation,
            &LoopConfig {
                max_attempts: 4,
                max_stalled: 1,
                ..config("stalls")
            },
            &mut proposer,
        )
        .unwrap_err();
        assert!(
            matches!(error, AuthorError::Stalled { attempts: 2, .. }),
            "{error:?}"
        );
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
            timeout_secs: 30,
        };
        let error = run_loop(
            broken,
            facts,
            &expectation,
            &LoopConfig {
                max_attempts: 2,
                ..config("shell-feedback")
            },
            &mut proposer,
        )
        .unwrap_err();
        assert!(matches!(error, AuthorError::Exhausted { .. }));
        let log = std::fs::read_to_string(
            config("shell-feedback")
                .log_dir
                .join("attempt-01-proposer.json"),
        )
        .unwrap();
        assert!(log.contains("proposer exited"), "{log}");
    }
}

/// Consecutive rounds that produced the same failure set.
#[derive(Default)]
struct Progress {
    last: String,
    stalled: usize,
}

impl Progress {
    /// Record one round. Returns how many consecutive rounds, this one
    /// included, have produced the same failure set.
    fn observe(&mut self, signature: &str) -> usize {
        self.stalled = if signature == self.last {
            self.stalled + 1
        } else {
            0
        };
        self.last = signature.to_string();
        self.stalled
    }

    /// Whether the loop has stopped making progress. Zero disables the guard.
    fn exceeds(&mut self, limit: usize, signature: &str) -> bool {
        limit > 0 && self.observe(signature) >= limit
    }
}

/// Write one audit log entry.
///
/// A missing log is a failed round, so the error is returned rather than
/// swallowed. Serialising owned JSON cannot realistically fail, but a panic
/// inside a retry loop would destroy the very trail being written.
fn write_log(path: &Path, value: &Value) -> Result<(), AuthorError> {
    let text = serde_json::to_string_pretty(value)
        .map_err(|e| AuthorError::Invalid(format!("{}: {e}", path.display())))?;
    std::fs::write(path, text).map_err(|e| AuthorError::Io(path.to_path_buf(), e))
}

/// The failure set as one comparable string. Sorted, because two rounds that
/// produced the same failures in a different order have not progressed either.
fn signature(failures: &[Failure]) -> String {
    let mut parts: Vec<String> = failures
        .iter()
        .map(|f| format!("{}:{}", f.code, f.detail))
        .collect();
    parts.sort();
    parts.join("|")
}

#[cfg(test)]
mod signature_tests {
    use super::*;

    #[test]
    fn the_signature_ignores_the_order_of_the_failures() {
        let one = Failure {
            code: "a".into(),
            detail: "1".into(),
        };
        let two = Failure {
            code: "b".into(),
            detail: "2".into(),
        };
        assert_eq!(
            signature(&[one.clone(), two.clone()]),
            signature(&[two, one])
        );
    }

    #[test]
    fn a_repeated_signature_counts_as_stalling_and_a_new_one_resets_it() {
        let mut progress = Progress::default();
        assert_eq!(progress.observe("a"), 0);
        assert_eq!(progress.observe("a"), 1);
        assert_eq!(progress.observe("a"), 2);
        assert_eq!(progress.observe("b"), 0);
        assert!(!progress.exceeds(0, "b"), "zero disables the guard");
        assert!(progress.exceeds(1, "b"));
    }

    #[test]
    fn the_signature_separates_different_failures() {
        let one = Failure {
            code: "a".into(),
            detail: "1".into(),
        };
        let two = Failure {
            code: "a".into(),
            detail: "2".into(),
        };
        assert_ne!(signature(&[one]), signature(&[two]));
    }
}
