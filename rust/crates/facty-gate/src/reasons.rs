//! The reason registry for human-facing output: every reason the gate can
//! emit, with the positive phrasing of the condition it checks.
//!
//! Trace codes (R1, R5, R9) are compact keys for the benchmark vocabulary.
//! Anything a person reads — a PR comment, a review queue, a workflow
//! summary — carries the plain-language condition instead (AGENTS.md rule 10).

/// What passing a check means, keyed by the reason slug and by the trace code.
pub fn condition(code_or_slug: &str) -> &str {
    match code_or_slug {
        "unparseable-changeset" | "R9" => "Changeset parses",
        "hollow-test" | "R1" => "Tests have real assertions",
        "description-mismatch" | "R5-desc" => "Description matches the diff",
        "uncovered-source-change" | "R5-coverage" => "Source changes are covered",
        "unexplained-file" => "Every changed file belongs to a known tree",
        "config-only-exemption" => "Genuine code changes (not just config)",
        other => other,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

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
