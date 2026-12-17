//! Run records: what a code loop did, kept where a screen can read it.
//!
//! A run is the third artifact in the chain. The tree says what should become
//! true, a spec says what that means for this repository, and a run says what
//! was actually attempted and what the tests said. Keeping the record beside the
//! reviews — local, under `.facty/` — is deliberate: the branch is the durable
//! part, and the record is what the dashboard reads between runs.
//!
//! The record is written whether or not the loop succeeded. A run that stalled
//! is the one worth looking at.

use std::path::{Path, PathBuf};

use serde::{Deserialize, Serialize};

use crate::StoreError;

/// Where run records live, relative to the repository they belong to.
pub const RUNS: &str = ".facty/runs";

/// Where a run says it is alive: `<RUNS>/<slice>.pid`.
///
/// The worktree is not a lock. It outlives the run that made it, so "a worktree
/// exists" says a run happened, not that one is happening. A pid file says
/// which, and `kill -0` says whether the process behind it still is.
pub fn pid_path(repo_root: impl AsRef<Path>, slice: &str) -> PathBuf {
    repo_root.as_ref().join(RUNS).join(format!("{slice}.pid"))
}

/// The pid of a live run of this slice, when one is going.
pub fn running(repo_root: impl AsRef<Path>, slice: &str) -> Option<u32> {
    let text = std::fs::read_to_string(pid_path(repo_root, slice)).ok()?;
    let pid: u32 = text.trim().parse().ok()?;
    let alive = std::process::Command::new("kill")
        .arg("-0")
        .arg(pid.to_string())
        .status()
        .map(|status| status.success())
        .unwrap_or(false);
    if !alive {
        return None;
    }
    // A pid can be reused, and a killed run leaves its claim behind. The
    // command line is what proves the process is ours: a run of this slice,
    // not an unrelated process that happened to inherit the number.
    let printed = std::process::Command::new("ps")
        .args(["-p", &pid.to_string(), "-o", "command="])
        .output()
        .map(|out| String::from_utf8_lossy(&out.stdout).to_string())
        .unwrap_or_default();
    let ours = printed.contains("facty") && printed.contains(slice);
    ours.then_some(pid)
}

/// Announce this process as the run of one slice, and withdraw it when the
/// process ends however it ends.
pub struct RunClaim {
    path: PathBuf,
}

impl RunClaim {
    pub fn take(repo_root: impl AsRef<Path>, slice: &str) -> Result<RunClaim, StoreError> {
        let path = pid_path(repo_root.as_ref(), slice);
        if let Some(parent) = path.parent() {
            std::fs::create_dir_all(parent)
                .map_err(|source| StoreError::Io(parent.to_path_buf(), source))?;
        }
        std::fs::write(&path, std::process::id().to_string())
            .map_err(|source| StoreError::Io(path.clone(), source))?;
        Ok(RunClaim { path })
    }
}

impl Drop for RunClaim {
    fn drop(&mut self) {
        let _ = std::fs::remove_file(&self.path);
    }
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct RunRecord {
    /// The slice this run built, keyed `slice` in the record's JSON: the
    /// runs on disk predate the word.
    #[serde(rename = "slice")]
    pub slice: String,
    pub branch: String,
    pub worktree: String,
    pub attempts: usize,
    pub green: bool,
    /// True when the loop stopped because nothing was changing.
    #[serde(default)]
    pub stalled: bool,
    /// The commit the run left on the branch, when it got that far.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub committed: Option<String>,
    /// The last thing the tests said. Kept because it is the reason for the
    /// verdict, and a record without one is an assertion.
    #[serde(default)]
    pub last_output: Vec<String>,
    pub at: String,
}

impl RunRecord {
    /// One sentence a person reads, with no code in it beyond the commit.
    pub fn outcome(&self) -> String {
        match (self.green, self.stalled) {
            (true, _) => "the tests pass".into(),
            (false, true) => "stopped: nothing was changing".into(),
            (false, false) => "stopped: out of attempts".into(),
        }
    }

    pub fn short_commit(&self) -> Option<&str> {
        self.committed.as_deref()
    }
}

pub struct RunStore {
    root: PathBuf,
}

impl RunStore {
    pub fn open(repo_root: impl AsRef<Path>) -> RunStore {
        RunStore {
            root: repo_root.as_ref().join(RUNS),
        }
    }

    pub fn root(&self) -> &Path {
        &self.root
    }

    /// A file name that sorts in time order and survives a file system.
    fn file_name(record: &RunRecord) -> String {
        let stamp: String = record
            .at
            .chars()
            .filter(|c| c.is_ascii_alphanumeric())
            .collect();
        format!("{}-{stamp}.json", record.slice)
    }

    pub fn save(&self, record: &RunRecord) -> Result<PathBuf, StoreError> {
        std::fs::create_dir_all(&self.root).map_err(|e| StoreError::Io(self.root.clone(), e))?;
        let path = self.root.join(Self::file_name(record));
        let json = serde_json::to_string_pretty(record).map_err(|e| StoreError::Json {
            path: path.clone(),
            source: e,
        })?;
        std::fs::write(&path, format!("{json}\n")).map_err(|e| StoreError::Io(path.clone(), e))?;
        Ok(path)
    }

    /// Every record, newest first by the stamp on its name.
    ///
    /// A record that will not parse is an error rather than a skip, for the
    /// same reason a broken review record is: a run that vanishes from the list
    /// would read as a run that never happened.
    pub fn list(&self) -> Result<Vec<RunRecord>, StoreError> {
        let mut records = Vec::new();
        let Ok(entries) = std::fs::read_dir(&self.root) else {
            return Ok(records);
        };
        let mut paths: Vec<PathBuf> = entries
            .filter_map(|entry| entry.ok().map(|entry| entry.path()))
            .filter(|path| path.extension().is_some_and(|ext| ext == "json"))
            .collect();
        paths.sort();
        for path in paths {
            let text =
                std::fs::read_to_string(&path).map_err(|e| StoreError::Io(path.clone(), e))?;
            let record = serde_json::from_str(&text).map_err(|source| StoreError::Json {
                path: path.clone(),
                source,
            })?;
            records.push(record);
        }
        records.reverse();
        Ok(records)
    }

    /// The most recent run of one slice.
    pub fn latest(&self, slice: &str) -> Result<Option<RunRecord>, StoreError> {
        Ok(self
            .list()?
            .into_iter()
            .find(|record| record.slice == slice))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn scratch(name: &str) -> PathBuf {
        let dir = std::env::temp_dir().join(format!("facty-runs-{}-{name}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(&dir).expect("scratch");
        dir
    }

    fn record(slice: &str, at: &str, green: bool) -> RunRecord {
        RunRecord {
            slice: slice.into(),
            branch: format!("facty/{slice}"),
            worktree: "/tmp/wt".into(),
            attempts: 2,
            green,
            stalled: !green,
            committed: green.then(|| "abc1234".to_string()),
            last_output: vec!["not done yet".into()],
            at: at.into(),
        }
    }

    #[test]
    fn a_record_reads_back_as_the_document_it_was() {
        let root = scratch("roundtrip");
        let store = RunStore::open(&root);
        let written = record("EXP-1", "2026-12-11T10:00:00Z", false);

        let path = store.save(&written).expect("save");
        assert!(path.starts_with(root.join(".facty/runs")));
        let read = store.list().expect("list");
        assert_eq!(read, vec![written]);
    }

    #[test]
    fn the_list_is_newest_first() {
        let root = scratch("order");
        let store = RunStore::open(&root);
        for (at, green) in [
            ("2026-12-10T09:00:00Z", false),
            ("2026-12-11T09:00:00Z", true),
            ("2026-12-09T09:00:00Z", false),
        ] {
            store.save(&record("EXP-1", at, green)).unwrap();
        }

        let listed = store.list().unwrap();
        let order: Vec<&str> = listed.iter().map(|r| r.at.as_str()).collect();
        assert_eq!(
            order,
            vec![
                "2026-12-11T09:00:00Z",
                "2026-12-10T09:00:00Z",
                "2026-12-09T09:00:00Z"
            ]
        );
        assert!(store.latest("EXP-1").unwrap().unwrap().green);
        assert_eq!(store.latest("EXP-404").unwrap(), None);
    }

    #[test]
    fn a_stalled_run_says_so_in_words() {
        let root = scratch("words");
        let store = RunStore::open(&root);
        store
            .save(&record("EXP-1", "2026-12-11T09:00:00Z", false))
            .unwrap();

        let latest = store.latest("EXP-1").unwrap().unwrap();
        assert_eq!(latest.outcome(), "stopped: nothing was changing");
        assert_eq!(latest.short_commit(), None);
    }

    #[test]
    fn a_repository_that_has_never_run_anything_is_empty_rather_than_absent() {
        let root = scratch("empty");
        let store = RunStore::open(&root);
        assert!(store.list().unwrap().is_empty());
        assert!(!store.root().exists());
    }
}
