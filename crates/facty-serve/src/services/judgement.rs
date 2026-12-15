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
use crate::services::projection;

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
            write_run(record).await?;
        }
        Ok(())
    })
    .await
    .map_err(|e| e.to_string())?;

    projection::record(projection::JUDGEMENT, &digest_of(&records), records.len()).await?;

    Ok(records.len())
}

/// Replace one pull request's run and everything derived from it.
///
/// The frames, sections, lines and findings are children of the run, so deleting
/// the run cascades and a re-review replaces its predecessor rather than adding a
/// second opinion about the same pull request.
async fn write_run(record: &ReviewRecord) -> laravel::Result<()> {
    let id = run_id(record);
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

    write_frames(&id, record).await?;
    write_sections(&id, record).await?;
    write_findings(&id, record).await
}

async fn write_frames(id: &str, record: &ReviewRecord) -> laravel::Result<()> {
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
    Ok(())
}

/// The ten sections, each with its lines.
///
/// The heading and the question are stored beside the key because they are part
/// of what the document promised this reader: a page showing today's heading
/// against last month's verdict would be a different document.
async fn write_sections(id: &str, record: &ReviewRecord) -> laravel::Result<()> {
    for (position, section) in record.decision.sections().into_iter().enumerate() {
        let position = position as i16;
        let key = section.key;
        let heading = section.heading;
        let question = section.question;
        let emptied = section.lines.is_empty();
        let count = section.lines.len() as i16;
        db::query!(
            "insert into judgement_sections \
             (run_id, position, section, heading, question, emptied, lines, created_at, updated_at) \
             values ({id}, {position}, {key}, {heading}, {question}, {emptied}, {count}, now(), now())"
        )
        .statement()
        .await?;

        for (position, line) in section.lines.iter().enumerate() {
            let position = position as i16;
            let text = line.text.clone();
            let tone = tone_name(line.tone);
            db::query!(
                "insert into judgement_lines (run_id, section, position, text, tone, created_at, updated_at) \
                 values ({id}, {key}, {position}, {text}, {tone}, now(), now())"
            )
            .statement()
            .await?;
        }
    }
    Ok(())
}

async fn write_findings(id: &str, record: &ReviewRecord) -> laravel::Result<()> {
    for (position, finding) in record.decision.findings.iter().enumerate() {
        let position = position as i16;
        let fact = &finding.fact;
        let claim = &finding.claim;
        let statement = &finding.statement;
        let kind = finding.kind.name();
        let source = &finding.source;
        db::query!(
            "insert into judgement_findings \
             (run_id, position, fact, claim, statement, kind, source, created_at, updated_at) \
             values ({id}, {position}, {fact}, {claim}, {statement}, {kind}, {source}, now(), now())"
        )
        .statement()
        .await?;
    }
    Ok(())
}

/// The tone a line came out with, as the column spells it. `plain` is the
/// default and is written rather than left blank, so a query can group by it.
fn tone_name(tone: facty_gate::judgment::Tone) -> &'static str {
    use facty_gate::judgment::Tone;
    match tone {
        Tone::Plain => "plain",
        Tone::Held => "held",
        Tone::Failed => "failed",
        Tone::Unopened => "unopened",
        Tone::Note => "note",
    }
}

/// What the artifacts held, as one hash: the records in the order the store
/// returns them, each serialised whole.
fn digest_of(records: &[ReviewRecord]) -> String {
    projection::digest(
        records
            .iter()
            .map(|record| serde_json::to_string(record).unwrap_or_else(|e| format!("unreadable: {e}"))),
    )
}

/// Whether the projection on screen is still about the records on disk.
pub async fn watermark(root: &Path) -> projection::Watermark {
    let records = ReviewStore::open(root).list().unwrap_or_default();
    projection::watermark(projection::JUDGEMENT, &digest_of(&records), records.len()).await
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

/// One section of one verdict, as the projection holds it.
#[derive(Debug, Clone, PartialEq, Serialize, db::FromRow)]
pub struct SectionRow {
    pub position: i16,
    pub section: String,
    pub heading: String,
    pub question: String,
    pub emptied: bool,
    pub lines: i16,
}

/// One verdict's sections, in the order the document gives them.
pub async fn sections_of(run: &str) -> Result<Vec<SectionRow>, String> {
    db::query!(
        "select position, section, heading, question, emptied, lines from judgement_sections \
         where run_id = {run} order by position"
    )
    .select_as::<SectionRow>()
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

/// How many findings of each kind the gate has made, and how many of them bear
/// on a stated claim.
///
/// This is the table the disposition policy is argued from. A `hard` finding is
/// an invariant that fired; a `note` is something worth saying. If the notes
/// outnumber the invariants by a hundred to one the gate is narrating, not
/// gating, and the counts say so before anybody reads a document to find out.
#[derive(Debug, Clone, PartialEq, Serialize, db::FromRow)]
pub struct KindRow {
    pub kind: String,
    pub findings: i64,
    /// Findings naming a claim, as opposed to a counted observation.
    pub claims: i64,
    /// Verdicts this kind appeared in.
    pub verdicts: i64,
}

pub async fn findings_by_kind() -> Result<Vec<KindRow>, String> {
    let rows = db::query!(
        "select kind, count(*) as findings, count(*) filter (where claim <> '') as claims, \
         count(distinct run_id) as verdicts from judgement_findings group by kind"
    )
    .select_as::<KindRow>()
    .await
    .map_err(|e| e.to_string())?;

    // Strongest first, which is the order the disposition policy reads in and the
    // order the policy page lists them.
    let mut rows = rows;
    rows.sort_by_key(|row| match row.kind.as_str() {
        "hard" => 0,
        "richness" => 1,
        "soft" => 2,
        _ => 3,
    });
    Ok(rows)
}

/// One section, counted across every verdict: how often it came out empty, and
/// how much it had to say when it did not.
///
/// A section that is empty in every verdict is a question nobody's changeset ever
/// answers, and that is a fact about the document rather than about one review.
#[derive(Debug, Clone, PartialEq, Serialize, db::FromRow)]
pub struct SectionCensus {
    pub section: String,
    pub heading: String,
    pub question: String,
    pub verdicts: i64,
    pub empty: i64,
    pub lines: i64,
}

pub async fn section_census() -> Result<Vec<SectionCensus>, String> {
    let rows = db::query!(
        "select section, max(heading) as heading, max(question) as question, \
         count(*) as verdicts, count(*) filter (where emptied) as empty, coalesce(sum(lines), 0) as lines \
         from judgement_sections group by section"
    )
    .select_as::<SectionCensus>()
    .await
    .map_err(|e| e.to_string())?;

    // The document's own order, taken from the artifact rather than from the rows:
    // a section that no verdict carried would otherwise sort to the top.
    let mut rows = rows;
    rows.sort_by_key(|row| {
        facty_gate::judgment::SECTIONS
            .iter()
            .position(|(key, _, _)| *key == row.section)
            .unwrap_or(usize::MAX)
    });
    Ok(rows)
}
