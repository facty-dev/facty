//! `adopt`: take a checkout from "never seen by facty" to "gated and measured".
//!
//! Three outputs, all on disk so a person can read and diff them:
//! `.facty/ontology.json` (what the repo looks like, as a **proposed** layer),
//! `.facty/calibration.json`
//! (what the gate decided on its merged history), and `adopt-report.md` (the
//! prose a maintainer reads, ending with the exact next command).
//!
//! Adopt never enables merging. The opt-in file is the maintainer's decision,
//! after they have watched the gate comment on real pull requests.

use std::path::Path;

use facty_gate::Ontology;

use crate::calibrate::Calibration;

/// Everything the report needs, gathered before anything is written.
pub struct Adopted {
    pub dir: String,
    pub ontology: Ontology,
    pub calibration: Option<Calibration>,
}

impl Adopted {
    /// The one-line summary `adopt` prints when it finishes.
    pub fn summary(&self) -> String {
        let found = match &self.calibration {
            Some(cal) => cal.headline().to_string(),
            None => "ontology induced (no calibration: pass --remote owner/repo)".to_string(),
        };
        format!("adopted {} — {found}", self.dir)
    }
}

/// The markdown a maintainer reads. Deterministic: same inputs, same bytes.
pub fn render_report(adopted: &Adopted) -> String {
    let onto = &adopted.ontology;
    let mut out = vec![
        "# Facty adoption report".to_string(),
        String::new(),
        format!("Repository: `{}`", adopted.dir),
        String::new(),
        "## What facty found".to_string(),
        String::new(),
        format!("- source: `{}`", onto.source.path_pattern),
        format!("- language: {}", onto.source.language),
        format!("- tests: `{}`", onto.tests.path_pattern),
    ];
    if !onto.tests.extra_patterns.is_empty() {
        out.push(format!(
            "- more test patterns: {}",
            onto.tests
                .extra_patterns
                .iter()
                .map(|p| format!("`{p}`"))
                .collect::<Vec<_>>()
                .join(", ")
        ));
    }
    if !onto.other.is_empty() {
        out.push(format!(
            "- other trees it knows: {}",
            onto.other
                .iter()
                .map(|p| format!("`{p}`"))
                .collect::<Vec<_>>()
                .join(", ")
        ));
    }
    out.push(String::new());

    out.push("## How the gate did on this repo's merged pull requests".to_string());
    out.push(String::new());
    match &adopted.calibration {
        Some(cal) => {
            out.push(format!("- sample: {} merged pull requests", cal.sampled));
            out.push(format!("- passed: {}", cal.ready));
            out.push(format!("- not proven: {}", cal.unproven));
            out.push(format!("- false rejections: {}", cal.blocked.len()));
            for (number, why) in &cal.blocked {
                out.push(format!("  - #{number}: {why}"));
            }
            out.push(format!(
                "- model calls: {} ({:.2} per pull request; replays from the pinned cache cost none)",
                cal.calls,
                cal.calls_per_pr()
            ));
            if !cal.is_clean() {
                out.push(String::new());
                out.push(
                    "A merged pull request that the gate would block is a false rejection. Do not enable merging on this repository until that number is zero, or until the rule that fired is narrowed and the calibration re-run."
                        .to_string(),
                );
            }
        }
        None => {
            out.push(
                "No calibration was run. Pass `--remote owner/repo` to measure the gate against the repository's merged history; that number is what makes enabling merging defensible."
                    .to_string(),
            );
        }
    }
    out.push(String::new());

    out.push("## What to do next".to_string());
    out.push(String::new());
    out.push("1. Watch it without letting it merge:".to_string());
    out.push(String::new());
    out.push("   ```".to_string());
    out.push(format!(
        "   facty gate-pr <owner/repo> <number> --ontology {}/.facty/ontology.json --cache {}/.facty/claims --comment",
        adopted.dir, adopted.dir
    ));
    out.push("   ```".to_string());
    out.push(String::new());
    out.push(
        "2. Leave it in that mode long enough to see the comments on real work. The gate writes `decision.json` beside the evidence it read, so any verdict can be replayed with `facty explain`."
            .to_string(),
    );
    out.push(String::new());
    out.push("3. When you trust it, opt in:".to_string());
    out.push(String::new());
    out.push("   ```".to_string());
    out.push(format!(
        "   echo '{{\"enabled\": true, \"by\": \"<you>\"}}' > {}/.facty/auto-merge.json",
        adopted.dir
    ));
    out.push("   ```".to_string());
    out.push(String::new());
    out.push(
        "4. To stop merging at any time, delete that file or set `enabled` to false. Nothing else needs to change."
            .to_string(),
    );
    out.push(String::new());
    out.push("## The layer this wrote, and whether it acts".to_string());
    out.push(String::new());
    out.push(
        "`.facty/ontology.json` holds one layer: what the induction read, where it read it, and \
         whether anyone has accepted it. Until a person ratifies it the gate reports the layer \
         and does not judge with it, because a reading is not a convention."
            .to_string(),
    );
    out.push(String::new());
    out.push("```bash".to_string());
    out.push(format!(
        "facty ontology ratify --ontology {}/.facty/ontology.json --layer <name> --by <you>",
        adopted.dir
    ));
    out.push("```".to_string());
    out.push(String::new());
    out.join("\n")
}

/// The induced conventions, as a layer that says where it came from and whether
/// anyone has accepted it.
pub fn proposed_layer(onto: &Ontology, ratified_by: Option<&str>) -> facty_gate::Layer {
    let mut layer = onto.as_layer(
        &format!("{}-conventions", onto.repo),
        "shape",
        facty_gate::Provenance {
            from: facty_gate::From::Sensed,
            source: ".".into(),
            sensor: format!("adopt {}", env!("CARGO_PKG_VERSION")),
            at: jiff::Timestamp::now().to_string(),
            by: String::new(),
        },
    );
    if let Some(by) = ratified_by {
        layer.status = facty_gate::Status::Ratified;
        layer.provenance.by = by.to_string();
    }
    layer
}

/// Write the three artifacts under `<dir>/.facty` and return the report path.
///
/// The ontology is written as a **proposed** layer (ADR-0030): induction is a
/// reading, and a reading judges nothing until a person ratifies it. `ratified_by`
/// is that person's name, and passing one is the acceptance.
pub fn write_outputs(
    adopted: &Adopted,
    dir: &Path,
    ratified_by: Option<&str>,
) -> anyhow::Result<std::path::PathBuf> {
    let facty_dir = dir.join(".facty");
    std::fs::create_dir_all(&facty_dir)?;
    let layer = proposed_layer(&adopted.ontology, ratified_by);
    let document = serde_json::json!({
        "version": adopted.ontology.version,
        "repo": adopted.ontology.repo,
        "layers": [layer],
    });
    std::fs::write(
        facty_dir.join("ontology.json"),
        format!("{}\n", serde_json::to_string_pretty(&document)?),
    )?;
    if let Some(cal) = &adopted.calibration {
        let value = serde_json::json!({
            "repo": cal.repo,
            "sampled": cal.sampled,
            "ready": cal.ready,
            "unproven": cal.unproven,
            "falseRejections": cal.blocked.iter().map(|(n, why)| serde_json::json!({"number": n, "why": why})).collect::<Vec<_>>(),
            "calls": cal.calls,
        });
        std::fs::write(
            facty_dir.join("calibration.json"),
            format!("{}\n", serde_json::to_string_pretty(&value)?),
        )?;
    }
    let report = facty_dir.join("adopt-report.md");
    std::fs::write(&report, render_report(adopted))?;
    Ok(report)
}

#[cfg(test)]
mod tests {
    use super::*;
    use facty_gate::{ConfigTree, SourceTree, TestTree};

    fn onto() -> Ontology {
        Ontology {
            repo: "r".into(),
            source: SourceTree {
                path_pattern: "src/**".into(),
                language: "python".into(),
            },
            tests: TestTree {
                path_pattern: "tests/**".into(),
                extra_patterns: vec!["**/test_*.py".into()],
                framework: "pytest".into(),
                assertion_tokens: vec!["assert ".into()],
            },
            config: ConfigTree::default(),
            other: vec!["tools/**".into()],
            ..Ontology::default()
        }
    }

    fn clean() -> Calibration {
        Calibration {
            repo: "o/r".into(),
            sampled: 12,
            ready: 12,
            unproven: 0,
            blocked: Vec::new(),
            calls: 13,
            first_merged: Some("2026-01-02".into()),
            last_merged: Some("2026-12-01".into()),
            classes: Vec::new(),
            refusals: Vec::new(),
        }
    }

    #[test]
    fn the_report_names_the_patterns_and_the_next_command() {
        let adopted = Adopted {
            dir: "/tmp/repo".into(),
            ontology: onto(),
            calibration: Some(clean()),
        };
        let text = render_report(&adopted);
        assert!(text.contains("`src/**`"), "{text}");
        assert!(text.contains("`tests/**`"), "{text}");
        assert!(text.contains("test_*.py"), "{text}");
        assert!(text.contains("tools/**"), "{text}");
        assert!(text.contains("12 merged pull requests"), "{text}");
        assert!(text.contains("gate-pr <owner/repo>"), "{text}");
        assert!(text.contains("auto-merge.json"), "{text}");
        assert!(text.contains("13 (1.08 per pull request"), "{text}");
    }

    #[test]
    fn a_false_rejection_stops_the_celebration() {
        let mut cal = clean();
        cal.blocked.push((7u64, "R5 fires".into()));
        cal.ready = 11;
        let adopted = Adopted {
            dir: "/tmp/repo".into(),
            ontology: onto(),
            calibration: Some(cal),
        };
        let text = render_report(&adopted);
        assert!(text.contains("#7: R5 fires"), "{text}");
        assert!(text.contains("Do not enable merging"), "{text}");
    }

    #[test]
    fn no_calibration_says_so_plainly() {
        let adopted = Adopted {
            dir: "/tmp/repo".into(),
            ontology: onto(),
            calibration: None,
        };
        let text = render_report(&adopted);
        assert!(text.contains("No calibration was run"), "{text}");
        assert!(!text.contains("12 merged pull requests"), "{text}");
    }

    #[test]
    fn outputs_land_on_disk_and_are_stable() {
        let dir = std::env::temp_dir().join(format!("facty-adopt-{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        let adopted = Adopted {
            dir: dir.to_string_lossy().into_owned(),
            ontology: onto(),
            calibration: Some(clean()),
        };
        let report = write_outputs(&adopted, &dir, None).expect("write");
        assert!(report.exists());
        assert!(dir.join(".facty/ontology.json").exists());
        assert!(dir.join(".facty/calibration.json").exists());
        let first = std::fs::read_to_string(&report).unwrap();
        write_outputs(&adopted, &dir, None).expect("write again");
        assert_eq!(first, std::fs::read_to_string(&report).unwrap());
        std::fs::remove_dir_all(&dir).ok();
    }
}
