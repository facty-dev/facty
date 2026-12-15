//! The sync watermark: what a projection was derived from, and whether the
//! artifacts have moved since.
//!
//! A projection is a convenience and an artifact is the truth, so the two
//! disagree the moment somebody edits the tree or the gate writes a new record.
//! The page has to say which of the three states it is in — nothing to project,
//! projected and current, projected and behind — because an empty table reads as
//! a confident zero and a stale one reads as a fact.
//!
//! Staleness is decided by a **digest**, not by a clock. A mtime is whatever the
//! last checkout said, and a timestamp only proves that a sync happened, not that
//! it saw the current bytes. The digest names the exact content the rows were
//! derived from, so a one-character edit is visible and a `git checkout` that
//! changed nothing is not.

use sha2::{Digest, Sha256};

use laravel::db;
use serde::Serialize;

/// The two projections the dashboard makes, named as the rows name them.
pub const STRATEGY: &str = "strategy";
pub const JUDGEMENT: &str = "judgement";

/// What the last sync saw, and how it compares with what is on disk now.
///
/// `projected` is absent when no sync has ever run, which is a different claim
/// from "a sync ran and found nothing".
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct Watermark {
    pub name: String,
    pub at: Option<String>,
    pub projected: Option<i64>,
    /// How many items the artifacts hold now.
    pub present: usize,
    /// True when a sync ran and the artifacts are byte-identical to what it saw.
    pub current: bool,
}

impl Watermark {
    /// The line a reader gets, in the one sentence that answers *can I trust what
    /// this page shows*. `noun` is the plural the page uses for its items.
    pub fn saying(&self, noun: &str) -> String {
        match (&self.at, self.projected) {
            (None, _) if self.present == 0 => {
                format!("Nothing to project yet: there are no {noun} on disk.")
            }
            (None, _) => format!(
                "The {noun} on disk have never been projected, so this page is showing nothing rather than none. Run cargo xtask serve sync and it fills from them."
            ),
            (Some(at), Some(projected)) if self.current => {
                format!("Projected {projected} {noun} at {at}, and nothing has changed since.")
            }
            (Some(at), Some(projected)) => format!(
                "The last projection, at {at}, saw {projected} {noun}; there are {} on disk now, so this page is behind them. Run cargo xtask serve sync to catch up.",
                self.present
            ),
            (Some(at), None) => {
                format!("The last projection at {at} is not readable. Run cargo xtask serve sync again.")
            }
        }
    }

    /// True when the page must warn rather than report: a projection that is
    /// behind, or one that has never run, is not evidence about the repository.
    ///
    /// A tree that will not parse counts here too — it projects nothing, so a
    /// previous projection's rows are now about a document nobody can read. The
    /// only quiet case is a repository with neither artifacts nor a projection.
    pub fn behind(&self) -> bool {
        !self.current && (self.present > 0 || self.at.is_some())
    }

    /// What a stale projection's warning is worth: `ok` when the page can be
    /// trusted, `warn` when it cannot.
    pub fn tone(&self) -> &'static str {
        match self.behind() {
            true => "warn",
            false => "ok",
        }
    }
}

/// The digest of a sequence of parts, each length-prefixed so that no two
/// different sequences can hash the same bytes.
pub fn digest(parts: impl IntoIterator<Item = String>) -> String {
    let mut hasher = Sha256::new();
    for part in parts {
        hasher.update((part.len() as u64).to_be_bytes());
        hasher.update(part.as_bytes());
    }
    hex(&hasher.finalize())
}

/// The digest of one artifact's bytes. Used where the artifact is a file a person
/// may have edited by hand, so the hash is of exactly what is on disk.
pub fn digest_of_bytes(bytes: &[u8]) -> String {
    hex(&Sha256::digest(bytes))
}

fn hex(bytes: &[u8]) -> String {
    let mut out = String::with_capacity(bytes.len() * 2);
    for byte in bytes {
        out.push_str(&format!("{byte:02x}"));
    }
    out
}

/// Record what a sync saw. One row per projection, replaced in place: the
/// question is what the *last* sync saw, not every sync that ever ran.
pub async fn record(name: &str, digest: &str, rows: usize) -> Result<(), String> {
    let rows = rows as i64;
    let at = jiff::Timestamp::now().to_string();
    db::query!(
        "insert into projection_syncs (name, digest, rows, at, created_at, updated_at) \
         values ({name}, {digest}, {rows}, {at}, now(), now()) \
         on conflict (name) do update set digest = excluded.digest, rows = excluded.rows, \
         at = excluded.at, updated_at = now()"
    )
    .statement()
    .await
    .map_err(|e| e.to_string())?;
    Ok(())
}

/// The row a previous sync wrote, if there is one.
pub async fn recorded(name: &str) -> Result<Option<(String, i64, String)>, String> {
    #[derive(db::FromRow)]
    struct Row {
        digest: String,
        rows: i64,
        at: String,
    }

    let rows = db::query!("select digest, rows, at from projection_syncs where name = {name}")
        .select_as::<Row>()
        .await
        .map_err(|e| e.to_string())?;

    Ok(rows.into_iter().map(|row| (row.digest, row.rows, row.at)).next())
}

/// The watermark for one projection, from the digest of the artifacts on disk.
pub async fn watermark(name: &str, digest_now: &str, present: usize) -> Watermark {
    match recorded(name).await {
        Ok(Some((digest, rows, at))) => Watermark {
            name: name.to_string(),
            current: digest == digest_now,
            at: Some(at),
            projected: Some(rows),
            present,
        },
        Ok(None) => Watermark {
            name: name.to_string(),
            at: None,
            projected: None,
            present,
            current: false,
        },
        // A database that will not answer is not a fresh projection either.
        Err(_) => Watermark {
            name: name.to_string(),
            at: None,
            projected: None,
            present,
            current: false,
        },
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn fresh() -> Watermark {
        Watermark {
            name: JUDGEMENT.to_string(),
            at: Some("2026-12-15T03:20:00Z".to_string()),
            projected: Some(12),
            present: 12,
            current: true,
        }
    }

    #[test]
    fn a_current_projection_says_so_and_carries_no_warning() {
        assert_eq!(
            fresh().saying("verdicts"),
            "Projected 12 verdicts at 2026-12-15T03:20:00Z, and nothing has changed since."
        );
        assert_eq!(fresh().tone(), "ok");
        assert!(!fresh().behind());
    }

    #[test]
    fn a_projection_behind_the_artifacts_names_both_counts() {
        let behind = Watermark {
            present: 14,
            current: false,
            ..fresh()
        };
        let saying = behind.saying("verdicts");
        assert!(saying.contains("saw 12 verdicts"), "{saying}");
        assert!(saying.contains("there are 14 on disk now"), "{saying}");
        assert_eq!(behind.tone(), "warn");
        assert!(behind.behind());
    }

    #[test]
    fn a_projection_that_never_ran_is_not_a_zero() {
        let never = Watermark {
            at: None,
            projected: None,
            current: false,
            ..fresh()
        };
        assert!(never.saying("verdicts").contains("have never been projected"));
        assert_eq!(never.tone(), "warn");
    }

    #[test]
    fn nothing_on_disk_and_nothing_projected_is_still_a_plain_answer() {
        let empty = Watermark {
            at: None,
            projected: None,
            present: 0,
            current: false,
            ..fresh()
        };
        assert_eq!(
            empty.saying("verdicts"),
            "Nothing to project yet: there are no verdicts on disk."
        );
        // Nothing to be behind: an empty repository is not a stale projection.
        assert_eq!(empty.tone(), "ok");
    }

    #[test]
    fn a_digest_separates_parts_that_would_concatenate_the_same() {
        let a = digest(["ab".to_string(), "c".to_string()]);
        let b = digest(["a".to_string(), "bc".to_string()]);
        assert_ne!(a, b);
        assert_eq!(a.len(), 64);
    }
}

#[cfg(test)]
mod more_tests {
    use super::*;

    #[test]
    fn a_tree_that_no_longer_parses_is_not_a_quiet_page() {
        let broken = Watermark {
            name: STRATEGY.to_string(),
            at: Some("2026-12-15T03:20:00Z".to_string()),
            projected: Some(12),
            present: 0,
            current: false,
        };
        assert!(broken.behind());
        assert_eq!(broken.tone(), "warn");
        assert!(broken.saying("slices").contains("there are 0 on disk now"));
    }

    #[test]
    fn a_digest_of_bytes_is_the_same_digest_every_time() {
        assert_eq!(digest_of_bytes(b"{\"goal\":null}"), digest_of_bytes(b"{\"goal\":null}"));
        assert_ne!(digest_of_bytes(b"a"), digest_of_bytes(b"a "));
    }
}
