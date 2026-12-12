//! Mechanical facts: what a changeset says, typed, with nothing inferred.
//!
//! This is the layer the rules engine needs and the gate has never had. Every
//! check in `decide` computes a structural fact and consumes it in the same
//! breath, so there has never been anything for a rule to match against. These
//! are those facts, materialised.
//!
//! No model is called and nothing is guessed: every number here came from
//! counting the patch. Two runs over the same diff produce the same facts,
//! which is why `senses` and this share the discipline of a stable `source`.

use facty_model::Fact;

use crate::ontology::Ontology;
use crate::{hollow_test, orphans};
use facty_model::Values;

/// Every mechanical fact a changeset carries.
///
/// The subject is `changeset`: these describe the patch as a whole, not one
/// file, because every rule the gate runs today asks about the changeset.
pub fn facts_from_diff(diff: &str, onto: &Ontology) -> Vec<Fact> {
    let hollow = hollow_test(diff, onto);
    let mut facts = vec![
        count("test_files", hollow.test_files),
        count("test_scaffolding", hollow.test_scaffolding),
        count("test_deletions", hollow.test_deletions),
        count("added_test_any", hollow.added_test_any),
        count("added_test_lines", hollow.added_test_lines),
        count("assertion_calls", hollow.assertion_calls),
        count("data_entries", hollow.data_entries),
        count("unparseable_clauses", orphans(diff).len()),
    ];
    facts.sort_by(|a, b| a.predicate.cmp(&b.predicate));
    facts
}

/// One counted fact about the changeset.
fn count(predicate: &str, value: usize) -> Fact {
    Fact {
        id: format!("diff:changeset:{predicate}"),
        kind: Some("changeset".into()),
        subject: "changeset".into(),
        predicate: predicate.into(),
        values: Values {
            value_num: Some(value as f64),
            ..Default::default()
        },
        confidence: Some(1.0),
        source: Some("diff".into()),
        observed_at: None,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn onto() -> Ontology {
        let mut onto = Ontology::default();
        onto.tests.path_pattern = "**/tests/**".into();
        onto.tests.assertion_tokens = vec!["assert!".into()];
        onto
    }

    #[test]
    fn the_facts_are_stable_and_ordered() {
        let diff = "diff --git a/src/a.rs b/src/a.rs\n+x\n";
        let first = facts_from_diff(diff, &onto());
        let second = facts_from_diff(diff, &onto());
        assert_eq!(
            serde_json::to_string(&first).unwrap(),
            serde_json::to_string(&second).unwrap()
        );
        let predicates: Vec<&str> = first.iter().map(|f| f.predicate.as_str()).collect();
        let mut sorted = predicates.clone();
        sorted.sort();
        assert_eq!(predicates, sorted, "facts are ordered by predicate");
    }

    #[test]
    fn a_test_file_with_no_assertion_is_visible_as_a_fact() {
        let onto = onto();
        let diff = "diff --git a/tests/a.rs b/tests/a.rs\n+#[test]\n+fn t() {}\n";
        let facts = facts_from_diff(diff, &onto);
        let get = |p: &str| {
            facts
                .iter()
                .find(|f| f.predicate == p)
                .and_then(|f| f.values.value_num)
                .unwrap_or(0.0)
        };
        assert_eq!(get("test_files"), 1.0);
        assert_eq!(get("assertion_calls"), 0.0);
    }
}
