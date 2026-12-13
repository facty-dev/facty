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
    /// Evidence files the pack carries. Only a case pack has any, which is why
    /// the column a person reads is [`BundleRow::carries`] and not this number.
    pub evidence: usize,
    /// How many fixtures the pack ships, and whether one of them states the
    /// verdict the pack should reach.
    pub fixtures: usize,
    /// What this pack is made of, in the words that fit its kind. An ontology
    /// pack is conventions; a case pack is evidence; a demo is both plus an
    /// expected verdict.
    pub carries: String,
    /// The qualifier under the count: this pack's own shape, or why it has none.
    pub note: String,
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

/// What a pack is made of, in the unit its kind is measured in.
///
/// A catalogue column that counts one thing across every kind says something
/// false about the others: an ontology pack carries no case evidence and never
/// will, and printing "0" beside it reads as an empty pack. The substance of an
/// ontology is the shape it states, so that is what its row shows.
fn substance(bundle: &Bundle, evidence: usize, fixtures: usize) -> (String, String) {
    let kind = bundle.manifest.kind.clone().unwrap_or_else(|| "domain".into());
    if kind != "ontology" {
        let expected = fixtures > 0;
        return (
            format!("{evidence} evidence file{}", plural(evidence)),
            match expected {
                true => format!(
                    "{fixtures} fixture{}, one states the expected verdict",
                    plural(fixtures)
                ),
                false => format!("{fixtures} fixtures"),
            },
        );
    }
    let Some(doc) = bundle.docs.iter().find(|doc| doc["@type"] == "Ontology") else {
        return ("conventions".into(), "no ontology document in the pack".into());
    };
    let Ok(onto) = serde_json::from_value::<facty_gate::Ontology>(doc.clone()) else {
        return ("conventions".into(), "the document is not one the gate can read".into());
    };
    let mut note = Vec::new();
    let language = onto.source.language.trim();
    if !language.is_empty() {
        note.push(language.to_string());
    }
    let runner = onto.tests.framework.trim();
    if !runner.is_empty() {
        note.push(runner.to_string());
    }
    note.push(format!(
        "{} config pattern{}",
        onto.config.path_patterns.len(),
        plural(onto.config.path_patterns.len())
    ));
    let gaps = onto.problems().len();
    note.push(match gaps {
        0 => "states enough to judge a change".to_string(),
        1 => "1 gap in what it states".to_string(),
        _ => format!("{gaps} gaps in what it states"),
    });
    ("conventions".into(), note.join(" · "))
}

fn plural(count: usize) -> &'static str {
    match count {
        1 => "",
        _ => "s",
    }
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
            let contents = &bundle.manifest.contents;
            let count = |prefix: &str| contents.keys().filter(|key| key.starts_with(prefix)).count();
            let (evidence, fixtures) = (count("evidence/"), count("fixtures/"));
            let (carries, note) = substance(&bundle, evidence, fixtures);
            let created = bundle.manifest.created.unwrap_or_default();
            BundleRow {
                id: bundle.manifest.id,
                version: bundle.manifest.version,
                kind: bundle.manifest.kind.unwrap_or_else(|| "domain".into()),
                fingerprint: bundle.manifest.fingerprint,
                created_on: day(&created),
                created,
                evidence,
                fixtures,
                carries,
                note,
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
            fixtures: 0,
            carries: String::new(),
            note: String::new(),
            evidence: 0,
            verified: false,
            reason: e.to_string(),
        },
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn checkout() -> PathBuf {
        Path::new(env!("CARGO_MANIFEST_DIR")).join("../..")
    }

    /// A catalogue row says what the pack is for. An ontology pack carries no
    /// case evidence and never will, so its row counts conventions instead —
    /// and says whether it states enough to judge a change at all.
    #[test]
    fn a_pack_carries_what_its_kind_is_for() {
        let rows = bundles(&checkout());

        let ontology = rows
            .iter()
            .find(|row| row.kind == "ontology")
            .expect("this checkout carries its own ontology pack");
        assert_eq!(ontology.carries, "conventions");
        assert_eq!(ontology.evidence, 0, "an ontology pack holds no case evidence");
        assert!(
            ontology.note.contains("judge a change"),
            "the row says whether the shape is complete: {}",
            ontology.note
        );

        let case = rows.iter().find(|row| row.kind == "domain").expect("a domain pack");
        assert!(
            case.carries.ends_with("evidence file") || case.carries.ends_with("evidence files"),
            "a domain pack is measured in evidence: {}",
            case.carries
        );
        assert!(case.evidence > 0);
    }
}
