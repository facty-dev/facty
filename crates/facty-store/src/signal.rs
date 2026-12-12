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
pub fn read(root: &Path, source: &str) -> Reading {
    let source = source.trim();
    if let Some(verdict) = source.strip_prefix("reviews:") {
        return count_reviews(root, verdict.trim());
    }
    if let Some(rest) = source.strip_prefix("json:") {
        return read_json(root, rest.trim());
    }
    Reading::nothing(format!(
        "{source:?} is not a source this can read; use `reviews:<verdict>` or `json:<path>`"
    ))
}

fn count_reviews(root: &Path, verdict: &str) -> Reading {
    if verdict.is_empty() {
        return Reading::nothing("`reviews:` needs a verdict, as in `reviews:blocked`".into());
    }
    match ReviewStore::open(root).list() {
        Ok(records) => {
            let count = records
                .iter()
                .filter(|record| record.decision.verdict == verdict)
                .count();
            Reading::found(
                count.to_string(),
                format!("{count} review records reached {verdict}"),
            )
        }
        Err(error) => Reading::nothing(format!("the review records could not be read: {error}")),
    }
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
                    experiment: None,
                    at: "2026-12-11T09:14:07Z".into(),
                    decision: Decision {
                        verdict: verdict.into(),
                        reasons: Vec::new(),
                        summary: String::new(),
                        checks: Vec::new(),
                        trace: Vec::new(),
                        calls: 0,
                        tokens: 0,
                        explanations: Vec::new(),
                    },
                },
                None,
            )
            .unwrap();
    }

    #[test]
    fn the_review_reader_counts_the_verdict_it_is_asked_for() {
        let root = scratch("reviews");
        seed_review(&root, 1, "blocked");
        seed_review(&root, 2, "blocked");
        seed_review(&root, 3, "ready");

        let reading = read(&root, "reviews:blocked");
        assert_eq!(reading.measured.as_deref(), Some("2"));
        assert!(
            reading.detail.contains("2 review records"),
            "{}",
            reading.detail
        );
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
            read(&root, "json:report.json#/misses").measured.as_deref(),
            Some("0")
        );
        assert_eq!(
            read(&root, "json:report.json#/rate").measured.as_deref(),
            Some("0.86")
        );
        assert_eq!(
            read(&root, "json:report.json#/state").measured.as_deref(),
            Some("clean")
        );
        assert_eq!(
            read(&root, "json:report.json#/nested/n")
                .measured
                .as_deref(),
            Some("7")
        );
    }

    #[test]
    fn a_reader_that_finds_nothing_says_what_it_looked_for() {
        let root = scratch("missing");

        let absent = read(&root, "json:report.json#/misses");
        assert_eq!(absent.measured, None);
        assert!(
            absent.detail.contains("could not be read"),
            "{}",
            absent.detail
        );

        std::fs::write(root.join("report.json"), r#"{"other": 1, "list": [1, 2]}"#).unwrap();
        let no_pointer = read(&root, "json:report.json#/misses");
        assert_eq!(no_pointer.measured, None);
        assert!(
            no_pointer.detail.contains("nothing at"),
            "{}",
            no_pointer.detail
        );

        let not_a_value = read(&root, "json:report.json#/list");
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
        let reading = read(&root, "the calibration report");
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
        let reading = read(&root, "json:report.json#misses");
        assert_eq!(reading.measured, None);
        assert!(
            reading.detail.contains("must start with /"),
            "{}",
            reading.detail
        );
    }
}
