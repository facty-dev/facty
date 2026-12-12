//! Where the dashboard's artifacts live.
//!
//! One answer for every screen. `FACTY_ROOT` names the repository explicitly,
//! which is how one dashboard serves a checkout other than its own — the whole
//! point of a dashboard for a *target* repository. Otherwise the search walks
//! up from the application's base path, the way git looks for its worktree
//! root, and stops at the nearest directory that carries a marker.
//!
//! The build-time manifest path that used to sit in `catalog.rs` is gone on
//! purpose. `env!("CARGO_MANIFEST_DIR")` is baked into the binary at compile
//! time, so it names the machine that built it rather than the repository the
//! operator meant, and it cannot be pointed anywhere else at all.

use std::path::{Path, PathBuf};

/// Names the repository this dashboard renders.
pub const ROOT_VAR: &str = "FACTY_ROOT";

/// The framework's application directory. The search starts here rather than
/// at the process working directory, so an app started from elsewhere still
/// finds the checkout it belongs to.
const APP_BASE_PATH: &str = "APP_BASE_PATH";

/// A directory carrying any of these is a Facty checkout. Either one alone is
/// enough: a repository may have artifacts before it has signed bundles.
const MARKERS: [&str; 2] = [".facty", "bundles"];

#[derive(Debug, thiserror::Error, PartialEq, Eq)]
pub enum RootError {
    #[error("FACTY_ROOT names {0}, which is not a directory")]
    NotADirectory(PathBuf),
    #[error("no Facty checkout at or above {0}; set FACTY_ROOT to name one")]
    NotFound(PathBuf),
}

/// The repository to render, preferring the application's own setting.
///
/// `FACTY_ROOT` in the application's environment wins, then the process
/// environment, then the upward search. The application setting exists so a
/// test can render and edit a throwaway checkout without touching the one it
/// runs in.
pub fn configured() -> Result<PathBuf, RootError> {
    let named = laravel::config()
        .section::<crate::config::facty::Facty>()
        .root
        .clone()
        .or_else(|| std::env::var(ROOT_VAR).ok());
    match named {
        Some(named) => resolve(Some(&named)),
        None => resolve(None),
    }
}

/// The repository to render.
pub fn find() -> Result<PathBuf, RootError> {
    resolve(std::env::var(ROOT_VAR).ok().as_deref())
}

fn resolve(named: Option<&str>) -> Result<PathBuf, RootError> {
    if let Some(named) = named {
        let path = PathBuf::from(named);
        return match path.is_dir() {
            true => Ok(path),
            false => Err(RootError::NotADirectory(path)),
        };
    }
    let start = start_dir();
    find_from(&start).ok_or(RootError::NotFound(start))
}

fn start_dir() -> PathBuf {
    if let Some(base) = std::env::var_os(APP_BASE_PATH) {
        return PathBuf::from(base);
    }
    std::env::current_dir().unwrap_or_else(|_| PathBuf::from("."))
}

/// The nearest directory at or above `start` that carries a marker.
pub fn find_from(start: &Path) -> Option<PathBuf> {
    let start = start.canonicalize().unwrap_or_else(|_| start.to_path_buf());
    start
        .ancestors()
        .find(|dir| MARKERS.iter().any(|marker| dir.join(marker).exists()))
        .map(Path::to_path_buf)
}

#[cfg(test)]
mod tests {
    use super::*;

    /// The scratch directory, as the search reports it. `find_from` answers
    /// with a real path, and on macOS the temporary directory is reached
    /// through a symlink, so the expectation has to be real too.
    fn scratch(name: &str) -> PathBuf {
        let dir = std::env::temp_dir().join(format!("facty-root-{}-{name}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(&dir).expect("scratch");
        dir.canonicalize().expect("scratch is real")
    }

    #[test]
    fn the_nearest_marked_ancestor_wins() {
        let root = scratch("nearest");
        std::fs::create_dir_all(root.join(".facty")).unwrap();
        let nested = root.join("crates/app");
        std::fs::create_dir_all(&nested).unwrap();

        assert_eq!(find_from(&nested).as_deref(), Some(root.as_path()));
    }

    #[test]
    fn a_checkout_with_bundles_but_no_state_directory_is_still_a_checkout() {
        let root = scratch("bundles-only");
        std::fs::create_dir_all(root.join("bundles/demo")).unwrap();

        assert_eq!(find_from(&root).as_deref(), Some(root.as_path()));
    }

    #[test]
    fn an_unmarked_tree_has_no_answer_rather_than_a_wrong_one() {
        let root = scratch("unmarked");
        let nested = root.join("somewhere/deep");

        assert_eq!(find_from(&nested), None);
    }
}
