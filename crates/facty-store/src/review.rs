//! Review records: the decision a gate run left behind.
//!
//! A verdict is only worth something if a person can find it afterwards. The
//! gate used to write `decision.json` into a temporary directory and print it,
//! so a review survived as long as the directory did and nothing could list
//! what had been judged. A run now also writes a record here:
//!
//! ```text
//! .facty/reviews/<owner>-<repo>/<number>/
//!   record.json    # {repo, number, head, at, experiment, decision}
//!   diff.patch     # the changeset the decision judged
//! ```
//!
//! The record is local, like the rest of `.facty/`. The durable copy of a
//! decision is the comment the gate posts on the pull request; this directory
//! is what the dashboard reads between runs, so it can show a review without
//! paying for one. Which of the two is authoritative for a target repository is
//! a decision nobody has forced yet, and it stays visible as one.

use std::path::{Path, PathBuf};

use facty_model::{Fact, Values};

use facty_gate::Decision;
use serde::{Deserialize, Serialize};

use crate::StoreError;

/// Where review records live, relative to the repository they belong to.
pub const REVIEWS: &str = ".facty/reviews";

/// One gate run, addressed by the pull request it judged.
///
/// The envelope (`repo`, `number`, `head`, `at`) is what a screen sorts and
/// links by; the `decision` is untouched gate output, so a record replays
/// through `facty explain` exactly as the run printed it.
#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct ReviewRecord {
    /// `owner/repo`, as the forge names it.
    pub repo: String,
    pub number: u64,
    /// The commit that was judged. A record is only about the tree it names.
    #[serde(default)]
    pub head: Option<String>,
    /// The experiment this change serves, once the tree is an artifact
    /// (PRD-008 §6). Absent means nobody has claimed one yet.
    #[serde(default)]
    pub experiment: Option<String>,
    /// When the gate ran, RFC3339. The envelope is stamped; the decision it
    /// carries is not, because a decision must replay byte-identically.
    pub at: String,
    pub decision: Decision,
}

impl ReviewRecord {
    /// The directory name for this pull request: `owner-name`.
    ///
    /// The forge's separator becomes a dash. Decoding never goes backwards
    /// from a path — `repo` is read out of the record — so the collision that
    /// one-way encoding allows cannot mislabel a review.
    pub fn key(&self) -> String {
        repo_key(&self.repo)
    }

    pub fn verdict(&self) -> &str {
        &self.decision.verdict
    }

    /// A blocked verdict names at least one remedy a person can act on.
    pub fn blocked(&self) -> bool {
        self.decision.verdict == "blocked"
    }
}

/// `owner/repo` → `owner-repo`, refusing anything that could escape the
/// reviews directory.
pub fn repo_key(repo: &str) -> String {
    repo.replace('/', "-")
}

fn check_repo(repo: &str) -> Result<(), StoreError> {
    let well_formed = repo.split('/').count() == 2 && repo.split('/').all(is_segment);
    if !well_formed {
        return Err(StoreError::InvalidId(format!(
            "{repo:?} is not a repository name; expected owner/name"
        )));
    }
    Ok(())
}

/// A directory key is one path segment, so it cannot climb out of the reviews
/// directory however it was spelled.
fn check_key(key: &str) -> Result<(), StoreError> {
    if !is_segment(key) || key.contains('/') {
        return Err(StoreError::InvalidId(format!(
            "{key:?} is not a repository key; expected owner-name"
        )));
    }
    Ok(())
}

fn is_segment(part: &str) -> bool {
    !part.is_empty() && part != "." && part != ".."
}

/// The record directory for one repository.
pub struct ReviewStore {
    root: PathBuf,
}

impl ReviewStore {
    /// A store rooted at a repository checkout. Nothing is created until a
    /// record is written, so opening a store over a repository that has never
    /// been reviewed is not an error.
    pub fn open(repo_root: impl AsRef<Path>) -> ReviewStore {
        ReviewStore {
            root: repo_root.as_ref().join(REVIEWS),
        }
    }

    pub fn root(&self) -> &Path {
        &self.root
    }

    pub fn dir(&self, repo: &str, number: u64) -> PathBuf {
        self.dir_of_key(&repo_key(repo), number)
    }

    fn dir_of_key(&self, key: &str, number: u64) -> PathBuf {
        self.root.join(key).join(number.to_string())
    }

    /// Read by the directory key rather than by `owner/repo`, for a caller
    /// holding a URL segment. The record's own `repo` field is the authority
    /// on what the pull request was part of.
    pub fn read_key(&self, key: &str, number: u64) -> Result<ReviewRecord, StoreError> {
        check_key(key)?;
        self.read_path(&self.dir_of_key(key, number).join("record.json"))
    }

    pub fn diff_key(&self, key: &str, number: u64) -> Result<String, StoreError> {
        check_key(key)?;
        let path = self.dir_of_key(key, number).join("diff.patch");
        std::fs::read_to_string(&path).map_err(|e| StoreError::Io(path, e))
    }

    /// Write a record, and the changeset beside it when the caller has one.
    /// Re-reviewing a pull request replaces the previous record: the record
    /// describes the current head, and the history of verdicts is the comment
    /// thread rather than a directory of stale copies.
    pub fn save(&self, record: &ReviewRecord, diff: Option<&str>) -> Result<PathBuf, StoreError> {
        check_repo(&record.repo)?;
        let dir = self.dir(&record.repo, record.number);
        std::fs::create_dir_all(&dir).map_err(|e| StoreError::Io(dir.clone(), e))?;
        let path = dir.join("record.json");
        let json = serde_json::to_string_pretty(record).map_err(|e| StoreError::Json {
            path: path.clone(),
            source: e,
        })?;
        std::fs::write(&path, format!("{json}\n")).map_err(|e| StoreError::Io(path.clone(), e))?;
        if let Some(diff) = diff {
            let patch = dir.join("diff.patch");
            std::fs::write(&patch, diff).map_err(|e| StoreError::Io(patch, e))?;
        }
        Ok(dir)
    }

    pub fn read(&self, repo: &str, number: u64) -> Result<ReviewRecord, StoreError> {
        check_repo(repo)?;
        self.read_path(&self.dir(repo, number).join("record.json"))
    }

    fn read_path(&self, path: &Path) -> Result<ReviewRecord, StoreError> {
        read_record(path)
    }

    /// The changeset a record judged, when the run kept one.
    pub fn diff(&self, repo: &str, number: u64) -> Result<String, StoreError> {
        check_repo(repo)?;
        let path = self.dir(repo, number).join("diff.patch");
        std::fs::read_to_string(&path).map_err(|e| StoreError::Io(path, e))
    }

    /// Every record on disk, ordered by repository and then pull request.
    ///
    /// A record that will not parse is reported rather than skipped: a reviews
    /// directory that silently loses entries would let the dashboard claim
    /// "nothing has been reviewed" about work that had been.
    pub fn list(&self) -> Result<Vec<ReviewRecord>, StoreError> {
        let mut records = Vec::new();
        let Ok(repos) = std::fs::read_dir(&self.root) else {
            return Ok(records);
        };
        for repo in repos.flatten() {
            let Ok(numbers) = std::fs::read_dir(repo.path()) else {
                continue;
            };
            for number in numbers.flatten() {
                let path = number.path().join("record.json");
                if path.exists() {
                    records.push(read_record(&path)?);
                }
            }
        }
        records.sort_by(|a, b| (&a.repo, a.number).cmp(&(&b.repo, b.number)));
        Ok(records)
    }
}

fn read_record(path: &Path) -> Result<ReviewRecord, StoreError> {
    let text = std::fs::read_to_string(path).map_err(|e| StoreError::Io(path.into(), e))?;
    serde_json::from_str(&text).map_err(|source| StoreError::Json {
        path: path.into(),
        source,
    })
}

/// The review records as facts about settled work: what was judged, how it came out,
/// which paths it touched, and how old it is.
///
/// Facts and not a join, because the gate judges from facts (ADR-0027) and because the
/// store is downstream of the gate: a judgement that read this module directly would
/// invert the dependency. The caller that has both states the history and the clock.
pub fn settled_facts(root: &Path, now: &str) -> Vec<Fact> {
    let store = ReviewStore::open(root);
    let Ok(records) = store.list() else {
        return Vec::new();
    };
    let now = now.parse::<jiff::Timestamp>().ok();
    let mut facts = Vec::new();
    for record in records {
        let id = format!("{}#{}", record.repo, record.number);
        let mut push = |predicate: &str, value: &str| {
            facts.push(Fact {
                // The value is in the id: one pull request touches many paths, and an
                // id that ignored the path would keep whichever came first.
                id: format!("history:{predicate}:{id}->{value}"),
                kind: Some("history".into()),
                subject: id.clone(),
                predicate: predicate.into(),
                values: Values {
                    value_string: Some(value.to_string()),
                    ..Default::default()
                },
                confidence: Some(1.0),
                source: Some("review store".into()),
                observed_at: None,
            })
        };
        push("settled", "judged");
        push("verdict", &record.decision.verdict);
        // The diff the record kept is what says which paths it was about. A record
        // without one names no paths, and an empty set never matches a change.
        if let Ok(diff) = store.diff(&record.repo, record.number) {
            for path in facty_gate::diff_paths(&diff) {
                push("touches", &path);
            }
        }
        if let (Some(now), Ok(at)) = (now, record.at.parse::<jiff::Timestamp>()) {
            let days = now.duration_since(at).as_secs().max(0) / 86_400;
            if days > 0 {
                facts.push(Fact {
                    id: format!("history:age_days:{id}"),
                    kind: Some("history".into()),
                    subject: id.clone(),
                    predicate: "age_days".into(),
                    values: Values {
                        value_num: Some(days as f64),
                        ..Default::default()
                    },
                    confidence: Some(1.0),
                    source: Some("review store".into()),
                    observed_at: None,
                });
            }
        }
    }
    facts.sort_by(|a, b| a.id.cmp(&b.id));
    facts.dedup_by(|a, b| a.id == b.id);
    facts
}
