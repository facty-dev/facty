//! `facty run` — the code loop a slice entails.
//!
//! A spec says what should become true; this drives somebody to make it true
//! and stops when the repository's own tests agree. The *somebody* is a command:
//! it reads the brief on standard input, works in a worktree of the target
//! repository, and is free to be a model, a harness, or a shell script. That
//! choice is deliberate — the engine has no business calling a model to write
//! code (ADR-0003), and a command is the seam every harness already has.
//!
//! The loop is bounded twice. `max_attempts` counts work; `max_stalled` counts
//! rounds in which the failing test output did not change, which is the shape
//! of a loop that is busy without getting anywhere. Both stop the run rather
//! than letting a spend continue against no progress.
//!
//! The check an attempt is judged by senses when it can. A change that passes
//! the tests still has to satisfy the gate, and the gate's sensed claims are the
//! ones a reviewer will see — so the loop reads them, pins them, and reports
//! what it cost. The model never decides: `facty_gate::decide` turns the claims
//! into a verdict, and a claim it could not read is `unproven`, never a pass.
//! Without a key there is nothing to sense with, so the mechanical layer judges
//! alone and says so.
//!
//! A run ends at a commit on a branch. It does not push: pushing is a person's
//! action, and the branch is the artifact they decide what to do with.

use std::path::{Path, PathBuf};

use facty_gate::Ontology;
use facty_git::TargetRepo;
use facty_model::ost::OstTree;
use facty_store::run::{RunRecord, RunStore};
use facty_store::strategy::StrategyStore;

/// How many lines of failure output are carried into the next brief.
const FAILURE_TAIL: usize = 40;

pub struct RunOptions {
    pub experiment: String,
    /// The command that does the work: brief on stdin, worktree as its cwd.
    pub proposer: String,
    /// The command that decides. Defaults to the ontology's test framework.
    pub test: Option<String>,
    pub max_attempts: usize,
    /// Consecutive rounds with unchanged failures before stopping. Zero leaves
    /// only `max_attempts`.
    pub max_stalled: usize,
    /// Whether the self-check senses. On unless `FACTY_SENSE` says otherwise;
    /// stated rather than read here, so a test does not have to mutate the
    /// environment to mean "spend nothing".
    pub sense: bool,
}

/// What a run works from, before any worktree exists.
///
/// Split out so `--print-prompt` can show the bytes the harness would receive
/// without opening a worktree or starting an agent: a preview that composes the
/// brief its own way would stop being a preview.
pub struct Prepared {
    /// The stack above the slice, as text.
    pub lineage: String,
    /// The slice's derived spec, as text.
    pub spec: String,
    /// The command that decides, defaults from the ontology.
    pub test: String,
    /// The slice's hypothesis, in its own words: what a commit and a decision
    /// record quote.
    pub statement: String,
}

/// Read the tree, derive the spec if it is missing, and collect the lineage.
pub fn prepare(root: &Path, ontology: &Path, experiment: &str) -> Result<Prepared, String> {
    let tree = StrategyStore::open(root)
        .load()
        .map_err(|e| e.to_string())?
        .ok_or_else(|| "this repository has no strategy tree yet".to_string())?;
    let slice = tree
        .experiments
        .iter()
        .find(|e| e.id == experiment)
        .ok_or_else(|| format!("{experiment} is not an experiment in this tree"))?;

    // A run without a spec is a run without a brief. Derive one first, so the
    // thing the loop works from exists on disk where a person can read it.
    if slice.spec.is_none() {
        facty_store::spec::derive(root, experiment, ontology)?;
    }
    let spec_path = facty_store::spec::path_for(root, experiment);
    let spec =
        std::fs::read_to_string(&spec_path).map_err(|e| format!("{}: {e}", spec_path.display()))?;

    let lineage = StrategyStore::open(root)
        .load()
        .ok()
        .flatten()
        .map(|tree| lineage(&tree, experiment))
        .unwrap_or_default();

    let onto = Ontology::load(ontology).map_err(|e| e.to_string())?;
    Ok(Prepared {
        lineage,
        spec,
        test: onto.tests.framework.clone(),
        statement: slice.statement.clone(),
    })
}

pub fn run(root: &Path, ontology: &Path, options: &RunOptions) -> Result<RunRecord, String> {
    let Prepared {
        lineage,
        spec,
        test: framework,
        statement,
    } = prepare(root, ontology, &options.experiment)?;
    let onto = Ontology::load(ontology).map_err(|e| e.to_string())?;
    // `--test` beats the ontology's runner, which beats the default. The
    // prepared value is the ontology's, so a preview and a run agree.
    let test = options
        .test
        .clone()
        .or_else(|| non_empty(&framework))
        .unwrap_or_else(|| "cargo test".to_string());

    let repo = TargetRepo::open(root).map_err(|e| e.to_string())?;
    let base = facty_git::run(root, &["rev-parse", "--abbrev-ref", "HEAD"])
        .map(|name| name.trim().to_string())
        .unwrap_or_else(|_| "HEAD".to_string());
    let branch = format!("facty/{}", options.experiment);
    let name = format!("run-{}", options.experiment);
    // A worktree says a run happened here; a pid file says whether one is
    // happening. The distinction is what makes a re-run possible at all: the
    // first run leaves its worktree behind, and refusing on that alone turns
    // every stopped loop into manual cleanup.
    if let Some(pid) = facty_store::run::running(root, &options.experiment) {
        return Err(format!(
            "a run of {} is going (pid {pid}); wait for it, or stop it",
            options.experiment
        ));
    }
    let (_claim, worktree) =
        open_worktree(root, &repo, &base, &branch, &name, &options.experiment)?;

    let at = jiff::Timestamp::now().to_string();
    // Where the last run stopped, when the gate is what stopped it. A re-run
    // that begins with the gate's complaint is continuing a loop; one that
    // begins blank is starting over and will walk into the same refusal.
    let mut failures: Vec<String> = prior_failures(root, &options.experiment);
    let mut previous: Vec<String> = Vec::new();
    let mut stalled_for = 0usize;
    let mut attempts = 0usize;
    let mut green = false;

    for attempt in 1..=options.max_attempts {
        attempts = attempt;
        // An attempt is independent of the one before it — the harness writes
        // working-tree files and nothing is committed yet — so starting it from
        // the base the remote has *now* loses nothing. Without this, a run that
        // began twenty minutes ago pushes a branch cut from main as it was then,
        // and the pull request silently reverts whatever merged since.
        if let Some(note) = sync_base(&worktree, &base) {
            println!("{note}");
            failures.push(note);
        }
        let brief = describe(&lineage, &spec, attempt, options.max_attempts, &failures);
        // The harness tells the session which slice it is on, so the
        // session_start hook can open with the stack above it.
        let said = run_command(
            &options.proposer,
            &worktree,
            &brief,
            &[("FACTY_SLICE", options.experiment.clone())],
            deadline("FACTY_RUN_TIMEOUT", 2700),
        );
        // The harness's own output is kept: a harness that fails, or decides to
        // do nothing, is otherwise invisible — the tests pass because nothing
        // changed, and the run looks like a success.
        record_harness(root, &options.experiment, attempt, said.ok, &said.output);

        let verdict = run_command(
            &test,
            &worktree,
            "",
            &[],
            deadline("FACTY_TEST_TIMEOUT", 1200),
        );
        // The pull request will be read against `origin/<base>`, so the
        // self-check reads the same diff. Judging against a stale local ref is
        // how a green run produced a blocked pull request.
        let against = diff_base(&worktree, &base);
        match judge_attempt(
            &said,
            &verdict,
            root,
            &worktree,
            &against,
            &onto,
            Attempt {
                options,
                statement: &statement,
            },
        ) {
            Outcome::Ready => {
                green = true;
                break;
            }
            Outcome::Stop(reasons) => {
                failures = reasons;
                break;
            }
            Outcome::Again(reasons) => failures = reasons,
        }

        stalled_for = match failures == previous {
            true => stalled_for + 1,
            false => 0,
        };
        previous = failures.clone();
        if options.max_stalled > 0 && stalled_for >= options.max_stalled {
            break;
        }
    }

    let committed = match green {
        true => Some(commit(&worktree, &options.experiment, &statement)?),
        false => None,
    };

    let record = RunRecord {
        experiment: options.experiment.clone(),
        branch,
        worktree: worktree.display().to_string(),
        attempts,
        green,
        stalled: !green && options.max_stalled > 0 && stalled_for >= options.max_stalled,
        committed,
        last_output: failures,
        at,
    };
    RunStore::open(root)
        .save(&record)
        .map_err(|e| e.to_string())?;

    Ok(record)
}

/// Why what the loop produced is not ready, if it is not.
///
/// Three questions, in order. Did the change touch the slice at all — a diff of
/// lockfiles and logs passes every test in the repository because there is no
/// code in it to fail. What does the gate make of it, sensed when there is a key
/// to sense with. And if the gate refuses, in what words a person would say so.
///
/// The verdict is the engine's, always: the model reads evidence into claims,
/// `decide` turns claims into a decision, and a claim it could not read makes the
/// decision `unproven` rather than a pass. That is what keeps a loop from
/// grading its own homework with the same model that did the work.
fn not_ready(
    root: &Path,
    worktree: &Path,
    base: &str,
    onto: &Ontology,
    options: &RunOptions,
    statement: &str,
) -> Option<Vec<String>> {
    // The loop commits after it decides, so at this point the work is in the
    // working tree: stage it and diff the index against the base, or the gate
    // judges an empty changeset and passes everything.
    // Fail closed. Every step below that cannot run is a change nobody judged,
    // and an unjudged change must not be reported as ready — the loop would
    // hand a person a green branch on the strength of a failed `git add`.
    if let Err(error) = facty_git::run(worktree, &["add", "-A"]) {
        return Some(vec![format!(
            "the self-check could not stage the worktree ({error}), so nothing here is a verdict"
        )]);
    }
    let diff = match facty_git::run(worktree, &["diff", "--cached", base]) {
        Ok(diff) => diff,
        Err(error) => {
            return Some(vec![format!(
                "the self-check could not diff against `{base}` ({error}), so nothing here is a verdict"
            )]);
        }
    };
    let case = root
        .join(".facty/runs")
        .join(format!("{}-case", options.experiment));
    let evidence = case.join("evidence");
    if let Err(error) = std::fs::create_dir_all(&evidence) {
        return Some(vec![format!(
            "the self-check could not write its case directory ({error}), so nothing here is a verdict"
        )]);
    }
    if let Err(error) = std::fs::write(evidence.join("diff.patch"), &diff) {
        return Some(vec![format!(
            "the self-check could not write the changeset ({error}), so nothing here is a verdict"
        )]);
    }
    // The title is the hypothesis the attempt was given. The gate's description
    // claim reads it, and a diff of an unstated change has nothing to check a
    // description against.
    std::fs::write(
        evidence.join("title.txt"),
        format!("{}: {}\n", options.experiment, statement.trim()),
    )
    .ok()?;
    std::fs::write(
        evidence.join("body.md"),
        format!("Worked by `facty run {}`.\n", options.experiment),
    )
    .ok()?;

    let touched: Vec<String> = facty_gate::diff_paths(&diff)
        .into_iter()
        .filter(|path| {
            onto.source.touches(std::slice::from_ref(path))
                || onto.tests.touches(std::slice::from_ref(path))
        })
        .collect();
    if touched.is_empty() {
        return Some(vec![format!(
            "the harness changed nothing under `{}` or `{}`: the tests pass because the slice \
             was never attempted",
            onto.source.path_pattern, onto.tests.path_pattern
        )]);
    }

    let decision = match consult(root, &case, onto, options.sense) {
        Ok(decision) => decision,
        // The gate was asked and could not answer. A self-check that cannot run
        // must not report "ready": say so, and let a person decide what the
        // attempt is worth.
        Err(error) => {
            return Some(vec![format!(
                "the gate could not judge this change ({error}), so nothing here is a verdict"
            )]);
        }
    };
    // Only `ready` is ready. `unproven` means the gate could not read a claim,
    // which is not a pass (ADR-0024), and the loop is the one place that had
    // quietly treated it as one.
    let sensed = options.sense && facty_gate::sense::api_key().is_some();
    if acceptable(&decision.verdict, sensed) {
        return None;
    }
    let mut reasons = vec![format!(
        "the tests pass, but the gate does not call this ready ({}): {}",
        decision.verdict, decision.summary
    )];
    if decision.calls > 0 {
        reasons.push(format!(
            "- {} claim(s) were read from the model to reach that verdict, and are pinned so the \
             same change replays",
            decision.calls
        ));
    }
    for reason in &decision.reasons {
        reasons.push(format!(
            "- {}: {}",
            reason,
            facty_gate::reasons::remedy(reason)
        ));
    }
    for check in decision.checks.iter().filter(|check| check.fired) {
        reasons.push(format!("- {}: {}", check.rule, check.detail));
    }
    Some(reasons)
}

/// Whether the loop may call this verdict ready.
///
/// `blocked` never is. `ready` always is. `unproven` is the gate saying it could
/// not read a claim: with a key in hand that is a failure of the attempt, but
/// without one the mechanical layer is the documented weaker verdict, and the
/// loop says so rather than refusing to work offline.
fn acceptable(verdict: &str, sensed: bool) -> bool {
    match verdict {
        "ready" => true,
        "blocked" => false,
        _ => !sensed,
    }
}

/// Whether the loop senses, given the `FACTY_SENSE` setting.
///
/// On by default, because the verdict an attempt is judged by should be the
/// verdict a reviewer gets, and the mechanical layer alone is the weaker claim.
/// `cache`, `replay` or `off` turns it off for a machine that means to spend
/// nothing — and then a claim nobody pinned reads as `unproven`, not as a pass.
pub(crate) fn senses(setting: Option<&str>) -> bool {
    !matches!(setting, Some("cache" | "replay" | "off"))
}

/// Ask the gate to judge one changeset.
///
/// Sensed when the loop can sense: nothing forbids it and a key is available.
/// The answers are pinned in the checkout's cache — the same one a terminal and
/// the dashboard read — so an attempt that changes nothing replays for free, and
/// every fetch lands in the spend ledger under `run_gate`. Without a key there is
/// nothing to sense with, so the mechanical layer answers alone and the verdict
/// is the one the gate would reach from a parser's counts.
fn consult(
    root: &Path,
    case: &Path,
    onto: &Ontology,
    sense: bool,
) -> Result<facty_gate::Decision, String> {
    let cache = (sense && facty_gate::sense::api_key().is_some()).then(|| {
        let mut cache = facty_gate::SenseCache::new(&root.join(".facty/claims"));
        // Live on purpose: a pinned claim still costs nothing, and a claim that
        // is not pinned should be read rather than reported as unproven.
        cache.live = true;
        cache.op = "run_gate".into();
        cache
    });
    facty_gate::decide(case, onto, cache.as_ref(), &[]).map_err(|error| error.to_string())
}

/// Keep what the harness said, so a silent one leaves a trace.
fn record_harness(root: &Path, experiment: &str, attempt: usize, ok: bool, output: &str) {
    let path = root
        .join(facty_store::run::RUNS)
        .join(format!("{experiment}-harness.log"));
    if let Some(parent) = path.parent() {
        let _ = std::fs::create_dir_all(parent);
    }
    let mut text = format!(
        "\n=== attempt {attempt}: {} ===\n",
        if ok { "exited 0" } else { "failed" }
    );
    text.push_str(output.trim_end());
    text.push('\n');
    if let Ok(mut file) = std::fs::OpenOptions::new()
        .create(true)
        .append(true)
        .open(&path)
    {
        use std::io::Write as _;
        let _ = file.write_all(text.as_bytes());
    }
}

fn non_empty(text: &str) -> Option<String> {
    match text.trim() {
        "" => None,
        other => Some(other.to_string()),
    }
}

/// The stack above the slice, as the brief's opening: the outcome, the problems
/// between it and this slice, and the bet.
///
/// A harness session's goal is one slice, but the slice only means something
/// against what it serves. Carrying the chain keeps the work in scope without
/// asking the agent to go and read a tree that a worktree may not hold — and it
/// is the same chain `facty strategy slice` returns, in fewer words.
pub fn lineage(tree: &OstTree, experiment: &str) -> String {
    let Some(slice) = tree.experiments.iter().find(|e| e.id == experiment) else {
        return String::new();
    };
    let Some(bet) = tree.solutions.iter().find(|s| s.id == slice.solution) else {
        return String::new();
    };

    let mut chain: Vec<&facty_model::ost::Opportunity> = Vec::new();
    let mut cursor = tree.opportunities.iter().find(|o| o.id == bet.opportunity);
    while let Some(problem) = cursor {
        chain.push(problem);
        cursor = problem
            .parent
            .as_deref()
            .and_then(|parent| tree.opportunities.iter().find(|o| o.id == parent));
    }
    chain.reverse();

    let mut out = vec!["## Where this slice sits".to_string(), String::new()];
    out.push(format!(
        "The outcome it serves: {}{}.",
        tree.goal.statement,
        match &tree.goal.measure {
            Some(measure) => format!(", measured by {measure}"),
            None => String::new(),
        }
    ));
    if !chain.is_empty() {
        out.push("The problems in the way, outermost first:".into());
        for problem in chain {
            out.push(format!("- {} ({})", problem.statement, problem.id));
        }
    }
    out.push(format!("The bet: {} ({}).", bet.statement, bet.id));
    if let Some(changes) = &bet.bet {
        out.push(format!("  It bets that {changes}"));
    }
    out.push(format!(
        "This slice is at {} and {}, one of {} slice(s) on the tree. The product's own rung is {}.",
        slice.stage.as_str(),
        slice.mode.as_str(),
        tree.experiments.len(),
        tree.stage().map(|s| s.as_str()).unwrap_or("not stated")
    ));
    out.join("\n")
}

/// The brief the proposer works from: the stack above the slice, the spec, where
/// in the loop it is, and what went wrong last time. Everything a person would
/// want in its place.
pub fn describe(
    lineage: &str,
    spec: &str,
    attempt: usize,
    max_attempts: usize,
    failures: &[String],
) -> String {
    let mut out = Vec::new();
    if !lineage.trim().is_empty() {
        out.push(lineage.trim_end().to_string());
        out.push(String::new());
    }
    out.push(spec.trim_end().to_string());
    out.push(String::new());
    out.push("---".to_string());
    out.push(format!(
        "Attempt {attempt} of {max_attempts}. Work in this worktree. The branch is yours to push and open a draft pull request from; merging is not."
    ));
    if failures.is_empty() {
        out.push("Nothing has run yet, so there is no failure to work from.".into());
    } else {
        out.push(String::new());
        out.push("## What the last attempt got wrong".into());
        out.push(String::new());
        out.push("```".into());
        out.extend(failures.iter().cloned());
        out.push("```".into());
    }
    out.join("\n")
}

fn run_command(
    command: &str,
    dir: &Path,
    stdin: &str,
    env: &[(&str, String)],
    timeout: std::time::Duration,
) -> crate::process::Verdict {
    crate::process::run_bounded(command, dir, stdin, env, timeout)
}

/// What one attempt established. Three answers, because a hang is neither a
/// pass nor a test failure and the loop treats it differently from both.
enum Outcome {
    /// Tests pass and the gate does not refuse the change.
    Ready,
    /// Try again, with these reasons attached to the next brief.
    Again(Vec<String>),
    /// Do not try again: something did not finish, and a retry would hang too.
    Stop(Vec<String>),
}

/// What the loop knows about an attempt besides the two commands it just ran.
///
/// The statement is here because the case the gate judges has to be titled with
/// the hypothesis it was given: a diff of an unstated change has nothing for a
/// description claim to check.
struct Attempt<'a> {
    options: &'a RunOptions,
    statement: &'a str,
}

/// Read one attempt: what the tests said, then what the gate said about the diff.
///
/// Tests passing is necessary, not sufficient — "ready for review" also means the
/// gate does not refuse the change. That check senses when it is allowed to, so
/// the loop reads the claims a reviewer will read; the engine still decides, and
/// its reasons are what the next attempt reads.
fn judge_attempt(
    said: &crate::process::Verdict,
    verdict: &crate::process::Verdict,
    root: &Path,
    worktree: &Path,
    base: &str,
    onto: &Ontology,
    attempt: Attempt<'_>,
) -> Outcome {
    if let Some(stopped) = hung(said, verdict) {
        return Outcome::Stop(stopped);
    }
    if !verdict.ok {
        return Outcome::Again(tail(&verdict.output));
    }
    let judged = not_ready(
        root,
        worktree,
        base,
        onto,
        attempt.options,
        attempt.statement,
    );
    match judged {
        None => Outcome::Ready,
        Some(reasons) => Outcome::Again(reasons),
    }
}

/// Take the run's claim and return the worktree it works in.
///
/// A worktree says a run happened here; a pid file says whether one is
/// happening. The distinction is what makes a re-run possible at all: the first
/// run leaves its worktree behind, and refusing on that alone turns every
/// stopped loop into manual cleanup. A fresh run's branch starts from the base
/// the pull request will be read against, because a branch cut from a stale head
/// makes a pull request that reverts everything merged in between.
fn open_worktree(
    root: &Path,
    repo: &TargetRepo,
    base: &str,
    branch: &str,
    name: &str,
    experiment: &str,
) -> Result<(facty_store::run::RunClaim, PathBuf), String> {
    if let Some(pid) = facty_store::run::running(root, experiment) {
        return Err(format!(
            "a run of {experiment} is going (pid {pid}); wait for it, or stop it"
        ));
    }
    let claim = facty_store::run::RunClaim::take(root, experiment).map_err(|e| e.to_string())?;

    let path = repo.state_dir().join("worktrees").join(name);
    if path.exists() {
        // A resumed run continues the branch the worktree holds.
        return Ok((claim, path));
    }
    let at_base = format!("origin/{base}");
    let from = match facty_git::run(root, &["rev-parse", "--verify", &at_base]).is_ok() {
        true => at_base,
        false => "HEAD".to_string(),
    };
    let _ = repo.branch_from(branch, &from);
    let worktree = repo
        .worktree_branch(name, branch)
        .map_err(|e| e.to_string())?;
    Ok((claim, worktree))
}

/// What the gate said about this slice last time, when it said anything other
/// than ready.
pub fn prior_failures(root: &Path, experiment: &str) -> Vec<String> {
    let Ok(records) = facty_store::review::ReviewStore::open(root).list() else {
        return Vec::new();
    };
    let newest = records
        .iter()
        .filter(|record| record.experiment.as_deref() == Some(experiment))
        .max_by_key(|record| (&record.at, record.number));
    let Some(record) = newest else {
        return Vec::new();
    };
    if record.decision.verdict == "ready" {
        return Vec::new();
    }
    let mut said = vec![format!(
        "the gate last judged {} #{} as {}: {}",
        record.repo, record.number, record.decision.verdict, record.decision.summary
    )];
    for reason in &record.decision.reasons {
        said.push(format!(
            "- {}: {}",
            facty_gate::reasons::title(reason),
            facty_gate::reasons::remedy(reason)
        ));
    }
    said
}

/// The ref a changeset is judged against: the remote's base when there is one,
/// because that is what a pull request shows, and the local name otherwise.
fn diff_base(worktree: &Path, base: &str) -> String {
    let remote = format!("origin/{base}");
    match facty_git::run(worktree, &["rev-parse", "--verify", &remote]) {
        Ok(_) => remote,
        Err(_) => base.to_string(),
    }
}

/// Move the worktree to the base the remote has now, when it has moved ahead.
///
/// Returns the sentence a person reads, or nothing when the checkout has no
/// origin (a local-only run behaves as it always did) or is already current.
fn sync_base(worktree: &Path, base: &str) -> Option<String> {
    let remote = format!("origin/{base}");
    facty_git::run(worktree, &["fetch", "--quiet", "origin", base]).ok()?;
    let behind = facty_git::run(
        worktree,
        &["rev-list", "--count", &format!("HEAD..{remote}")],
    )
    .ok()?;
    if behind.trim().parse::<usize>().unwrap_or(0) == 0 {
        return None;
    }
    facty_git::run(worktree, &["reset", "--hard", &remote]).ok()?;
    Some(format!(
        "the base moved: this attempt starts from {remote}, which the checkout did not have"
    ))
}

/// Why an attempt stopped, when it stopped because something did not finish.
fn hung(said: &crate::process::Verdict, verdict: &crate::process::Verdict) -> Option<Vec<String>> {
    match verdict.timed_out {
        true => Some(tail(&verdict.output)),
        false => match said.timed_out {
            true => Some(tail(&said.output)),
            false => None,
        },
    }
}

/// One attempt's deadline, in seconds. The knob belongs to the operator because
/// the number does: a large slice legitimately takes longer than a small one, and
/// the value that matters is the one that stops a hang, not a slow build.
fn deadline(variable: &str, default_secs: u64) -> std::time::Duration {
    let secs = std::env::var(variable)
        .ok()
        .and_then(|value| value.parse::<u64>().ok())
        .filter(|secs| *secs > 0)
        .unwrap_or(default_secs);
    std::time::Duration::from_secs(secs)
}

fn tail(output: &str) -> Vec<String> {
    let lines: Vec<&str> = output
        .lines()
        .filter(|line| !line.trim().is_empty())
        .collect();
    let start = lines.len().saturating_sub(FAILURE_TAIL);
    lines[start..].iter().map(|line| line.to_string()).collect()
}

fn commit(worktree: &Path, experiment: &str, statement: &str) -> Result<String, String> {
    facty_git::commit_all(worktree, &format!("feat({experiment}): {statement}"))
        .map_err(|e| e.to_string())?;
    facty_git::run(worktree, &["rev-parse", "--short", "HEAD"])
        .map(|sha| sha.trim().to_string())
        .map_err(|e| e.to_string())
}

/// The title and body a pull request is opened with.
///
/// Built from the tree, so a reviewer reads what the slice promised and how it
/// will be measured rather than a restatement of the diff. Deterministic: the
/// same slice always produces the same words.
pub fn pull_request_text(tree: &OstTree, experiment: &str) -> Result<(String, String), String> {
    let slice = tree
        .experiments
        .iter()
        .find(|e| e.id == experiment)
        .ok_or_else(|| format!("{experiment} is not an experiment in this tree"))?;
    let solution = tree.solutions.iter().find(|s| s.id == slice.solution);
    let problem = solution.and_then(|solution| {
        tree.opportunities
            .iter()
            .find(|o| o.id == solution.opportunity)
    });

    let title = format!("feat({}): {}", slice.id, slice.statement);
    let mut body = vec![
        slice.statement.clone(),
        String::new(),
        match (problem, solution) {
            (Some(problem), Some(solution)) => format!(
                "A slice of **{}** ({}), testing **{}** ({}).",
                problem.statement, problem.id, solution.statement, solution.id
            ),
            _ => "The tree no longer holds the problem and bet this slice came from.".to_string(),
        },
        String::new(),
        format!(
            "Passes when {} {}, read from `{}`.",
            slice.pass_signal.threshold.wording(),
            slice.pass_signal.measure,
            slice.pass_signal.source
        ),
    ];
    if let Some(journey) = slice.journey.as_deref().filter(|j| !j.trim().is_empty()) {
        body.push(String::new());
        body.push(format!("A person walks this path: {journey}"));
    }
    body.push(String::new());
    body.push(format!(
        "Worked by `facty run {}`. The tree is the source of truth: {}.",
        slice.id,
        facty_model::ost::TREE_PATH
    ));
    Ok((title, body.join("\n")))
}

/// The experiments that have a spec, so a caller can see what is ready to run.
#[allow(dead_code)] // the CLI lists readiness through `strategy tree`; tests use it
pub fn ready(tree: &OstTree) -> Vec<&facty_model::ost::Experiment> {
    tree.experiments
        .iter()
        .filter(|experiment| experiment.spec.is_some())
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;
    use facty_model::ost::{
        Goal, GoalStatus, Opportunity, OpportunityStatus, PassSignal, Solution, Threshold,
    };

    fn scratch(name: &str) -> std::path::PathBuf {
        let dir = std::env::temp_dir().join(format!("facty-run-{}-{name}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(&dir).expect("scratch");
        dir
    }

    /// The loop senses by default and stops when told to. The switch exists
    /// because a machine that intends to spend nothing still has to be able to
    /// run the loop, and `cargo xtask test` sets it for exactly that reason.
    /// The loop may only call one verdict ready. `unproven` is the gate saying
    /// it could not read a claim, which ADR-0024 makes a verdict in its own
    /// right — and the loop had been treating it as a pass.
    /// A run must start its attempts from the base the remote has now. Without
    /// this, a branch cut twenty minutes ago pushes a pull request that reverts
    /// whatever merged in between — which is exactly how #38 came to be blocked.
    #[test]
    fn an_attempt_starts_from_the_base_the_remote_has_now() {
        let root = prepared("moving-base");
        let origin = scratch("moving-base-origin");
        facty_git::run(&origin, &["init", "--bare", "--initial-branch=main"]).expect("bare origin");
        facty_git::run(
            &root,
            &[
                "remote",
                "add",
                "origin",
                origin.to_str().expect("utf-8 path"),
            ],
        )
        .expect("add origin");
        facty_git::run(&root, &["push", "--quiet", "origin", "main"]).expect("push main");

        // somebody else merges while the run is underway
        let elsewhere = scratch("moving-base-elsewhere");
        facty_git::run(
            &elsewhere,
            &[
                "clone",
                "--quiet",
                origin.to_str().expect("utf-8 path"),
                ".",
            ],
        )
        .expect("clone");
        std::fs::write(elsewhere.join("LANDED.md"), "merged while the run ran\n").unwrap();
        facty_git::commit_all(&elsewhere, "a merge on main").expect("commit");
        facty_git::run(&elsewhere, &["push", "--quiet", "origin", "HEAD:main"])
            .expect("push newer main");

        let proposer = harness(
            &root,
            "adds-a-file",
            "touch done\nprintf '// worked\\n' >> src/lib.rs\nmkdir -p tests\nprintf '#[test]\\nfn it_works() { assert!(true); }\\n' > tests/it.rs",
        );
        let run = run(
            &root,
            &root.join(".facty/ontology.json"),
            &options(&proposer),
        )
        .expect("run");

        assert!(run.green, "{run:?}");
        assert!(
            facty_git::run(&root, &["show", "facty/EXP-1:LANDED.md"]).is_ok(),
            "the branch carries what main has now, not only what it had at the start"
        );
    }

    /// A finished run leaves its worktree behind. A second run over it resumes
    /// the branch instead of refusing, which is what makes a broken loop
    /// re-runnable rather than manual cleanup.
    #[test]
    fn a_finished_run_is_re_runnable() {
        let root = prepared("resume");
        let proposer = harness(
            &root,
            "first",
            "touch done\nprintf '// one\\n' >> src/lib.rs\nmkdir -p tests\nprintf '#[test]\\nfn it_works() { assert!(true); }\\n' > tests/it.rs",
        );
        let first = run(
            &root,
            &root.join(".facty/ontology.json"),
            &options(&proposer),
        )
        .expect("first run");
        assert!(first.green, "{first:?}");

        let again = run(
            &root,
            &root.join(".facty/ontology.json"),
            &options(&proposer),
        )
        .expect("a finished run can be run again");

        assert!(again.green, "{again:?}");
        assert_eq!(
            facty_store::run::running(&root, "EXP-1"),
            None,
            "the claim is withdrawn when the process that took it ends"
        );
    }

    /// A re-run begins with the gate's complaint, so it continues the loop
    /// instead of walking into the same refusal blind.
    #[test]
    fn a_re_run_starts_from_what_the_gate_said() {
        let root = prepared("prior");
        facty_store::review::ReviewStore::open(&root)
            .save(
                &facty_store::review::ReviewRecord {
                    repo: "facty-dev/facty".into(),
                    number: 38,
                    head: None,
                    experiment: Some("EXP-1".into()),
                    at: "2026-12-13T14:45:16Z".into(),
                    decision: facty_gate::Decision {
                        verdict: "blocked".into(),
                        reasons: vec!["hollow-test".into()],
                        summary: "Blocked: the tests assert nothing.".into(),
                        ..Default::default()
                    },
                },
                None,
            )
            .expect("seed a verdict");

        let said = prior_failures(&root, "EXP-1");

        assert!(said[0].contains("blocked"), "{said:?}");
        assert!(
            said.iter().any(|line| line.contains("assert nothing")),
            "{said:?}"
        );
        assert!(
            said.iter().any(|line| line.contains("assertions")),
            "the remedy travels with the reason: {said:?}"
        );
        assert!(
            prior_failures(&root, "EXP-2").is_empty(),
            "another slice starts blank"
        );
    }

    /// A pid is not proof: it can be reused, and a killed run leaves its claim
    /// behind. The command line is what says the process is this run.
    #[test]
    fn a_run_that_is_going_is_refused() {
        let root = prepared("live");
        let pid = facty_store::run::pid_path(&root, "EXP-1");
        std::fs::create_dir_all(pid.parent().unwrap()).unwrap();

        // a process that looks like a run of EXP-1 from the outside
        let mut child = std::process::Command::new("sh");
        child.args(["-c", "sleep 30; :", "facty", "run", "EXP-1"]);
        let mut child = child.spawn().expect("spawn");
        std::fs::write(&pid, child.id().to_string()).unwrap();

        let refused = run(&root, &root.join(".facty/ontology.json"), &options("true"))
            .expect_err("a live run is not started twice");
        let _ = child.kill();
        let _ = child.wait();

        assert!(refused.contains("is going"), "{refused}");

        // the same pid, once the process that held it is gone, is not a run
        assert_eq!(facty_store::run::running(&root, "EXP-1"), None);
    }

    #[test]
    fn only_a_ready_verdict_is_ready() {
        assert!(acceptable("ready", true));
        assert!(acceptable("ready", false));
        assert!(!acceptable("blocked", true), "a refusal is never ready");
        assert!(!acceptable("blocked", false));
        assert!(
            !acceptable("unproven", true),
            "with a key in hand, a claim the gate could not read is not a pass"
        );
        assert!(
            acceptable("unproven", false),
            "without one, the mechanical layer is the weaker verdict the run documents"
        );
    }

    #[test]
    fn the_loop_senses_unless_it_is_told_not_to() {
        assert!(senses(None), "unset means read a claim rather than abstain");
        assert!(senses(Some("live")));
        for off in ["cache", "replay", "off"] {
            assert!(!senses(Some(off)), "{off} means spend nothing");
        }
    }

    /// A repository with a tree holding one slice that has a happy path.
    fn prepared(name: &str) -> std::path::PathBuf {
        let root = scratch(name);
        facty_git::init(&root).expect("git init");
        std::fs::write(root.join("README.md"), "a repository\n").unwrap();
        // A crate with no dependencies, so `cargo test --offline` is a real
        // test command and costs a second rather than a minute.
        std::fs::write(
            root.join("Cargo.toml"),
            "[package]\nname = \"slice\"\nversion = \"0.1.0\"\nedition = \"2021\"\n",
        )
        .unwrap();
        std::fs::create_dir_all(root.join("src")).unwrap();
        std::fs::write(
            root.join("src/lib.rs"),
            "pub fn greet() -> &'static str {\n    \"hi\"\n}\n",
        )
        .unwrap();
        std::fs::write(root.join(".gitignore"), "/target\n").unwrap();
        facty_git::commit_all(&root, "init").expect("first commit");
        std::fs::create_dir_all(root.join(".facty")).unwrap();
        std::fs::write(
            root.join(".facty/ontology.json"),
            // `r##` because a token list holds `"#[test]"`, and `"#` would end
            // an `r#` string early.
            r##"{"repo":"scratch","source":{"path_pattern":"src/**","language":"rust"},
                "tests":{"path_pattern":"tests/**","framework":"test -f done",
                "assertion_tokens":["assert!","assert_eq!","assert_ne!","#[test]"]},
                "config":{"path_patterns":["*.md"]},"other":[]}"##,
        )
        .unwrap();

        StrategyStore::open(&root)
            .edit(|tree| {
                tree.set_goal("the slice is built", None, None)?;
                tree.add_opportunity("nothing is built", None, OpportunityStatus::Supported)?;
                tree.add_solution("OPP-1", "build it", Some("it can be built".into()))?;
                tree.add_experiment(
                    "SOL-1",
                    "the feature exists and its test passes",
                    Some("a person uses the feature".to_string()),
                    PassSignal {
                        measure: "files that are done".into(),
                        threshold: Threshold::AtLeast(1.0),
                        source: "json:count.json#/done".into(),
                    },
                )?;
                Ok(())
            })
            .expect("seed the tree");
        root
    }

    /// A harness as a file, the way the e2e writes one: a command assembled
    /// out of Rust, shell and printf escapes is unreadable and breaks quietly.
    fn harness(root: &std::path::Path, name: &str, body: &str) -> String {
        use std::os::unix::fs::PermissionsExt as _;
        let path = root.join(format!("{name}.sh"));
        std::fs::write(
            &path,
            format!("#!/usr/bin/env bash\nset -eu\ncat > /dev/null\n{body}\n"),
        )
        .unwrap();
        let mut perms = std::fs::metadata(&path).unwrap().permissions();
        perms.set_mode(0o755);
        std::fs::set_permissions(&path, perms).unwrap();
        path.display().to_string()
    }

    /// The work the brief asks for: a source change and a test that asserts
    /// something about it.
    const WRITES_CODE: &str = r#"mkdir -p tests
cat > src/lib.rs <<'RS'
pub fn greet(name: &str) -> String {
    format!("hello, {name}")
}
RS
cat > tests/greet.rs <<'RS'
#[test]
fn a_named_person_is_greeted_by_name() {
    assert_eq!(slice::greet("ada"), "hello, ada");
}
RS"#;

    fn options(proposer: &str) -> RunOptions {
        RunOptions {
            experiment: "EXP-1".into(),
            proposer: proposer.into(),
            test: Some("test -f done".into()),
            max_attempts: 3,
            max_stalled: 2,
            // Stated, not inherited: a test must never reach a provider, and a
            // developer running `cargo test` has a key in ~/.vibe/.env.
            sense: false,
        }
    }

    #[test]
    fn a_loop_that_gets_there_stops_at_once_and_leaves_a_commit() {
        let root = prepared("green");
        // The "model": does nothing the first time, finishes the work the
        // second. It proves the brief reaches it and that the test decides.
        let proposer = harness(
            &root,
            "works",
            &format!("if [ -f tried ]; then\n{WRITES_CODE}\nelse\n  touch tried\nfi"),
        );

        let run = run(
            &root,
            &root.join(".facty/ontology.json"),
            &RunOptions {
                test: Some("cargo test --offline --quiet".into()),
                ..options(proposer.as_str())
            },
        )
        .expect("run");

        assert!(run.green, "{run:?}");
        assert_eq!(run.attempts, 2, "it stopped when the tests passed");
        assert!(run.committed.is_some());
        assert_eq!(run.branch, "facty/EXP-1");
        let committed = run.committed.clone().unwrap();
        let log = facty_git::run(&root, &["log", "--oneline", "-n", "2", "facty/EXP-1"]).unwrap();
        assert!(log.contains(&committed), "{log}");
        assert!(log.contains("feat(EXP-1)"), "{log}");
    }

    #[test]
    fn the_run_record_says_what_happened_and_where_it_lives() {
        let root = prepared("record");
        let proposer = harness(&root, "writes", WRITES_CODE);
        let _ = run(
            &root,
            &root.join(".facty/ontology.json"),
            &RunOptions {
                test: Some("cargo test --offline --quiet".into()),
                ..options(proposer.as_str())
            },
        )
        .expect("run");

        let store = RunStore::open(&root);
        assert!(store.root().starts_with(root.join(".facty/runs")));
        let listed = store.list().expect("a record");
        assert_eq!(listed.len(), 1, "one run, one record");
        assert!(listed[0].green);
        assert_eq!(listed[0].attempts, 1, "the harness got there first time");
        assert_eq!(listed[0].experiment, "EXP-1");
        assert_eq!(listed[0].outcome(), "the tests pass");
    }

    #[test]
    fn a_loop_that_never_changes_anything_stops_stalled_and_commits_nothing() {
        let root = prepared("stalled");
        // Runs, changes nothing, so the failure output never changes either.
        // The test reports on every round, which is what a real runner does.
        let proposer = harness(&root, "idle", "echo working");
        let options = RunOptions {
            // The `false` matters: without it the echo masks the failure and
            // the loop would commit work the test never accepted.
            test: Some("test -f done || { echo 'done is missing'; false; }".into()),
            ..options(proposer.as_str())
        };

        let run = run(&root, &root.join(".facty/ontology.json"), &options).expect("run");

        assert!(!run.green);
        assert!(run.stalled, "{run:?}");
        // The first attempt establishes the baseline, so two rounds with an
        // unchanged failure set is the third attempt.
        assert_eq!(run.attempts, 3);
        assert!(run.committed.is_none());
        assert!(
            run.last_output
                .iter()
                .any(|line| line.contains("done is missing")),
            "the record keeps what the test said: {:?}",
            run.last_output
        );
    }

    #[test]
    fn tests_that_pass_over_a_change_the_gate_refuses_are_not_ready_for_review() {
        let root = prepared("refused");
        // The test command passes, because an empty test really does pass. The
        // gate is what notices there is nothing in it.
        let proposer = harness(
            &root,
            "hollow",
            "mkdir -p tests\ncat > tests/hollow.rs <<'RS'\n#[test]\nfn greeting_is_fine() {\n}\nRS",
        );

        let run = run(
            &root,
            &root.join(".facty/ontology.json"),
            &RunOptions {
                max_attempts: 1,
                test: Some("cargo test --offline --quiet".into()),
                ..options(proposer.as_str())
            },
        )
        .expect("run");

        assert!(!run.green, "{run:?}");
        assert!(
            run.last_output
                .iter()
                .any(|line| line.contains("does not call this ready")),
            "the loop is told why it is not ready: {:?}",
            run.last_output
        );
        assert!(
            run.last_output
                .iter()
                .any(|line| line.contains("hollow-test")),
            "{:?}",
            run.last_output
        );

        // The case the verdict was reached from is complete, which is what the
        // sensed path needs: a diff, a title and a body. The test above runs the
        // check with sensing off, so this is the half that would have been
        // missing the first time a key was present.
        let evidence = root.join(".facty/runs/EXP-1-case/evidence");
        for file in ["title.txt", "body.md", "diff.patch"] {
            assert!(
                evidence.join(file).exists(),
                "the gate's evidence is incomplete: {file} is missing"
            );
        }
    }

    #[test]
    fn a_harness_that_changes_nothing_is_not_a_success_even_when_no_test_fails() {
        let root = prepared("did-nothing");
        // The repository has tests, so "cargo test" passes without touching
        // anything. Only the diff can tell that nothing was attempted.
        std::fs::create_dir_all(root.join("tests")).unwrap();
        std::fs::write(
            root.join("tests/smoke.rs"),
            "#[test]\nfn it_runs() {\n    assert_eq!(2 + 2, 4);\n}\n",
        )
        .unwrap();
        facty_git::commit_all(&root, "a test to pass").unwrap();

        let run = run(
            &root,
            &root.join(".facty/ontology.json"),
            &RunOptions {
                max_attempts: 1,
                test: Some("cargo test --offline --quiet".into()),
                ..options(&harness(&root, "idle", "echo did nothing"))
            },
        )
        .expect("run");

        assert!(!run.green, "{run:?}");
        assert!(
            run.last_output
                .iter()
                .any(|line| line.contains("changed nothing")),
            "{:?}",
            run.last_output
        );
        // And what the harness said is kept, so a silent one is diagnosable.
        let log = root.join(".facty/runs/EXP-1-harness.log");
        let written = std::fs::read_to_string(&log).expect("the harness log");
        assert!(written.contains("did nothing"), "{written}");
        assert!(written.contains("attempt 1"), "{written}");
    }

    #[test]
    fn the_brief_carries_the_spec_the_attempt_and_the_last_failure() {
        let brief = describe(
            "",
            "# EXP-1 — the slice\n\nA person walks…",
            2,
            3,
            &["error[E1]: boom".into()],
        );

        assert!(brief.contains("A person walks"), "{brief}");
        assert!(brief.contains("Attempt 2 of 3"), "{brief}");
        assert!(brief.contains("error[E1]: boom"), "{brief}");
        assert!(
            brief.contains("merging is not"),
            "the brief names what the loop must not decide: {brief}"
        );
    }

    /// The brief opens with the stack above the slice: the outcome, the problems
    /// between it and the slice, the bet, and where the slice stands. A harness
    /// session's goal is the slice, and this is what keeps it in scope.
    #[test]
    fn the_brief_opens_with_the_stack_the_slice_sits_in() {
        let mut tree = OstTree::default();
        tree.set_goal(
            "a maintainer trusts the merge",
            Some("false rejections".into()),
            None,
        )
        .unwrap();
        tree.add_opportunity(
            "the verdict is invisible",
            None,
            facty_model::ost::OpportunityStatus::Supported,
        )
        .unwrap();
        tree.add_opportunity(
            "nobody knows which slice a change serves",
            Some("OPP-1"),
            facty_model::ost::OpportunityStatus::Supported,
        )
        .unwrap();
        tree.add_solution("OPP-2", "keep the decision", Some("it will be read".into()))
            .unwrap();
        tree.add_experiment(
            "SOL-1",
            "a change names its slice",
            Some("open a pull request".into()),
            facty_model::ost::PassSignal {
                measure: "pull requests naming a slice".into(),
                threshold: facty_model::ost::Threshold::AtLeast(1.0),
                source: "reviews:ready".into(),
            },
        )
        .unwrap();

        let said = lineage(&tree, "EXP-1");
        assert!(said.contains("## Where this slice sits"), "{said}");
        assert!(said.contains("a maintainer trusts the merge"), "{said}");
        assert!(said.contains("measured by false rejections"), "{said}");
        assert!(
            said.find("the verdict is invisible").unwrap()
                < said.find("nobody knows which slice").unwrap(),
            "problems read outermost first: {said}"
        );
        assert!(said.contains("It bets that it will be read"), "{said}");
        assert!(said.contains("at spike and diverge"), "{said}");

        let brief = describe(&said, "# EXP-1 — the slice", 1, 3, &[]);
        assert!(
            brief.find("Where this slice sits").unwrap() < brief.find("# EXP-1").unwrap(),
            "the context comes before the spec: {brief}"
        );
    }

    #[test]
    fn a_run_of_something_that_is_not_a_slice_is_refused_before_a_worktree_exists() {
        let root = prepared("unknown");
        let refused = run(
            &root,
            &root.join(".facty/ontology.json"),
            &RunOptions {
                experiment: "EXP-404".into(),
                ..options("true")
            },
        )
        .unwrap_err();

        assert!(refused.contains("not an experiment"), "{refused}");
        assert!(!root.join(".facty/worktrees/run-EXP-404").exists());
    }

    #[test]
    fn the_pull_request_says_what_the_slice_promised_and_how_it_is_measured() {
        let tree = StrategyStore::open(prepared("pr-text"))
            .load()
            .expect("load")
            .expect("a tree");

        let (title, body) = pull_request_text(&tree, "EXP-1").expect("text");

        assert_eq!(title, "feat(EXP-1): the feature exists and its test passes");
        assert!(
            body.contains("A slice of **nothing is built** (OPP-1)"),
            "{body}"
        );
        assert!(body.contains("testing **build it** (SOL-1)"), "{body}");
        assert!(
            body.contains("Passes when at least 1 files that are done"),
            "{body}"
        );
        assert!(body.contains("read from `json:count.json#/done`"), "{body}");
        assert!(body.contains("A person walks this path"), "{body}");
        assert!(body.contains("Worked by `facty run EXP-1`"), "{body}");
    }

    #[test]
    fn only_a_slice_with_a_spec_is_ready_to_run() {
        let mut tree = OstTree {
            goal: Goal {
                id: "GOAL-1".into(),
                statement: String::new(),
                measure: None,
                horizon: None,
                status: GoalStatus::Active,
                evidence: Vec::new(),
            },
            opportunities: Vec::<Opportunity>::new(),
            solutions: Vec::<Solution>::new(),
            experiments: Vec::new(),
        };
        tree.experiments.push(facty_model::ost::Experiment {
            id: "EXP-1".into(),
            solution: "SOL-1".into(),
            statement: String::new(),
            journey: None,
            pass_signal: PassSignal {
                measure: String::new(),
                threshold: Threshold::AtMost(0.0),
                source: String::new(),
            },
            stage: facty_model::ost::Stage::Spike,
            mode: facty_model::ost::Mode::Diverge,
            spec: None,
            status: facty_model::ost::ExperimentStatus::Planned,
            outcome: None,
            landed_at: None,
            evidence: Vec::new(),
        });
        assert!(ready(&tree).is_empty());
        tree.experiments[0].spec = Some("strategy/specs/EXP-1.md".into());
        assert_eq!(ready(&tree).len(), 1);
    }
}
