//! Projecting review records into the schema, and reading the claim ledger
//! across them.
//!
//! A record under `.facty/reviews/` explains one verdict; this projection makes
//! the claims inside every verdict countable. That is the question the ontology
//! needs answered — which claim earns its keep, which one has never been retired
//! by evidence, and which ones are `open` because nobody could evaluate them —
//! and no single record can answer it.
//!
//! The counting happens in SQL. A frame's slots are `hstore`, so `slots->'claim'`
//! groups and counts without loading a document, and a new slot name costs no
//! migration. The reads below are the whole reason the column is hstore.

use std::path::Path;

use facty_gate::reasons;
use facty_store::review::{ReviewRecord, ReviewStore};
use laravel::db;
use laravel::model::create;
use serde::Serialize;

use crate::models::JudgementRun;

/// The three things evidence can do to a claim. A claim whose falsifier could
/// not be sensed is `open`: that is the whole of what `unproven` means, and it
/// is a state of the frame rather than an absence of one.
pub const STATES: [&str; 3] = ["retired", "survives", "open"];

/// The slots the gate fills today. A new one is a bind, not a migration — which
/// is the point of storing slots in an hstore.
pub const SLOTS: [&str; 2] = ["claim", "observed"];

/// One claim, counted across every review on disk.
#[derive(Debug, Clone, PartialEq, Serialize)]
pub struct ClaimRow {
    pub claim: String,
    /// The plain-language name of the condition, from the reason registry.
    pub title: String,
    /// How many frames carried this claim.
    pub reviewed: i64,
    pub retired: i64,
    pub survives: i64,
    pub open: i64,
    /// What the gate last observed, so a count is anchored to something read.
    pub observed: String,
}

/// One frame, read back for a screen or a test.
#[derive(Debug, Clone, PartialEq, Serialize, db::FromRow)]
pub struct FrameRow {
    pub position: i16,
    pub state: String,
    pub claim: Option<String>,
    pub observed: Option<String>,
}

/// Replace the projection with the records on disk.
///
/// Keyed by `owner/repo#number`, so a re-review replaces its run and its frames
/// instead of adding a second opinion of the same pull request.
pub async fn sync(root: &Path) -> Result<usize, String> {
    let records = ReviewStore::open(root).list().map_err(|e| e.to_string())?;

    db::transaction(async |_| {
        for record in &records {
            let id = run_id(record);
            // The frames go with the run: the foreign key cascades.
            db::table("judgement_runs")
                .filter(db::col("id").eq(&id))
                .delete()
                .await?;

            create!(JudgementRun {
                id: &id,
                repo: &record.repo,
                number: record.number as i64,
                head: &record.head,
                experiment: &record.experiment,
                verdict: &record.decision.verdict,
                summary: &record.decision.summary,
                calls: record.decision.calls as i32,
                tokens: record.decision.tokens as i64,
                reviewed_at: &record.at,
            })
            .await?;

            for (position, frame) in frames(record).into_iter().enumerate() {
                let position = position as i16;
                let state = frame.state;
                let claim = frame.claim;
                let observed = frame.observed;
                db::query!(
                    "insert into judgement_frames (run_id, position, state, slots, created_at, updated_at) \
                     values ({id}, {position}, {state}, hstore('claim', {claim}) || hstore('observed', {observed}), now(), now())"
                )
                .statement()
                .await?;
            }
        }

        Ok(())
    })
    .await
    .map_err(|e| e.to_string())?;

    Ok(records.len())
}

/// Every claim the gate has evaluated, counted, and named in words a person
/// reads. Ordered by how often it stood: a condition that never fires is a
/// condition to argue about, and the list should put the load-bearing ones
/// first.
pub async fn claims() -> Result<Vec<ClaimRow>, String> {
    #[derive(db::FromRow)]
    struct Counts {
        claim: String,
        state: String,
        frames: i64,
    }

    let counts = db::query!(
        "select slots->'claim' as claim, state, count(*) as frames from judgement_frames \
         where slots->'claim' is not null group by 1, 2"
    )
    .select_as::<Counts>()
    .await
    .map_err(|e| e.to_string())?;

    let mut rows: Vec<ClaimRow> = Vec::new();
    for count in counts {
        let row = match rows.iter_mut().find(|row| row.claim == count.claim) {
            Some(row) => row,
            None => {
                rows.push(ClaimRow {
                    title: reasons::title(&count.claim).to_string(),
                    claim: count.claim.clone(),
                    reviewed: 0,
                    retired: 0,
                    survives: 0,
                    open: 0,
                    observed: String::new(),
                });
                rows.last_mut().expect("just pushed")
            }
        };
        row.reviewed += count.frames;
        match count.state.as_str() {
            "retired" => row.retired += count.frames,
            "survives" => row.survives += count.frames,
            _ => row.open += count.frames,
        }
    }

    for latest in latest_observations().await? {
        if let Some(row) = rows.iter_mut().find(|row| row.claim == latest.0) {
            row.observed = latest.1;
        }
    }

    rows.sort_by(|a, b| {
        (b.survives, b.reviewed)
            .cmp(&(a.survives, a.reviewed))
            .then_with(|| a.claim.cmp(&b.claim))
    });
    Ok(rows)
}

/// One run's frames, in the order the gate evaluated them.
pub async fn frames_of(run: &str) -> Result<Vec<FrameRow>, String> {
    db::query!(
        "select position, state, slots->'claim' as claim, slots->'observed' as observed \
         from judgement_frames where run_id = {run} order by position"
    )
    .select_as::<FrameRow>()
    .await
    .map_err(|e| e.to_string())
}

/// The slot names the vocabulary actually uses, with how many frames fill each.
///
/// `each` unpivots the hstore, which is the census an ontology needs: a slot
/// nobody fills is a field the gate carries for no reason, and a slot that
/// appears is a new thing the gate decided to record.
pub async fn slot_vocabulary() -> Result<Vec<(String, i64)>, String> {
    #[derive(db::FromRow)]
    struct Slot {
        name: String,
        frames: i64,
    }

    let rows = db::query!(
        "select kv.key as name, count(*) as frames from judgement_frames, each(slots) as kv \
         group by kv.key order by frames desc, kv.key"
    )
    .select_as::<Slot>()
    .await
    .map_err(|e| e.to_string())?;

    Ok(rows.into_iter().map(|row| (row.name, row.frames)).collect())
}

async fn latest_observations() -> Result<Vec<(String, String)>, String> {
    #[derive(db::FromRow)]
    struct Latest {
        claim: String,
        observed: Option<String>,
    }

    let rows = db::query!(
        "select distinct on (slots->'claim') slots->'claim' as claim, slots->'observed' as observed \
         from judgement_frames where slots->'claim' is not null order by slots->'claim', id desc"
    )
    .select_as::<Latest>()
    .await
    .map_err(|e| e.to_string())?;

    Ok(rows
        .into_iter()
        .map(|row| (row.claim, row.observed.unwrap_or_default()))
        .collect())
}

struct Frame {
    claim: Option<String>,
    observed: Option<String>,
    state: &'static str,
}

/// The claims inside a record: one frame per check the gate ran, and one open
/// frame when it ran none, because a verdict reached without evaluating anything
/// is `unproven` and the screen has to be able to say so.
fn frames(record: &ReviewRecord) -> Vec<Frame> {
    let decision = &record.decision;
    if decision.checks.is_empty() {
        let blocked_on = decision
            .trace
            .last()
            .cloned()
            .unwrap_or_else(|| decision.summary.clone());
        return vec![Frame {
            claim: None,
            observed: Some(blocked_on),
            state: "open",
        }];
    }
    decision
        .checks
        .iter()
        .map(|check| Frame {
            claim: Some(check.rule.clone()),
            observed: Some(check.detail.clone()),
            state: match check.fired {
                true => "survives",
                false => "retired",
            },
        })
        .collect()
}

fn run_id(record: &ReviewRecord) -> String {
    format!("{}#{}", record.repo, record.number)
}

#[cfg(test)]
mod tests {
    use super::*;
    use facty_gate::{Check, Decision};

    fn record(checks: Vec<Check>, reasons: Vec<String>) -> ReviewRecord {
        ReviewRecord {
            repo: "facty-dev/facty".into(),
            number: 42,
            head: Some("abc1234".into()),
            experiment: Some("EXP-1".into()),
            at: "2026-12-11T09:00:00Z".into(),
            decision: Decision {
                verdict: "blocked".into(),
                reasons,
                summary: "Blocked: the pull request's tests assert nothing.".into(),
                checks,
                trace: vec!["R1 fires".into()],
                calls: 0,
                tokens: 0,
                explanations: Vec::new(),
                ..Default::default()
            },
        }
    }

    /// A check that fired is a claim that stood, not one that was retired. The
    /// two words are the difference between "the evidence withdrew this" and
    /// "nothing did", and a screen that swapped them would invert every verdict.
    #[test]
    fn a_fired_check_survives_and_a_clean_one_is_retired() {
        let frames = frames(&record(
            vec![
                Check {
                    rule: "hollow-test".into(),
                    fired: true,
                    detail: "5 test lines, no assertion".into(),
                    evaluated: true,
                },
                Check {
                    rule: "unexplained-file".into(),
                    fired: false,
                    detail: "every code file falls in a known tree".into(),
                    evaluated: true,
                },
            ],
            vec!["hollow-test".into()],
        ));

        assert_eq!(frames.len(), 2);
        assert_eq!(frames[0].state, "survives");
        assert_eq!(frames[1].state, "retired");
    }

    /// A verdict with no checks evaluated nothing, so it gets one open frame
    /// carrying the reason it could not look. Zero frames would render as
    /// "nothing happened", which is the opposite of unproven.
    #[test]
    fn a_verdict_with_no_checks_is_one_open_frame() {
        let frames = frames(&record(Vec::new(), Vec::new()));
        assert_eq!(frames.len(), 1);
        assert_eq!(frames[0].state, "open");
        assert_eq!(frames[0].claim, None);
        assert_eq!(frames[0].observed.as_deref(), Some("R1 fires"));
    }

    /// The claim slot has to agree with the record's own reason list: the
    /// surviving frames are exactly the reasons it reports.
    #[test]
    fn surviving_frames_are_the_records_reasons() {
        let frames = frames(&record(
            vec![
                Check {
                    rule: "hollow-test".into(),
                    fired: true,
                    detail: String::new(),
                    evaluated: true,
                },
                Check {
                    rule: "unexplained-file".into(),
                    fired: true,
                    detail: String::new(),
                    evaluated: true,
                },
            ],
            vec!["hollow-test".into(), "unexplained-file".into()],
        ));
        let mut survivors: Vec<String> = frames
            .iter()
            .filter(|f| f.state == "survives")
            .filter_map(|f| f.claim.clone())
            .collect();
        survivors.sort();
        assert_eq!(survivors, vec!["hollow-test", "unexplained-file"]);
    }

    /// Every slot the projection writes is named here, so a slot added without
    /// this list is caught by the census query in `tests/projection.rs`.
    #[test]
    fn the_projection_fills_the_declared_slots() {
        let frames = frames(&record(
            vec![Check {
                rule: "hollow-test".into(),
                fired: true,
                detail: "5 test lines, no assertion".into(),
                evaluated: true,
            }],
            vec!["hollow-test".into()],
        ));
        assert_eq!(SLOTS, ["claim", "observed"]);
        assert!(frames[0].claim.is_some() && frames[0].observed.is_some());
    }

    #[test]
    fn a_run_is_keyed_by_repository_and_number() {
        assert_eq!(run_id(&record(Vec::new(), Vec::new())), "facty-dev/facty#42");
    }
}
