//! Questions on disk: the inbox is a directory, because it is a queue of artifacts.
//!
//! One file per question under `.facty/questions`, named by the question's id. A file
//! and not a row, for the same reason a review record is: it is committed, diffs in a
//! pull request, and survives the database being rebuilt. The answer is part of the
//! question rather than a separate document, because an answer without its question is
//! a sentence nobody can check.

use std::path::{Path, PathBuf};

use crate::StoreError;
use facty_gate::questions::{Question, Status};

/// The inbox: where a question waits for a person.
#[derive(Debug, Clone)]
pub struct QuestionStore {
    root: PathBuf,
}

impl QuestionStore {
    /// Open the inbox under a checkout: `<repo>/.facty/questions`.
    pub fn open(repo_root: impl AsRef<Path>) -> QuestionStore {
        QuestionStore {
            root: repo_root.as_ref().join(".facty/questions"),
        }
    }

    pub fn dir(&self) -> &Path {
        &self.root
    }

    fn path(&self, id: &str) -> PathBuf {
        self.root.join(format!("{}.json", file_name(id)))
    }

    /// Every question the inbox holds, open ones first, then by id.
    ///
    /// A file that will not parse is skipped rather than failing the read: one corrupt
    /// question must not make an operator's whole queue disappear.
    pub fn list(&self) -> Result<Vec<Question>, StoreError> {
        let mut out = Vec::new();
        let Ok(entries) = std::fs::read_dir(&self.root) else {
            return Ok(out);
        };
        for entry in entries.flatten() {
            let path = entry.path();
            if path.extension().and_then(|ext| ext.to_str()) != Some("json") {
                continue;
            }
            let Ok(text) = std::fs::read_to_string(&path) else {
                continue;
            };
            if let Ok(question) = serde_json::from_str::<Question>(&text) {
                out.push(question);
            }
        }
        out.sort_by(|a, b| {
            b.wants_a_person()
                .cmp(&a.wants_a_person())
                .then(a.id.cmp(&b.id))
        });
        Ok(out)
    }

    /// The questions that still want a person.
    pub fn waiting(&self) -> Result<Vec<Question>, StoreError> {
        Ok(self
            .list()?
            .into_iter()
            .filter(Question::wants_a_person)
            .collect())
    }

    pub fn read(&self, id: &str) -> Result<Question, StoreError> {
        let path = self.path(id);
        let text =
            std::fs::read_to_string(&path).map_err(|error| StoreError::Io(path.clone(), error))?;
        serde_json::from_str(&text).map_err(|source| StoreError::Json { path, source })
    }

    pub fn save(&self, question: &Question) -> Result<PathBuf, StoreError> {
        std::fs::create_dir_all(&self.root)
            .map_err(|error| StoreError::Io(self.root.clone(), error))?;
        let path = self.path(&question.id);
        let json = serde_json::to_string_pretty(question).map_err(|source| StoreError::Json {
            path: path.clone(),
            source,
        })?;
        std::fs::write(&path, format!("{json}\n"))
            .map_err(|error| StoreError::Io(path.clone(), error))?;
        Ok(path)
    }

    /// Write the questions a decision raised, leaving any already-answered one alone.
    ///
    /// A question is about a claim, not about one run of the gate: re-judging the same
    /// change must not throw away the answer somebody already gave.
    pub fn raise(&self, questions: &[Question]) -> Result<Vec<Question>, StoreError> {
        let existing = self.list()?;
        let mut written = Vec::new();
        for question in questions {
            if existing
                .iter()
                .any(|known| known.id == question.id && !known.status.wants_a_person())
            {
                continue;
            }
            self.save(question)?;
            written.push(question.clone());
        }
        Ok(written)
    }

    /// Answer one question, and say whether it was still open.
    pub fn answered(
        &self,
        id: &str,
        held: bool,
        because: &str,
        by: &str,
        at: &str,
    ) -> Result<Question, StoreError> {
        let question = self.read(id)?.answered(held, because, by, at);
        self.save(&question)?;
        Ok(question)
    }

    /// Decline one question: visible as declined, never silently closed.
    pub fn declined(&self, id: &str, because: &str, at: &str) -> Result<Question, StoreError> {
        let question = self.read(id)?.declined(because, at);
        self.save(&question)?;
        Ok(question)
    }

    /// The facts the inbox can contribute: every answered question, as evidence.
    ///
    /// A declined question contributes nothing, and that is deliberate — a decline is an
    /// answer about the question, not about the change.
    pub fn facts(&self) -> Result<Vec<facty_model::Fact>, StoreError> {
        Ok(self
            .list()?
            .iter()
            .filter(|question| question.status == Status::Answered)
            .filter_map(Question::fact)
            .collect())
    }
}

/// A question id as a filename: the id already reads `q:<slug>`, and a colon is not
/// portable in a path.
fn file_name(id: &str) -> String {
    id.replace(':', "-")
}

#[cfg(test)]
mod tests {
    use super::*;

    fn scratch(name: &str) -> PathBuf {
        let dir = std::env::temp_dir().join(format!("facty-inbox-{}-{name}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(&dir).unwrap();
        dir
    }

    /// An answered question stays answered when the gate runs again: the answer is
    /// somebody's work, and re-judging a change does not take it back.
    #[test]
    fn re_judging_does_not_throw_away_an_answer() {
        let root = scratch("keep");
        let store = QuestionStore::open(&root);
        let question = Question::raised("description-mismatch", "2026-12-15T06:00:00Z");
        store.raise(std::slice::from_ref(&question)).expect("raise");
        store
            .answered(
                &question.id,
                true,
                "the body lists the files",
                "chart",
                "t1",
            )
            .expect("answer");

        let again = store
            .raise(std::slice::from_ref(&question))
            .expect("raise again");
        assert!(again.is_empty(), "an answered question is not replaced");
        assert_eq!(store.read(&question.id).unwrap().status, Status::Answered);
        let _ = std::fs::remove_dir_all(&root);
    }

    /// A decline is on the page as a decline, with the reason.
    #[test]
    fn a_declined_question_reads_as_declined_and_contributes_no_fact() {
        let root = scratch("declined");
        let store = QuestionStore::open(&root);
        let question = Question::raised("description-mismatch", "2026-12-15T06:00:00Z");
        store.raise(std::slice::from_ref(&question)).expect("raise");
        store
            .declined(
                &question.id,
                "generated diff, nobody wrote a description",
                "t1",
            )
            .expect("decline");

        let listed = store.read(&question.id).expect("read");
        assert_eq!(listed.status, Status::Declined);
        assert!(listed.declined_because.contains("generated"));
        assert!(
            store.waiting().expect("waiting").is_empty(),
            "it wants nobody now"
        );
        assert!(
            store.facts().expect("facts").is_empty(),
            "a decline settles nothing"
        );
        let _ = std::fs::remove_dir_all(&root);
    }
}
