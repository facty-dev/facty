//! Reading a pass signal: the value an experiment compares against its
//! threshold.
//!
//! PRD-008 §5 asks for an evaluation that costs no model call and replays
//! byte-identically. That is only possible if the *source* of a measurement is
//! a closed grammar rather than a sentence. Two readers here, and a third has
//! to argue for itself:
//!
//! ```text
//! reviews:<verdict>            how many review records reached that verdict
//! json:<path>[#/<pointer>]     a value inside a committed JSON artifact
//! ```
//!
//! A source that matches neither, a file that is not there, a pointer that
//! lands on nothing — each reads as no value rather than as zero. The
//! difference matters: an unreadable signal is `inconclusive`, and reporting it
//! as `missed` would blame a person for a missing file.

use std::path::Path;

use serde_json::Value;

use crate::review::ReviewStore;

/// What a signal source produced, and what to tell a person about it.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Reading {
    /// The value, verbatim, when one could be read.
    pub measured: Option<String>,
    /// One line a person reads: where it looked, and what it found or why not.
    pub detail: String,
}

impl Reading {
    fn found(value: String, detail: String) -> Reading {
        Reading {
            measured: Some(value),
            detail,
        }
    }

    fn nothing(detail: String) -> Reading {
        Reading {
            measured: None,
            detail,
        }
    }
}

/// Read one signal source against a repository checkout.
pub fn read(root: &Path, experiment: &str, source: &str) -> Reading {
    let source = source.trim();
    if let Some(verdict) = source.strip_prefix("reviews:") {
        return newest_verdict(root, experiment, verdict.trim());
    }
    if let Some(rest) = source.strip_prefix("json:") {
        return read_json(root, rest.trim());
    }
    Reading::nothing(format!(
        "{source:?} is not a source this can read; use `reviews:<verdict>` or `json:<path>`"
    ))
}

/// Whether the newest verdict on *this slice* is the one asked about.
///
/// The old reading counted every blocked record in the checkout, for every
/// slice: a slice whose earlier attempt was blocked and whose landed pull
/// request was ready read as `missed` forever. What a pass signal is about is
/// the pull request that lands the work, so it reads the latest verdict that
/// names the slice — 1 when it is `blocked`, 0 when it is not.
fn newest_verdict(root: &Path, experiment: &str, verdict: &str) -> Reading {
    if verdict.is_empty() {
        return Reading::nothing("`reviews:` needs a verdict, as in `reviews:blocked`".into());
    }
    let records = match ReviewStore::open(root).list() {
        Ok(records) => records,
        Err(error) => {
            return Reading::nothing(format!("the review records could not be read: {error}"));
        }
    };
    let newest = records
        .iter()
        .filter(|record| record.experiment.as_deref() == Some(experiment))
        .max_by_key(|record| (&record.at, record.number));
    let Some(record) = newest else {
        return Reading::nothing(format!("no verdict has named {experiment} yet"));
    };
    let reached = record.decision.verdict == verdict;
    Reading::found(
        u8::from(reached).to_string(),
        format!(
            "the newest verdict on {experiment} is {}, on {} #{}",
            record.decision.verdict, record.repo, record.number
        ),
    )
}

fn read_json(root: &Path, rest: &str) -> Reading {
    let (relative, pointer) = match rest.split_once('#') {
        Some((path, pointer)) => (path, pointer),
        None => (rest, ""),
    };
    if relative.is_empty() {
        return Reading::nothing("`json:` needs a path, as in `json:report.json#/misses`".into());
    }
    let path = root.join(relative);
    let text = match std::fs::read_to_string(&path) {
        Ok(text) => text,
        Err(error) => {
            return Reading::nothing(format!("{} could not be read: {error}", path.display()));
        }
    };
    let document: Value = match serde_json::from_str(&text) {
        Ok(document) => document,
        Err(error) => {
            return Reading::nothing(format!("{} is not JSON: {error}", path.display()));
        }
    };
    let pointer = match pointer.is_empty() {
        true => "",
        false if pointer.starts_with('/') => pointer,
        false => {
            return Reading::nothing(format!(
                "the pointer {pointer:?} must start with /, as in #/misses"
            ));
        }
    };
    match document.pointer(pointer) {
        Some(Value::Number(number)) => Reading::found(
            number.to_string(),
            format!("{relative}{pointer} is {number}"),
        ),
        Some(Value::String(text)) => {
            Reading::found(text.clone(), format!("{relative}{pointer} is {text:?}"))
        }
        Some(Value::Bool(flag)) => {
            Reading::found(flag.to_string(), format!("{relative}{pointer} is {flag}"))
        }
        Some(other) => Reading::nothing(format!(
            "{relative}{pointer} is {other}, which is not a value to compare"
        )),
        None => Reading::nothing(format!("{relative} has nothing at {pointer}")),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn scratch(name: &str) -> std::path::PathBuf {
        let dir = std::env::temp_dir().join(format!("facty-signal-{}-{name}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(&dir).expect("scratch");
        dir
    }

    fn seed_review(root: &Path, number: u64, verdict: &str) {
        use crate::review::ReviewRecord;
        use facty_gate::Decision;

        ReviewStore::open(root)
            .save(
                &ReviewRecord {
                    repo: "facty-dev/facty".into(),
                    number,
                    head: None,
                    experiment: Some("EXP-1".into()),
                    at: format!("2026-12-11T09:14:{number:02}Z"),
                    decision: Decision {
                        verdict: verdict.into(),
                        reasons: Vec::new(),
                        summary: String::new(),
                        checks: Vec::new(),
                        trace: Vec::new(),
                        calls: 0,
                        tokens: 0,
                        explanations: Vec::new(),
                        ..Default::default()
                    },
                },
                None,
            )
            .unwrap();
    }

    #[test]
    /// The reading is about the slice's own pull requests, and about the newest
    /// verdict: a slice whose first attempt was blocked and whose landed pull
    /// request was ready is not "missed", it is done.
    fn the_review_reader_reads_the_newest_verdict_on_this_slice() {
        let root = scratch("reviews");
        seed_review(&root, 1, "blocked");
        seed_review(&root, 2, "blocked");
        seed_review(&root, 3, "ready");

        let reading = read(&root, "EXP-1", "reviews:blocked");
        assert_eq!(
            reading.measured.as_deref(),
            Some("0"),
            "the newest verdict is ready, so nothing blocked stands against it: {}",
            reading.detail
        );

        seed_review(&root, 4, "blocked");
        let reading = read(&root, "EXP-1", "reviews:blocked");
        assert_eq!(reading.measured.as_deref(), Some("1"));
        assert!(
            reading
                .detail
                .contains("the newest verdict on EXP-1 is blocked"),
            "{}",
            reading.detail
        );

        let other = read(&root, "EXP-9", "reviews:blocked");
        assert_eq!(other.measured, None, "an unjudged slice has no reading");
    }

    #[test]
    fn the_json_reader_takes_a_number_a_string_or_a_flag() {
        let root = scratch("json");
        std::fs::write(
            root.join("report.json"),
            r#"{"misses": 0, "rate": 0.86, "state": "clean", "passed": true, "nested": {"n": 7}}"#,
        )
        .unwrap();

        assert_eq!(
            read(&root, "EXP-1", "json:report.json#/misses")
                .measured
                .as_deref(),
            Some("0")
        );
        assert_eq!(
            read(&root, "EXP-1", "json:report.json#/rate")
                .measured
                .as_deref(),
            Some("0.86")
        );
        assert_eq!(
            read(&root, "EXP-1", "json:report.json#/state")
                .measured
                .as_deref(),
            Some("clean")
        );
        assert_eq!(
            read(&root, "EXP-1", "json:report.json#/nested/n")
                .measured
                .as_deref(),
            Some("7")
        );
    }

    #[test]
    fn a_reader_that_finds_nothing_says_what_it_looked_for() {
        let root = scratch("missing");

        let absent = read(&root, "EXP-1", "json:report.json#/misses");
        assert_eq!(absent.measured, None);
        assert!(
            absent.detail.contains("could not be read"),
            "{}",
            absent.detail
        );

        std::fs::write(root.join("report.json"), r#"{"other": 1, "list": [1, 2]}"#).unwrap();
        let no_pointer = read(&root, "EXP-1", "json:report.json#/misses");
        assert_eq!(no_pointer.measured, None);
        assert!(
            no_pointer.detail.contains("nothing at"),
            "{}",
            no_pointer.detail
        );

        let not_a_value = read(&root, "EXP-1", "json:report.json#/list");
        assert_eq!(not_a_value.measured, None);
        assert!(
            not_a_value.detail.contains("not a value to compare"),
            "{}",
            not_a_value.detail
        );
    }

    #[test]
    fn a_source_outside_the_grammar_is_refused_with_the_two_forms_it_accepts() {
        let root = scratch("grammar");
        let reading = read(&root, "EXP-1", "the calibration report");
        assert_eq!(reading.measured, None);
        assert!(
            reading.detail.contains("reviews:<verdict>"),
            "{}",
            reading.detail
        );
    }

    #[test]
    fn a_pointer_that_does_not_start_at_the_root_is_refused() {
        let root = scratch("pointer");
        std::fs::write(root.join("report.json"), r#"{"misses": 0}"#).unwrap();
        let reading = read(&root, "EXP-1", "json:report.json#misses");
        assert_eq!(reading.measured, None);
        assert!(
            reading.detail.contains("must start with /"),
            "{}",
            reading.detail
        );
    }
}
