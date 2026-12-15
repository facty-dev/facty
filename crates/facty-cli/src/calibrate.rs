//! Calibration: gate a repository's own merged pull requests.
//!
//! Every merged PR shipped, so every `blocked` on one is a false rejection.
//! That is the number that decides whether a repo may switch auto-merge on, and
//! it is measured, not assumed.

use std::path::Path;

use anyhow::{Context, Result};
use facty_gate::{Ontology, SenseCache, decide};

/// What one calibration run found.
#[derive(Debug, Clone)]
pub struct Calibration {
    pub repo: String,
    pub sampled: usize,
    pub ready: usize,
    pub unproven: usize,
    /// PR number → the first trace line that says why it blocked.
    pub blocked: Vec<(u64, String)>,
    /// Paid model calls the sample cost (cache hits are free).
    pub calls: u32,
    /// The sample's merged-date range, oldest and newest. A calibration that
    /// silently reaches back a decade is measuring an old convention.
    pub first_merged: Option<String>,
    pub last_merged: Option<String>,
}

impl Calibration {
    pub fn is_clean(&self) -> bool {
        self.blocked.is_empty()
    }

    pub fn calls_per_pr(&self) -> f64 {
        if self.sampled == 0 {
            0.0
        } else {
            self.calls as f64 / self.sampled as f64
        }
    }

    /// The line a report leads with.
    pub fn headline(&self) -> String {
        if self.is_clean() {
            format!(
                "{} merged pull requests sampled, {} passed, 0 false rejections",
                self.sampled, self.ready
            )
        } else {
            format!(
                "{} merged pull requests sampled, {} false rejection(s)",
                self.sampled,
                self.blocked.len()
            )
        }
    }
}

/// Gate every merged PR in the sample. `cache` pins claims; without it the
/// sensed layer is skipped and every clean mechanical result is `unproven`.
pub fn calibrate_repo(
    forge: &facty_forge::Forge,
    repo: &str,
    onto: &Ontology,
    cache: Option<&Path>,
    live: bool,
    limit: u64,
) -> Result<Calibration> {
    let pulls = forge.merged_pulls(repo, limit)?;
    if pulls.is_empty() {
        anyhow::bail!("{repo}: no merged pull requests in the sample");
    }
    let mut cal = Calibration {
        repo: repo.to_string(),
        sampled: pulls.len(),
        ready: 0,
        unproven: 0,
        blocked: Vec::new(),
        calls: 0,
        first_merged: None,
        last_merged: None,
    };
    for pr in &pulls {
        let diff = forge
            .diff(repo, pr.number)
            .with_context(|| format!("{repo}#{}: fetch the diff", pr.number))?;
        let dir = std::env::temp_dir().join(format!(
            "facty-cal-{}-{}",
            repo.replace('/', "-"),
            pr.number
        ));
        std::fs::create_dir_all(dir.join("evidence"))?;
        std::fs::write(dir.join("evidence/title.txt"), format!("{}\n", pr.title))?;
        std::fs::write(
            dir.join("evidence/body.md"),
            pr.body.clone().unwrap_or_default(),
        )?;
        std::fs::write(dir.join("evidence/diff.patch"), &diff)?;
        let sensed = cache.map(|dir| {
            let mut cache = SenseCache::new(dir);
            cache.live = live;
            cache.op = "calibrate_prs".into();
            cache
        });
        let decision = decide(&dir, onto, sensed.as_ref(), &[])?;
        cal.calls += decision.calls;
        if let Some(merged) = pr.merged_at.clone() {
            let day = merged.chars().take(10).collect::<String>();
            if cal.first_merged.as_ref().is_none_or(|f| day < *f) {
                cal.first_merged = Some(day.clone());
            }
            if cal.last_merged.as_ref().is_none_or(|l| day > *l) {
                cal.last_merged = Some(day);
            }
        }
        match decision.verdict.as_str() {
            "ready" => cal.ready += 1,
            "blocked" => {
                let why = decision
                    .trace
                    .iter()
                    .find(|t| t.contains("fires"))
                    .cloned()
                    .unwrap_or_default();
                cal.blocked.push((pr.number, why));
            }
            _ => cal.unproven += 1,
        }
        std::fs::remove_dir_all(&dir).ok();
    }
    Ok(cal)
}

/// The console report, shared by `calibrate-prs` and `adopt`.
/// The calibration as a published report: the three numbers that matter, and an honest
/// line for any of them this run could not measure.
///
/// The roadmap names them — misses on the seeded corpus, false rejections on merged work,
/// and attention per merge — and a report that quietly omitted the third would read as
/// though it had been measured. A number nobody measured is written as a gap with the step
/// that would fill it, which is the same rule `unproven` follows everywhere else.
pub fn report(cal: &Calibration, corpus: Option<&str>) -> String {
    let mut out = vec![
        format!("# Calibration: {}", cal.repo),
        String::new(),
        format!("Sample: {} merged pull request(s).", cal.sampled),
        String::new(),
        "## Misses on the seeded corpus".into(),
        String::new(),
        match corpus {
            Some(said) => said.to_string(),
            None => "Not measured by this run. Pass `--corpus <dir>` to replay the labelled \
                     cases, or run `facty calibrate <cases> --ontology <file>`."
                .to_string(),
        },
        String::new(),
        "## False rejections on merged work".into(),
        String::new(),
        format!(
            "{} of {} merged pull request(s) were blocked — every one of them shipped, so \
             every one is a false rejection.",
            cal.blocked.len(),
            cal.sampled
        ),
    ];
    for (number, why) in &cal.blocked {
        out.push(format!("- #{number}: {why}"));
    }
    out.push(String::new());
    out.push("## Attention per merge".into());
    out.push(String::new());
    out.push(
        "Not measured yet. It needs the settled work the tree records — merges, and the \
         human interventions before them — which the review store does not carry on its own."
            .to_string(),
    );
    out.push(String::new());
    out.push("## What it cost".into());
    out.push(String::new());
    out.push(format!(
        "{} model call(s), {:.2} per pull request.",
        cal.calls,
        cal.calls_per_pr()
    ));
    out.push(String::new());
    out.join("\n")
}

pub fn render(cal: &Calibration) -> String {
    let mut out = vec![format!("calibration: {} — {}", cal.repo, cal.headline())];
    out.push(format!("  ready:    {}", cal.ready));
    out.push(format!("  unproven: {}", cal.unproven));
    out.push(format!(
        "  blocked:  {} (false rejections)",
        cal.blocked.len()
    ));
    for (number, why) in &cal.blocked {
        out.push(format!("    #{number}: {why}"));
    }
    if let (Some(first), Some(last)) = (&cal.first_merged, &cal.last_merged) {
        out.push(format!("  merged:   {first} .. {last}"));
    }
    out.push(format!(
        "  calls:    {} model call(s), {:.2} per PR",
        cal.calls,
        cal.calls_per_pr()
    ));
    out.join("\n")
}

#[cfg(test)]
mod tests {
    use super::*;

    fn sample(blocked: Vec<(u64, String)>) -> Calibration {
        Calibration {
            repo: "o/r".into(),
            sampled: 4,
            ready: 4 - blocked.len(),
            unproven: 0,
            blocked,
            calls: 8,
            first_merged: Some("2026-01-02".into()),
            last_merged: Some("2026-12-01".into()),
        }
    }

    #[test]
    fn a_clean_run_says_so_and_costs_per_pr() {
        let cal = sample(Vec::new());
        assert!(cal.is_clean());
        assert_eq!(
            cal.headline(),
            "4 merged pull requests sampled, 4 passed, 0 false rejections"
        );
        assert!((cal.calls_per_pr() - 2.0).abs() < f64::EPSILON);
        assert!(render(&cal).contains("2.00 per PR"));
    }

    #[test]
    fn a_blocked_run_names_the_pr_and_the_rule() {
        let cal = sample(vec![(7, "R5 fires: no coverage".into())]);
        assert!(!cal.is_clean());
        let text = render(&cal);
        assert!(text.contains("#7: R5 fires: no coverage"), "{text}");
        assert!(text.contains("1 (false rejections)"), "{text}");
    }

    fn calibration(blocked: Vec<(u64, String)>) -> Calibration {
        Calibration {
            repo: "demo/demo".into(),
            sampled: 4,
            ready: 2,
            unproven: 1,
            blocked,
            calls: 8,
            first_merged: None,
            last_merged: None,
        }
    }

    /// A report names the three numbers. Where one was not measured it says so and says
    /// what would measure it — a number nobody measured must not read as a zero.
    #[test]
    fn the_report_names_all_three_numbers_and_its_gaps() {
        let report = report(&calibration(vec![(7, "hollow-test".into())]), None);
        assert!(
            report.contains("## Misses on the seeded corpus"),
            "{report}"
        );
        assert!(
            report.contains("## False rejections on merged work"),
            "{report}"
        );
        assert!(report.contains("## Attention per merge"), "{report}");
        assert!(report.contains("Not measured by this run"), "{report}");
        assert!(report.contains("Not measured yet"), "{report}");
        assert!(report.contains("1 of 4"), "{report}");
        assert!(report.contains("#7: hollow-test"), "{report}");
        assert!(report.contains("2.00 per pull request"), "{report}");
    }

    /// A clean sample is still a measurement, and the report says zero rather than
    /// nothing.
    #[test]
    fn a_clean_sample_reports_zero_false_rejections() {
        let report = report(
            &calibration(Vec::new()),
            Some("0 of 6 corpus cases missed."),
        );
        assert!(report.contains("0 of 4"), "{report}");
        assert!(report.contains("0 of 6 corpus cases missed."), "{report}");
    }
}
