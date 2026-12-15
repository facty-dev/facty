//! The decision is a document with named sections, and every surface renders
//! those sections rather than composing its own prose (ADR-0035 §8).
//!
//! The tests here are the ones that would fail if a renderer went back to reading
//! `reasons` or `checks` directly: a document with reasons and no sections must
//! render nothing about the reasons, because a reason is a machine index and the
//! sections are what a person is asked to read.

use facty_gate::Decision;
use facty_gate::judgment::{
    Derived, DispositionPolicy, Kind, SECTIONS, render_comment, render_plain,
};

/// A decision built the way the gate builds one: from checks it settled, with the
/// verdict left to follow. Nothing here states a verdict, because nothing gets to.
fn decision(hollow: bool, described: bool) -> Decision {
    let mut decision = Decision {
        checks: vec![
            facty_gate::Check {
                rule: "hollow-test".into(),
                fired: hollow,
                detail: match hollow {
                    true => "1 test file(s), 0 assertion call(s)".into(),
                    false => "1 test file(s), 3 assertion call(s)".into(),
                },
                evaluated: true,
            },
            facty_gate::Check {
                rule: "description-mismatch".into(),
                fired: false,
                detail: match described {
                    true => "description matches the diff".into(),
                    false => "no API key, so the description was not read".into(),
                },
                evaluated: described,
            },
        ],
        trace: vec!["R1 examined the test files".into()],
        ..Default::default()
    };
    decision.fill_sections(
        &DispositionPolicy::default(),
        Derived {
            facts: &[],
            cited: &[],
            authorities: &[],
        },
    );
    decision
}

/// A person reads the comment alone, so the comment has to be the whole document:
/// ten numbered sections, in the order a judgment reads.
#[test]
fn both_renderings_carry_all_ten_sections_in_order() {
    let decision = decision(false, true);
    let comment = render_comment(&decision, None);
    let plain = render_plain(&decision);

    let mut last_in_comment: Option<usize> = None;
    let mut last_in_plain: Option<usize> = None;
    for (nth, (_, heading, _)) in SECTIONS.iter().enumerate() {
        let numbered = format!("{} {heading}", nth + 1);
        let at = comment.find(&numbered).unwrap_or_else(|| {
            panic!("the comment is missing section {nth} ({heading}):\n{comment}")
        });
        assert!(
            last_in_comment.is_none_or(|last| at > last),
            "section {nth} ({heading}) is out of order in the comment"
        );
        last_in_comment = Some(at);

        let at = plain.find(&numbered).unwrap_or_else(|| {
            panic!("the terminal is missing section {nth} ({heading}):\n{plain}")
        });
        assert!(
            last_in_plain.is_none_or(|last| at > last),
            "section {nth} ({heading}) is out of order in the terminal"
        );
        last_in_plain = Some(at);
    }
}

/// The proof that the renderers read sections and not the machine index. A
/// decision carrying a reason but no section that explains it renders nothing
/// about the reason — which is what stops a comment from disagreeing with the
/// document it claims to be.
#[test]
fn a_reason_with_no_section_behind_it_is_not_rendered() {
    let hollow = Decision {
        verdict: "blocked".into(),
        reasons: vec!["hollow-test".into()],
        ..Default::default()
    };
    let comment = render_comment(&hollow, None);
    assert!(
        !comment.contains("assert nothing"),
        "the renderer is reading reasons, not sections:\n{comment}"
    );
    assert!(
        comment.contains("No claim applied to this change."),
        "an empty section says it is empty:\n{comment}"
    );
}

/// An empty section is a sentence, never an absent key (ADR-0035 §6). A reader
/// must not have to tell "nothing here" from "we forgot".
#[test]
fn a_section_with_nothing_to_say_still_says_something() {
    let decision = decision(false, true);
    let comment = render_comment(&decision, None);
    assert!(comment.contains("none cited"), "{comment}");
    assert!(
        comment.contains("No source was weighed"),
        "nothing was found, so nothing was believed:\n{comment}"
    );
}

/// A reader who wants to know what would change the verdict finds it in the
/// analysis, named as evidence rather than as advice.
#[test]
fn a_held_claim_names_the_evidence_that_would_settle_it_and_what_happened() {
    let decision = decision(false, false);
    let comment = render_comment(&decision, None);
    assert!(
        comment.contains("would have been retired by"),
        "the analysis names a falsifier:\n{comment}"
    );
    assert!(
        comment.contains("an assertion call or a data entry"),
        "the falsifier is the evidence, not the remedy:\n{comment}"
    );
    assert!(
        comment.contains("Description matches the diff — not evaluated"),
        "an unevaluated claim is not a pass:\n{comment}"
    );
    assert!(
        comment.contains("a description that says what the diff does"),
        "an unevaluated claim still names what would settle it:\n{comment}"
    );
}

/// The verdict and the order are separate thoughts: what was concluded, then what
/// follows. A pass recommends a merge; nothing concludes one.
#[test]
fn the_order_follows_from_the_verdict_and_never_concludes_the_merge() {
    let pass = decision(false, true);
    let comment = render_comment(&pass, None);
    assert!(comment.contains("recommend_merge"), "{comment}");
    assert!(
        !comment.contains("- merge on"),
        "a pack may not conclude a merge:\n{comment}"
    );

    let blocked = decision(true, true);
    let comment = render_comment(&blocked, None);
    assert!(
        comment.contains("Merging is withheld"),
        "a block says the merge is withheld:\n{comment}"
    );
    assert!(
        !comment.contains("recommend_merge"),
        "and does not recommend what it withholds:\n{comment}"
    );
}

/// A reader who is told no is owed the way to yes: a block carries the remedy for
/// each claim that did not hold, in the words the registry gives it.
#[test]
fn a_block_carries_the_remedy_for_every_claim_that_did_not_hold() {
    let decision = decision(true, true);
    let comment = render_comment(&decision, None);
    assert!(
        comment.contains("Merging is withheld"),
        "the block says the merge is withheld:\n{comment}"
    );
    assert!(
        comment.contains("Add real assertions"),
        "and says what would change it:\n{comment}"
    );
    assert!(
        comment.contains("Tests have real assertions — the remedy"),
        "bound to the claim it addresses:\n{comment}"
    );
}

/// The footer is the caller's context and never a section: where the record is.
#[test]
fn the_footer_names_the_record_without_joining_a_section() {
    let decision = decision(false, true);
    let plain = render_plain(&decision);
    let comment = render_comment(&decision, Some("the record is at `.facty/reviews/x.json`"));
    assert!(!plain.contains(".facty/reviews/x.json"));
    assert!(comment.contains(".facty/reviews/x.json"));
    assert!(
        comment.rfind(".facty/reviews/x.json").unwrap()
            > comment
                .find(&format!("{} {}", SECTIONS.len(), SECTIONS[9].1))
                .unwrap(),
        "the footer comes after the last section"
    );
}

/// A repository states its own risk appetite in the ontology, and the gate obeys
/// it. What it may not state is a disposition nobody has heard of, or a `hard`
/// finding it would like to ignore.
#[test]
fn the_ontology_states_the_policy_and_problems_rejects_a_bad_one() {
    let mut onto = facty_gate::Ontology {
        repo: "facty-dev/facty".into(),
        source: facty_gate::SourceTree {
            path_pattern: "crates/**".into(),
            ..Default::default()
        },
        tests: facty_gate::TestTree {
            path_pattern: "crates/**/tests/**".into(),
            framework: "cargo test".into(),
            assertion_tokens: vec!["assert!".into()],
            ..Default::default()
        },
        dispositions: [("soft".to_string(), "nothing".to_string())]
            .into_iter()
            .collect(),
        ..Default::default()
    };

    let policy = onto.disposition_policy();
    assert_eq!(
        policy.disposition(Kind::Soft),
        facty_gate::judgment::Disposition::Nothing
    );

    onto.dispositions
        .insert("hollow-test".into(), "ignore".into());
    let problems = onto.problems();
    assert!(
        problems
            .iter()
            .any(|issue| issue.field == "dispositions" && issue.detail.contains("hollow-test")),
        "an unknown kind is a validation error: {problems:?}"
    );
}
