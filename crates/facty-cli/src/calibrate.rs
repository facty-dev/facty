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
}
