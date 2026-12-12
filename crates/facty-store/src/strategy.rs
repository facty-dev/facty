//! The strategy store: the intent tree, as a committed artifact.
//!
//! PRD-008 §6 puts the tree in git rather than Postgres, and the reason is the
//! same one that puts cases in git: "was this the right thing to build" has to
//! replay beside "was it built well". The tree is one document at
//! `strategy/tree.json`, not one file per node, because the invariants that
//! matter are between nodes — a solution names an opportunity that has to
//! exist — and those are checkable only against the whole tree at once.
//!
//! This store does not commit. A strategy edit is a change to what the project
//! intends, so it leaves the working tree dirty on purpose and a person decides
//! what the commit says.

use std::path::{Path, PathBuf};

use facty_model::ost::OstTree;

use crate::StoreError;

/// The tree, relative to the repository it belongs to. Defined with the
/// artifact so a message that names the path cannot drift from the store.
pub const STRATEGY: &str = facty_model::ost::TREE_PATH;

pub struct StrategyStore {
    root: PathBuf,
}

impl StrategyStore {
    pub fn open(repo_root: impl AsRef<Path>) -> StrategyStore {
        StrategyStore {
            root: repo_root.as_ref().to_path_buf(),
        }
    }

    pub fn path(&self) -> PathBuf {
        self.root.join(STRATEGY)
    }

    /// The tree, or `None` when this repository has not stated one.
    ///
    /// Absent and empty are different answers: a repository with no tree needs
    /// somebody to write one, and a repository whose tree is empty needs to be
    /// told the goal states nothing. Both are shown, neither is invented.
    pub fn load(&self) -> Result<Option<OstTree>, StoreError> {
        let path = self.path();
        if !path.exists() {
            return Ok(None);
        }
        let text = std::fs::read_to_string(&path).map_err(|e| StoreError::Io(path.clone(), e))?;
        let tree = serde_json::from_str(&text).map_err(|source| StoreError::Json {
            path: path.clone(),
            source,
        })?;
        Ok(Some(tree))
    }

    /// Write the tree, tagged as an artifact the way the rest of the model is.
    pub fn save(&self, tree: &OstTree) -> Result<PathBuf, StoreError> {
        let path = self.path();
        if let Some(parent) = path.parent() {
            std::fs::create_dir_all(parent).map_err(|e| StoreError::Io(parent.into(), e))?;
        }
        let json = serde_json::to_string_pretty(&tree.to_doc()).map_err(|e| StoreError::Json {
            path: path.clone(),
            source: e,
        })?;
        std::fs::write(&path, format!("{json}\n")).map_err(|e| StoreError::Io(path.clone(), e))?;
        Ok(path)
    }
}
