//! The inbox: what the gate could not read, waiting for a person.
//!
//! The queue is a directory of question files ([`facty_store::questions`]), and this
//! module turns them into rows a template lays out without knowing the gate's field
//! names. The sentence a person reads is the question's own — the claim in the reason
//! registry's words, and the falsifier that would settle it — so the page cannot
//! disagree with the analysis it is asking about.
//!
//! Two things are deliberately on every row. **What would settle it**, because a
//! question nobody can answer is a complaint. And **who answered or declined**, because
//! an answer is somebody's work and the record of it is the point.

use std::path::Path;

use facty_gate::questions::{Question, Status};
use facty_store::StoreError;
use serde::Serialize;

/// One question, as the page shows it.
#[derive(Serialize, Clone)]
pub struct QuestionRow {
    pub id: String,
    /// The claim in plain language: "Description matches the diff".
    pub claim: String,
    /// The whole question, in the words it was raised with.
    pub sentence: String,
    /// What evidence would settle it.
    pub falsifier: String,
    /// `open`, `answered`, `declined`, and so on, as the page prints it.
    pub status: String,
    /// `warn` while it wants a person, `ok` when answered, `bad` when it expired.
    pub tone: &'static str,
    /// True while a person can still do something about it.
    pub waiting: bool,
    pub answer_by: Option<String>,
    pub answer_because: Option<String>,
    /// Whether the answer said the claim held, so the page can say which way it went.
    pub answer_held: Option<bool>,
    pub declined_because: Option<String>,
    /// The same instant, phrased for a table cell.
    pub when: String,
}

/// The page's data.
#[derive(Serialize)]
pub struct Page {
    pub rows: Vec<QuestionRow>,
    /// How many still want a person, which is the number the heading carries.
    pub waiting: usize,
    /// How many are settled, so a reader can tell an empty queue from an empty inbox.
    pub settled: usize,
    pub root: String,
    /// Why the inbox could not be read, when it could not.
    pub problem: Option<String>,
}

/// An empty page with the reason it is empty.
pub fn unavailable(problem: String) -> Page {
    Page {
        rows: Vec::new(),
        waiting: 0,
        settled: 0,
        root: String::new(),
        problem: Some(problem),
    }
}

/// Read the inbox. A question that will not parse is skipped by the store rather than
/// taking the whole page down: one corrupt file must not hide an operator's queue.
pub fn page(root: &Path) -> Page {
    let store = facty_store::questions::QuestionStore::open(root);
    match store.list() {
        Ok(questions) => Page {
            waiting: questions.iter().filter(|q| q.wants_a_person()).count(),
            settled: questions.iter().filter(|q| !q.wants_a_person()).count(),
            rows: questions.iter().map(row).collect(),
            root: root.display().to_string(),
            problem: None,
        },
        Err(error) => unavailable(format!("The inbox could not be read: {error}")),
    }
}

/// Answer one question, which settles the claim it was about.
///
/// The person's name comes from the form rather than from a session, because there is no
/// team tier yet and a fabricated identity would be worse than an asked one. When auth
/// lands this becomes `Authenticated(user)` and nothing else changes.
pub fn answer(root: &Path, id: &str, held: bool, because: &str, by: &str, at: &str) -> Result<Question, StoreError> {
    facty_store::questions::QuestionStore::open(root).answered(id, held, because, by, at)
}

/// Decline one question: it stays on the page as declined and settles nothing.
pub fn decline(root: &Path, id: &str, because: &str, by: &str, at: &str) -> Result<Question, StoreError> {
    facty_store::questions::QuestionStore::open(root).declined(id, &format!("{because} ({by})"), at)
}

fn row(question: &Question) -> QuestionRow {
    QuestionRow {
        id: question.id.clone(),
        claim: question.text.clone(),
        sentence: question.sentence(),
        falsifier: question.falsifier.clone(),
        status: question.status.name().to_string(),
        tone: tone(question.status),
        waiting: question.wants_a_person(),
        answer_by: question.answer.as_ref().map(|answer| answer.by.clone()),
        answer_because: question
            .answer
            .as_ref()
            .map(|answer| answer.because.clone())
            .filter(|because| !because.is_empty()),
        answer_held: question.answer.as_ref().map(|answer| answer.held),
        declined_because: match question.declined_because.is_empty() {
            true => None,
            false => Some(question.declined_because.clone()),
        },
        when: crate::strategy::when(&question.at),
    }
}

/// The class the row wears. A question that expired is not a pass, so it reads as a
/// failure rather than as settled.
fn tone(status: Status) -> &'static str {
    match status {
        Status::Open | Status::Asked => "warn",
        Status::Answered => "ok",
        Status::Declined => "mute",
        Status::Superseded | Status::Expired => "bad",
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn scratch(name: &str) -> std::path::PathBuf {
        let dir = std::env::temp_dir().join(format!("facty-inbox-page-{}-{name}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(&dir).unwrap();
        dir
    }

    /// An empty inbox says it is empty rather than looking broken, and counts nothing as
    /// waiting.
    #[test]
    fn an_empty_inbox_reads_as_empty() {
        let root = scratch("empty");
        let page = page(&root);
        assert!(page.problem.is_none(), "{:?}", page.problem);
        assert_eq!(page.waiting, 0);
        assert_eq!(page.settled, 0);
        assert!(page.rows.is_empty());
        let _ = std::fs::remove_dir_all(&root);
    }

    /// A question on the page carries what would settle it, which is the difference
    /// between a queue and a complaint.
    #[test]
    fn a_question_shows_what_would_settle_it() {
        let root = scratch("one");
        let store = facty_store::questions::QuestionStore::open(&root);
        store
            .raise(&[facty_gate::questions::Question::raised(
                "description-mismatch",
                "2026-12-15T06:00:00Z",
            )])
            .expect("raise");

        let page = page(&root);
        assert_eq!(page.waiting, 1);
        assert_eq!(page.settled, 0);
        let row = &page.rows[0];
        assert_eq!(row.status, "open");
        assert_eq!(row.tone, "warn");
        assert!(row.waiting);
        assert!(row.falsifier.contains("a description that says what the diff does"));
        assert!(row.sentence.contains("Could you settle whether"));
        let _ = std::fs::remove_dir_all(&root);
    }

    /// An answered question stays on the page with the name behind it: the record of who
    /// settled it is half the value of asking.
    #[test]
    fn an_answered_question_keeps_the_name_of_who_answered_it() {
        let root = scratch("answered");
        let store = facty_store::questions::QuestionStore::open(&root);
        let question = facty_gate::questions::Question::raised("description-mismatch", "2026-12-15T06:00:00Z");
        store.raise(std::slice::from_ref(&question)).expect("raise");
        answer(
            &root,
            &question.id,
            true,
            "the body names the files",
            "chart",
            "2026-12-15T07:00:00Z",
        )
        .expect("answer");

        let page = page(&root);
        assert_eq!(page.waiting, 0);
        assert_eq!(page.settled, 1);
        let row = &page.rows[0];
        assert_eq!(row.status, "answered");
        assert_eq!(row.tone, "ok");
        assert_eq!(row.answer_by.as_deref(), Some("chart"));
        assert_eq!(row.answer_because.as_deref(), Some("the body names the files"));
        assert_eq!(row.answer_held, Some(true));
        let _ = std::fs::remove_dir_all(&root);
    }

    /// A decline is visible as declined with its reason, and it is not counted as waiting.
    #[test]
    fn a_declined_question_is_visible_and_settled() {
        let root = scratch("declined");
        let store = facty_store::questions::QuestionStore::open(&root);
        let question = facty_gate::questions::Question::raised("description-mismatch", "2026-12-15T06:00:00Z");
        store.raise(std::slice::from_ref(&question)).expect("raise");
        decline(&root, &question.id, "generated diff", "chart", "2026-12-15T07:00:00Z").expect("decline");

        let page = page(&root);
        assert_eq!(page.waiting, 0);
        assert_eq!(page.settled, 1);
        assert_eq!(page.rows[0].status, "declined");
        assert!(
            page.rows[0]
                .declined_because
                .as_deref()
                .is_some_and(|because| because.contains("generated"))
        );
        let _ = std::fs::remove_dir_all(&root);
    }
}
