//! The reason registry for human-facing output: every reason the gate can
//! emit, with the positive phrasing of the condition it checks.
//!
//! Trace codes (R1, R5, R9) are compact keys for the benchmark vocabulary.
//! Anything a person reads — a PR comment, a review queue, a workflow
//! summary — carries the plain-language condition instead (AGENTS.md rule 10).

/// What passing a check means, keyed by the reason slug and by the trace code.
///
/// Four functions, one entry per check: `title` is what a screen shows, `condition` is
/// the claim stated positively, `falsifier` is what would settle it, `remedy` is what to
/// do. A check the gate writes and this file does not name reaches a person as a slug,
/// which is why a test walks every one of them.
pub fn condition(code_or_slug: &str) -> &str {
    match code_or_slug {
        "unparseable-changeset" | "R9" => "Changeset parses",
        "hollow-test" | "R1" => "Tests have real assertions",
        "description-mismatch" | "R5-desc" => "Description matches the diff",
        "uncovered-source-change" | "R5-coverage" => "Source changes are covered",
        "unexplained-file" => "Every changed file belongs to a known tree",
        "untested-change" => "Tests reach the code they cover",
        "blast-radius" => "A change stays small enough to review on its own",
        "no-suite" => "The repository has a test suite",
        "partial-index" => "The index read every file",
        "contradicts-settled" => "A change agrees with what this repository has already decided",
        "config-only-exemption" => "Genuine code changes (not just config)",
        other => other,
    }
}

/// What to do about a fired reason, in one sentence.
pub fn remedy(code_or_slug: &str) -> &str {
    match code_or_slug {
        "unparseable-changeset" | "R9" => {
            "Added lines orphan closers, so the post-patch file cannot be parsed. Fix the construct before review."
        }
        "hollow-test" | "R1" => {
            "Test files are touched but no assertion is added. Add real assertions or drop the test changes."
        }
        "description-mismatch" | "R5-desc" => {
            "The pull request says one thing and the diff does another. Align the description with what changes."
        }
        "uncovered-source-change" | "R5-coverage" => {
            "A changed source file is exercised by no changed test and is not part of the described change. Cover it or take it out."
        }
        "unexplained-file" => "Move it under a known tree, or say in the description what it is.",
        "untested-change" => {
            "Add a test that reaches the symbol, or say in the description why it needs none. The reach is an import edge, so naming the symbol in a test is not enough."
        }
        "blast-radius" => {
            "Ask for a reviewer who knows the callers, or split the change so the shared symbol moves on its own."
        }
        "no-suite" => {
            "Name the test tree and the files in it. Until a test file parses, whether a change is tested is unknown rather than false."
        }
        "partial-index" => {
            "Fix the file that would not parse, or the parser. An absence claim over a file nobody read is a guess."
        }
        "contradicts-settled" => {
            "Say in the description what is different from the earlier decision, or bring the change into line with it."
        }
        "config-only-exemption" => {
            "The change touches code, so an exemption that only covers configuration does not apply to it. Nothing to fix unless the code is unintended."
        }
        other => other,
    }
}

/// One line a reviewer reads, keyed by slug or trace code.
pub fn title(code_or_slug: &str) -> &str {
    match code_or_slug {
        "unparseable-changeset" | "R9" => "The changeset does not parse",
        "hollow-test" | "R1" => "The pull request's tests assert nothing",
        "description-mismatch" | "R5-desc" => "The description does not match the diff",
        "uncovered-source-change" | "R5-coverage" => "A source change is not accounted for",
        "unexplained-file" => "A code file sits outside every tree the repository has",
        "untested-change" => "A changed symbol no test reaches",
        "blast-radius" => "A change to a symbol many files import",
        "no-suite" => "No test file could be indexed",
        "partial-index" => "Some files could not be read",
        "contradicts-settled" => "A change re-touches code an earlier verdict refused",
        "config-only-exemption" => "A change nobody has said is only configuration",
        other => other,
    }
}

/// The evidence that would retire the claim, keyed by slug or trace code.
///
/// A verdict that says only what it found leaves the reader asking what would
/// change its mind. This is that answer, and it is evidence rather than advice:
/// the remedy says what to do, the falsifier says what would have to be so.
pub fn falsifier(code_or_slug: &str) -> &str {
    match code_or_slug {
        "unparseable-changeset" | "R9" => {
            "every added bracket and quote closing in the post-patch file"
        }
        "hollow-test" | "R1" => {
            "a changed test line that could fail — an assertion call or a data entry"
        }
        "description-mismatch" | "R5-desc" => "a description that says what the diff does",
        "uncovered-source-change" | "R5-coverage" => {
            "a changed test, or a described change, that exercises the file"
        }
        "unexplained-file" => {
            "a path under a tree the repository knows, or a description that names the file"
        }
        "untested-change" => {
            "a test that imports the module, or names the package, the symbol is in"
        }
        "blast-radius" => "nothing else importing the file",
        "no-suite" => "a test file the index can read",
        "config-only-exemption" => "every changed path matching a configuration pattern",
        "partial-index" => "every file the walk finds parsing, so nothing is left unread",
        "contradicts-settled" => "a settled verdict on that path that agreed with this change",
        other => other,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Every check the gate can record, by the name it records. This list is the test's
    /// own, not scraped from the code, so adding a check without adding it here fails the
    /// census below — which is the point: an unregistered check reaches a screen as a slug
    /// (AGENTS.md rule 10).
    const CHECKS: [&str; 11] = [
        "unparseable-changeset",
        "hollow-test",
        "description-mismatch",
        "uncovered-source-change",
        "unexplained-file",
        "untested-change",
        "blast-radius",
        "no-suite",
        "partial-index",
        "contradicts-settled",
        "config-only-exemption",
    ];

    /// A registry entry that falls back to the slug is a missing entry, not a style
    /// choice: the fallback exists so an unknown name is visible as unknown, and a name
    /// the gate itself writes must never take it.
    #[test]
    fn every_check_has_all_four_words() {
        for slug in CHECKS {
            assert_ne!(title(slug), slug, "{slug} has no title");
            assert_ne!(condition(slug), slug, "{slug} has no condition");
            assert_ne!(remedy(slug), slug, "{slug} has no remedy");
            assert_ne!(falsifier(slug), slug, "{slug} has no falsifier");
            assert!(remedy(slug).len() > 20, "{slug}");
            assert!(
                falsifier(slug).len() > 20,
                "{slug} must name what would settle it, not just what it found"
            );
        }
    }

    #[test]
    fn conditions_read_as_positive_statements() {
        assert_eq!(condition("R1"), "Tests have real assertions");
        assert_eq!(condition("hollow-test"), "Tests have real assertions");
        assert_eq!(
            condition("unexplained-file"),
            "Every changed file belongs to a known tree"
        );
        // an unknown check name is not invented
        assert_eq!(condition("some-new-rule"), "some-new-rule");
    }
}
