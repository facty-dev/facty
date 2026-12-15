//! The policy page: what this system is allowed to do here, and who said so.
//!
//! Four questions, and one screen, because they are the same question asked of different
//! layers. What a finding obliges (the ontology's `dispositions`). Which verbs a pack may
//! license and which need a policy above it (ADR-0036). Whether this repository has opted
//! into merging at all (`.facty/auto-merge.json`). And how much weight an evidence class
//! carries, and which one may eliminate a hypothesis (ADR-0034).
//!
//! Nothing here decides anything: every row is read from the artifact that decides it. The
//! page exists so an operator can answer "who allowed that" without reading three JSON
//! files, and the answer names the file.

use std::path::Path;

use facty_gate::Ontology;
use facty_gate::judgment::{Class, DispositionPolicy, Kind};
use facty_gate::order::{Authority, authority_for};
use serde::Serialize;

/// The screen's data.
#[derive(Serialize)]
pub struct Page {
    /// The four sections, in the order a reader needs them.
    pub dispositions: Vec<DispositionRow>,
    pub verbs: Vec<VerbRow>,
    pub merge: MergeRow,
    pub evidence: Vec<EvidenceRow>,
    /// The repository the policy was read from, so a screenshot cannot be mistaken for
    /// a different checkout's.
    pub root: String,
    /// Why nothing could be read, when nothing could.
    pub problem: Option<String>,
}

/// What a finding of one kind obliges, and whether this repository stated it or the
/// default applies.
#[derive(Serialize)]
pub struct DispositionRow {
    pub kind: String,
    pub disposition: String,
    /// True when the repository stated it in its ontology, false when the default holds.
    pub stated: bool,
    /// Why the row exists at all, in one sentence.
    pub because: String,
}

/// One verb an order may carry, and the layer that may license it.
#[derive(Serialize)]
pub struct VerbRow {
    pub verb: String,
    pub licensed_by: String,
    /// Whether this repository's policies actually hold that licence today.
    pub in_force: bool,
}

/// Whether merging is licensed here, and by whom.
#[derive(Serialize)]
pub struct MergeRow {
    pub licensed: bool,
    pub licence: String,
    pub by: String,
    /// What to write to opt in, shown whether or not it is in force.
    pub remedy: String,
}

/// How much a class of evidence is worth, and what it may do.
#[derive(Serialize)]
pub struct EvidenceRow {
    pub class: String,
    pub weight: String,
    pub may_eliminate: bool,
    /// Who produces evidence of this class, in this system.
    pub source: String,
}

/// The words each kind of finding obliges, for a page that would otherwise print
/// `withhold` at a product manager.
/// What kind of thing a finding of this kind is — its nature, not its consequence.
///
/// The consequence is the column beside it, and a repository may move that; describing it
/// here as well would leave the two disagreeing the first time somebody did.
fn duty(kind: Kind) -> &'static str {
    match kind {
        Kind::Hard => "a claim whose falsifier fired: an invariant, not a preference",
        Kind::Soft => "a risk observation with no stated invariant behind it",
        Kind::Richness => "the evidence could not carry the claim",
        Kind::Note => "something a reviewer would want to know",
    }
}

/// Who produces evidence of this class.
fn source(class: Class) -> &'static str {
    match class {
        Class::Direct => "the diff, the index, an analyser — counted, not inferred",
        Class::Corroborated => "a second source that agrees independently",
        Class::Expert => "a competent reader: a person's answer, a model's reading",
        Class::Custom => "settled work on the same code path, discounted by age",
        Class::Hearsay => "something someone said about the work; it may open a question only",
    }
}

fn authority_name(authority: Authority) -> &'static str {
    match authority {
        Authority::Pack => "the pack",
        Authority::Policy => "a policy or the constitution",
        Authority::Constitution => "the constitution",
    }
}

/// An unreadable checkout still renders: the page says which files it looked for rather
/// than showing an empty policy that reads like "nothing is allowed".
pub fn unavailable(problem: String) -> Page {
    Page {
        dispositions: Vec::new(),
        verbs: Vec::new(),
        merge: MergeRow {
            licensed: false,
            licence: String::new(),
            by: String::new(),
            remedy: String::new(),
        },
        evidence: Vec::new(),
        root: String::new(),
        problem: Some(problem),
    }
}

pub fn page(root: &Path) -> Page {
    let ontology = read_ontology(root);
    // The defaults are shown whether or not the repository stated any: an empty table
    // would read as "nothing is allowed", which is the opposite of the truth.
    let dispositions = dispositions_of(ontology.as_ref());
    let merge = merge_policy(root);
    Page {
        verbs: verbs_in_force(&merge),
        dispositions,
        merge,
        evidence: evidence_rows(),
        root: root.display().to_string(),
        problem: match ontology.is_some() {
            true => None,
            false => Some(format!(
                "No ontology at {}/.facty/ontology.json, so what a finding obliges is the \
                 default rather than anything this repository decided.",
                root.display()
            )),
        },
    }
}

fn read_ontology(root: &Path) -> Option<Ontology> {
    Ontology::load(&root.join(".facty/ontology.json")).ok()
}

/// Every kind, with what it obliges and whether the repository said so itself.
fn dispositions_of(onto: Option<&Ontology>) -> Vec<DispositionRow> {
    let stated = onto.map(|onto| &onto.dispositions);
    let policy = match stated {
        Some(pairs) => DispositionPolicy::from_pairs(
            pairs
                .iter()
                .map(|(kind, disposition)| (kind.as_str(), disposition.as_str())),
        ),
        None => DispositionPolicy::default(),
    };
    [Kind::Hard, Kind::Soft, Kind::Richness, Kind::Note]
        .into_iter()
        .map(|kind| DispositionRow {
            kind: kind.name().to_string(),
            disposition: policy.disposition(kind).name().to_string(),
            stated: stated.is_some_and(|pairs| pairs.contains_key(kind.name())),
            because: duty(kind).to_string(),
        })
        .collect()
}

/// Every verb the executor performs, with the layer that may license it and whether this
/// repository holds that licence today.
fn verbs_in_force(merge: &MergeRow) -> Vec<VerbRow> {
    [
        "comment",
        "add_label",
        "remove_label",
        "recommend_merge",
        "mark_ready",
        "mark_draft",
        "close",
        "reopen",
        "approve",
        "request_changes",
        "merge",
    ]
    .into_iter()
    .map(|verb| {
        let authority = authority_for(verb);
        VerbRow {
            verb: verb.to_string(),
            licensed_by: authority
                .map(|authority| authority_name(authority).to_string())
                .unwrap_or_else(|| "nobody: the executor refuses it".into()),
            // The pack is always in force; a policy only when the artifact exists.
            in_force: match authority {
                Some(Authority::Pack) => true,
                Some(Authority::Policy) => verb != "merge" || merge.licensed,
                Some(Authority::Constitution) | None => false,
            },
        }
    })
    .collect()
}

/// Whether this repository licenses merging, read from the policy file that decides it.
fn merge_policy(root: &Path) -> MergeRow {
    let remedy = format!(
        "echo '{{\"enabled\": true, \"by\": \"your-name\"}}' > {}/.facty/auto-merge.json",
        root.display()
    );
    match facty_forge::auto_merge_policy(root) {
        Some(policy) => MergeRow {
            licensed: true,
            licence: policy.licence,
            by: policy.by,
            remedy,
        },
        None => MergeRow {
            licensed: false,
            licence: String::new(),
            by: String::new(),
            remedy,
        },
    }
}

/// The five evidence classes, strongest first, with what each may do.
fn evidence_rows() -> Vec<EvidenceRow> {
    [
        Class::Direct,
        Class::Corroborated,
        Class::Expert,
        Class::Custom,
        Class::Hearsay,
    ]
    .into_iter()
    .map(|class| EvidenceRow {
        class: class.name().to_string(),
        weight: format!("{:.2}", class.weight()),
        may_eliminate: class.may_eliminate(),
        source: source(class).to_string(),
    })
    .collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    fn scratch(name: &str) -> std::path::PathBuf {
        let dir = std::env::temp_dir().join(format!("facty-policy-{}-{name}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(dir.join(".facty")).unwrap();
        dir
    }

    /// With no policy artifacts the page still renders, and says the defaults are the
    /// defaults rather than implying the repository chose them.
    #[test]
    fn a_checkout_with_no_policy_shows_the_defaults_and_says_so() {
        let root = scratch("defaults");
        let page = page(&root);
        assert!(page.problem.is_some(), "no ontology is named");
        assert_eq!(page.dispositions.len(), 4);
        assert!(
            page.dispositions.iter().all(|row| !row.stated),
            "nothing was stated, so nothing claims to be"
        );
        let hard = page.dispositions.iter().find(|row| row.kind == "hard").unwrap();
        assert_eq!(hard.disposition, "withhold");
        assert!(!page.merge.licensed, "no policy file is no licence");
        assert!(page.merge.remedy.contains("auto-merge.json"));
        let _ = std::fs::remove_dir_all(&root);
    }

    /// A stated disposition is marked as stated, so a reader can tell a decision from a
    /// default.
    #[test]
    fn a_stated_disposition_is_marked_as_one() {
        let root = scratch("stated");
        std::fs::write(
            root.join(".facty/ontology.json"),
            r#"{"repo":"demo","source":{"path_pattern":"src/**"},
                "tests":{"path_pattern":"t/**","framework":"cargo test","assertion_tokens":["assert!"]},
                "dispositions":{"soft":"withhold"}}"#,
        )
        .unwrap();
        let page = page(&root);
        let soft = page.dispositions.iter().find(|row| row.kind == "soft").unwrap();
        assert_eq!(soft.disposition, "withhold");
        assert!(soft.stated);
        let _ = std::fs::remove_dir_all(&root);
    }

    /// The merge row reads the policy that licenses merging, and names who stands behind
    /// it — the whole point of the artifact.
    #[test]
    fn a_licensed_merge_names_who_licensed_it() {
        let root = scratch("merge");
        std::fs::write(
            root.join(".facty/auto-merge.json"),
            r#"{"enabled": true, "licence": "policy:auto-merge@2", "by": "chart"}"#,
        )
        .unwrap();
        let page = page(&root);
        assert!(page.merge.licensed);
        assert_eq!(page.merge.licence, "policy:auto-merge@2");
        assert_eq!(page.merge.by, "chart");
        let merge = page.verbs.iter().find(|verb| verb.verb == "merge").unwrap();
        assert!(merge.in_force, "the policy in force licenses the verb");
        let comment = page.verbs.iter().find(|verb| verb.verb == "comment").unwrap();
        assert_eq!(comment.licensed_by, "the pack");
        assert!(comment.in_force);
        let _ = std::fs::remove_dir_all(&root);
    }

    /// Only `direct` evidence may eliminate a hypothesis; everything else orders or opens
    /// a question. That is the whole of ADR-0034 on one row per class.
    #[test]
    fn only_direct_evidence_may_eliminate() {
        let rows = evidence_rows();
        assert_eq!(rows.len(), 5);
        assert_eq!(
            rows.iter().filter(|row| row.may_eliminate).count(),
            1,
            "one class may eliminate"
        );
        assert_eq!(rows[0].class, "direct");
        assert!(rows[0].may_eliminate);
        assert!(!rows.iter().last().unwrap().may_eliminate);
    }
}
