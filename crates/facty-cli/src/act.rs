//! Carrying a judgement out: the CLI's side of the order.
//!
//! [`facty_gate::order`] decides whether an element may be performed; this module
//! is the only thing that performs one. Two jobs, and both belong to the binary
//! rather than to the gate:
//!
//! - **the adapter.** A `target` is `owner/repo#number`, and the forge speaks in
//!   `(repo, number)`. That translation is the boundary, so it lives here.
//! - **the invocation policy.** The pack says what follows from a verdict; a run
//!   says what *this* run should do about it. `--comment` and `--label` are that
//!   choice, and they are the invocation's, not the pack's, which is why the filter
//!   is here and the licence check is in the gate.
//!
//! The completion log sits beside the review record, so a second run over the same
//! head finds what the first one did.

use std::path::Path;

use facty_forge::Forge;
use facty_gate::judgment::OrderElement;
use facty_gate::order::{Actions, CompletionLog, Outcome, Record};

/// What a run was asked to do with the order.
#[derive(Debug, Clone, Copy, Default)]
pub struct Asked {
    pub comment: bool,
    pub label: bool,
}

impl Asked {
    /// Whether this invocation wants this element performed. An element that only
    /// states something — a recommendation — is always carried, because carrying it
    /// does nothing and dropping it would lose the statement from the record.
    fn wants(&self, verb: &str) -> bool {
        match verb {
            "comment" => self.comment,
            "add_label" | "remove_label" => self.label,
            _ => true,
        }
    }
}

/// The forge, as the executor sees it.
///
/// It carries the verdict because merging is the one verb the forge itself also judges:
/// `merge_if_ready` refuses anything but `ready`, so the adapter has to know what the
/// decision concluded.
pub struct ForgeActions<'a> {
    forge: &'a Forge,
    verdict: &'a str,
}

impl<'a> ForgeActions<'a> {
    pub fn new(forge: &'a Forge, verdict: &'a str) -> Self {
        Self { forge, verdict }
    }
}

impl Actions for ForgeActions<'_> {
    fn comment(&mut self, target: &str, body: &str) -> Result<(), String> {
        let (repo, number) = split_target(target)?;
        self.forge
            .comment(&repo, number, body)
            .map_err(|error| error.to_string())
    }

    fn label(&mut self, target: &str, label: &str) -> Result<(), String> {
        let (repo, number) = split_target(target)?;
        // The forge owns the label convention: `facty:<verdict>`, and the ones the
        // gate has set before are replaced. Stripping the prefix here is what keeps
        // that convention in one place rather than two.
        let verdict = label.strip_prefix("facty:").unwrap_or(label);
        self.forge
            .label(&repo, number, verdict)
            .map_err(|error| error.to_string())
    }

    fn merge(&mut self, target: &str) -> Result<(), String> {
        let (repo, number) = split_target(target)?;
        self.forge
            .merge_if_ready(&repo, number, self.verdict)
            .map(|_| ())
            .map_err(|error| error.to_string())
    }
}

/// `owner/repo#51` as the forge names it.
pub fn split_target(target: &str) -> Result<(String, u64), String> {
    let (repo, number) = target.rsplit_once('#').ok_or_else(|| {
        format!("`{target}` is not a pull request: it should be owner/repo#number")
    })?;
    let number = number
        .parse::<u64>()
        .map_err(|_| format!("`{target}` does not end in a pull request number"))?;
    if !repo.contains('/') {
        return Err(format!(
            "`{target}` does not name an owner and a repository"
        ));
    }
    Ok((repo.to_string(), number))
}

/// Carry out what this run asked for, and report each element.
///
/// `record_dir` is the review record's directory: the log is written beside it, so
/// "already done" survives as long as the review does.
pub fn carry_out(carry: Carry<'_>, forge: &Forge, record_dir: &Path) -> Vec<Record> {
    let Carry {
        order,
        held,
        asked,
        body,
        at,
        verdict,
    } = carry;
    let wanted: Vec<OrderElement> = order
        .iter()
        .filter(|element| asked.wants(&element.verb))
        .cloned()
        .collect();
    if wanted.is_empty() {
        return Vec::new();
    }
    let mut log = CompletionLog::open(&record_dir.join("order.jsonl"));
    let mut actions = ForgeActions::new(forge, verdict);
    facty_gate::order::execute(&wanted, held, &mut actions, &mut log, body, at)
}

/// One invocation of the executor: the order to carry, what was asked for, and the
/// context a comment and a merge need.
///
/// One value rather than six positional arguments, because three of them are strings and
/// a mis-ordered pair of those compiles.
#[derive(Debug, Clone, Copy)]
pub struct Carry<'a> {
    pub order: &'a [OrderElement],
    /// The layers in force, as `pack:…` and `policy:…` strings.
    pub held: &'a [String],
    pub asked: Asked,
    pub body: &'a str,
    pub at: &'a str,
    /// What the decision concluded, which the forge checks again before merging.
    pub verdict: &'a str,
}

/// One line a person reads for each element.
pub fn render(records: &[Record]) -> String {
    records
        .iter()
        .map(|record| {
            let mark = match record.outcome {
                Outcome::Done => "done",
                Outcome::Skipped => "skipped",
                Outcome::Blocked => "blocked",
                Outcome::Failed => "failed",
            };
            format!(
                "{mark}: {} on {} — {}",
                record.verb, record.target, record.detail
            )
        })
        .collect::<Vec<_>>()
        .join("\n")
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_target_is_a_pull_request_or_it_is_an_error() {
        assert_eq!(
            split_target("facty-dev/facty#51").unwrap(),
            ("facty-dev/facty".to_string(), 51)
        );
        assert!(split_target("facty-dev/facty").is_err());
        assert!(split_target("facty#51").is_err());
        assert!(split_target("facty-dev/facty#abc").is_err());
    }

    #[test]
    fn a_run_that_asked_for_nothing_asks_for_no_comment_and_no_label() {
        let asked = Asked::default();
        assert!(!asked.wants("comment"));
        assert!(!asked.wants("add_label"));
        // but the statement is always carried
        assert!(asked.wants("recommend_merge"));
    }
}
