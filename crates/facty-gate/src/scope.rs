//! What a written exemption covers: one typed question, answered by a person.
//!
//! The ontology's induced exemptions arrive as prose — "docs-only changes are
//! merged without tests" — and prose cannot be matched against a changeset. This
//! turns the prose into globs over changed paths, which is the smallest thing
//! that can be matched and the easiest thing to correct by hand.
//!
//! It goes through the same client as every other model call (ADR-0026): one
//! prompt, one shape, cached by prompt so asking twice costs nothing, and the
//! answer is validated here rather than trusted. Nothing is written — a scope
//! that reaches `.facty/ontology.json` got there through a person's edit, which is
//! also what keeps an exemption from becoming a bypass somebody's model invented.

use crate::propose::{Proposal, propose};
use crate::sense::SenseCache;
use crate::{GateError, Ontology, Scope};

/// Ask what the exemption covers, given the trees this repository actually has.
///
/// The trees are the evidence, and they matter: a proposal has to use the path
/// shapes this repository holds, or it names directories that do not exist. They
/// are also the whole of what the model is given about the repository — no file
/// contents, no history, so the question cannot become an expensive one.
pub fn propose_scope(
    cache: &SenseCache,
    onto: &Ontology,
    claim: &str,
    source: &str,
) -> Result<Scope, GateError> {
    let answer = propose(cache, &proposal(onto, claim, source))?;
    scope_from(&answer)
}

/// The question and the shape, so a test can state what was asked without
/// keeping a second copy of the prompt.
pub fn proposal<'a>(onto: &'a Ontology, claim: &'a str, source: &'a str) -> Proposal<'a> {
    Proposal {
        ask: "say which changed paths an exemption covers, as globs",
        shape: serde_json::json!({
            "paths": ["docs/**"],
            "reason": "the sentence that explains the scope in one line",
        }),
        input: serde_json::json!({
            "repository": onto.repo,
            "this_repository_holds": {
                "source": onto.source.path_pattern,
                "tests": onto.tests.path_pattern,
                "test_patterns": onto.tests.extra_patterns,
                "config": onto.config.path_patterns,
                "other": onto.other,
            },
            "the_exemption": {
                "claim": claim,
                "source": source,
            },
        }),
    }
}

/// Read the answer as a scope, and refuse one that could not be matched.
///
/// A glob with a space in it is a sentence wearing a pattern's clothes, and it
/// would silently match nothing — the failure mode that makes an exemption look
/// applied when it never fires.
pub fn scope_from(answer: &serde_json::Value) -> Result<Scope, GateError> {
    let paths: Vec<String> = answer["paths"]
        .as_array()
        .map(|items| {
            items
                .iter()
                .filter_map(|item| item.as_str())
                .map(|path| path.trim().to_string())
                .filter(|path| !path.is_empty())
                .collect()
        })
        .unwrap_or_default();
    if paths.is_empty() {
        return Err(GateError::Sense(
            "the answer scoped nothing: an exemption with no paths explains no change".into(),
        ));
    }
    if let Some(bad) = paths.iter().find(|path| path.contains(char::is_whitespace)) {
        return Err(GateError::Sense(format!(
            "{bad:?} is not a path pattern: a glob with a space matches nothing"
        )));
    }
    Ok(Scope { paths })
}

#[cfg(test)]
mod tests {
    use super::*;

    fn onto() -> Ontology {
        Ontology::from_json(
            r#"{"repo":"expressjs/express",
                "source":{"path_pattern":"lib/**","language":"javascript"},
                "tests":{"path_pattern":"test/**","framework":"mocha"},
                "config":{"path_patterns":["*.md","package.json",".github/**"]}}"#,
        )
        .expect("an ontology")
    }

    /// A pinned answer replays: the question is asked once and costs nothing the
    /// second time, which is what makes it safe to put behind a command.
    #[test]
    fn a_proposed_scope_replays_from_the_cache() {
        let dir = std::env::temp_dir().join(format!("facty-scope-{}", std::process::id()));
        std::fs::remove_dir_all(&dir).ok();
        let cache = SenseCache::new(&dir);
        // The reason a repair would never take: the shape carries a second key
        // the answer omits, so pin the answer the validator accepts.
        let claim = "docs-only changes are merged without tests";
        let source = "PR #7529 (Readme.md only)";
        let prompt = crate::propose::prompt(&proposal(&onto(), claim, source));
        cache
            .remember(
                &prompt,
                r#"{"paths":["*.md",".github/**"],"reason":"docs and workflow files only"}"#,
            )
            .expect("pin");

        let scope = propose_scope(&cache, &onto(), claim, source).expect("replays");
        assert_eq!(
            scope.paths,
            vec!["*.md".to_string(), ".github/**".to_string()]
        );
        std::fs::remove_dir_all(&dir).ok();
    }

    /// An answer that scopes nothing, or scopes a sentence, is refused before it
    /// can become a document.
    #[test]
    fn a_scope_that_could_not_match_is_refused() {
        let empty = serde_json::json!({"paths": []});
        assert!(scope_from(&empty).is_err());

        let prose = serde_json::json!({"paths": ["docs and workflow files"]});
        let error = scope_from(&prose).expect_err("a sentence is not a pattern");
        assert!(error.to_string().contains("matches nothing"), "{error}");

        let padded = serde_json::json!({"paths": ["  ", "docs/**"]});
        assert_eq!(
            scope_from(&padded).unwrap().paths,
            vec!["docs/**".to_string()]
        );
    }
}
