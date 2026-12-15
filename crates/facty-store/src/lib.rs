//! The on-disk artifact stores — cases and review records.
//!
//! Three stores, three lifetimes. A case is the substrate in ADR-0019 and lives
//! in git; a review record is the decision a gate run rendered, kept under
//! `.facty/reviews/` so a screen can show it without paying for another run
//! ([`review`]); the intent tree is a committed artifact at
//! `strategy/tree.json` ([`strategy`]); a run record is what a code loop did
//! ([`run`]). [`spec`] turns a slice and the repository's ontology into the
//! document that says what implementing it means.
//!
//! ## The case store
//!
//! Per ADR-0019: git is the system of record. A case is a branch; a worktree
//! per case gives concurrent sessions their own checkout; every write is a
//! commit, so audit = the commit log and replay = checkout. The files are the
//! artifact model in its file projection:
//!
//! ```text
//! cases/<case>/
//!   case.json           # {id, bundle, bundleVersion, fingerprint, engineVersion, created}
//!   facts.json          # Fact docs (evidence + derived)
//!   derivations.json    # Derivation docs (the lineage)
//!   questions.json      # OpenQuestion docs opened at runtime
//!   pack/{rules,hypotheses,constraints,questions}.json
//!   verdicts/<phase>.json
//! ```
//!
//! The store shells to the `git` binary: the same porcelain the Python store
//! uses, no C dependency, and the working tree stays inspectable. A later
//! slice can swap the plumbing for gitoxide without changing this surface.

pub mod phase;
pub mod questions;
pub mod review;
pub mod run;
pub mod signal;
pub mod spec;
pub mod strategy;

use std::collections::BTreeMap;
use std::path::{Path, PathBuf};
use std::process::Command;

use facty_bundle::Bundle;
use facty_engine::{Pack, State};
use facty_model::{Derivation, Fact, Question, doc_type};
use serde::{Deserialize, Serialize};
use serde_json::Value;
use thiserror::Error;

pub const WORKTREES: &str = ".facty/worktrees";
const IDENTITY: [&str; 4] = ["-c", "user.name=facty", "-c", "user.email=facty@localhost"];

#[derive(Debug, Error)]
pub enum StoreError {
    #[error("{0}: {1}")]
    Io(PathBuf, #[source] std::io::Error),
    #[error("{path}: invalid JSON: {source}")]
    Json {
        path: PathBuf,
        #[source]
        source: serde_json::Error,
    },
    #[error("git: {0}")]
    Git(String),
    #[error(transparent)]
    Bundle(#[from] facty_bundle::BundleError),
    #[error("no case named {0}")]
    NoCase(String),
    #[error("case {0} already exists")]
    Exists(String),
    #[error("invalid case id: {0}")]
    InvalidId(String),
    #[error("not a facty store (no .git): {0}")]
    NotAStore(PathBuf),
    #[error("engine rejected the pack: {0}")]
    Engine(String),
}

/// The case registry document (`case.json` on the case branch).
#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct CaseInfo {
    pub id: String,
    pub bundle: String,
    pub bundle_version: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub fingerprint: Option<String>,
    pub engine_version: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub created: Option<String>,
}

/// Everything a case branch carries, as loaded for a run.
#[derive(Debug, Clone)]
pub struct CaseFiles {
    pub info: CaseInfo,
    pub pack: Pack,
    pub facts: Vec<Fact>,
    pub derivations: Vec<Derivation>,
    pub questions: Vec<Question>,
}

impl CaseFiles {
    /// A fresh run state seeded from the committed documents.
    pub fn state(&self) -> State {
        let mut state = State::new();
        state.insert_facts(self.facts.clone());
        for derivation in &self.derivations {
            state
                .derivations
                .insert(derivation.id.clone(), derivation.clone());
        }
        for question in &self.questions {
            state
                .open_questions
                .insert(question.id.clone(), question.clone());
        }
        state
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum WriteOutcome {
    Committed,
    Unchanged,
}

pub struct Store {
    root: PathBuf,
}

impl Store {
    /// Create (or adopt) a store repo at `root`: `git init -b main`, a
    /// `.gitignore` for machine-local state, and the initial commit every
    /// case branch starts from.
    pub fn init(root: &Path) -> Result<Store, StoreError> {
        std::fs::create_dir_all(root).map_err(|e| StoreError::Io(root.into(), e))?;
        if !root.join(".git").exists() {
            git(root, &["init", "-b", "main"])?;
        }
        let ignore_path = root.join(".gitignore");
        let mut ignore = std::fs::read_to_string(&ignore_path).unwrap_or_default();
        if !ignore.lines().any(|line| line.trim() == ".facty/") {
            ignore.push_str(".facty/\n");
            std::fs::write(&ignore_path, ignore)
                .map_err(|e| StoreError::Io(ignore_path.clone(), e))?;
        }
        if has_changes(root)? {
            git(root, &["add", ".gitignore"])?;
            commit(root, "store: init")?;
        }
        Ok(Store {
            root: root.to_path_buf(),
        })
    }

    /// Open an existing store repo.
    pub fn open(root: &Path) -> Result<Store, StoreError> {
        if !root.join(".git").exists() {
            return Err(StoreError::NotAStore(root.to_path_buf()));
        }
        Ok(Store {
            root: root.to_path_buf(),
        })
    }

    pub fn root(&self) -> &Path {
        &self.root
    }

    /// The worktree checkout of one case (the directory a session works in).
    pub fn worktree_path(&self, id: &str) -> PathBuf {
        self.root.join(WORKTREES).join(id)
    }

    /// The case directory inside its worktree.
    pub fn case_dir(&self, id: &str) -> PathBuf {
        self.worktree_path(id).join("cases").join(id)
    }

    /// Cases as branch names under `case/`.
    pub fn list_cases(&self) -> Result<Vec<String>, StoreError> {
        let out = git(
            &self.root,
            &[
                "for-each-ref",
                "--format=%(refname:short)",
                "refs/heads/case/",
            ],
        )?;
        let mut cases: Vec<String> = out
            .lines()
            .filter_map(|line| line.trim().strip_prefix("case/"))
            .map(str::to_string)
            .collect();
        cases.sort();
        Ok(cases)
    }

    /// Create a case branch + worktree from a verified bundle and commit the
    /// pack. Fails closed: an unsigned or tampered bundle is refused by
    /// `Bundle::load` before anything is written.
    pub fn create_case(&self, id: &str, bundle: &Bundle) -> Result<PathBuf, StoreError> {
        validate_id(id)?;
        let branch = format!("case/{id}");
        if self.branch_exists(&branch)? {
            return Err(StoreError::Exists(id.to_string()));
        }
        let worktree = self.worktree_path(id);
        if worktree.exists() {
            return Err(StoreError::Exists(worktree.display().to_string()));
        }
        if let Some(parent) = worktree.parent() {
            std::fs::create_dir_all(parent).map_err(|e| StoreError::Io(parent.into(), e))?;
        }
        let worktree_arg = worktree
            .to_str()
            .ok_or_else(|| StoreError::Git("worktree path is not UTF-8".into()))?;
        git(
            &self.root,
            &["worktree", "add", "-b", &branch, worktree_arg, "main"],
        )?;

        let case_dir = self.case_dir(id);
        std::fs::create_dir_all(case_dir.join("pack"))
            .map_err(|e| StoreError::Io(case_dir.clone(), e))?;
        std::fs::create_dir_all(case_dir.join("verdicts"))
            .map_err(|e| StoreError::Io(case_dir.clone(), e))?;

        let mut by_type: BTreeMap<String, Vec<Value>> = BTreeMap::new();
        for doc in &bundle.docs {
            if let Some(kind) = doc_type(doc) {
                by_type
                    .entry(kind.to_string())
                    .or_default()
                    .push(doc.clone());
            }
        }
        let mut pack_docs = |kind: &str| -> Vec<Value> {
            let mut docs = by_type.remove(kind).unwrap_or_default();
            docs.sort_by_key(|doc| {
                doc.get("id")
                    .and_then(Value::as_str)
                    .unwrap_or("")
                    .to_string()
            });
            docs
        };

        let info = CaseInfo {
            id: id.to_string(),
            bundle: bundle.manifest.id.clone(),
            bundle_version: bundle.manifest.version.clone(),
            fingerprint: Some(bundle.manifest.fingerprint.clone()),
            engine_version: format!("facty {}", env!("CARGO_PKG_VERSION")),
            created: bundle.manifest.created.clone(),
        };
        write_json(&case_dir.join("case.json"), &info)?;
        write_json(&case_dir.join("facts.json"), &Vec::<Value>::new())?;
        write_json(&case_dir.join("derivations.json"), &Vec::<Value>::new())?;
        write_json(&case_dir.join("questions.json"), &Vec::<Value>::new())?;
        for (kind, file) in [
            ("Rule", "rules.json"),
            ("Hypothesis", "hypotheses.json"),
            ("Constraint", "constraints.json"),
            ("Question", "questions.json"),
        ] {
            write_json(&case_dir.join("pack").join(file), &pack_docs(kind))?;
        }

        git(&worktree, &["add", "."])?;
        if has_changes(&worktree)? {
            commit(
                &worktree,
                &format!(
                    "case: create {id} from {}@{}",
                    bundle.manifest.id, bundle.manifest.version
                ),
            )?;
        }
        Ok(worktree)
    }

    /// Load the committed documents of a case.
    pub fn read_case(&self, id: &str) -> Result<CaseFiles, StoreError> {
        let case_dir = self.case_dir(id);
        if !case_dir.exists() {
            return Err(StoreError::NoCase(id.to_string()));
        }
        let info: CaseInfo = read_json(&case_dir.join("case.json"))?;
        let facts: Vec<Fact> = read_json(&case_dir.join("facts.json"))?;
        let derivations: Vec<Derivation> = read_json(&case_dir.join("derivations.json"))?;
        let questions: Vec<Question> = read_json(&case_dir.join("questions.json"))?;

        let mut docs: Vec<Value> = Vec::new();
        for file in [
            "rules.json",
            "hypotheses.json",
            "constraints.json",
            "questions.json",
        ] {
            let path = case_dir.join("pack").join(file);
            if path.exists() {
                let mut part: Vec<Value> = read_json(&path)?;
                docs.append(&mut part);
            }
        }
        let pack = Pack::from_docs(&docs).map_err(StoreError::Engine)?;
        Ok(CaseFiles {
            info,
            pack,
            facts,
            derivations,
            questions,
        })
    }

    /// Merge evidence facts into the case and commit. Returns how many ids
    /// were new.
    pub fn add_facts(&self, id: &str, facts: Vec<Fact>) -> Result<usize, StoreError> {
        let case_dir = self.case_dir(id);
        let path = case_dir.join("facts.json");
        let existing: Vec<Fact> = if path.exists() {
            read_json(&path)?
        } else {
            Vec::new()
        };
        let mut by_id: BTreeMap<String, Fact> =
            existing.into_iter().map(|f| (f.id.clone(), f)).collect();
        let mut added = 0;
        for fact in facts {
            if !by_id.contains_key(&fact.id) {
                added += 1;
            }
            by_id.insert(fact.id.clone(), fact);
        }
        write_docs(&path, by_id.values().map(Fact::to_doc).collect())?;
        let worktree = self.worktree_path(id);
        git(&worktree, &["add", "."])?;
        if has_changes(&worktree)? {
            commit(&worktree, &format!("case {id}: add {added} fact(s)"))?;
        }
        Ok(added)
    }

    /// Persist a run: facts (now including derived), derivations, open
    /// questions and the verdict, then commit. A replay that changes nothing
    /// commits nothing.
    pub fn write_run(
        &self,
        id: &str,
        phase: &str,
        state: &State,
        verdict: &Value,
    ) -> Result<WriteOutcome, StoreError> {
        let case_dir = self.case_dir(id);
        write_docs(
            &case_dir.join("facts.json"),
            state.facts.values().map(Fact::to_doc).collect(),
        )?;
        write_docs(
            &case_dir.join("derivations.json"),
            state.derivations.values().map(Derivation::to_doc).collect(),
        )?;
        write_docs(
            &case_dir.join("questions.json"),
            state
                .open_questions
                .values()
                .map(|q| q.to_doc("OpenQuestion"))
                .collect(),
        )?;
        write_json(
            &case_dir.join("verdicts").join(format!("{phase}.json")),
            verdict,
        )?;
        let worktree = self.worktree_path(id);
        git(&worktree, &["add", "."])?;
        if has_changes(&worktree)? {
            commit(&worktree, &format!("run phase {phase}: {id}"))?;
            Ok(WriteOutcome::Committed)
        } else {
            Ok(WriteOutcome::Unchanged)
        }
    }

    /// The committed verdict of a phase, exactly as it was committed.
    pub fn read_verdict(&self, id: &str, phase: &str) -> Result<Value, StoreError> {
        read_json(
            &self
                .case_dir(id)
                .join("verdicts")
                .join(format!("{phase}.json")),
        )
    }

    fn branch_exists(&self, branch: &str) -> Result<bool, StoreError> {
        let out = git(
            &self.root,
            &["for-each-ref", "--format=%(refname:short)", "refs/heads/"],
        )?;
        Ok(out.lines().any(|line| line.trim() == branch))
    }
}

fn validate_id(id: &str) -> Result<(), StoreError> {
    let ok = !id.is_empty()
        && id
            .chars()
            .all(|c| c.is_ascii_alphanumeric() || c == '-' || c == '_');
    if ok {
        Ok(())
    } else {
        Err(StoreError::InvalidId(id.to_string()))
    }
}

fn git(dir: &Path, args: &[&str]) -> Result<String, StoreError> {
    let output = Command::new("git")
        .arg("-C")
        .arg(dir)
        .args(args)
        .output()
        .map_err(|e| StoreError::Io(dir.to_path_buf(), e))?;
    if !output.status.success() {
        return Err(StoreError::Git(format!(
            "git {}: {}",
            args.join(" "),
            String::from_utf8_lossy(&output.stderr).trim()
        )));
    }
    Ok(String::from_utf8_lossy(&output.stdout).into_owned())
}

fn commit(dir: &Path, message: &str) -> Result<(), StoreError> {
    let output = Command::new("git")
        .arg("-C")
        .arg(dir)
        .args(IDENTITY)
        .args(["commit", "-m", message])
        .output()
        .map_err(|e| StoreError::Io(dir.to_path_buf(), e))?;
    if !output.status.success() {
        return Err(StoreError::Git(format!(
            "git commit: {}",
            String::from_utf8_lossy(&output.stderr).trim()
        )));
    }
    Ok(())
}

fn has_changes(dir: &Path) -> Result<bool, StoreError> {
    let out = git(dir, &["status", "--porcelain"])?;
    Ok(!out.trim().is_empty())
}

fn write_json<T: Serialize>(path: &Path, value: &T) -> Result<(), StoreError> {
    let mut text = serde_json::to_string_pretty(value).map_err(|e| StoreError::Json {
        path: path.to_path_buf(),
        source: e,
    })?;
    text.push('\n');
    std::fs::write(path, text).map_err(|e| StoreError::Io(path.to_path_buf(), e))
}

fn write_docs(path: &Path, docs: Vec<Value>) -> Result<(), StoreError> {
    write_json(path, &docs)
}

fn read_json<T: for<'de> Deserialize<'de>>(path: &Path) -> Result<T, StoreError> {
    let text = std::fs::read_to_string(path).map_err(|e| StoreError::Io(path.to_path_buf(), e))?;
    serde_json::from_str(&text).map_err(|source| StoreError::Json {
        path: path.to_path_buf(),
        source,
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn case_ids_are_restricted() {
        assert!(validate_id("assembly-unpaid-invoice").is_ok());
        assert!(validate_id("../escape").is_err());
        assert!(validate_id("").is_err());
    }
}
