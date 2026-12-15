//! Credibility and authorities (ADR-0034): what a decision cites, and on what footing.
//!
//! The exit for this stage is two sentences. A decision that cites a neighbour names it
//! as an authority rather than as a reason, and a decision with no authorities renders
//! "none cited". The classes exist so that a similarity and a compiler's answer cannot
//! be added together: they order survivors, and only `direct` evidence eliminates.

use std::path::PathBuf;

use facty_gate::judgment::Class;
use facty_gate::{Ontology, decide, judgment};
use facty_model::{Fact, Values};

fn scratch(name: &str) -> PathBuf {
    let dir = std::env::temp_dir().join(format!("facty-auth-{}-{name}", std::process::id()));
    let _ = std::fs::remove_dir_all(&dir);
    std::fs::create_dir_all(&dir).expect("scratch");
    dir
}

fn ontology() -> Ontology {
    Ontology {
        repo: "demo".into(),
        source: facty_gate::SourceTree {
            path_pattern: "src/**".into(),
            language: "rust".into(),
        },
        tests: facty_gate::TestTree {
            path_pattern: "tests/**".into(),
            framework: "cargo test".into(),
            assertion_tokens: vec!["assert!".into()],
            ..Default::default()
        },
        ..Default::default()
    }
}

fn text(predicate: &str, subject: &str, value: &str) -> Fact {
    Fact {
        id: format!("history:{predicate}:{subject}->{value}"),
        kind: Some("history".into()),
        subject: subject.into(),
        predicate: predicate.into(),
        values: Values {
            value_string: Some(value.into()),
            ..Default::default()
        },
        confidence: Some(1.0),
        source: Some("review store".into()),
        observed_at: None,
    }
}

fn age(subject: &str, days: u32) -> Fact {
    Fact {
        id: format!("history:age_days:{subject}"),
        kind: Some("history".into()),
        subject: subject.into(),
        predicate: "age_days".into(),
        values: Values {
            value_num: Some(days as f64),
            ..Default::default()
        },
        confidence: Some(1.0),
        source: Some("review store".into()),
        observed_at: None,
    }
}

/// A case whose patch changes `src/lib.rs`.
fn case(name: &str) -> PathBuf {
    let dir = scratch(name);
    std::fs::create_dir_all(dir.join("evidence")).expect("mkdir");
    std::fs::write(
        dir.join("evidence/diff.patch"),
        "diff --git a/src/lib.rs b/src/lib.rs\n\
         --- a/src/lib.rs\n\
         +++ b/src/lib.rs\n\
         @@ -1,3 +1,3 @@\n\
         \x20pub fn build() -> usize {\n\
         -    1\n\
         +    2\n\
         \x20}\n",
    )
    .expect("diff");
    dir
}

/// History a change re-touches: a settled refusal on the same path, forty days old.
fn refused_on_the_same_path() -> Vec<Fact> {
    vec![
        text("settled", "demo/demo#7", "judged"),
        text("verdict", "demo/demo#7", "blocked"),
        text("touches", "demo/demo#7", "src/lib.rs"),
        age("demo/demo#7", 40),
    ]
}

fn section(decision: &facty_gate::Decision, key: &str) -> judgment::Section {
    decision
        .sections()
        .into_iter()
        .find(|section| section.key == key)
        .unwrap_or_else(|| panic!("no {key} section"))
}

/// The exit's first sentence: the neighbour is an authority, in the authority section,
/// with its class and its age — and it is *not* one of the reasons the verdict rests on.
#[test]
fn a_cited_neighbour_is_an_authority_and_not_a_reason() {
    let case = case("cites");
    let decision = decide(&case, &ontology(), None, &refused_on_the_same_path()).expect("decide");

    assert_eq!(decision.authorities.len(), 1);
    let cited = &decision.authorities[0];
    assert_eq!(cited.work, "demo/demo#7");
    assert_eq!(
        cited.class,
        Class::Custom.name(),
        "the weakest admitted class"
    );
    assert_eq!(cited.age_days, Some(40));
    assert_eq!(cited.discount, "age", "a precedent this old is discounted");
    assert!(cited.is_stale());

    // The authority is rendered in its own section, with the weight it was given.
    let authorities = section(&decision, "authorities");
    assert_eq!(authorities.lines.len(), 1);
    assert!(
        authorities.lines[0].text.contains("demo/demo#7"),
        "{}",
        authorities.lines[0].text
    );
    assert!(
        authorities.lines[0].text.contains("custom"),
        "the class is on the page: {}",
        authorities.lines[0].text
    );

    // And it is not a reason: `reasons` is the claim slugs that did not hold, and a
    // precedent never joins them.
    assert!(
        !decision
            .reasons
            .iter()
            .any(|reason| reason.contains("demo")),
        "{:?}",
        decision.reasons
    );

    // The credibility section says why it was discounted, so a reader does not have to
    // infer it from a date.
    let credibility = section(&decision, "credibility");
    let history = credibility
        .lines
        .iter()
        .find(|line| line.text.starts_with("settled history"))
        .unwrap_or_else(|| panic!("no history row: {:?}", credibility.lines));
    assert!(history.text.contains("custom"), "{}", history.text);
    assert!(
        history.text.contains("discounted for age"),
        "{}",
        history.text
    );
    let _ = std::fs::remove_dir_all(&case);
}

/// The contradiction is a finding, and it is `soft`: the earlier refusal may have been
/// about a different defect, so it asks a question rather than blocking.
#[test]
fn a_change_that_re_touches_a_refused_path_says_so() {
    let case = case("contradicts");
    let decision = decide(&case, &ontology(), None, &refused_on_the_same_path()).expect("decide");

    let contradiction = decision
        .findings
        .iter()
        .find(|finding| finding.claim == "contradicts-settled")
        .unwrap_or_else(|| panic!("no finding: {:?}", decision.findings));
    assert_eq!(contradiction.kind, facty_gate::judgment::Kind::Soft);
    assert!(
        contradiction.statement.contains("demo/demo#7"),
        "{}",
        contradiction.statement
    );
    assert!(
        contradiction.statement.contains("src/lib.rs"),
        "{}",
        contradiction.statement
    );
    let _ = std::fs::remove_dir_all(&case);
}

/// The exit's second sentence, and the half that keeps the section honest: nothing cited
/// renders as the sentence "none cited", not as a missing heading or a blank.
#[test]
fn a_decision_with_no_authorities_renders_none_cited() {
    let case = case("none");
    let decision = decide(&case, &ontology(), None, &[]).expect("decide");
    assert!(decision.authorities.is_empty());

    let authorities = section(&decision, "authorities");
    assert!(authorities.lines.is_empty());
    assert_eq!(authorities.empty, "none cited");

    let comment = judgment::render_comment(&decision, None);
    assert!(comment.contains("none cited"), "{comment}");
    assert!(comment.contains("What came before"), "{comment}");
    let _ = std::fs::remove_dir_all(&case);
}

/// A precedent that decided nothing on this path is not cited at all: an authority is a
/// claim about *this* change, and a neighbour that shares no path shares no argument.
#[test]
fn an_unrelated_neighbour_is_not_cited() {
    let case = case("unrelated");
    let elsewhere = vec![
        text("settled", "demo/demo#8", "judged"),
        text("verdict", "demo/demo#8", "blocked"),
        text("touches", "demo/demo#8", "src/other.rs"),
    ];
    let decision = decide(&case, &ontology(), None, &elsewhere).expect("decide");
    assert!(
        decision.authorities.is_empty(),
        "{:?}",
        decision.authorities
    );
    assert!(
        !decision
            .findings
            .iter()
            .any(|finding| finding.claim == "contradicts-settled")
    );
    let _ = std::fs::remove_dir_all(&case);
}

/// A fresh precedent is cited with its age and *not* discounted: age is a fact, and a
/// discount is a decision about it.
#[test]
fn a_fresh_precedent_is_cited_without_a_discount() {
    let case = case("fresh");
    let history = vec![
        text("settled", "demo/demo#9", "judged"),
        text("verdict", "demo/demo#9", "ready"),
        text("touches", "demo/demo#9", "src/lib.rs"),
        age("demo/demo#9", 2),
    ];
    let decision = decide(&case, &ontology(), None, &history).expect("decide");
    assert_eq!(decision.authorities.len(), 1);
    assert_eq!(decision.authorities[0].age_days, Some(2));
    assert!(decision.authorities[0].discount.is_empty());
    assert!(!decision.authorities[0].is_stale());
    let _ = std::fs::remove_dir_all(&case);
}

/// The classes are an order, and only the strongest may eliminate. That is the whole of
/// ADR-0034 in two assertions, and it is what stops a similarity becoming a verdict.
#[test]
fn only_direct_evidence_may_eliminate() {
    assert!(Class::Direct.may_eliminate());
    for class in [
        Class::Corroborated,
        Class::Expert,
        Class::Custom,
        Class::Hearsay,
    ] {
        assert!(!class.may_eliminate(), "{} may only order", class.name());
    }
    assert!(Class::Direct.weight() > Class::Custom.weight());
    assert!(Class::Custom.weight() > Class::Hearsay.weight());
}
