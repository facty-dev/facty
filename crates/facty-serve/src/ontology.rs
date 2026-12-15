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
    /// The layers the document is a stack of, in the order they apply. Empty for a
    /// version 1 document, which was always one base layer.
    pub layers: Vec<LayerView>,
    /// How many of them are in force, and how many are only proposed.
    pub in_force: usize,
    pub proposed: usize,
    /// True when every layer is proposed: the gate reports them and judges with
    /// nothing, which a reader has to be told rather than left to infer.
    pub nothing_judges: bool,
    /// What a finding of each kind obliges, as this repository stated it.
    pub dispositions: Vec<DispositionView>,
}

/// One layer, as a reader needs to see it: what it says, where it came from, and
/// whether anybody accepted it.
#[derive(Serialize, Debug)]
pub struct LayerView {
    pub name: String,
    pub kind: String,
    /// `base`, `sensed` or `stated`.
    pub from: String,
    /// `proposed`, `ratified` or `retired`.
    pub status: String,
    pub source: String,
    pub sensor: String,
    pub at: String,
    /// Who accepted it. Empty while it is proposed, and that emptiness is the point.
    pub by: String,
    pub in_force: bool,
    /// The fields this layer states, by name, so a reader can see what it covers.
    pub states: Vec<String>,
}

/// One row of the policy: what a finding of this kind obliges.
#[derive(Serialize, Debug)]
pub struct DispositionView {
    pub kind: String,
    pub disposition: String,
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
        layers: Vec::new(),
        in_force: 0,
        proposed: 0,
        nothing_judges: false,
        dispositions: Vec::new(),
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
    let layers: Vec<LayerView> = onto.layers.iter().map(layer_view).collect();
    let in_force = onto.layers.iter().filter(|layer| layer.judges()).count();
    let proposed = onto
        .layers
        .iter()
        .filter(|layer| layer.status == facty_gate::Status::Proposed)
        .count();
    // The screen shows the view the gate judges with, not the raw fields: a
    // document whose conventions live in a ratified layer has them, and reading the
    // flat fields would show a repository with no conventions at all.
    let shaped = onto.resolved();
    Page {
        present: true,
        problem: None,
        layers,
        in_force,
        proposed,
        nothing_judges: !onto.layers.is_empty() && in_force == 0,
        dispositions: onto
            .dispositions
            .iter()
            .map(|(kind, disposition)| DispositionView {
                kind: kind.clone(),
                disposition: disposition.clone(),
            })
            .collect(),
        pack: Some(row.id),
        pack_version: Some(row.version),
        document_version: Some(onto.version.clone()),
        signed_by: Some(row.signed_by),
        repo: Some(shaped.repo.clone()),
        source: Some(shaped.source.path_pattern.clone()),
        language: Some(shaped.source.language.clone()),
        tests: Some(shaped.tests.path_pattern.clone()),
        framework: Some(shaped.tests.framework.clone()),
        assertion_tokens: shaped.tests.assertion_tokens.clone(),
        config: shaped.config.path_patterns.clone(),
        other: shaped.other.clone(),
        build: match &shaped.build {
            Build {
                command: None,
                test_command: None,
            } => None,
            build => Some(BuildView {
                command: build.command.clone(),
                test_command: build.test_command.clone(),
            }),
        },
        priors: shaped.priors.iter().map(prior_view).collect(),
        exemptions: shaped.exemptions.iter().map(exemption_view).collect(),
        problems: problems.iter().map(issue_view).collect(),
        knows_the_shape: shaped.knows_the_shape(),
    }
}

/// One layer, with the words a reader needs rather than the enum's.
fn layer_view(layer: &facty_gate::Layer) -> LayerView {
    LayerView {
        name: layer.name.clone(),
        kind: layer.kind.clone(),
        from: match layer.provenance.from {
            facty_gate::From::Base => "base",
            facty_gate::From::Sensed => "sensed",
            facty_gate::From::Stated => "stated",
        }
        .to_string(),
        status: match layer.status {
            facty_gate::Status::Proposed => "proposed",
            facty_gate::Status::Ratified => "ratified",
            facty_gate::Status::Retired => "retired",
        }
        .to_string(),
        source: layer.provenance.source.clone(),
        sensor: layer.provenance.sensor.clone(),
        at: layer.provenance.at.clone(),
        by: layer.provenance.by.clone(),
        in_force: layer.judges(),
        states: layer
            .statements
            .stated()
            .into_iter()
            .map(|(field, _)| field.to_string())
            .collect(),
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

    /// A layered document is a stack of claims about itself, and the screen has to
    /// show which of them are in force and who accepted them. A reader who cannot see
    /// that cannot tell what the gate is judging with.
    #[test]
    fn a_layered_document_shows_its_layers_and_who_accepted_them() {
        let page = page(Some(row(serde_json::json!({
            "repo": "facty-dev/facty",
            "layers": [
                { "name": "read-from-the-tree", "kind": "shape",
                  "provenance": {"from": "sensed", "source": ".", "sensor": "adopt 0.1.0",
                                 "at": "2026-12-15T01:00:00Z", "by": "chart"},
                  "status": "ratified",
                  "statements": {"source": {"path_pattern": "crates/**", "language": "rust"}} },
                { "name": "a-person-said", "kind": "conventions",
                  "provenance": {"from": "stated", "by": "chart"},
                  "status": "proposed",
                  "statements": {"tests": {"path_pattern": "crates/**/tests/**",
                                            "framework": "cargo test",
                                            "assertion_tokens": ["assert!"]}} }
            ]
        }))));
        assert!(page.present, "{:?}", page.problem);
        assert_eq!(page.layers.len(), 2);
        assert_eq!(page.layers[0].status, "ratified");
        assert_eq!(page.layers[0].from, "sensed");
        assert_eq!(page.layers[0].by, "chart");
        assert_eq!(page.layers[0].states, vec!["source"]);
        assert!(page.layers[0].in_force);
        assert_eq!(page.layers[1].status, "proposed");
        assert!(!page.layers[1].in_force);
        assert_eq!(page.in_force, 1);
        assert_eq!(page.proposed, 1);
        assert!(!page.nothing_judges);
    }

    /// The shape comes from the resolved view. Reading the flat fields would show a
    /// document whose conventions live in a layer as having none — the mistake the
    /// gate already made once and `problems()` now avoids.
    #[test]
    fn the_shape_is_the_view_the_gate_judges_with() {
        let page = page(Some(row(serde_json::json!({
            "repo": "facty-dev/facty",
            "source": {"path_pattern": "nothing/**"},
            "layers": [{ "name": "the-real-one", "kind": "shape",
                         "provenance": {"from": "stated", "by": "chart"},
                         "status": "ratified",
                         "statements": {"source": {"path_pattern": "crates/**", "language": "rust"},
                                        "tests": {"path_pattern": "crates/**/tests/**",
                                                  "framework": "cargo test",
                                                  "assertion_tokens": ["assert!"]}} }]
        }))));
        assert_eq!(page.source.as_deref(), Some("crates/**"));
        assert_eq!(page.tests.as_deref(), Some("crates/**/tests/**"));
        assert!(page.knows_the_shape);
    }

    /// A stack in which nothing is ratified judges with nothing, and the page says so
    /// rather than rendering a confident-looking empty table.
    #[test]
    fn a_stack_with_nothing_in_force_says_so() {
        let page = page(Some(row(serde_json::json!({
            "repo": "facty-dev/facty",
            "layers": [{ "name": "a-reading", "kind": "shape",
                         "provenance": {"from": "sensed", "source": "."},
                         "status": "proposed",
                         "statements": {"source": {"path_pattern": "src/**"}} }]
        }))));
        assert!(page.nothing_judges);
        assert_eq!(page.in_force, 0);
        assert_eq!(page.proposed, 1);
        // and the resolved view is what a reader can see: nothing
        assert_eq!(page.source.as_deref(), Some(""));
        assert!(
            page.problems
                .iter()
                .any(|issue| issue.detail.contains("no layer is in force")),
            "{:?}",
            page.problems
        );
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
