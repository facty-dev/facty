//! The conventions the gate judges a repository with, on one screen.
//!
//! The row comes from the signed pack (`seeders/ontology.rs`), so what is on the
//! screen is what the signature covered. This module reads the document back into
//! the gate's own type rather than re-describing it: the page cannot disagree with
//! the gate about what a convention means, and `problems()` is the gate's answer
//! rather than a second opinion.
//!
//! A checkout with no pack seeds no row, and this says which one it looked for
//! instead of rendering an empty screen that reads like a repository with no
//! conventions.

use facty_gate::{Build, Exemption, Issue, Ontology, Prior};
use serde::Serialize;

use crate::models::Ontology as Row;

/// The parts of the seeded row this screen reads.
///
/// A struct rather than the model so a test can state a document without a
/// database row behind it, and so nothing here can write.
#[derive(Debug)]
pub struct Pack {
    pub id: String,
    /// The pack's version, as the signature covered it.
    pub version: String,
    pub signed_by: String,
    pub doc: serde_json::Value,
}

impl From<Row> for Pack {
    fn from(row: Row) -> Pack {
        Pack {
            id: row.id,
            version: row.version,
            signed_by: row.signed_by,
            doc: row.doc,
        }
    }
}

/// The screen's data.
#[derive(Serialize, Debug)]
pub struct Page {
    pub present: bool,
    /// Why there is nothing to show, when there is nothing to show.
    pub problem: Option<String>,
    pub pack: Option<String>,
    /// The pack's version, as the signature covered it.
    pub pack_version: Option<String>,
    /// The document's own shape version, which is a different thing.
    pub document_version: Option<String>,
    pub signed_by: Option<String>,
    pub repo: Option<String>,
    pub source: Option<String>,
    pub language: Option<String>,
    pub tests: Option<String>,
    pub framework: Option<String>,
    pub assertion_tokens: Vec<String>,
    pub config: Vec<String>,
    pub other: Vec<String>,
    pub build: Option<BuildView>,
    pub priors: Vec<PriorView>,
    pub exemptions: Vec<ExemptionView>,
    /// What the gate says is missing or inconsistent, in its own words.
    pub problems: Vec<IssueView>,
    /// Whether the document says enough to judge a change.
    pub knows_the_shape: bool,
}

#[derive(Serialize, Debug)]
pub struct BuildView {
    pub command: Option<String>,
    pub test_command: Option<String>,
}

#[derive(Serialize, Debug)]
pub struct PriorView {
    pub claim: String,
    /// The rate as a percentage a person reads, or nothing when it was never
    /// measured — which is not the same as 0%.
    pub rate: Option<String>,
    pub sample: Option<u64>,
    pub source: String,
}

#[derive(Serialize, Debug)]
pub struct ExemptionView {
    pub claim: String,
    pub paths: Vec<String>,
    pub source: String,
    /// Said beside the claim, so an exemption that explains nothing does not
    /// read like one that does.
    pub scoped: bool,
}

#[derive(Serialize, Debug)]
pub struct IssueView {
    pub field: String,
    pub detail: String,
}

/// An empty page with the reason it is empty.
pub fn unavailable(problem: String) -> Page {
    Page {
        present: false,
        problem: Some(problem),
        pack: None,
        pack_version: None,
        document_version: None,
        signed_by: None,
        repo: None,
        source: None,
        language: None,
        tests: None,
        framework: None,
        assertion_tokens: Vec::new(),
        config: Vec::new(),
        other: Vec::new(),
        build: None,
        priors: Vec::new(),
        exemptions: Vec::new(),
        problems: Vec::new(),
        knows_the_shape: false,
    }
}

/// Read the seeded row as the screen's data. A document that will not parse is
/// reported rather than hidden: the row exists and claims to be the conventions.
pub fn page(row: Option<Pack>) -> Page {
    let Some(row) = row else {
        return unavailable(
            "This checkout has no seeded ontology. `cargo xtask serve sync` seeds it from \
             `bundles/ontology-facty-dev` when that pack is present."
                .to_string(),
        );
    };
    let onto: Ontology = match serde_json::from_value(row.doc.clone()) {
        Ok(onto) => onto,
        Err(error) => {
            return unavailable(format!("{} carries a document the gate cannot read: {error}", row.id));
        }
    };
    let problems = onto.problems();
    Page {
        present: true,
        problem: None,
        pack: Some(row.id),
        pack_version: Some(row.version),
        document_version: Some(onto.version.clone()),
        signed_by: Some(row.signed_by),
        repo: Some(onto.repo.clone()),
        source: Some(onto.source.path_pattern.clone()),
        language: Some(onto.source.language.clone()),
        tests: Some(onto.tests.path_pattern.clone()),
        framework: Some(onto.tests.framework.clone()),
        assertion_tokens: onto.tests.assertion_tokens.clone(),
        config: onto.config.path_patterns.clone(),
        other: onto.other.clone(),
        build: match &onto.build {
            Build {
                command: None,
                test_command: None,
            } => None,
            build => Some(BuildView {
                command: build.command.clone(),
                test_command: build.test_command.clone(),
            }),
        },
        priors: onto.priors.iter().map(prior_view).collect(),
        exemptions: onto.exemptions.iter().map(exemption_view).collect(),
        problems: problems.iter().map(issue_view).collect(),
        knows_the_shape: onto.knows_the_shape(),
    }
}

fn prior_view(prior: &Prior) -> PriorView {
    PriorView {
        claim: prior.claim.clone(),
        rate: prior.rate.map(|rate| format!("{:.0}%", rate * 100.0)),
        sample: prior.sample,
        source: prior.source.clone(),
    }
}

fn exemption_view(exemption: &Exemption) -> ExemptionView {
    ExemptionView {
        claim: exemption.claim.clone(),
        paths: exemption.scope.paths.clone(),
        source: exemption.source.clone(),
        scoped: !exemption.scope.paths.is_empty(),
    }
}

fn issue_view(issue: &Issue) -> IssueView {
    IssueView {
        field: issue.field.clone(),
        detail: issue.detail.clone(),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn row(doc: serde_json::Value) -> Pack {
        Pack {
            id: "ontology-test".into(),
            version: "1.2.3".into(),
            signed_by: "fingerprint".into(),
            doc,
        }
    }

    /// The page reads the document through the gate's type, so a field the gate
    /// gained shows up here without a second description of it.
    #[test]
    fn the_page_reads_the_document_through_the_gates_own_type() {
        let page = page(Some(row(serde_json::json!({
            "repo": "facty-dev/facty",
            "source": {"path_pattern": "crates/**", "language": "rust"},
            "tests": {"path_pattern": "crates/**/tests/**", "framework": "cargo test",
                      "assertion_tokens": ["assert!"]},
            "config": {"path_patterns": ["docs/**"]},
            "priors": [{"claim": "source changes add tests", "rate": 0.9, "sample": 10,
                        "source": "merge-history"}],
            "exemptions": [{"claim": "docs-only changes need no tests",
                            "scope": {"paths": ["docs/**"]}, "source": "PR #7529"}]
        }))));
        assert!(page.present, "{:?}", page.problem);
        assert_eq!(page.repo.as_deref(), Some("facty-dev/facty"));
        assert_eq!(page.document_version.as_deref(), Some("1"));
        assert_eq!(page.pack_version.as_deref(), Some("1.2.3"));
        assert_eq!(page.priors[0].rate.as_deref(), Some("90%"));
        assert_eq!(page.priors[0].sample, Some(10));
        assert!(page.exemptions[0].scoped);
        assert_eq!(page.problems.len(), 0, "{:?}", page.problems);
        assert!(page.knows_the_shape);
    }

    /// An unmeasured habit shows no rate, because 0% is a measurement and silence
    /// is not.
    #[test]
    fn a_prior_with_no_rate_shows_no_percentage() {
        let page = page(Some(row(serde_json::json!({
            "repo": "o/r", "source": {"path_pattern": "src/**"},
            "tests": {"path_pattern": "t/**", "framework": "x", "assertion_tokens": ["a"]},
            "priors": [{"claim": "nobody measured this", "source": "guess"}]
        }))));
        assert_eq!(page.priors[0].rate, None);
        assert_eq!(page.priors[0].sample, None);
    }

    /// A document the gate cannot read is a problem on the screen, not an empty
    /// one: the row claims to be the conventions either way.
    #[test]
    fn an_unreadable_document_is_reported() {
        let page = page(Some(row(serde_json::json!({"source": 7}))));
        assert!(!page.present);
        assert!(
            page.problem.unwrap_or_default().contains("cannot read"),
            "the reason is on the page"
        );
    }
}
