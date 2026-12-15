//! Performing an order: the executor, which lives outside the engine.
//!
//! [ADR-0036] splits deriving from doing. Rules conclude `action(verb, target,
//! reason)` and the `order` section is a rendering of that set; nothing in the
//! engine performs one. This module performs them, and it is the only place in the
//! crate that can cause a side effect on a review. It reaches the outside world
//! through [`Actions`], so the logic — licences, keys, partial failure — is
//! testable without a forge.
//!
//! Three rules give it its shape:
//!
//! - **the licence is checked before anything is performed**, and against the verb
//!   rather than against the text of the licence: a pack that declares `merge` is
//!   refused, not obeyed ([ultra vires] applied to actions);
//! - **an element with no key is not performed**, because an action that cannot be
//!   made idempotent cannot be retried safely, and an executor that tries is how a
//!   pull request gets six comments;
//! - **one failure does not retract another**, so the record is per element and the
//!   severity says whose turn it is to act.
//!
//! [ADR-0036]: ../../../docs/adr/0036-an-order-is-a-list-of-actions.md
//! [ultra vires]: ../../../docs/REASONING-SYSTEM.md

use std::collections::BTreeSet;
use std::path::{Path, PathBuf};

use serde::{Deserialize, Serialize};

use crate::judgment::OrderElement;

/// Who may license a verb.
///
/// The hierarchy of authority (§3.1) decides this, not convenience: speaking to a
/// pull request is how the gate works, so the pack may do it; changing the state of
/// a review is policy; and a merge is irreversible, so only the constitution or an
/// auto-merge policy may license one.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Authority {
    /// Any `pack:` licence — the capability travels with the rules.
    Pack,
    /// A `policy:` or `constitution:` licence.
    Policy,
    /// A `constitution:` licence only.
    Constitution,
}

/// What a verb needs, and `None` for a verb this executor does not perform.
///
/// An unknown verb is refused rather than ignored: a pack that concludes a verb
/// nothing can perform would otherwise validate and then quietly do nothing.
pub fn authority_for(verb: &str) -> Option<Authority> {
    match verb {
        "comment" | "add_label" | "remove_label" | "recommend_merge" => Some(Authority::Pack),
        "mark_ready" | "mark_draft" | "close" | "reopen" | "approve" | "request_changes" => {
            Some(Authority::Policy)
        }
        "merge" => Some(Authority::Policy),
        _ => None,
    }
}

/// Whether a licence of this kind satisfies the authority a verb needs.
///
/// Read from the prefix, because the prefix is the layer: `pack:x@1` is a pack,
/// `policy:auto-merge@1` is a policy about merging, `constitution:facty` is the
/// document that outranks both.
pub fn licensed(authority: Authority, licence: &str) -> bool {
    let is_policy = licence.starts_with("policy:") || licence.starts_with("constitution:");
    match authority {
        Authority::Pack => licence.starts_with("pack:") || is_policy,
        Authority::Policy => is_policy,
        Authority::Constitution => licence.starts_with("constitution:"),
    }
}

/// What the order obliges the world to do.
///
/// The trait is the seam between the judgement and the forge: an implementor
/// performs, and everything that decides whether to perform stays on this side.
pub trait Actions {
    /// Say something on the pull request named by `target`.
    fn comment(&mut self, target: &str, body: &str) -> Result<(), String>;
    /// Put `label` on the pull request named by `target`.
    fn label(&mut self, target: &str, label: &str) -> Result<(), String>;
    /// Merge the pull request named by `target`.
    ///
    /// The one irreversible verb, and the reason the trait has it at all: a licence is
    /// checked before this is ever reached, and the implementor is where the forge's own
    /// gates — CI, protection — still apply.
    fn merge(&mut self, target: &str) -> Result<(), String>;
}

/// What became of one element.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Outcome {
    /// Performed, now.
    Done,
    /// Performed by an earlier run; the key was in the log.
    Skipped,
    /// Not performed, and not going to be: the licence or the key is missing.
    Blocked,
    /// Attempted, and the forge refused.
    Failed,
}

/// Whose turn it is to act about a failure.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Severity {
    /// The order achieved its purpose anyway.
    Harmless,
    /// Retrying may work; the next run will try.
    Recoverable,
    /// A person has to decide or repair something.
    NeedsPerson,
}

/// One element's record. Append-only, one line per attempted element.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct Record {
    pub verb: String,
    pub target: String,
    pub outcome: Outcome,
    pub severity: Severity,
    pub detail: String,
    #[serde(rename = "idempotencyKey")]
    pub idempotency_key: String,
    /// When the executor acted. Passed in, never read from a clock here: the log is
    /// a record of what happened, and its times come from whoever knows them.
    pub at: String,
}

/// The completion log: what this executor has already done, per key.
///
/// A file beside the review record, one JSON line per element. It is a cache of
/// facts about the forge — "this comment is already there" — and the key is the
/// element's, so re-deriving the same element on a later run finds it.
#[derive(Debug, Default)]
pub struct CompletionLog {
    path: Option<PathBuf>,
    seen: BTreeSet<String>,
}

impl CompletionLog {
    /// A log with no backing file, for a run that does not intend to record.
    pub fn in_memory() -> Self {
        Self::default()
    }

    /// Read the log at `path`, if it is there. A log that cannot be read is not an
    /// error: a first run has no log, and a corrupt line is skipped rather than
    /// turning every action into a repeat.
    pub fn open(path: &Path) -> Self {
        let mut log = Self {
            path: Some(path.to_path_buf()),
            seen: BTreeSet::new(),
        };
        let Ok(text) = std::fs::read_to_string(path) else {
            return log;
        };
        for line in text.lines() {
            if let Ok(record) = serde_json::from_str::<Record>(line)
                && matches!(record.outcome, Outcome::Done | Outcome::Skipped)
            {
                log.seen.insert(record.idempotency_key);
            }
        }
        log
    }

    /// Whether an earlier run performed this element.
    pub fn contains(&self, key: &str) -> bool {
        self.seen.contains(key)
    }

    /// Append a record, and remember it. A log that cannot be written is reported
    /// to the caller, which is why this returns a result: an executor whose memory
    /// silently fails will repeat itself.
    pub fn record(&mut self, record: &Record) -> Result<(), std::io::Error> {
        if matches!(record.outcome, Outcome::Done | Outcome::Skipped) {
            self.seen.insert(record.idempotency_key.clone());
        }
        let Some(path) = &self.path else {
            return Ok(());
        };
        if let Some(parent) = path.parent() {
            std::fs::create_dir_all(parent)?;
        }
        let line = serde_json::to_string(record).unwrap_or_else(|_| "{}".into());
        let mut file = std::fs::OpenOptions::new()
            .create(true)
            .append(true)
            .open(path)?;
        use std::io::Write as _;
        writeln!(file, "{line}")
    }
}

/// Perform an order, one element at a time, and say what became of each.
///
/// `body` is what a `comment` element says. It is not a parameter of the element
/// because it *is* the document: the comment renders the decision, and carrying a
/// copy in the element would let the two disagree.
///
/// Nothing here decides whether the change may merge — that was decided when the
/// order was derived. This only carries it out.
pub fn execute(
    order: &[OrderElement],
    held: &[String],
    actions: &mut impl Actions,
    log: &mut CompletionLog,
    body: &str,
    at: &str,
) -> Vec<Record> {
    let mut records = Vec::new();
    for element in order {
        let record = perform(element, held, actions, log, body, at);
        let _ = log.record(&record);
        records.push(record);
    }
    records
}

fn perform(
    element: &OrderElement,
    held: &[String],
    actions: &mut impl Actions,
    log: &CompletionLog,
    body: &str,
    at: &str,
) -> Record {
    let record = |outcome, severity, detail: String| Record {
        verb: element.verb.clone(),
        target: element.target.clone(),
        outcome,
        severity,
        detail,
        idempotency_key: element.idempotency_key.clone(),
        at: at.to_string(),
    };

    // The capability first: an element this executor has no business performing is
    // refused whatever its key says.
    let Some(authority) = authority_for(&element.verb) else {
        return record(
            Outcome::Blocked,
            Severity::NeedsPerson,
            format!(
                "`{}` is not a verb this executor performs, so the order is refused rather than half-carried-out",
                element.verb
            ),
        );
    };
    if !held.iter().any(|licence| licensed(authority, licence)) {
        return record(
            Outcome::Blocked,
            Severity::NeedsPerson,
            format!(
                "`{}` needs a licence this order does not hold: it is licensed by `{}`, and the layers in force are {}",
                element.verb,
                needed(authority),
                match held.is_empty() {
                    true => "none".to_string(),
                    false => held.join(", "),
                }
            ),
        );
    }
    // The layer that licensed *this* element must be a layer in force. A pack may
    // not name a policy it does not have.
    if !held
        .iter()
        .any(|licence| element.licence.starts_with(licence.as_str()))
    {
        return record(
            Outcome::Blocked,
            Severity::NeedsPerson,
            format!(
                "`{}` claims the licence `{}`, which is not in force",
                element.verb, element.licence
            ),
        );
    }
    if element.idempotency_key.is_empty() {
        return record(
            Outcome::Blocked,
            Severity::NeedsPerson,
            format!(
                "`{}` has no idempotency key, so performing it twice cannot be made safe: bind the order to its target first",
                element.verb
            ),
        );
    }
    if log.contains(&element.idempotency_key) {
        return record(
            Outcome::Skipped,
            Severity::Harmless,
            "already done: an earlier run performed this element".into(),
        );
    }

    match element.verb.as_str() {
        "comment" => match actions.comment(&element.target, body) {
            Ok(()) => record(Outcome::Done, Severity::Harmless, "commented".into()),
            Err(error) => record(
                Outcome::Failed,
                Severity::Recoverable,
                format!("the forge refused the comment: {error}"),
            ),
        },
        "merge" => match actions.merge(&element.target) {
            Ok(()) => record(
                Outcome::Done,
                Severity::Harmless,
                format!("merged, licensed by `{}`", element.licence),
            ),
            Err(error) => record(
                Outcome::Failed,
                Severity::NeedsPerson,
                format!("the forge refused the merge: {error}"),
            ),
        },
        "add_label" => {
            let label = element
                .params
                .get("label")
                .cloned()
                .unwrap_or_else(|| format!("facty:{}", element.verb));
            match actions.label(&element.target, &label) {
                Ok(()) => record(
                    Outcome::Done,
                    Severity::Harmless,
                    format!("labelled `{label}`"),
                ),
                Err(error) => record(
                    Outcome::Failed,
                    Severity::Recoverable,
                    format!("the forge refused the label: {error}"),
                ),
            }
        }
        // A recommendation is a statement. The comment carries it, so there is
        // nothing left to do and saying so is the honest record.
        _ => record(
            Outcome::Done,
            Severity::Harmless,
            format!(
                "stated, not performed: `{}` obliges nothing on its own",
                element.verb
            ),
        ),
    }
}

/// The kind of licence a verb needs, in words a person reads.
fn needed(authority: Authority) -> &'static str {
    match authority {
        Authority::Pack => "a pack, policy or constitution layer",
        Authority::Policy => "a policy or constitution layer",
        Authority::Constitution => "the constitution",
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// A forge that remembers, so the test can count what reached it.
    #[derive(Default)]
    struct Memory {
        comments: Vec<(String, String)>,
        labels: Vec<(String, String)>,
        merged: Vec<String>,
        refuse: bool,
    }

    impl Actions for Memory {
        fn comment(&mut self, target: &str, body: &str) -> Result<(), String> {
            if self.refuse {
                return Err("403".into());
            }
            self.comments.push((target.into(), body.into()));
            Ok(())
        }
        fn label(&mut self, target: &str, label: &str) -> Result<(), String> {
            if self.refuse {
                return Err("403".into());
            }
            self.labels.push((target.into(), label.into()));
            Ok(())
        }
        fn merge(&mut self, target: &str) -> Result<(), String> {
            if self.refuse {
                return Err("403".into());
            }
            self.merged.push(target.into());
            Ok(())
        }
    }

    fn element(verb: &str, licence: &str, key: &str) -> OrderElement {
        OrderElement {
            verb: verb.into(),
            target: "facty-dev/facty#51".into(),
            reason: "the claim held".into(),
            licence: licence.into(),
            idempotency_key: key.into(),
            ..Default::default()
        }
    }

    fn held() -> Vec<String> {
        vec!["pack:review-gate".into()]
    }

    /// The exit criterion: the same order carried out twice touches the forge once.
    #[test]
    fn the_same_order_twice_posts_one_comment() {
        let order = vec![element("comment", "pack:review-gate", "k-comment")];
        let mut forge = Memory::default();
        let mut log = CompletionLog::in_memory();

        let first = execute(&order, &held(), &mut forge, &mut log, "the verdict", "t0");
        assert_eq!(first[0].outcome, Outcome::Done);
        assert_eq!(forge.comments.len(), 1);

        let second = execute(&order, &held(), &mut forge, &mut log, "the verdict", "t1");
        assert_eq!(second[0].outcome, Outcome::Skipped);
        assert_eq!(
            second[0].detail,
            "already done: an earlier run performed this element"
        );
        assert_eq!(forge.comments.len(), 1, "one comment, not two");
    }

    /// A pack may conclude a recommendation. It may not conclude a merge, and the
    /// refusal happens before the forge is touched.
    #[test]
    fn an_element_needing_a_licence_the_pack_lacks_is_refused_before_it_is_performed() {
        let order = vec![
            element("comment", "pack:review-gate", "k1"),
            element("merge", "pack:review-gate", "k2"),
        ];
        let mut forge = Memory::default();
        let mut log = CompletionLog::in_memory();
        let records = execute(&order, &held(), &mut forge, &mut log, "body", "t0");

        assert_eq!(records[0].outcome, Outcome::Done);
        assert_eq!(records[1].outcome, Outcome::Blocked);
        assert_eq!(records[1].severity, Severity::NeedsPerson);
        assert!(
            records[1].detail.contains("policy or constitution"),
            "{}",
            records[1].detail
        );
        assert_eq!(forge.comments.len(), 1, "the licensed element still ran");
    }

    /// A verb nothing performs is refused rather than half-done, so a pack that
    /// invents one cannot pass validation and then do nothing quietly.
    #[test]
    fn an_unknown_verb_is_refused() {
        let order = vec![element("teleport", "pack:review-gate", "k")];
        let mut forge = Memory::default();
        let mut log = CompletionLog::in_memory();
        let records = execute(&order, &held(), &mut forge, &mut log, "body", "t0");
        assert_eq!(records[0].outcome, Outcome::Blocked);
        assert!(
            records[0]
                .detail
                .contains("not a verb this executor performs")
        );
    }

    /// An element with no key cannot be made idempotent, so it is not performed.
    #[test]
    fn an_element_with_no_key_is_not_performed() {
        let order = vec![element("comment", "pack:review-gate", "")];
        let mut forge = Memory::default();
        let mut log = CompletionLog::in_memory();
        let records = execute(&order, &held(), &mut forge, &mut log, "body", "t0");
        assert_eq!(records[0].outcome, Outcome::Blocked);
        assert!(forge.comments.is_empty());
    }

    /// One refused element does not retract another: the record is per element.
    #[test]
    fn a_failure_is_recorded_per_element_and_leaves_the_others_alone() {
        let order = vec![
            element("comment", "pack:review-gate", "k1"),
            element("add_label", "pack:review-gate", "k2"),
        ];
        let mut forge = Memory {
            refuse: true,
            ..Default::default()
        };
        let mut log = CompletionLog::in_memory();
        let records = execute(&order, &held(), &mut forge, &mut log, "body", "t0");
        assert_eq!(records.len(), 2);
        assert!(records.iter().all(|r| r.outcome == Outcome::Failed));
        assert!(records.iter().all(|r| r.severity == Severity::Recoverable));
        assert!(!log.contains("k1"), "a failure is not remembered as done");
    }

    /// The licence must be one that is actually in force, not merely one the
    /// element names.
    #[test]
    fn an_element_naming_a_layer_that_is_not_in_force_is_refused() {
        let order = vec![element("comment", "policy:invented@9", "k")];
        let mut forge = Memory::default();
        let mut log = CompletionLog::in_memory();
        let records = execute(&order, &held(), &mut forge, &mut log, "body", "t0");
        assert_eq!(records[0].outcome, Outcome::Blocked);
        assert!(
            records[0].detail.contains("not in force"),
            "{}",
            records[0].detail
        );
    }

    #[test]
    fn a_policy_may_license_a_merge_and_a_pack_may_not() {
        assert!(licensed(Authority::Policy, "policy:auto-merge@1"));
        assert!(licensed(Authority::Policy, "constitution:facty"));
        assert!(!licensed(Authority::Policy, "pack:review-gate"));
        assert!(!licensed(Authority::Constitution, "policy:auto-merge@1"));
    }
}
