//! Calibration: gate a repository's own merged pull requests.
//!
//! Every merged PR shipped, so every `blocked` on one is a false rejection.
//! That is the number that decides whether a repo may switch auto-merge on, and
//! it is measured, not assumed.

use std::path::Path;

use anyhow::{Context, Result};
use facty_gate::judgment::Class;
use facty_gate::reasons;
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
    /// What each class of evidence did on this sample: how often a decision
    /// believed a source of that class, and how many of those decisions refused
    /// work that shipped. This is the measurement stage 7's declared weights were
    /// waiting for.
    pub classes: Vec<ClassRecord>,
    /// Which claims refused shipped work, most often first.
    pub refusals: Vec<ClaimRefusal>,
}

/// One class of evidence, measured rather than declared.
#[derive(Debug, Clone, PartialEq)]
pub struct ClassRecord {
    pub class: String,
    /// Decisions that believed at least one source of this class.
    pub decisions: usize,
    /// Of those, the ones that refused work which had already shipped.
    pub refused: usize,
}

impl ClassRecord {
    /// The rate at which believing this class went with a false rejection. `None`
    /// when the class was never believed: a rate with no denominator is not a rate.
    pub fn rate(&self) -> Option<f64> {
        match self.decisions {
            0 => None,
            decisions => Some(self.refused as f64 / decisions as f64),
        }
    }
}

/// One claim, and how many shipped pull requests it refused.
#[derive(Debug, Clone, PartialEq)]
pub struct ClaimRefusal {
    pub claim: String,
    pub refused: usize,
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

    /// How many of the sample's merges would have needed a person before the
    /// merge. A blocked verdict stops it; an `unproven` one asks a question. Both
    /// are somebody looking, which is the number the roadmap calls attention per
    /// merge.
    pub fn attention(&self) -> usize {
        self.blocked.len() + self.unproven
    }

    /// Attention per merge, or `None` when there is no sample to divide by.
    ///
    /// The denominator is the sample itself, and every pull request in it is
    /// merged by construction: `merged_pulls` only returns shipped work. That is
    /// what makes this a rate over merges rather than over reviews.
    pub fn attention_per_merge(&self) -> Option<f64> {
        match self.sampled {
            0 => None,
            sampled => Some(self.attention() as f64 / sampled as f64),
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
        classes: Vec::new(),
        refusals: Vec::new(),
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
        account(&mut cal, pr.number, &decision);
        std::fs::remove_dir_all(&dir).ok();
    }
    Ok(cal)
}

/// Fold one decision into the sample's tally.
///
/// One place, because a decision is counted three times over — its verdict, the
/// claims that refused it, and the classes of evidence it believed — and three
/// separate passes over the same document is how the numbers start disagreeing.
fn account(cal: &mut Calibration, number: u64, decision: &facty_gate::Decision) {
    match decision.verdict.as_str() {
        "ready" => cal.ready += 1,
        "blocked" => {
            let why = decision
                .trace
                .iter()
                .find(|t| t.contains("fires"))
                .cloned()
                .unwrap_or_default();
            cal.blocked.push((number, why));
            for claim in &decision.reasons {
                match cal.refusals.iter_mut().find(|row| row.claim == *claim) {
                    Some(row) => row.refused += 1,
                    None => cal.refusals.push(ClaimRefusal {
                        claim: claim.clone(),
                        refused: 1,
                    }),
                }
            }
        }
        _ => cal.unproven += 1,
    }

    // A class is counted once per decision that believed it, not once per source
    // of that class: the question is which kinds of evidence the decision leant
    // on, and leaning on two compiler readings is one decision believing the
    // compiler.
    let refused = decision.verdict != "ready";
    for credibility in &decision.credibility {
        match cal
            .classes
            .iter_mut()
            .find(|row| row.class == credibility.class)
        {
            Some(row) => {
                row.decisions += 1;
                row.refused += usize::from(refused);
            }
            None => cal.classes.push(ClassRecord {
                class: credibility.class.clone(),
                decisions: 1,
                refused: usize::from(refused),
            }),
        }
    }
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
        String::new(),
    ];
    for (number, why) in &cal.blocked {
        out.push(format!("- #{number}: {why}"));
    }
    out.push(String::new());
    out.push("## Attention per merge".into());
    out.push(String::new());
    out.push(match cal.attention_per_merge() {
        Some(rate) => format!(
            "{:.2} per merge. {} of {} shipped pull request(s) would have needed a person \
first: {} stopped by a refused verdict, {} by a question the gate could not answer. \
The target is 0.00, a merge nobody has to comment on.",
            rate,
            cal.attention(),
            cal.sampled,
            cal.blocked.len(),
            cal.unproven
        ),
        None => "Not measurable: the sample holds no merged pull request.".to_string(),
    });
    out.push(String::new());
    out.extend(classes_section(cal));
    out.extend(refusals_section(cal));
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

/// What each class of evidence did on this sample, with the weight it is declared.
///
/// The two columns answer different questions and are printed side by side on
/// purpose: the weight orders survivors and is the same in every repository, while
/// the rate is what believing that class cost *here*. A class whose rate is high is
/// a class to discount in this repository's ontology — a policy edit, which
/// re-derives the verdicts rather than rewriting them.
fn classes_section(cal: &Calibration) -> Vec<String> {
    if cal.classes.is_empty() {
        return vec![
            "## Which evidence produced the false rejections".into(),
            String::new(),
            "Nothing was believed: the decisions that were read cite no source.".into(),
            String::new(),
        ];
    }
    let mut rows = cal.classes.clone();
    rows.sort_by(|a, b| {
        b.rate()
            .partial_cmp(&a.rate())
            .unwrap_or(std::cmp::Ordering::Equal)
            .then_with(|| b.decisions.cmp(&a.decisions))
    });
    let mut out = vec![
        "## Which evidence produced the false rejections".into(),
        String::new(),
        "| Class | Declared weight | Decisions that believed it | False rejections | Rate |".into(),
        "|---|---|---|---|---|".into(),
    ];
    for row in &rows {
        let weight = Class::named(&row.class).map(|class| format!("{:.2}", class.weight()));
        out.push(format!(
            "| {} | {} | {} | {} | {} |",
            row.class,
            weight.unwrap_or_else(|| "—".into()),
            row.decisions,
            row.refused,
            match row.rate() {
                Some(rate) => format!("{rate:.2}"),
                None => "—".into(),
            }
        ));
    }
    out.push(String::new());
    out.push(
        "The weight is the declared ordering (ADR-0034); the rate is measured. Moving a \
weight is an edit to the ontology, and every verdict re-derives from it."
            .into(),
    );
    out.push(String::new());
    out
}

/// Which claims refused shipped work. A claim that fires on merged pull requests
/// here is either too eager or measuring the wrong thing, and the count is the
/// argument for changing one or the other.
fn refusals_section(cal: &Calibration) -> Vec<String> {
    let mut out = vec!["## Which claims refused shipped work".into(), String::new()];
    if cal.refusals.is_empty() {
        out.push("No claim refused anything in this sample.".into());
        out.push(String::new());
        return out;
    }
    let mut rows = cal.refusals.clone();
    rows.sort_by(|a, b| {
        b.refused
            .cmp(&a.refused)
            .then_with(|| a.claim.cmp(&b.claim))
    });
    for row in &rows {
        // The registry's words first, the slug beside them: the same rule every
        // surface follows, and the slug is what a person greps for afterwards.
        out.push(format!(
            "- {} (`{}`) — {} of {}",
            reasons::title(&row.claim),
            row.claim,
            row.refused,
            cal.sampled
        ));
    }
    out.push(String::new());
    out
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
    if let Some(rate) = cal.attention_per_merge() {
        out.push(format!(
            "  attention: {:.2} per merge ({} of {} would have needed a person)",
            rate,
            cal.attention(),
            cal.sampled
        ));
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
            classes: Vec::new(),
            refusals: Vec::new(),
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
            classes: Vec::new(),
            refusals: Vec::new(),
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
        assert!(
            report.contains("0.50 per merge. 2 of 4 shipped pull request(s)"),
            "{report}"
        );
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

    /// Attention per merge is a rate over shipped work, and a rate without a
    /// denominator is not a rate: an empty sample says it cannot measure rather
    /// than dividing by zero.
    #[test]
    fn attention_needs_a_sample_to_be_a_rate() {
        let mut empty = calibration(Vec::new());
        empty.sampled = 0;
        empty.ready = 0;
        empty.unproven = 0;
        assert_eq!(empty.attention_per_merge(), None);
        assert!(report(&empty, None).contains("the sample holds no merged"));
    }

    /// A blocked verdict and an unproven one both send somebody to look, which is
    /// the whole of what attention per merge counts.
    #[test]
    fn blocked_and_unproven_both_count_as_attention() {
        let cal = calibration(vec![(7, "hollow-test".into()), (8, "hollow-test".into())]);
        assert_eq!(
            cal.attention(),
            3,
            "two refused and one that asked a question"
        );
        assert!((cal.attention_per_merge().unwrap() - 0.75).abs() < f64::EPSILON);
    }

    /// A class is counted once per decision that believed it, and the rate is what
    /// believing it cost on this sample — the declared weight sits beside it so a
    /// reader can see the two disagree.
    #[test]
    fn a_class_is_measured_against_the_weight_it_is_declared() {
        let mut cal = calibration(vec![(7, "hollow-test".into())]);
        cal.classes = vec![
            ClassRecord {
                class: "direct".into(),
                decisions: 4,
                refused: 1,
            },
            ClassRecord {
                class: "custom".into(),
                decisions: 2,
                refused: 2,
            },
            ClassRecord {
                class: "expert".into(),
                decisions: 0,
                refused: 0,
            },
        ];
        let text = report(&cal, None);
        assert!(text.contains("| custom | 0.60 | 2 | 2 | 1.00 |"), "{text}");
        assert!(text.contains("| direct | 1.00 | 4 | 1 | 0.25 |"), "{text}");
        assert!(
            text.contains("| expert | 0.70 | 0 | 0 | — |"),
            "a class nobody believed has no rate: {text}"
        );
        // Highest rate first: the class to discount before it is believed again.
        let custom = text.find("| custom |").expect("custom row");
        let direct = text.find("| direct |").expect("direct row");
        assert!(custom < direct, "{text}");
    }

    /// A class the document does not know keeps its row and drops the weight,
    /// rather than vanishing or inventing one.
    #[test]
    fn an_undeclared_class_has_no_weight_in_the_report() {
        let mut cal = calibration(Vec::new());
        cal.classes = vec![ClassRecord {
            class: "telepathy".into(),
            decisions: 1,
            refused: 0,
        }];
        let text = report(&cal, None);
        assert!(text.contains("| telepathy | — | 1 | 0 | 0.00 |"), "{text}");
    }

    /// Which claims refused shipped work, most often first.
    #[test]
    fn the_report_names_the_claims_that_refused_shipped_work() {
        let mut cal = calibration(vec![(7, "hollow-test".into())]);
        cal.refusals = vec![
            ClaimRefusal {
                claim: "hollow-test".into(),
                refused: 1,
            },
            ClaimRefusal {
                claim: "untested-change".into(),
                refused: 3,
            },
        ];
        let text = report(&cal, None);
        assert!(text.contains("3 of 4"), "{text}");
        assert!(
            text.contains("A changed symbol no test reaches (`untested-change`)"),
            "the registry's words, then the slug: {text}"
        );
        let untested = text.find("untested-change").expect("row");
        let hollow = text.find("`hollow-test`").expect("row");
        assert!(untested < hollow, "most refused first: {text}");
    }
}
