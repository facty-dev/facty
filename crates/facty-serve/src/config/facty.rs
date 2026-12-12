//! The dashboard's own settings.
//!
//! Read from the application's environment rather than the process's, so a test
//! can point the application at a throwaway checkout. A write test that ran
//! against the process environment would edit the repository it is testing.

use laravel::config::Env;

/// The checkout this dashboard renders and edits.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct Facty {
    /// `FACTY_ROOT`, when it is set. Absent means "find the nearest checkout".
    pub root: Option<String>,
}

impl Facty {
    /// Read the section from the application's environment.
    pub fn from_env(env: &Env) -> Facty {
        Facty {
            root: env.get::<String>("FACTY_ROOT"),
        }
    }
}
