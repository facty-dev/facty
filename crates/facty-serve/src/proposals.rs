//! A proposal is a draft, not a record.
//!
//! Asking a model for slices costs a call and takes as long as it takes; the
//! answer has to outlive the request that asked for it without becoming part of
//! the tree. So it lands as one file beside the cache, keyed by the bet, and the
//! page reads the newest one.
//!
//! Nothing here writes the tree. Accepting a proposal is a separate act by a
//! person, through the form that already exists, and that is what keeps the
//! dashboard's two roles apart: it can *ask* on the operator's behalf, and it
//! cannot *decide* for them.
//!
//! The call itself goes through `facty_gate`, the same client the command line
//! uses, with the same cache. There is no second way to reach a model here
//! (ADR-0026), so a question asked from a page and one asked from a terminal
//! share an answer.

use std::path::{Path, PathBuf};

use facty_gate::slices::{self, Judged};
use facty_store::strategy::StrategyStore;
use serde::{Deserialize, Serialize};

/// One draft, with what made it.
///
/// The provenance is part of the answer: a person deciding whether to trust a
/// proposal is entitled to know which model wrote it and when, and whether it
/// cost anything at all.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct Draft {
    /// When it was asked for.
    pub at: String,
    /// The model that answered.
    pub model: String,
    /// What the tree did with each slice.
    pub judged: Judged,
}

/// A question that was asked and could not be answered.
///
/// A live ask runs on the queue, off the request, so its failure would land
/// nowhere a person looks. It is kept beside the draft it did not become, and
/// the page reads it back: a button that spends a call owes an answer either way.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct Failed {
    /// When it was tried.
    pub at: String,
    /// What went wrong, in the words the client gave.
    pub reason: String,
}

/// Where a solution's failed question lives: beside its draft.
pub fn failed_path(root: &Path, solution: &str) -> PathBuf {
    root.join(".facty/proposals").join(format!("{solution}.error.json"))
}

/// Keep `reason` as the last thing this solution's question hit.
pub fn write_failure(root: &Path, solution: &str, reason: &str) -> Result<(), String> {
    let path = failed_path(root, solution);
    if let Some(dir) = path.parent() {
        std::fs::create_dir_all(dir).map_err(|e| e.to_string())?;
    }
    let failed = Failed {
        at: jiff::Timestamp::now().to_string(),
        reason: reason.to_string(),
    };
    let json = serde_json::to_string_pretty(&failed).map_err(|e| e.to_string())?;
    std::fs::write(&path, format!("{json}\n")).map_err(|e| e.to_string())
}

/// The last failure, if the last thing that happened was one.
pub fn read_failure(root: &Path, solution: &str) -> Option<Failed> {
    let text = std::fs::read_to_string(failed_path(root, solution)).ok()?;
    serde_json::from_str(&text).ok()
}

/// Forget a failure, so a stale one does not outlive the question that replaces it.
pub fn clear_failure(root: &Path, solution: &str) {
    let _ = std::fs::remove_file(failed_path(root, solution));
}

/// Where a bet's draft lives. Beside the cache, which is machine-local state
/// like a draft is: `.facty/` is not committed, and a draft that were would read
/// as a decision somebody made.
pub fn path(root: &Path, solution: &str) -> PathBuf {
    root.join(".facty/proposals").join(format!("{solution}.json"))
}

/// Ask for slices at a bet and keep the draft.
///
/// Blocking on purpose: every caller runs it off the request thread (the
/// dashboard's queued job). `live` is the switch the command line takes too —
/// without it only a pinned answer is read, so asking twice costs nothing and a
/// page can offer the button without surprising anybody.
pub fn ask(root: &Path, solution: &str, live: bool) -> Result<Draft, String> {
    let tree = StrategyStore::open(root)
        .load()
        .map_err(|e| e.to_string())?
        .unwrap_or_default();
    let mut cache = facty_gate::SenseCache::new(&root.join(".facty/claims"));
    cache.live = live;
    // Named for the spend ledger, so a reader can tell a page's question from a
    // terminal's.
    cache.op = "dashboard_propose_slices".into();
    let judged = slices::ask(&cache, &tree, solution).map_err(|error| error.to_string())?;
    // An answer replaces whatever the last attempt failed at.
    clear_failure(root, solution);
    let draft = Draft {
        at: jiff::Timestamp::now().to_string(),
        model: cache.model.clone(),
        judged,
    };
    write(root, &draft)?;
    Ok(draft)
}

/// Keep one draft, replacing the bet's previous one.
///
/// Replacing rather than appending on purpose: a draft is a question's latest
/// answer, not a history. What a person did about it lives in the tree, with a
/// commit behind it.
pub fn write(root: &Path, draft: &Draft) -> Result<PathBuf, String> {
    let path = path(root, &draft.judged.solution);
    if let Some(parent) = path.parent() {
        std::fs::create_dir_all(parent).map_err(|e| format!("cannot keep a draft in {}: {e}", parent.display()))?;
    }
    let body = serde_json::to_string_pretty(draft).map_err(|e| e.to_string())?;
    std::fs::write(&path, format!("{body}\n"))
        .map_err(|e| format!("cannot keep a draft at {}: {e}", path.display()))?;
    Ok(path)
}

/// The bet's newest draft, when there is one. An unreadable draft is reported as
/// absent: the page's job is to show the tree, and a stale file is not a reason
/// to fail the screen.
pub fn read(root: &Path, solution: &str) -> Option<Draft> {
    let text = std::fs::read_to_string(path(root, solution)).ok()?;
    serde_json::from_str(&text).ok()
}

#[cfg(test)]
mod tests {
    use super::*;

    fn scratch(name: &str) -> PathBuf {
        let dir = std::env::temp_dir().join(format!("facty-drafts-{}-{name}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(&dir).expect("scratch");
        dir
    }

    fn draft(solution: &str) -> Draft {
        Draft {
            at: "2026-12-13T00:00:00Z".into(),
            model: "a-model".into(),
            judged: Judged {
                solution: solution.into(),
                accepted: vec![slices::Accepted {
                    statement: "a reviewer reads the verdict first".into(),
                    journey: Some("a reviewer opens a pull request".into()),
                    measure: "reviews read before the diff".into(),
                    passes_when: "at least 1".into(),
                    source: "reviews:ready".into(),
                }],
                refused: Vec::new(),
                wrote: false,
            },
        }
    }

    /// A draft survives the round trip, so a page can show what the model said
    /// after the request that asked has gone.
    #[test]
    fn a_draft_reads_back_with_what_made_it() {
        let dir = scratch("round-trip");
        write(&dir, &draft("SOL-1")).expect("write");
        let back = read(&dir, "SOL-1").expect("read");
        assert_eq!(back.model, "a-model");
        assert_eq!(back.judged.accepted.len(), 1);
        assert!(!back.judged.wrote, "a draft never claims to have written");
        assert!(read(&dir, "SOL-9").is_none(), "an unasked bet has no draft");
    }

    /// Setting a bet's draft replaces it rather than growing a history: the
    /// history is the tree, with commits behind it.
    #[test]
    fn the_second_question_replaces_the_first_answer() {
        let dir = scratch("replace");
        write(&dir, &draft("SOL-1")).expect("first");
        let mut newer = draft("SOL-1");
        newer.at = "2026-12-14T00:00:00Z".into();
        write(&dir, &newer).expect("second");
        assert_eq!(std::fs::read_dir(dir.join(".facty/proposals")).unwrap().count(), 1);
        assert_eq!(read(&dir, "SOL-1").unwrap().at, "2026-12-14T00:00:00Z");
    }
}
