//! A read-only catalog of the signed bundles on disk.
//!
//! The dashboard reads artifacts; it never writes one. A bundle that fails
//! verification is reported as unverified with the reason it failed, because
//! showing it as signed would be a claim the engine cannot back.
//!
//! The repository root is an argument rather than a constant, so a screen can
//! be pointed at any checkout and a test can build one ([`crate::root`]).

use std::path::{Path, PathBuf};

use facty_bundle::Bundle;
use serde::Serialize;

#[derive(Serialize, Clone)]
pub struct BundleRow {
    pub id: String,
    pub version: String,
    pub kind: String,
    pub fingerprint: String,
    /// The manifest's stamp, verbatim, for the JSON reader.
    pub created: String,
    /// The same stamp cut to its date, for a table cell.
    pub created_on: String,
    pub evidence: usize,
    pub verified: bool,
    pub reason: String,
}

/// Every bundle directory that carries a manifest, in name order so the page
/// does not reshuffle between requests.
pub fn bundles(root: &Path) -> Vec<BundleRow> {
    let dir = root.join("bundles");
    let Ok(entries) = std::fs::read_dir(&dir) else {
        return Vec::new();
    };
    let mut dirs: Vec<PathBuf> = entries
        .filter_map(|e| e.ok().map(|e| e.path()))
        .filter(|p| p.join("manifest.json").exists())
        .collect();
    dirs.sort();
    dirs.iter().map(|p| row(p)).collect()
}

/// The date part of an RFC3339 stamp, or the stamp unchanged when it is not
/// one. A cell shows the day; the exact instant stays on the row for a reader
/// who needs it.
fn day(stamp: &str) -> String {
    stamp.split('T').next().unwrap_or_default().to_string()
}

fn row(dir: &Path) -> BundleRow {
    let name = dir
        .file_name()
        .map(|s| s.to_string_lossy().into_owned())
        .unwrap_or_default();

    match Bundle::load(dir) {
        Ok(bundle) => {
            let evidence = bundle
                .manifest
                .contents
                .keys()
                .filter(|k| k.starts_with("evidence/"))
                .count();
            let created = bundle.manifest.created.unwrap_or_default();
            BundleRow {
                id: bundle.manifest.id,
                version: bundle.manifest.version,
                kind: bundle.manifest.kind.unwrap_or_else(|| "domain".into()),
                fingerprint: bundle.manifest.fingerprint,
                created_on: day(&created),
                created,
                evidence,
                verified: true,
                reason: String::new(),
            }
        }
        Err(e) => BundleRow {
            id: name,
            version: "-".into(),
            kind: "-".into(),
            fingerprint: "-".into(),
            created: String::new(),
            created_on: String::new(),
            evidence: 0,
            verified: false,
            reason: e.to_string(),
        },
    }
}
