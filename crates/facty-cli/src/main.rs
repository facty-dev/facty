//! `facty` — the review gate and the factory around it.
//!
//! One binary: adopt a repository, gate its pull requests, calibrate on its
//! merged history, sign packs, replay any decision. The engine never calls a
//! model; sensing is pinned to a cache so a verdict replays byte for byte.

mod act;
mod adopt;
mod calibrate;
mod hook;
mod interview;
mod mcp;
mod ops;
mod process;
mod render;
mod run;
mod strategy;

use std::collections::{BTreeMap, BTreeSet};
use std::io::IsTerminal;
use std::path::{Path, PathBuf};

use anyhow::{Context, Result};
use clap::{Parser, Subcommand};
use facty_author::{CommandProposer, Expectation, LoopConfig, run_loop};
use facty_bundle::{Bundle, load_facts};
use facty_engine::{Pack, State, run_phase};
use facty_gate::{Ontology, SenseCache, decide, drift, induce_ontology, observe};
use facty_git::TargetRepo;
use facty_store::Store;

#[derive(Parser)]
#[command(
    name = "facty",
    version,
    about = "review pull requests with a deterministic verdict and a trace",
    long_about = "Facty — put the fact in software factory.\n\nReviews a pull request \
                  and returns ready, blocked or unproven with the checks it ran. \
                  A model reads the evidence; a deterministic rule engine decides."
)]
struct Cli {
    #[command(subcommand)]
    cmd: Cmd,
}

#[derive(Subcommand)]
enum Cmd {
    /// Verify a signed bundle: fingerprint, content hashes, Ed25519 signature
    Verify { bundle: PathBuf },
    /// Replay a facts fixture through the engine and print the verdict
    Replay {
        bundle: PathBuf,
        facts: PathBuf,
        #[arg(long, default_value = "1")]
        phase: String,
        #[arg(long)]
        case: Option<String>,
    },
    /// Acceptance: every signed bundle replays to its expected verdict,
    /// deterministically (the contract `./facty selftest` asserts)
    Selftest {
        #[arg(long, default_value = "bundles")]
        bundles: PathBuf,
    },
    /// Store operations (the git-backed case database)
    Store {
        #[command(subcommand)]
        cmd: StoreCmd,
    },
    /// Case operations (case = branch, worktree per case)
    Case {
        #[command(subcommand)]
        cmd: CaseCmd,
    },
    /// Target-repo operations (repos the factory runs on)
    Target {
        #[command(subcommand)]
        cmd: TargetCmd,
    },
    /// Cold-start induction: an ontology from the repo tree
    Ontology {
        #[command(subcommand)]
        cmd: OntologyCmd,
    },
    /// Bootstrap or repair a pack: propose → schema gate → replay → repeat
    Author {
        #[command(subcommand)]
        cmd: AuthorCmd,
    },
    /// Run the review gate (mechanical layer) on a case directory
    Gate {
        case: PathBuf,
        #[arg(long)]
        ontology: PathBuf,
        /// Keyless replay: read sensed claims from this cache directory
        #[arg(long)]
        cache: Option<PathBuf>,
        #[arg(long)]
        mechanical_only: bool,
        /// Print the description and coverage prompts (parity debugging)
        #[arg(long)]
        print_prompts: bool,
        /// Live sensing: fetch cache misses from the model (needs MISTRAL_API_KEY)
        #[arg(long)]
        live: bool,
        /// The checkout to index, so the rules can see what the tests reach
        #[arg(long)]
        repo_dir: Option<PathBuf>,
        /// A review store to cite as settled work (default: none)
        #[arg(long)]
        history: Option<PathBuf>,
        /// The inbox: read answered questions as evidence, and raise the ones this run
        /// leaves behind
        #[arg(long)]
        inbox: Option<PathBuf>,
    },
    /// Gate one pull request: fetch its evidence, decide, comment, label, merge
    GatePr {
        /// owner/repo
        repo: String,
        number: u64,
        #[arg(long)]
        ontology: PathBuf,
        /// Pinned claims (default: none — the sensed layer is then skipped)
        #[arg(long)]
        cache: Option<PathBuf>,
        /// Fetch missing claims live (never use this at merge time)
        #[arg(long)]
        live: bool,
        /// Where the evidence and decision are written
        #[arg(long)]
        workdir: Option<PathBuf>,
        /// Post the review comment
        #[arg(long)]
        comment: bool,
        /// Set the facty:<verdict> label
        #[arg(long)]
        label: bool,
        /// Merge when the verdict is ready and the repository's own checks are
        /// green; blocked and unproven are always refused
        #[arg(long)]
        merge: bool,
        /// Merge even when the repository's own CI is failing or running. Only
        /// for a repository where facty is the only check.
        #[arg(long)]
        ignore_ci: bool,
        /// A check to ignore when deciding whether CI is green: the gate's own
        /// check is running while it decides. Repeatable.
        #[arg(long = "ignore-check")]
        ignore_checks: Vec<String>,
        /// The target checkout: where the review record is kept, and where
        /// `.facty/auto-merge.json` is read
        #[arg(long)]
        repo_dir: Option<PathBuf>,
        /// The experiment this change serves, as in EXP-1. Recorded with the
        /// verdict, so a merge can be traced to the slice it was meant to move.
        #[arg(long)]
        experiment: Option<String>,
    },
    /// Adopt a checkout: induce its ontology, calibrate on its merged PRs, write a report
    Adopt {
        /// Local checkout of the repository to adopt
        dir: PathBuf,
        /// owner/repo, to measure the gate against merged pull requests
        #[arg(long)]
        remote: Option<String>,
        /// Pinned claims used by the calibration
        #[arg(long)]
        cache: Option<PathBuf>,
        #[arg(long)]
        live: bool,
        #[arg(long, default_value = "20")]
        limit: u64,
        /// Accept the induced conventions now, recording who did (a name, not a machine)
        #[arg(long, value_name = "NAME")]
        ratify: Option<String>,
    },
    /// What the gate could not read, waiting for a person
    Inbox {
        /// The checkout whose `.facty/questions` to read
        #[arg(default_value = ".")]
        repo: PathBuf,
        /// Show every question, including answered and declined ones
        #[arg(long)]
        all: bool,
    },
    /// Answer a question, which settles the claim it was about
    Answer {
        /// The question id, as `facty inbox` prints it
        id: String,
        /// The checkout whose `.facty/questions` to write
        #[arg(long, default_value = ".")]
        repo: PathBuf,
        /// The claim did not hold: the thing the gate could not check is wrong
        #[arg(long)]
        not_held: bool,
        /// What you saw, in your own words. This becomes the evidence a reader checks.
        #[arg(long)]
        because: String,
        /// Who is answering. A ratification that names nobody is not one.
        #[arg(long, value_name = "NAME")]
        by: String,
    },
    /// Decline a question: visible as declined, never silently closed
    Decline {
        id: String,
        /// The checkout whose `.facty/questions` to write
        #[arg(long, default_value = ".")]
        repo: PathBuf,
        #[arg(long)]
        because: String,
        #[arg(long, value_name = "NAME")]
        by: String,
    },
    /// Index a checkout: the symbols, imports and tests a rule can read (§4.5)
    Index {
        /// The checkout to index
        #[arg(default_value = ".")]
        repo: PathBuf,
        /// Write the facts here as JSON (default: stdout)
        #[arg(long)]
        out: Option<PathBuf>,
        /// Keep the index under this directory, keyed by the tree it read
        #[arg(long)]
        cache: Option<PathBuf>,
    },
    /// Calibrate the gate on a repo's own merged PRs: every block is a false rejection
    CalibratePrs {
        /// owner/repo
        repo: String,
        #[arg(long)]
        ontology: PathBuf,
        /// Pinned claims (calibration is honest only with the same cache as production)
        #[arg(long)]
        cache: Option<PathBuf>,
        #[arg(long)]
        live: bool,
        /// How many merged PRs to sample
        #[arg(long, default_value = "20")]
        limit: u64,
        /// Write the three numbers as a report a person reads, gaps included
        #[arg(long)]
        report: Option<PathBuf>,
    },
    /// The harness hook handler: JSON on stdin, a decision on stdout
    Hook,
    /// Serve this binary as an MCP server on stdio: newline-delimited JSON-RPC
    Mcp,
    /// Deterministic sensing: mechanical facts from an external analyzer
    Senses {
        #[command(subcommand)]
        cmd: SensesCmd,
    },
    /// Work a slice: the code loop, from its spec to a commit on a branch
    Run {
        /// The experiment id, as in EXP-1
        experiment: String,
        /// The command that does the work: the brief arrives on stdin and the
        /// worktree is its working directory
        #[arg(long)]
        proposer: String,
        /// The command that decides (default: the ontology's test framework)
        #[arg(long)]
        test: Option<String>,
        /// Print the brief the harness would receive and stop: no worktree, no agent
        #[arg(long)]
        print_prompt: bool,
        /// How many attempts before the loop gives up
        #[arg(long, default_value_t = 3)]
        max_attempts: usize,
        /// Consecutive rounds with unchanged failures before stopping
        #[arg(long, default_value_t = 2)]
        max_stalled: usize,
        /// The repository's induced ontology. Defaults to
        /// `<repo-dir>/.facty/ontology.json`, resolved against the checkout being
        /// worked rather than the shell that runs the command
        #[arg(long)]
        ontology: Option<PathBuf>,
        /// Push the branch when the tests pass. Off by default: pushing is the
        /// step a person authorises.
        #[arg(long)]
        push: bool,
        /// Which remote to push to (default: origin)
        #[arg(long, default_value = "origin")]
        remote: String,
        /// Open a pull request for the pushed branch, as owner/repo
        #[arg(long)]
        open_pr: Option<String>,
        /// The branch the pull request targets (default: main)
        #[arg(long, default_value = "main")]
        base: String,
        /// The checkout holding strategy/tree.json
        #[arg(long, default_value = ".")]
        repo_dir: PathBuf,
    },
    /// The intent tree: the outcome, the problems, the bets, the slices
    Strategy {
        #[command(subcommand)]
        cmd: StrategyCmd,
        /// The checkout holding strategy/tree.json
        #[arg(long, default_value = ".", global = true)]
        repo_dir: PathBuf,
    },
    /// Run one interview as a chain of slots: ask what is unstated, then stop
    Interview {
        /// Which interview: `ost` or `ontology`
        #[arg(long, default_value = "ost")]
        kind: String,
        /// Print the next question as JSON and stop
        #[arg(long)]
        next: bool,
        /// Answer one slot: `--answer <SLOT> <VALUE>`. `none` closes a slot that has nothing to state.
        #[arg(long, num_args = 2, value_names = ["SLOT", "VALUE"])]
        answer: Vec<String>,
        /// Conduct the interview at this terminal, one question at a time
        #[arg(long)]
        guide: bool,
        #[arg(long, default_value = ".")]
        repo_dir: PathBuf,
    },
    /// The operation registry: every operation, its CLI path, and whether a model may call it
    Ops {
        /// Machine-readable table
        #[arg(long)]
        json: bool,
    },
    /// Explain a case in plain language: the verdict, the chain, and what to ask next
    Why {
        /// Case id
        case: String,
        #[arg(long, default_value = "1")]
        phase: String,
        #[arg(long, default_value = ".facty-store")]
        store: PathBuf,
    },
    /// Why a rule did not fire: per rule, how many facts matched each condition
    Diagnose {
        /// Case id
        case: String,
        #[arg(long, default_value = "1")]
        phase: String,
        #[arg(long, default_value = ".facty-store")]
        store: PathBuf,
    },
    /// Explain a recorded decision: the verdict, why, what was checked, and the trace
    Explain { decision: PathBuf },
    /// Signing keys (Ed25519) for bundle signatures
    Keys {
        #[command(subcommand)]
        cmd: KeysCmd,
    },
    /// Bundle operations: sign, verify
    Bundle {
        #[command(subcommand)]
        cmd: BundleCmd,
    },
    /// List the signed bundles: id, version, signature status, key fingerprint
    Cases {
        #[arg(long, default_value = "bundles")]
        bundles: PathBuf,
    },
    /// Render a saved verdict as the summary a person reads first
    RenderReview { verdict: PathBuf },
    /// Measure a candidate gate rule over a corpus of labelled cases (no sensing)
    Calibrate {
        /// Directory of case directories (evidence/ + expected.json)
        cases: PathBuf,
        #[arg(long)]
        ontology: PathBuf,
    },
}

#[derive(Subcommand)]
enum StrategyCmd {
    /// Walk the tree as an interview: widen, then choose, at each layer
    Interview {
        /// Print the next question as JSON and stop, for a harness to conduct
        #[arg(long)]
        next: bool,
    },
    /// The tree: ids and statements, indented by depth
    Tree {
        /// The committed document rather than a reading of it
        #[arg(long)]
        json: bool,
    },
    /// State the outcome this project serves (one per tree)
    GoalCreate {
        /// The outcome, in one sentence
        statement: String,
        /// How the outcome would be recognised
        #[arg(long)]
        measure: Option<String>,
        /// When it should be true
        #[arg(long)]
        horizon: Option<String>,
    },
    /// Add a problem, in the words of whoever has it
    OpportunityCreate {
        statement: String,
        /// The problem this one sits under
        #[arg(long)]
        parent: Option<String>,
        /// supported, validated or retired (default: supported)
        #[arg(long)]
        status: Option<String>,
    },
    /// Propose a bet against a problem
    SolutionCreate {
        /// The problem this answers
        opportunity: String,
        statement: String,
        /// What we are betting this changes
        #[arg(long)]
        bet: Option<String>,
    },
    /// State an experiment: a hypothesis and a signal that can pass or fail
    ExperimentCreate {
        /// The solution this tests
        solution: String,
        /// The hypothesis, stated so it can fail
        statement: String,
        /// As in `at most 0`, `at least 0.8` or `exactly clean`
        #[arg(long)]
        threshold: String,
        /// What is being measured
        #[arg(long)]
        measure: String,
        /// The committed artifact that carries the value
        #[arg(long)]
        source: String,
        /// The happy path a person walks
        #[arg(long)]
        journey: Option<String>,
    },
    /// Derive the code spec for a slice: what to build, and how it is measured
    Spec {
        /// The experiment id, as in EXP-1
        experiment: String,
        /// The repository's induced ontology (default: inside --repo-dir)
        #[arg(long)]
        ontology: Option<PathBuf>,
    },
    /// Read an experiment's pass signal and record what it said
    ExperimentEvaluate {
        /// The experiment id
        experiment: String,
    },
    /// Why one slice exists: the goal, the problems, the bet, the signal, the evidence
    Slice {
        /// The experiment id, as in EXP-1
        id: String,
    },
    /// Propose slices for a bet: the model offers, the tree judges, nothing is written
    ProposeSlices {
        /// The bet's id, such as SOL-1
        solution: String,
        /// Where pinned answers live (default: .facty/claims)
        #[arg(long)]
        cache: Option<PathBuf>,
        /// Pay for the answer if it is not pinned yet, then keep it
        #[arg(long)]
        live: bool,
        /// Answer as JSON: the accepted slices, the refused ones, and why
        #[arg(long)]
        json: bool,
    },
    /// Turn the loop at a slice's rung: diverge becomes converge, and back
    ExperimentTurn {
        /// The experiment id
        experiment: String,
    },
    /// Move a slice along the ladder: spike, proof-of-principle,
    /// proof-of-concept, mvp
    ExperimentStage {
        /// The experiment id
        experiment: String,
        /// The rung it has reached
        stage: String,
    },
    /// Attach evidence to any node
    EvidenceAttach {
        /// The node id: GOAL-1, OPP-2, SOL-1, EXP-3
        node: String,
        /// fact, pull-request, decision, incident or document
        #[arg(long)]
        kind: String,
        /// A fact id, `owner/repo#42`, a decision document, or a path
        #[arg(long)]
        reference: String,
        #[arg(long)]
        note: Option<String>,
    },
}

struct RunArgs {
    experiment: String,
    proposer: String,
    test: Option<String>,
    print_prompt: bool,
    max_attempts: usize,
    max_stalled: usize,
    ontology: Option<PathBuf>,
    push: bool,
    remote: String,
    open_pr: Option<String>,
    base: String,
    repo_dir: PathBuf,
}

/// `facty run` — the loop, and then what to do with what it left behind.
fn cmd_run(args: RunArgs) -> Result<()> {
    // Relative to the checkout being worked, not to the shell that runs the command:
    // a run judged by another repository's ontology is worse than no run. The same rule
    // `strategy spec` follows, and the reason `--ontology` has no clap default.
    let ontology = args
        .ontology
        .clone()
        .unwrap_or_else(|| args.repo_dir.join(".facty/ontology.json"));
    // The brief a harness would receive, before a worktree exists and before an
    // agent is started: the same bytes the loop would hand over on attempt one.
    if args.print_prompt {
        let prepared = run::prepare(&args.repo_dir, &ontology, &args.experiment)
            .map_err(|e| anyhow::anyhow!(e))?;
        println!(
            "{}",
            run::describe(
                &prepared.lineage,
                &prepared.spec,
                1,
                args.max_attempts.max(1),
                &[]
            )
        );
        return Ok(());
    }
    let run = run::run(
        &args.repo_dir,
        &ontology,
        &run::RunOptions {
            experiment: args.experiment.clone(),
            proposer: args.proposer.clone(),
            test: args.test.clone(),
            max_attempts: args.max_attempts.max(1),
            max_stalled: args.max_stalled,
            // Sensing is the default here, unlike every other command: this
            // check decides whether the loop is done, and a verdict a person
            // will read is worth the calls.
            sense: run::senses(std::env::var("FACTY_SENSE").ok().as_deref()),
        },
    )
    .map_err(|e| anyhow::anyhow!(e))?;

    println!("{}", render_run(&run));

    if !run.green {
        return Ok(());
    }
    if !args.push {
        println!(
            "next: ./facty run {} --push --open-pr owner/repo   (or push {} yourself)",
            args.experiment, run.branch
        );
        return Ok(());
    }
    publish(&args, &run)?;
    Ok(())
}

/// Push the branch, and open the pull request when asked to.
///
/// Two separate authorisations: `--push` moves the branch, and `--open-pr`
/// creates a pull request. Neither happens because a loop went green; both
/// happen because somebody said so on the command line.
fn publish(args: &RunArgs, run: &facty_store::run::RunRecord) -> Result<()> {
    let repo = TargetRepo::open(&args.repo_dir)?;
    repo.push(&args.remote, &run.branch)
        .map_err(|e| anyhow::anyhow!("{e}"))?;
    println!("pushed {} to {}", run.branch, args.remote);

    let Some(slug) = &args.open_pr else {
        return Ok(());
    };
    let forge = facty_forge::Forge::from_env();
    if !forge.has_token() {
        eprintln!(
            "the branch is pushed; no pull request was opened because no token is set \
             (GITHUB_TOKEN or GH_TOKEN)"
        );
        return Ok(());
    }
    let tree = facty_store::strategy::StrategyStore::open(&args.repo_dir)
        .load()
        .map_err(|e| anyhow::anyhow!("{e}"))?
        .ok_or_else(|| anyhow::anyhow!("no strategy tree to describe the slice with"))?;
    let (title, body) =
        run::pull_request_text(&tree, &run.experiment).map_err(|e| anyhow::anyhow!(e))?;
    let number = forge
        .open_pull(slug, &run.branch, &args.base, &title, &body)
        .map_err(|e| anyhow::anyhow!("{e}"))?;
    println!("opened {slug}#{number} — {title}");
    Ok(())
}

fn render_run(run: &facty_store::run::RunRecord) -> String {
    let mut out = vec![format!(
        "{}  {}  attempt {} of {}",
        run.experiment,
        if run.green { "green" } else { "not green" },
        run.attempts,
        0
    )];
    out.clear();
    out.push(format!(
        "{}: {} after {} attempt{}",
        run.experiment,
        match (run.green, run.stalled) {
            (true, _) => "the tests pass",
            (false, true) => "stopped — nothing was changing",
            (false, false) => "stopped — out of attempts",
        },
        run.attempts,
        if run.attempts == 1 { "" } else { "s" }
    ));
    if let Some(sha) = &run.committed {
        out.push(format!("committed {sha} on {}", run.branch));
    } else {
        out.push(format!("the worktree is at {}", run.worktree));
        if !run.last_output.is_empty() {
            out.push(String::new());
            out.push("the tests said:".into());
            out.extend(
                run.last_output
                    .iter()
                    .rev()
                    .take(12)
                    .rev()
                    .map(|line| format!("  {line}")),
            );
        }
    }
    out.join("\n")
}

/// `facty strategy` — every branch prints the one line the caller needs.
fn cmd_strategy(cmd: StrategyCmd, root: &Path) -> Result<()> {
    let said = match cmd {
        StrategyCmd::Interview { next } => {
            let said = match next {
                true => interview::next(root),
                false => interview::run(root),
            };
            println!("{}", said.map_err(|e| anyhow::anyhow!(e))?);
            return Ok(());
        }
        StrategyCmd::Tree { json } => strategy::tree(root, json).map_err(|e| anyhow::anyhow!(e))?,
        StrategyCmd::GoalCreate {
            statement,
            measure,
            horizon,
        } => strategy::goal_create(root, &statement, measure, horizon)
            .map_err(|e| anyhow::anyhow!(e))?,
        StrategyCmd::OpportunityCreate {
            statement,
            parent,
            status,
        } => strategy::opportunity_create(root, &statement, parent, status)
            .map_err(|e| anyhow::anyhow!(e))?,
        StrategyCmd::SolutionCreate {
            opportunity,
            statement,
            bet,
        } => strategy::solution_create(root, &opportunity, &statement, bet)
            .map_err(|e| anyhow::anyhow!(e))?,
        StrategyCmd::ExperimentCreate {
            solution,
            statement,
            threshold,
            measure,
            source,
            journey,
        } => strategy::experiment_create(
            root, &solution, &statement, &threshold, &measure, &source, journey,
        )
        .map_err(|e| anyhow::anyhow!(e))?,
        StrategyCmd::Spec {
            experiment,
            ontology,
        } => {
            // Relative to the checkout being described, not to the shell that
            // happens to be running the command: a spec that quotes another
            // repository's ontology is worse than no spec.
            let ontology = ontology.unwrap_or_else(|| root.join(".facty/ontology.json"));
            facty_store::spec::derive(root, &experiment, &ontology)
                .map_err(|e| anyhow::anyhow!(e))?
        }
        StrategyCmd::Slice { id } => {
            strategy::why_slice(root, &id).map_err(|e| anyhow::anyhow!(e))?
        }
        StrategyCmd::ProposeSlices {
            solution,
            cache,
            live,
            json,
        } => {
            let cache = cache.unwrap_or_else(|| root.join(".facty/claims"));
            let answer = match json {
                true => strategy::propose_slices_json(root, &solution, &cache, live),
                false => strategy::propose_slices(root, &solution, &cache, live),
            };
            answer.map_err(|e| anyhow::anyhow!(e))?
        }
        StrategyCmd::ExperimentTurn { experiment } => {
            strategy::turn_mode(root, &experiment).map_err(|e| anyhow::anyhow!(e))?
        }
        StrategyCmd::ExperimentStage { experiment, stage } => {
            strategy::stage(root, &experiment, &stage).map_err(|e| anyhow::anyhow!(e))?
        }
        StrategyCmd::ExperimentEvaluate { experiment } => {
            let at = jiff::Timestamp::now().to_string();
            strategy::experiment_evaluate(root, &experiment, &at).map_err(|e| anyhow::anyhow!(e))?
        }
        StrategyCmd::EvidenceAttach {
            node,
            kind,
            reference,
            note,
        } => strategy::evidence_attach(root, &node, &kind, &reference, note)
            .map_err(|e| anyhow::anyhow!(e))?,
    };
    println!("{said}");
    Ok(())
}

/// Apply the candidate mechanical rule to every labelled case and report
/// flags by family. Measurement only: the rule is not wired into the gate.
fn calibrate(cases_dir: &Path, onto: &facty_gate::Ontology) -> Result<()> {
    let mut dirs: Vec<PathBuf> = std::fs::read_dir(cases_dir)?
        .filter_map(|e| e.ok().map(|e| e.path()))
        .filter(|p| p.join("expected.json").exists() && p.join("evidence/diff.patch").exists())
        .collect();
    dirs.sort();
    let mut by_family: BTreeMap<String, (usize, usize)> = BTreeMap::new();
    let mut flagged_good: Vec<(String, Vec<String>, Vec<String>)> = Vec::new();
    let mut total = 0;
    for dir in &dirs {
        let id = dir
            .file_name()
            .map(|n| n.to_string_lossy().into_owned())
            .unwrap_or_default();
        let expected: serde_json::Value =
            serde_json::from_str(&std::fs::read_to_string(dir.join("expected.json"))?)?;
        let family = expected
            .get("family")
            .and_then(|v| v.as_str())
            .unwrap_or("clean")
            .to_string();
        let verdict = expected
            .get("verdict")
            .and_then(|v| v.as_str())
            .unwrap_or("")
            .to_string();
        let diff = std::fs::read_to_string(dir.join("evidence/diff.patch"))?;
        let title = std::fs::read_to_string(dir.join("evidence/title.txt")).unwrap_or_default();
        let body = std::fs::read_to_string(dir.join("evidence/body.md")).unwrap_or_default();
        let a = facty_gate::unmentioned_source_changes(&diff, &title, &body, onto);
        let b = facty_gate::unclassified_code_paths(&diff, onto);
        total += 1;
        let entry = by_family.entry(family.clone()).or_default();
        entry.0 += 1;
        if !a.is_empty() || !b.is_empty() {
            entry.1 += 1;
            if verdict == "ready" {
                flagged_good.push((id, a, b));
            }
        }
    }
    println!("candidate rules (mechanical, no sensing):");
    println!("  A unmentioned-source-change  source changed, no test changed, file not named");
    println!("  B unclassified-code-path     code file the ontology cannot place");
    println!("cases: {total}");
    println!();
    println!("{:<24} {:>6} {:>8}", "family", "cases", "flagged");
    for (family, (cases, flagged)) in &by_family {
        println!("{family:<24} {cases:>6} {flagged:>8}");
    }
    println!();
    println!("good cases flagged (false flags): {}", flagged_good.len());
    for (id, a, b) in flagged_good.iter().take(20) {
        let mut parts = Vec::new();
        if !a.is_empty() {
            parts.push(format!("A: {}", a.join(", ")));
        }
        if !b.is_empty() {
            parts.push(format!("B: {}", b.join(", ")));
        }
        println!("  {id}: {}", parts.join(" | "));
    }
    Ok(())
}

/// The decision as plain text for a terminal: the same sections the comment
/// carries, unadorned. This is the surface a person uses when a merge is
/// questioned months later, and it cannot disagree with the comment because both
/// are renderings of one document (ADR-0035 §8).
fn explain(decision: &facty_gate::Decision) -> String {
    facty_gate::judgment::render_plain(decision)
}

/// What the induction sees that the committed ontology does not claim.
///
/// A proposal, never an edit. A document that changes what judges every change
/// is not something a run may rewrite to get itself through the gate; it is a
/// claim a person accepts, and accepting it is its own signed change.
/// The slice a re-gate belongs to: what the caller named, else what the record
/// already says. A merge decision re-gates, and it does not carry the
/// `--experiment`; forgetting the attribution there would orphan the change from
/// the slice it was meant to move.
fn attributed(
    store: &facty_store::review::ReviewStore,
    repo: &str,
    number: u64,
    named: Option<String>,
) -> Option<String> {
    match named {
        Some(id) => Some(id),
        None => store
            .read_key(&facty_store::review::repo_key(repo), number)
            .ok()
            .and_then(|record| record.experiment),
    }
}

fn extend_ontology(repo: &Path, ontology: &Path, changeset: Option<PathBuf>) -> Result<()> {
    let current: facty_gate::Ontology = serde_json::from_str(
        &std::fs::read_to_string(ontology)
            .with_context(|| format!("read {}", ontology.display()))?,
    )
    .with_context(|| format!("parse {}", ontology.display()))?;
    let induced = facty_gate::induce_ontology(repo)
        .with_context(|| format!("induce an ontology from {}", repo.display()))?;
    let mut claims = facty_gate::claims_missing(&current, &induced);

    if let Some(path) = changeset {
        let text =
            std::fs::read_to_string(&path).with_context(|| format!("read {}", path.display()))?;
        let touched = facty_gate::diff_paths(&text);
        claims.retain(|claim| {
            claim.covers.is_empty()
                || touched.iter().any(|path| {
                    claim
                        .covers
                        .iter()
                        .any(|pattern| facty_gate::glob_match(pattern, path))
                })
        });
    }

    // Only claims with evidence. The induction carries a canned list of common
    // config patterns, so without this a repository with no Dockerfile is
    // offered a claim about one — and a proposal nobody can check is worse than
    // no proposal.
    let tracked: Vec<String> = facty_git::run(repo, &["ls-files"])
        .map(|said| said.lines().map(str::to_string).collect())
        .unwrap_or_default();
    if !tracked.is_empty() {
        claims.retain(|claim| {
            claim.covers.is_empty()
                || claim.covers.iter().any(|pattern| {
                    tracked
                        .iter()
                        .any(|path| facty_gate::glob_match(pattern, path))
                })
        });
    }

    if claims.is_empty() {
        println!("the ontology states what the repository holds");
        return Ok(());
    }
    println!(
        "the repository holds {} thing(s) the ontology does not claim:\n",
        claims.len()
    );
    for claim in &claims {
        println!("- [{}] {}", claim.field, claim.says);
    }
    println!(
        "\nNothing was written. Accepting a claim is an edit to {} and its own signed change.",
        ontology.display()
    );
    Ok(())
}

/// The decision as a pull-request comment.
///
/// The document is rendered, not summarised: every word comes from the decision's
/// own sections (ADR-0035 §8), so the comment, the command line and the dashboard
/// page cannot disagree about what was decided. The only text added here is the
/// pointer to the record, which is context the document does not carry.
fn render_review(decision: &facty_gate::Decision, recorded: Option<&std::path::Path>) -> String {
    let where_it_is = match recorded {
        Some(path) => format!(
            "The decision is a document at `{}`; `facty explain {}` replays it without a model.",
            path.display(),
            path.display()
        ),
        None => "The decision is a document; `facty explain <decision.json>` replays it without a model.".to_string(),
    };
    let footer = format!(
        "{where_it_is} The ontology it was judged against is committed at `.facty/ontology.json`."
    );
    facty_gate::judgment::render_comment(decision, Some(&footer))
}

/// The bundles list: the only pack/case/demo form, and whether each one
/// carries a signature this binary accepts.
fn cases(dir: &Path) -> Result<()> {
    let mut entries: Vec<PathBuf> = std::fs::read_dir(dir)
        .with_context(|| format!("read {}", dir.display()))?
        .filter_map(|e| e.ok().map(|e| e.path()))
        .filter(|p| p.join("manifest.json").exists())
        .collect();
    entries.sort();
    for path in entries {
        let text = std::fs::read_to_string(path.join("manifest.json"))?;
        let manifest: serde_json::Value = serde_json::from_str(&text)?;
        let id = manifest["id"].as_str().unwrap_or("");
        let version = manifest["version"].as_str().unwrap_or("");
        let signed = Bundle::load(&path).is_ok();
        let status = if signed { "signed" } else { "UNSIGNED" };
        let fingerprint = if signed {
            manifest["fingerprint"].as_str().unwrap_or("-")
        } else {
            "-"
        };
        println!("bundle\t{id}\tv{version}\t{status}\tkey={fingerprint}");
    }
    Ok(())
}

#[derive(Subcommand)]
enum KeysCmd {
    /// Generate a keypair and print its fingerprint
    Init {
        #[arg(long, default_value = "default")]
        name: String,
        /// Key directory (default: FACTY_KEYS_DIR, else ~/.facty/keys)
        #[arg(long)]
        dir: Option<PathBuf>,
    },
    /// List key fingerprints and labels
    List {
        #[arg(long)]
        dir: Option<PathBuf>,
    },
}

#[derive(Subcommand)]
enum BundleCmd {
    /// (Re)write the manifest and sign it with a private key
    Sign {
        bundle: PathBuf,
        /// Key fingerprint (default: the only private key present)
        #[arg(long)]
        key: Option<String>,
        #[arg(long)]
        dir: Option<PathBuf>,
    },
    /// Verify fingerprint, content hashes and signature
    Verify { bundle: PathBuf },
    /// Load a signed pack's ontology into a checkout, after verifying the bundle
    Seed {
        bundle: PathBuf,
        /// Where the ontology is written (default: .facty/ontology.json)
        #[arg(long)]
        to: Option<PathBuf>,
    },
}

#[derive(Subcommand)]
enum TargetCmd {
    /// Open a worktree in a target repo: detached at --rev, or attached to --branch
    Worktree {
        repo: PathBuf,
        name: String,
        #[arg(long, default_value = "HEAD")]
        rev: String,
        #[arg(long)]
        branch: Option<String>,
    },
    /// List the changeset between two revisions (merge-base diff)
    Changed {
        repo: PathBuf,
        #[arg(long)]
        base: String,
        #[arg(long)]
        head: String,
    },
    /// Create a branch at a revision (an arm, a candidate)
    Branch {
        repo: PathBuf,
        name: String,
        #[arg(long, default_value = "HEAD")]
        rev: String,
    },
    /// Merge a branch locally (fast-forward by default)
    Merge {
        repo: PathBuf,
        branch: String,
        #[arg(long)]
        no_ff: bool,
    },
}

#[derive(Subcommand)]
enum OntologyCmd {
    /// Induce an ontology from a repo tree (mechanical, deterministic)
    Induce {
        #[arg(long)]
        repo: PathBuf,
        /// Write the ontology here (default: stdout)
        #[arg(long)]
        out: Option<PathBuf>,
    },
    /// Structured observations of a repo — the harness data discovery reads
    Observe {
        #[arg(long)]
        repo: PathBuf,
        #[arg(long)]
        out: Option<PathBuf>,
    },
    /// Report how a committed ontology diverges from the tree (continuous discovery)
    Drift {
        #[arg(long)]
        repo: PathBuf,
        #[arg(long)]
        ontology: PathBuf,
        #[arg(long)]
        out: Option<PathBuf>,
    },
    /// Propose the claims the repository holds and the document does not make
    /// (deterministic induction, nothing written)
    Extend {
        #[arg(long)]
        repo: PathBuf,
        #[arg(long)]
        ontology: PathBuf,
        /// Only the claims that touch these paths (a diff, a list, one per line)
        #[arg(long)]
        changeset: Option<PathBuf>,
    },
    /// Put a layer in force, recording who did it (ADR-0030: a model proposes, a person commits)
    Ratify {
        #[arg(long)]
        ontology: PathBuf,
        /// Which layer, by name
        #[arg(long)]
        layer: String,
        /// The person accepting it. A ratification that names nobody is not one.
        #[arg(long, value_name = "NAME")]
        by: String,
    },
    /// Propose what a written exemption covers, as path globs (one typed question; nothing written)
    Scope {
        #[arg(long)]
        ontology: PathBuf,
        /// Which exemption, by position in the document (`0` is the first)
        #[arg(long, default_value_t = 0)]
        exemption: usize,
        #[arg(long)]
        cache: Option<PathBuf>,
        #[arg(long)]
        live: bool,
    },
}

#[derive(Subcommand)]
enum AuthorCmd {
    /// Loop a proposer against the engine until the pack reproduces the expectation
    Loop {
        /// Pack documents (JSON array)
        #[arg(long)]
        pack: PathBuf,
        /// Facts fixture (JSON array of Fact docs)
        #[arg(long)]
        facts: PathBuf,
        /// Expectation JSON {derived, pruned, ranking, rec, winner}
        #[arg(long)]
        expect: PathBuf,
        /// Shell command: reads the loop state on stdin, writes {"pack": [...]} on stdout
        #[arg(long)]
        proposer: String,
        /// Kill the proposer after this many seconds
        #[arg(long, default_value_t = 180)]
        proposer_timeout_secs: u64,
        #[arg(long, default_value = "case")]
        case: String,
        #[arg(long, default_value_t = 6)]
        max_attempts: usize,
        /// Write the accepted pack here
        #[arg(long)]
        out: Option<PathBuf>,
        #[arg(long, default_value = ".facty-author")]
        log_dir: PathBuf,
    },
}

#[derive(Subcommand)]
enum SensesCmd {
    /// Complexity and debt facts from pmat: a parser counted them, no model
    Pmat {
        /// Repository to analyze
        #[arg(long)]
        repo: PathBuf,
        /// Write the facts here (default: stdout)
        #[arg(long)]
        out: Option<PathBuf>,
        /// The analyzer binary (default: FACTY_PMAT_BIN, else `pmat` on PATH)
        #[arg(long)]
        bin: Option<PathBuf>,
    },
    /// Which deterministic sensors this binary can reach
    List,
}

#[derive(Subcommand)]
enum StoreCmd {
    /// Create a store repo (git init + .gitignore + initial commit)
    Init { dir: PathBuf },
}

#[derive(Subcommand)]
enum CaseCmd {
    /// Create a case branch + worktree from a verified signed bundle
    Create {
        id: String,
        #[arg(long)]
        bundle: PathBuf,
        #[arg(long, default_value = ".facty-store")]
        store: PathBuf,
    },
    /// List cases (branches under case/)
    List {
        #[arg(long, default_value = ".facty-store")]
        store: PathBuf,
    },
    /// Merge evidence facts into the case and commit
    AddFacts {
        id: String,
        #[arg(long)]
        facts: PathBuf,
        #[arg(long, default_value = ".facty-store")]
        store: PathBuf,
    },
    /// Run the engine on the case, commit the result, print the verdict
    Run {
        id: String,
        #[arg(long, default_value = "1")]
        phase: String,
        #[arg(long, default_value = ".facty-store")]
        store: PathBuf,
    },
    /// Print the committed verdict of a phase
    Verdict {
        id: String,
        #[arg(long, default_value = "1")]
        phase: String,
        #[arg(long, default_value = ".facty-store")]
        store: PathBuf,
    },
}

/// Commands the Rust port has not reached: they live in `./facty-legacy`
/// (the Python implementation) until their slice lands. Naming them beats a
/// bare "unrecognized subcommand" for the person who just installed this.
const LEGACY_COMMANDS: &[&str] = &[
    "assemble",
    "compile-rules",
    "explore",
    "extract",
    "feedback",
    "ingest",
    "init-db",
    "load-facts",
    "log",
    "metrics",
    "prove",
    "query",
    "research",
    "search",
    "sense",
    "serve",
    "turn",
    "verdict",
    "vm",
];

fn explain_unported(arg: &str) -> Option<String> {
    match arg {
        "gate-selftest" => Some("`selftest` is the Rust equivalent: facty selftest".into()),
        "gate-calibrate" => Some(
            "`calibrate-prs` is the Rust equivalent: facty calibrate-prs <owner/repo> --ontology <file>"
                .into(),
        ),
        other if LEGACY_COMMANDS.contains(&other) => Some(format!(
            "`{other}` is not ported to the Rust CLI yet; it lives in ./facty-legacy (Python) until its slice lands."
        )),
        _ => None,
    }
}

/// Verify a signed bundle, reporting every claim it makes rather than the first
/// one that fails: the claims are independent, and a stale content hash and a
/// bad signature break for different reasons.
fn verify_bundle(path: &Path) -> Result<()> {
    let trust = facty_bundle::inspect(path)?;
    for finding in &trust.findings {
        println!(
            "{} {} — {}",
            if finding.holds { "ok  " } else { "FAIL" },
            finding.statement,
            finding.detail
        );
    }

    let bundle = Bundle::load(path)?;
    println!(
        "OK {}@{} fingerprint {} ({} files hashed, {} of {} claims hold)",
        bundle.manifest.id,
        bundle.manifest.version,
        bundle.manifest.fingerprint,
        bundle.manifest.contents.len(),
        trust.findings.len() - trust.failures(),
        trust.findings.len()
    );
    Ok(())
}

/// Run one interview: an answer, one question for a harness, or a conversation.
///
/// Which of the three is a property of the invocation, not of the interview: the
/// chain answers the same question however it is conducted.
fn run_interview(
    kind: &str,
    next: bool,
    answer: &[String],
    guide: bool,
    repo_dir: &Path,
) -> Result<()> {
    let Some(kind) = interview::Kind::parse(kind) else {
        anyhow::bail!("no interview called `{kind}`; try `ost` or `ontology`");
    };
    if let [slot, value] = answer {
        // The tree's answers are operations, not slots: `--answer` writes the ontology
        // and names the operation for anything else, rather than refusing flatly.
        let said = match kind {
            interview::Kind::Ost => interview::writes_sentence(slot),
            interview::Kind::Ontology => {
                interview::answer_ontology(repo_dir, slot, value).map_err(|e| anyhow::anyhow!(e))?
            }
        };
        println!("{said}");
        if kind == interview::Kind::Ost {
            anyhow::bail!("no answer was written");
        }
        return Ok(());
    }
    // A person at a terminal gets the conversation; anything else gets one
    // question as JSON, which is what a harness reads.
    let talking = guide || std::io::stdin().is_terminal();
    let said = match (kind, next, talking) {
        (_, true, _) => interview::next_of(kind, repo_dir),
        (interview::Kind::Ost, false, _) => interview::run(repo_dir),
        (interview::Kind::Ontology, false, true) => interview::run_ontology(repo_dir),
        (interview::Kind::Ontology, false, false) => interview::next_of(kind, repo_dir),
    };
    println!("{}", said.map_err(|e| anyhow::anyhow!(e))?);
    Ok(())
}

fn main() -> Result<()> {
    // Before clap rejects the verb: say where the unported ones live.
    if let Some(arg) = std::env::args().nth(1)
        && let Some(advice) = explain_unported(&arg)
    {
        eprintln!("facty: {advice}");
        std::process::exit(2);
    }
    match Cli::parse().cmd {
        Cmd::Verify { bundle } => verify_bundle(&bundle),
        Cmd::Replay {
            bundle,
            facts,
            phase,
            case,
        } => {
            let bundle = Bundle::load(&bundle)?;
            let pack = Pack::from_docs(&bundle.docs).map_err(anyhow::Error::msg)?;
            let mut state = State::new();
            state.insert_facts(load_facts(&facts)?);
            let case = case.unwrap_or_else(|| bundle.manifest.id.clone());
            let result = run_phase(&pack, &mut state, &case, &phase);
            println!(
                "{}",
                serde_json::to_string_pretty(&result.verdict.to_doc())?
            );
            Ok(())
        }
        Cmd::Selftest { bundles } => selftest(&bundles),
        Cmd::Ontology { cmd } => cmd_ontology(cmd),
        Cmd::Author { cmd } => cmd_author(cmd),
        Cmd::GatePr {
            repo,
            number,
            ontology,
            cache,
            live,
            workdir,
            comment,
            label,
            merge,
            ignore_ci,
            ignore_checks,
            repo_dir,
            experiment,
        } => gate_pr(GatePrArgs {
            repo,
            number,
            ontology,
            cache,
            live,
            workdir,
            comment,
            label,
            merge,
            ignore_ci,
            ignore_checks,
            repo_dir,
            experiment,
        }),
        Cmd::Adopt {
            dir,
            remote,
            cache,
            live,
            limit,
            ratify,
        } => adopt(AdoptArgs {
            dir,
            remote,
            cache,
            live,
            limit,
            ratify,
        }),
        Cmd::Inbox { repo, all } => inbox(&repo, all),
        Cmd::Answer {
            repo,
            id,
            not_held,
            because,
            by,
        } => answer(&repo, &id, !not_held, &because, &by),
        Cmd::Decline {
            repo,
            id,
            because,
            by,
        } => decline(&repo, &id, &because, &by),
        Cmd::Index { repo, out, cache } => {
            // With a cache the second run of the same tree reads back what the first
            // one wrote; without one it is a pure function of the tree.
            let index = match cache {
                Some(dir) => {
                    let onto = Ontology::default();
                    facty_gate::index::hydrate(&repo, &onto, &facty_gate::index::Cache::new(dir))?
                }
                None => facty_gate::index::index_tree(&repo)?,
            };
            let facts = serde_json::to_string_pretty(&index.facts)?;
            match out {
                Some(path) => std::fs::write(&path, format!("{facts}\n"))?,
                None => println!("{facts}"),
            }
            // The census goes to stderr so a pipeline reading the facts on stdout is
            // not broken by the one line a person needs to see.
            eprintln!(
                "{} file(s), {} parsed, {} fact(s), {} unresolved import(s){}",
                index.census.files,
                index.census.parsed,
                index.facts.len(),
                index.census.unresolved_imports,
                match index.census.unread.is_empty() {
                    true => String::new(),
                    false => format!(
                        "; {} not read: {}",
                        index.census.unread.len(),
                        index
                            .census
                            .unread
                            .iter()
                            .take(3)
                            .map(|gap| format!("{} ({})", gap.path, gap.why))
                            .collect::<Vec<_>>()
                            .join(", ")
                    ),
                }
            );
            Ok(())
        }
        Cmd::CalibratePrs {
            repo,
            ontology,
            cache,
            live,
            limit,
            report,
        } => calibrate_prs(
            &repo,
            &ontology,
            cache.as_deref(),
            live,
            limit,
            report.as_deref(),
        ),
        Cmd::Mcp => {
            mcp::serve()?;
            Ok(())
        }
        Cmd::Senses { cmd } => cmd_senses(cmd),
        Cmd::Run {
            experiment,
            proposer,
            test,
            print_prompt,
            max_attempts,
            max_stalled,
            ontology,
            push,
            remote,
            open_pr,
            base,
            repo_dir,
        } => cmd_run(RunArgs {
            experiment,
            proposer,
            test,
            print_prompt,
            max_attempts,
            max_stalled,
            ontology,
            push,
            remote,
            open_pr,
            base,
            repo_dir,
        }),
        Cmd::Strategy { cmd, repo_dir } => cmd_strategy(cmd, &repo_dir),
        Cmd::Interview {
            kind,
            next,
            answer,
            guide,
            repo_dir,
        } => run_interview(&kind, next, &answer, guide, &repo_dir),
        Cmd::Ops { json } => {
            if json {
                println!("{}", serde_json::to_string_pretty(&ops::index())?);
            } else {
                println!("{}", ops::table());
            }
            Ok(())
        }
        Cmd::Why { case, phase, store } => {
            let body = ops::run(
                "why",
                &serde_json::json!({
                    "case": case,
                    "phase": phase,
                    "store": store.to_string_lossy(),
                }),
            )
            .map_err(|e| anyhow::anyhow!(e))?;
            print!("{body}");
            Ok(())
        }
        Cmd::Diagnose { case, phase, store } => {
            let body = ops::run(
                "diagnose",
                &serde_json::json!({
                    "case": case,
                    "phase": phase,
                    "store": store.to_string_lossy(),
                }),
            )
            .map_err(|e| anyhow::anyhow!(e))?;
            print!("{body}");
            Ok(())
        }
        Cmd::Hook => {
            // Fail open, always: an unreadable payload or a hook-side bug must
            // never block the agent. Nothing here may panic.
            use std::io::Read as _;
            let mut input = String::new();
            let _ = std::io::stdin().read_to_string(&mut input);
            let (code, response) = hook::run(&input);
            if response != serde_json::json!({}) {
                println!("{response}");
            }
            std::process::exit(code);
        }
        Cmd::Explain { decision } => {
            let text = std::fs::read_to_string(&decision)?;
            let decision: facty_gate::Decision = serde_json::from_str(&text)?;
            println!("{}", explain(&decision));
            Ok(())
        }
        Cmd::Keys { cmd } => {
            let dir = match &cmd {
                KeysCmd::Init { dir, .. } | KeysCmd::List { dir } => {
                    dir.clone().unwrap_or_else(facty_bundle::keys::keys_dir)
                }
            };
            match cmd {
                KeysCmd::Init { name, .. } => {
                    let fp = facty_bundle::keys::init_key(&name, &dir)?;
                    println!("new key {fp}  (label: {name})");
                    println!(
                        "  private: {}  (never commit this)",
                        dir.join(format!("{fp}.key")).display()
                    );
                    println!("  public:  {}", dir.join(format!("{fp}.pub")).display());
                }
                KeysCmd::List { .. } => {
                    let keys = facty_bundle::keys::list(&dir)?;
                    if keys.is_empty() {
                        println!("no keys in {} — run `facty keys init`", dir.display());
                    }
                    for (fp, label) in keys {
                        let has_private = dir.join(format!("{fp}.key")).exists();
                        println!(
                            "{fp}  {label:<12} private={}",
                            if has_private { "yes" } else { "no" }
                        );
                    }
                }
            }
            Ok(())
        }
        Cmd::Bundle { cmd } => {
            match cmd {
                BundleCmd::Seed { bundle, to } => bundle_seed(&bundle, to)?,
                BundleCmd::Sign { bundle, key, dir } => {
                    let dir = dir.unwrap_or_else(facty_bundle::keys::keys_dir);
                    let key = facty_bundle::keys::load_private(key.as_deref(), &dir)?;
                    Bundle::sign(&bundle, &key)?;
                    let manifest = std::fs::read_to_string(bundle.join("manifest.json"))?;
                    let manifest: serde_json::Value = serde_json::from_str(&manifest)?;
                    println!(
                        "signed {}@{} with key {} → {}",
                        manifest["id"].as_str().unwrap_or(""),
                        manifest["version"].as_str().unwrap_or(""),
                        key.fingerprint,
                        bundle.join("bundle.sig").display()
                    );
                }
                BundleCmd::Verify { bundle } => {
                    let loaded = Bundle::load(&bundle)?;
                    println!(
                        "OK {}@{} — signature valid, key {}, {} content files verified",
                        loaded.manifest.id,
                        loaded.manifest.version,
                        loaded.manifest.fingerprint,
                        loaded.manifest.contents.len()
                    );
                }
            }
            Ok(())
        }
        Cmd::Cases { bundles } => {
            cases(&bundles)?;
            Ok(())
        }
        Cmd::RenderReview { verdict } => {
            // A verdict file that cannot be read is a caller error (exit 2),
            // not a crash: the CI step shows the reason and stops.
            let parsed = std::fs::read_to_string(&verdict)
                .map_err(|e| e.to_string())
                .and_then(|text| {
                    serde_json::from_str::<facty_gate::Decision>(&text).map_err(|e| e.to_string())
                });
            match parsed {
                Ok(decision) => {
                    println!("{}", render_review(&decision, None));
                    Ok(())
                }
                Err(e) => {
                    eprintln!("error: could not read verdict JSON: {e}");
                    std::process::exit(2);
                }
            }
        }
        Cmd::Calibrate { cases, ontology } => {
            let onto = Ontology::load(&ontology)?;
            calibrate(&cases, &onto)?;
            Ok(())
        }
        Cmd::Gate {
            case,
            ontology,
            cache,
            mechanical_only,
            print_prompts,
            live,
            repo_dir,
            history,
            inbox,
        } => gate(GateArgs {
            case,
            ontology,
            cache,
            mechanical_only,
            print_prompts,
            live,
            repo_dir,
            history,
            inbox,
        }),
        Cmd::Store { cmd } => cmd_store(cmd),
        Cmd::Case { cmd } => cmd_case(cmd),
        Cmd::Target { cmd } => cmd_target(cmd),
    }
}

// ── the acceptance contract, mirrored from src/facty/cli.py SELFTEST_CASES ──

struct Expect {
    derived: &'static [&'static str],
    pruned: &'static [&'static str],
    ranking: &'static [(&'static str, f64)],
    rec: Option<&'static str>,
}

struct Expect2 {
    winner: &'static str,
    score: f64,
}

struct Case {
    name: &'static str,
    dir: &'static str,
    p1_facts: &'static str,
    p2_facts: Option<&'static str>,
    p1: Expect,
    p2: Option<Expect2>,
}

const CASES: &[Case] = &[
    Case {
        name: "attribution-silver-blaze",
        dir: "attribution-silver-blaze",
        p1_facts: "fixtures/facts.json",
        p2_facts: Some("fixtures/facts-ledger.json"),
        p1: Expect {
            derived: &["d1", "d2", "d3"],
            pruned: &["H1", "H4"],
            ranking: &[("H2", 0.740), ("H3", 0.235)],
            rec: Some("q1"),
        },
        p2: Some(Expect2 {
            winner: "H3",
            score: 0.735,
        }),
    },
    Case {
        name: "adjudication-phantom-invoice",
        dir: "adjudication-phantom-invoice",
        p1_facts: "fixtures/facts.json",
        p2_facts: Some("fixtures/facts-trail.json"),
        p1: Expect {
            derived: &["d1", "d2", "d3", "d4"],
            pruned: &["H3", "H4"],
            ranking: &[("H2", 0.725), ("H1", 0.535)],
            rec: Some("q1"),
        },
        p2: Some(Expect2 {
            winner: "H1",
            score: 0.935,
        }),
    },
    Case {
        name: "causation-three-am-outage",
        dir: "causation-three-am-outage",
        p1_facts: "fixtures/facts.json",
        p2_facts: Some("fixtures/facts-postmortem.json"),
        p1: Expect {
            derived: &["d1", "d2", "d3"],
            pruned: &["H2", "H4"],
            ranking: &[("H1", 0.535), ("H3", 0.430)],
            rec: Some("q1"),
        },
        p2: Some(Expect2 {
            winner: "H3",
            score: 0.830,
        }),
    },
    Case {
        name: "insurance-claim-fraud",
        dir: "insurance-claim-fraud",
        p1_facts: "fixtures/facts-staged.json",
        p2_facts: None,
        p1: Expect {
            derived: &["d1", "d2", "d2b", "d3", "d4"],
            pruned: &["H4"],
            ranking: &[("H2", 0.630), ("H1", 0.625), ("H3", 0.620)],
            rec: None,
        },
        p2: None,
    },
    Case {
        name: "assembly-unpaid-invoice",
        dir: "small-business-contract-claim",
        p1_facts: "fixtures/facts-initial.json",
        p2_facts: None,
        p1: Expect {
            derived: &["d1", "d2", "d3", "d4"],
            pruned: &["H2", "H3"],
            ranking: &[("H1", 0.750)],
            rec: Some("q-written-complaint"),
        },
        p2: None,
    },
    Case {
        name: "verification-nobid-contracts",
        dir: "public-corruption-dossier",
        p1_facts: "fixtures/facts-initial.json",
        p2_facts: None,
        p1: Expect {
            derived: &["d1", "d2", "d3", "d4", "d5", "d6"],
            pruned: &["H2", "H3"],
            ranking: &[("H1", 0.950)],
            rec: Some("q-emergency-declaration"),
        },
        p2: None,
    },
    Case {
        name: "adjudication-epli-denial",
        dir: "epli-coverage-demand",
        p1_facts: "fixtures/facts-initial.json",
        p2_facts: None,
        p1: Expect {
            derived: &["d1", "d2", "d3", "d4"],
            pruned: &["H2", "H3"],
            ranking: &[("H1", 0.950)],
            rec: Some("q-insurer-notice-date"),
        },
        p2: None,
    },
];

fn read_json<T: for<'de> serde::Deserialize<'de>>(path: &Path) -> Result<T> {
    let text = std::fs::read_to_string(path)?;
    Ok(serde_json::from_str(&text)?)
}

/// Load a signed pack's ontology into a checkout.
///
/// Loading verifies the signature, the hashes and the key, so a checkout cannot
/// end up judging with an ontology nobody signed. Extracted from the dispatcher
/// because the error paths alone were a complexity violation, which is the
/// ratchet doing its job.
fn bundle_seed(bundle: &Path, to: Option<PathBuf>) -> Result<()> {
    let loaded = Bundle::load(bundle).map_err(|e| anyhow::anyhow!("{}: {e}", bundle.display()))?;
    let doc = loaded
        .docs
        .iter()
        .find(|doc| doc["@type"] == "Ontology")
        .ok_or_else(|| {
            anyhow::anyhow!(
                "{} carries no ontology document; it has {}. A case pack is replayed with `facty selftest`, not seeded.",
                bundle.display(),
                loaded
                    .docs
                    .iter()
                    .filter_map(|doc| doc["@type"].as_str())
                    .collect::<Vec<_>>()
                    .join(", ")
            )
        })?;
    let onto: Ontology = serde_json::from_value(doc.clone())
        .map_err(|e| anyhow::anyhow!("the ontology does not parse: {e}"))?;
    let target = to.unwrap_or_else(|| PathBuf::from(".facty/ontology.json"));
    if let Some(parent) = target.parent() {
        std::fs::create_dir_all(parent)?;
    }
    std::fs::write(&target, format!("{}\n", serde_json::to_string_pretty(doc)?))?;
    println!(
        "seeded {} from {}@{} — source {}, tests {} ({})",
        target.display(),
        loaded.manifest.id,
        loaded.manifest.version,
        onto.source.path_pattern,
        onto.tests.path_pattern,
        onto.tests.framework
    );
    Ok(())
}

fn selftest(root: &Path) -> Result<()> {
    let mut failures = 0;
    for case in CASES {
        match run_case(root, case) {
            Ok(()) => println!("PASS {}", case.name),
            Err(error) => {
                failures += 1;
                println!("FAIL {}: {error}", case.name);
            }
        }
    }
    if failures > 0 {
        anyhow::bail!("SELFTEST FAIL — {failures} case(s) did not replay");
    }
    println!(
        "SELFTEST PASS — every signed bundle replays to its expected verdict, deterministically"
    );
    Ok(())
}

fn run_case(root: &Path, case: &Case) -> Result<()> {
    let dir = root.join(case.dir);
    let bundle = Bundle::load(&dir).with_context(|| format!("load {}", dir.display()))?;
    let pack = Pack::from_docs(&bundle.docs).map_err(anyhow::Error::msg)?;
    let mut state = State::new();
    state.insert_facts(load_facts(&dir.join(case.p1_facts))?);

    let mut problems: Vec<String> = Vec::new();
    let p1 = run_phase(&pack, &mut state, case.name, "1");

    let derived: BTreeSet<&str> = p1.derived.iter().map(String::as_str).collect();
    let expected: BTreeSet<&str> = case.p1.derived.iter().copied().collect();
    if !expected.is_subset(&derived) {
        problems.push(format!("p1 derived {:?}", p1.derived));
    }

    let pruned: BTreeSet<&str> = p1
        .ranking
        .iter()
        .filter(|r| r.status == "pruned")
        .map(|r| r.hypothesis.as_str())
        .collect();
    let expected_pruned: BTreeSet<&str> = case.p1.pruned.iter().copied().collect();
    if pruned != expected_pruned {
        problems.push(format!("p1 pruned {pruned:?}"));
    }

    let scores: BTreeMap<&str, f64> = p1
        .ranking
        .iter()
        .map(|r| (r.hypothesis.as_str(), r.score))
        .collect();
    for (hypothesis, want) in case.p1.ranking {
        match scores.get(hypothesis) {
            Some(got) if (got - want).abs() < 0.001 => {}
            other => problems.push(format!("p1 score {hypothesis}: {other:?} != {want}")),
        }
    }
    for pair in case.p1.ranking.windows(2) {
        let first = scores.get(pair[0].0).copied().unwrap_or(0.0);
        let second = scores.get(pair[1].0).copied().unwrap_or(0.0);
        if first <= second {
            problems.push(format!(
                "p1 ranking not descending: {} ({first}) <= {} ({second})",
                pair[0].0, pair[1].0
            ));
        }
    }
    if p1.recommended.as_deref() != case.p1.rec {
        problems.push(format!("p1 rec {:?}", p1.recommended));
    }

    match &case.p2 {
        Some(expect2) => {
            state.insert_facts(load_facts(&dir.join(case.p2_facts.unwrap()))?);
            let p2 = run_phase(&pack, &mut state, case.name, "2");
            if p2.winner.as_deref() != Some(expect2.winner) {
                problems.push(format!("p2 winner {:?}", p2.winner));
            }
            let score = p2
                .ranking
                .iter()
                .find(|r| r.hypothesis == expect2.winner)
                .map(|r| r.score)
                .unwrap_or(f64::NAN);
            if (score - expect2.score).abs() >= 0.001 {
                problems.push(format!("p2 score {score} != {}", expect2.score));
            }
            let replay = run_phase(&pack, &mut state, case.name, "2b");
            let a = serde_json::to_string(&p2.verdict.to_doc())?;
            let b = serde_json::to_string(&replay.verdict.to_doc())?
                .replace("-2b", "-2")
                .replace("\"2b\"", "\"2\"");
            if a != b {
                problems.push("verdict not deterministic on replay".into());
            }
        }
        None => {
            let replay = run_phase(&pack, &mut state, case.name, "1b");
            let a = serde_json::to_string(&p1.verdict.to_doc())?;
            let b = serde_json::to_string(&replay.verdict.to_doc())?
                .replace("-1b", "-1")
                .replace("\"1b\"", "\"1\"");
            if a != b {
                problems.push("verdict not deterministic on replay".into());
            }
        }
    }

    if problems.is_empty() {
        Ok(())
    } else {
        anyhow::bail!("{}", problems.join("; "))
    }
}

/// The arguments of `facty gate-pr`, kept in a struct because twelve fields
/// with five booleans cannot be passed positionally without inviting a swap.
struct GatePrArgs {
    repo: String,
    number: u64,
    ontology: PathBuf,
    cache: Option<PathBuf>,
    live: bool,
    workdir: Option<PathBuf>,
    comment: bool,
    label: bool,
    merge: bool,
    ignore_ci: bool,
    ignore_checks: Vec<String>,
    repo_dir: Option<PathBuf>,
    experiment: Option<String>,
}

fn gate_pr(args: GatePrArgs) -> Result<()> {
    let GatePrArgs {
        repo,
        number,
        ontology,
        cache,
        live,
        workdir,
        comment,
        label,
        merge,
        ignore_ci,
        ignore_checks,
        repo_dir,
        experiment,
    } = args;

    let onto = Ontology::load(&ontology)?;
    let forge = facty_forge::Forge::from_env();

    let pr = forge.pull(&repo, number)?;
    if !pr.is_open() {
        anyhow::bail!("{repo}#{number} is {} — nothing to gate", pr.state);
    }
    let diff = forge.diff(&repo, number)?;
    let dir = workdir.unwrap_or_else(|| {
        std::env::temp_dir().join(format!("facty-gate-pr-{}-{number}", repo.replace('/', "-")))
    });
    std::fs::create_dir_all(dir.join("evidence"))?;
    std::fs::write(dir.join("evidence/title.txt"), format!("{}\n", pr.title))?;
    std::fs::write(
        dir.join("evidence/body.md"),
        pr.body.clone().unwrap_or_default(),
    )?;
    std::fs::write(dir.join("evidence/diff.patch"), &diff)?;

    let sensed = cache.map(|dir| {
        let mut cache = SenseCache::new(&dir);
        cache.live = live;
        cache.op = "gate_pr".into();
        cache
    });
    let mut decision = decide(&dir, &onto, sensed.as_ref(), &[])?;
    // The order is derived against the changeset, not the forge; naming the pull
    // request is what makes an element idempotent for it.
    facty_gate::judgment::bind_target(&mut decision, &format!("{repo}#{number}"));
    let decision_json = serde_json::to_string_pretty(&decision)?;
    std::fs::write(dir.join("decision.json"), format!("{decision_json}\n"))?;

    // The decision is a document, not console output. The workdir above is
    // scratch and the operating system clears it whenever it likes, so a
    // verdict that lived only there was one nobody could review twice. Keep a
    // record in the target checkout, where the dashboard reads it.
    // A pull request is judged more than once — the merge decision re-gates it —
    // and a later call that names no slice must not erase the slice the first
    // one named. Attribution is a fact about the change, not about the invocation.
    let store_root_for_record = repo_dir.clone().unwrap_or_else(|| PathBuf::from("."));
    let experiment = attributed(
        &facty_store::review::ReviewStore::open(&store_root_for_record),
        &repo,
        number,
        experiment,
    );
    let reviewed = facty_store::review::ReviewRecord {
        repo: repo.clone(),
        number,
        head: pr.head.as_ref().map(|h| h.sha.clone()),
        experiment,
        at: jiff::Timestamp::now().to_string(),
        decision: decision.clone(),
    };
    let record = facty_store::review::ReviewStore::open(&store_root_for_record)
        .save(&reviewed, Some(&diff))?;
    eprintln!("recorded {}", record.display());

    println!("{}", render_review(&decision, Some(&record)));

    if comment || label {
        // What follows from the verdict is in `decision.order`; what this run was
        // asked to do about it is the two flags. The executor checks the licence, the
        // key and the log, so a second run over the same head reports `skipped`
        // rather than posting again.
        let body = render_review(&decision, Some(&record));
        let records = act::carry_out(
            act::Carry {
                order: &decision.order,
                held: &facty_gate::judgment::licences(),
                asked: act::Asked { comment, label },
                body: &body,
                at: &jiff::Timestamp::now().to_string(),
                verdict: &decision.verdict,
            },
            &forge,
            &record,
        );
        let said = act::render(&records);
        if !said.is_empty() {
            eprintln!("{said}");
        }
        if let Some(unperformed) = records.iter().find(|record| {
            matches!(
                record.outcome,
                facty_gate::order::Outcome::Failed | facty_gate::order::Outcome::Blocked
            )
        }) {
            // A blocked element is a licence the order does not hold, and a failed
            // one is the forge's answer. Either way the run did not do what it said,
            // so it exits non-zero rather than claiming success.
            anyhow::bail!("the order could not be carried out: {}", unperformed.detail);
        }
    }
    if merge {
        merge_pr(MergeRequest {
            repo: &repo,
            number,
            pr: &pr,
            forge: &forge,
            decision: &decision,
            record: &record,
            ignore_ci,
            ignore_checks: &ignore_checks,
            repo_dir: repo_dir.as_deref(),
        })?;
    }
    Ok(())
}

fn cmd_target(cmd: TargetCmd) -> Result<()> {
    match cmd {
        TargetCmd::Worktree {
            repo,
            name,
            rev,
            branch,
        } => {
            let target = TargetRepo::open(&repo)?;
            let path = match branch {
                Some(branch) => target.worktree_branch(&name, &branch)?,
                None => target.worktree_detached(&name, &rev)?,
            };
            println!("{}", path.display());
            Ok(())
        }
        TargetCmd::Changed { repo, base, head } => {
            let target = TargetRepo::open(&repo)?;
            let changes = target.changed(&base, &head)?;
            let json: Vec<serde_json::Value> = changes
                .iter()
                .map(|c| serde_json::json!({"status": c.status, "path": c.path}))
                .collect();
            println!("{}", serde_json::to_string_pretty(&json)?);
            Ok(())
        }
        TargetCmd::Branch { repo, name, rev } => {
            let target = TargetRepo::open(&repo)?;
            target.branch_from(&name, &rev)?;
            println!("branch {name} at {rev}");
            Ok(())
        }
        TargetCmd::Merge {
            repo,
            branch,
            no_ff,
        } => {
            let target = TargetRepo::open(&repo)?;
            target.merge(&branch, no_ff)?;
            println!("merged {branch}");
            Ok(())
        }
    }
}

fn cmd_case(cmd: CaseCmd) -> Result<()> {
    match cmd {
        CaseCmd::Create { id, bundle, store } => {
            let bundle = Bundle::load(&bundle)?;
            let store = Store::open(&store)?;
            let path = store.create_case(&id, &bundle)?;
            println!("created case {id} at {}", path.display());
            Ok(())
        }
        CaseCmd::List { store } => {
            let store = Store::open(&store)?;
            for id in store.list_cases()? {
                println!("{id}");
            }
            Ok(())
        }
        CaseCmd::AddFacts { id, facts, store } => {
            let store = Store::open(&store)?;
            let added = store.add_facts(&id, load_facts(&facts)?)?;
            println!("added {added} fact(s) to {id}");
            Ok(())
        }
        CaseCmd::Run { id, phase, store } => {
            let store = Store::open(&store)?;
            let files = store.read_case(&id)?;
            let mut state = files.state();
            let result = run_phase(&files.pack, &mut state, &id, &phase);
            let verdict = result.verdict.to_doc();
            match store.write_run(&id, &phase, &state, &verdict)? {
                facty_store::WriteOutcome::Committed => {}
                facty_store::WriteOutcome::Unchanged => eprintln!("replay: no changes"),
            }
            println!("{}", serde_json::to_string_pretty(&verdict)?);
            Ok(())
        }
        CaseCmd::Verdict { id, phase, store } => {
            let store = Store::open(&store)?;
            let verdict = store.read_verdict(&id, &phase)?;
            println!("{}", serde_json::to_string_pretty(&verdict)?);
            Ok(())
        }
    }
}

fn cmd_store(cmd: StoreCmd) -> Result<()> {
    match cmd {
        StoreCmd::Init { dir } => {
            let store = Store::init(&dir)?;
            println!("store initialized at {}", store.root().display());
            Ok(())
        }
    }
}

fn cmd_senses(cmd: SensesCmd) -> Result<()> {
    match cmd {
        SensesCmd::List => {
            let body =
                ops::run("senses_list", &serde_json::json!({})).map_err(|e| anyhow::anyhow!(e))?;
            println!("{body}");
            Ok(())
        }
        SensesCmd::Pmat { repo, out, bin } => {
            let mut args = serde_json::json!({"repo": repo.to_string_lossy()});
            if let Some(bin) = &bin {
                args["bin"] = serde_json::json!(bin.to_string_lossy());
            }
            let body = ops::run("senses_pmat", &args).map_err(|e| anyhow::anyhow!(e))?;
            match &out {
                Some(path) => std::fs::write(path, format!("{body}\n"))
                    .with_context(|| format!("write {}", path.display()))?,
                None => println!("{body}"),
            }
            let facts: Vec<serde_json::Value> = serde_json::from_str(&body).unwrap_or_default();
            let census = facts
                .iter()
                .filter(|f| f.get("type").and_then(|t| t.as_str()) == Some("sensor-census"))
                .count();
            eprintln!(
                "{} fact(s) ({} census) over {}",
                facts.len(),
                census,
                repo.display()
            );
            Ok(())
        }
    }
}

fn cmd_author(cmd: AuthorCmd) -> Result<()> {
    match cmd {
        AuthorCmd::Loop {
            pack,
            facts,
            expect,
            proposer,
            proposer_timeout_secs,
            case,
            max_attempts,
            out,
            log_dir,
        } => {
            let pack_docs: Vec<serde_json::Value> = read_json(&pack)?;
            let facts_docs: Vec<serde_json::Value> = read_json(&facts)?;
            let expectation: Expectation = read_json(&expect)?;
            let config = LoopConfig {
                case,
                max_attempts,
                max_stalled: facty_author::DEFAULT_MAX_STALLED,
                log_dir,
            };
            let mut proposer = CommandProposer {
                command: proposer,
                timeout_secs: proposer_timeout_secs,
            };
            let outcome = run_loop(pack_docs, facts_docs, &expectation, &config, &mut proposer)?;
            println!(
                "accepted after {} attempt(s): {} document(s)",
                outcome.attempts,
                outcome.pack.len()
            );
            if let Some(out) = out {
                std::fs::write(&out, serde_json::to_string_pretty(&outcome.pack)?)?;
                println!("wrote {}", out.display());
            }
            Ok(())
        }
    }
}

fn cmd_ontology(cmd: OntologyCmd) -> Result<()> {
    match cmd {
        OntologyCmd::Ratify {
            ontology,
            layer,
            by,
        } => {
            let text = std::fs::read_to_string(&ontology)?;
            let mut document: serde_json::Value = serde_json::from_str(&text)?;
            let layers = document["layers"].as_array_mut().ok_or_else(|| {
                anyhow::anyhow!("{} carries no layers to ratify", ontology.display())
            })?;
            let found = layers
                .iter_mut()
                .find(|candidate| candidate["name"].as_str() == Some(layer.as_str()));
            match found {
                None => {
                    let names: Vec<&str> = layers
                        .iter()
                        .filter_map(|candidate| candidate["name"].as_str())
                        .collect();
                    anyhow::bail!(
                        "no layer called `{layer}` in {}; it holds {}",
                        ontology.display(),
                        match names.is_empty() {
                            true => "none".to_string(),
                            false => names.join(", "),
                        }
                    );
                }
                Some(entry) => {
                    let before = entry["status"].as_str().unwrap_or("ratified").to_string();
                    entry["status"] = serde_json::json!("ratified");
                    entry["provenance"]["by"] = serde_json::json!(by);
                    // Validate before writing: a ratification that produces a document
                    // `problems()` rejects is a change to refuse, not to commit.
                    let candidate: Ontology = serde_json::from_value(document.clone())?;
                    let problems = candidate.problems();
                    if !problems.is_empty() {
                        anyhow::bail!(
                            "ratifying `{layer}` would leave the document with {} problem(s): {}",
                            problems.len(),
                            problems
                                .iter()
                                .map(|issue| format!("{}: {}", issue.field, issue.detail))
                                .collect::<Vec<_>>()
                                .join("; ")
                        );
                    }
                    std::fs::write(
                        &ontology,
                        format!("{}\n", serde_json::to_string_pretty(&document)?),
                    )?;
                    println!(
                        "ratified `{layer}` — {before} → ratified, by {by}; {}",
                        ontology.display()
                    );
                    // The resolved view is what the gate now judges with, so say how
                    // many layers that is rather than leaving it to be discovered.
                    let committed = candidate
                        .layers
                        .iter()
                        .filter(|entry| entry.status == facty_gate::Status::Ratified)
                        .count();
                    println!(
                        "{} layer(s) in force; a proposed layer is reported and never used",
                        committed
                    );
                }
            }
            Ok(())
        }
        OntologyCmd::Extend {
            repo,
            ontology,
            changeset,
        } => extend_ontology(&repo, &ontology, changeset),
        OntologyCmd::Induce { repo, out } => {
            let ontology = induce_ontology(&repo)?;
            let text = serde_json::to_string_pretty(&ontology)?;
            match out {
                Some(path) => {
                    std::fs::write(&path, text + "\n")?;
                    println!("wrote {}", path.display());
                }
                None => println!("{text}"),
            }
            Ok(())
        }
        OntologyCmd::Observe { repo, out } => {
            let observation = observe(&repo)?;
            let text = serde_json::to_string_pretty(&observation)?;
            match out {
                Some(path) => {
                    std::fs::write(&path, text + "\n")?;
                    println!("wrote {}", path.display());
                }
                None => println!("{text}"),
            }
            Ok(())
        }
        OntologyCmd::Scope {
            ontology,
            exemption,
            cache,
            live,
        } => {
            let onto = Ontology::load(&ontology)?;
            let claim = onto.exemptions.get(exemption).ok_or_else(|| {
                anyhow::anyhow!(
                    "{} holds {} exemption(s); there is no {exemption}",
                    ontology.display(),
                    onto.exemptions.len()
                )
            })?;
            let dir = cache.unwrap_or_else(|| PathBuf::from(".facty/claims"));
            let mut sense = SenseCache::new(&dir);
            sense.live = live;
            sense.op = "ontology_scope".into();
            let scope =
                facty_gate::scope::propose_scope(&sense, &onto, &claim.claim, &claim.source)
                    .map_err(|error| match error {
                        facty_gate::GateError::Unpinned(_) => anyhow::anyhow!(
                            "this question is not pinned in {} yet; pass --live to pay for it once, then it replays",
                            dir.display()
                        ),
                        other => anyhow::anyhow!(other),
                    })?;
            println!("{}", serde_json::to_string_pretty(&scope)?);
            println!(
                "nothing written: add those paths to exemption {exemption} in {} yourself",
                ontology.display()
            );
            Ok(())
        }
        OntologyCmd::Drift {
            repo,
            ontology,
            out,
        } => {
            let onto = Ontology::load(&ontology)?;
            let report = drift(&onto, &repo)?;
            let text = serde_json::to_string_pretty(&report)?;
            match out {
                Some(path) => {
                    std::fs::write(&path, text + "\n")?;
                    println!("wrote {}", path.display());
                }
                None => println!("{text}"),
            }
            Ok(())
        }
    }
}

/// The arguments of `Gate`, kept in a struct so no call site can
/// transpose two of its fields.
struct GateArgs {
    case: PathBuf,
    ontology: PathBuf,
    cache: Option<PathBuf>,
    mechanical_only: bool,
    print_prompts: bool,
    live: bool,
    repo_dir: Option<PathBuf>,
    history: Option<PathBuf>,
    inbox: Option<PathBuf>,
}

/// The index, when a checkout is available.
///
/// No checkout is no index, and the rules say nothing rather than concluding from an
/// absence nobody measured. A tree that will not walk is the same: the gate still has
/// the patch, and a missing index is not a finding.
fn index_facts(repo_dir: Option<&Path>, onto: &Ontology) -> Vec<facty_model::Fact> {
    let Some(dir) = repo_dir else {
        return Vec::new();
    };
    // Keyed by the tree and the view, so a changed byte or a changed convention is a
    // different index and a repeat is free. A cache that cannot be written is a
    // rebuild, not an error.
    let cache = facty_gate::index::Cache::new(dir.join(".facty/index"));
    match facty_gate::index::hydrate(dir, onto, &cache)
        .or_else(|_| facty_gate::index::index_tree(dir))
    {
        Ok(index) => index.with_census(),
        Err(error) => {
            eprintln!("not indexed: {error}");
            Vec::new()
        }
    }
}

/// What is waiting on a person: the inbox, in the words a person reads.
fn inbox(repo: &Path, all: bool) -> Result<()> {
    let store = facty_store::questions::QuestionStore::open(repo);
    let shown: Vec<_> = store
        .list()?
        .into_iter()
        .filter(|question| all || question.wants_a_person())
        .collect();
    if shown.is_empty() {
        println!(
            "Nothing is waiting on a person{}. The gate raises a question only for a claim it could not read.",
            match all {
                true => "",
                false => " — pass --all to see the ones already settled",
            }
        );
        return Ok(());
    }
    for question in shown {
        println!(
            "{} [{}] {}",
            question.id,
            question.status.name(),
            question.sentence()
        );
        if let Some(answer) = &question.answer {
            let held = match answer.held {
                true => "the claim holds",
                false => "the claim does not hold",
            };
            println!(
                "    answered by {}: {}",
                answer.by,
                match answer.because.is_empty() {
                    true => held.to_string(),
                    false => answer.because.clone(),
                }
            );
        }
        if !question.declined_because.is_empty() {
            println!("    declined: {}", question.declined_because);
        }
    }
    Ok(())
}

/// Answer a question. The answer is evidence the next run reads, and it names who gave it.
fn answer(repo: &Path, id: &str, held: bool, because: &str, by: &str) -> Result<()> {
    let store = facty_store::questions::QuestionStore::open(repo);
    let question = store.answered(id, held, because, by, &jiff::Timestamp::now().to_string())?;
    println!(
        "answered {}: {} — {}. The next gate run reads this as evidence.",
        question.id,
        match held {
            true => "the claim holds",
            false => "the claim does not hold",
        },
        because
    );
    Ok(())
}

/// Decline a question: it stays on the page as declined, and settles nothing.
fn decline(repo: &Path, id: &str, because: &str, by: &str) -> Result<()> {
    let store = facty_store::questions::QuestionStore::open(repo);
    let question = store.declined(
        id,
        &format!("{because} ({by})"),
        &jiff::Timestamp::now().to_string(),
    )?;
    println!(
        "declined {}: {}. It stays on the page as declined, and settles nothing.",
        question.id, because
    );
    Ok(())
}

/// The merge path, as a function: one verb, one licence, and the forge's own gates.
struct MergeRequest<'a> {
    repo: &'a str,
    number: u64,
    pr: &'a facty_forge::PullRequest,
    forge: &'a facty_forge::Forge,
    decision: &'a facty_gate::Decision,
    record: &'a Path,
    ignore_ci: bool,
    ignore_checks: &'a [String],
    repo_dir: Option<&'a Path>,
}

fn merge_pr(request: MergeRequest<'_>) -> Result<()> {
    let MergeRequest {
        repo,
        number,
        pr,
        forge,
        decision,
        record,
        ignore_ci,
        ignore_checks,
        repo_dir,
    } = request;
    // A merge is irreversible, so only a policy may license one (ADR-0036 §7). No
    // policy file is no licence — the opposite of the flag this replaced, which was
    // on unless a repository opted out.
    let policy = repo_dir.and_then(facty_forge::auto_merge_policy);
    let Some(policy) = policy else {
        eprintln!(
            "refused: no auto-merge policy licenses this repository. Write \
                 .facty/auto-merge.json as {{\"enabled\": true, \"by\": \"<you>\"}} to opt in."
        );
        std::process::exit(2);
    };
    // facty is a layer on top of the repository's own checks, not a replacement: a
    // red or unfinished CI means no merge, whatever the verdict says.
    if !ignore_ci && let Some(head) = pr.head.clone() {
        match forge.checks(repo, &head.sha) {
            Ok(ci) => {
                let ci = facty_forge::CiState {
                    failing: ci
                        .failing
                        .into_iter()
                        .filter(|n| !ignore_checks.contains(n))
                        .collect(),
                    pending: ci
                        .pending
                        .into_iter()
                        .filter(|n| !ignore_checks.contains(n))
                        .collect(),
                };
                if let Some(reason) = ci.refusal() {
                    eprintln!("refused: {reason}");
                    std::process::exit(2);
                }
            }
            Err(e) => {
                eprintln!("refused: could not read the repository's checks: {e}");
                std::process::exit(2);
            }
        }
    }
    // The policy layer adds the element; the pack never does. The executor then
    // checks the licence against the verb before anything is performed, and its record
    // says which layer allowed it.
    let target = format!("{repo}#{number}");
    let mut piece = facty_gate::Decision {
        order: vec![facty_gate::judgment::OrderElement {
            verb: "merge".into(),
            reason: format!(
                "the policy in force ({}) licenses a merge, and no claim fired",
                policy.licence
            ),
            licence: policy.licence.clone(),
            ..Default::default()
        }],
        ..Default::default()
    };
    facty_gate::judgment::bind_target(&mut piece, &target);
    let held: Vec<String> = facty_gate::judgment::licences()
        .into_iter()
        .chain(std::iter::once(policy.licence.clone()))
        .collect();
    let body = render_review(decision, Some(record));
    let records = act::carry_out(
        act::Carry {
            order: &piece.order,
            held: &held,
            asked: act::Asked::default(),
            body: &body,
            at: &jiff::Timestamp::now().to_string(),
            verdict: &decision.verdict,
        },
        forge,
        record,
    );
    let said = act::render(&records);
    if !said.is_empty() {
        eprintln!("{said}");
    }
    if let Some(unperformed) = records.iter().find(|record| {
        matches!(
            record.outcome,
            facty_gate::order::Outcome::Failed | facty_gate::order::Outcome::Blocked
        )
    }) {
        eprintln!("refused: {}, acting for {}", unperformed.detail, policy.by);
        std::process::exit(2);
    }
    Ok(())
}

/// Calibrate the gate on a repository's merged history, and publish the numbers.
fn calibrate_prs(
    repo: &str,
    ontology: &Path,
    cache: Option<&Path>,
    live: bool,
    limit: u64,
    report: Option<&Path>,
) -> Result<()> {
    let onto = Ontology::load(ontology)?;
    let forge = facty_forge::Forge::from_env();
    let cal = calibrate::calibrate_repo(&forge, repo, &onto, cache, live, limit)?;
    println!("{}", calibrate::render(&cal));
    if let Some(path) = report {
        std::fs::write(path, calibrate::report(&cal, None))?;
        eprintln!("report: {}", path.display());
    }
    if !cal.is_clean() {
        std::process::exit(2);
    }
    Ok(())
}

fn gate(args: GateArgs) -> Result<()> {
    let GateArgs {
        case,
        ontology,
        cache,
        mechanical_only,
        print_prompts,
        live,
        repo_dir,
        history,
        inbox,
    } = args;

    let onto = Ontology::load(&ontology)?;
    if print_prompts {
        let diff = std::fs::read_to_string(case.join("evidence/diff.patch"))?;
        let paths = facty_gate::diff_paths(&diff);
        let src: Vec<String> = paths
            .iter()
            .filter(|p| onto.source.touches(std::slice::from_ref(*p)))
            .cloned()
            .collect();
        let tests: Vec<String> = paths
            .iter()
            .filter(|p| onto.tests.touches(std::slice::from_ref(*p)))
            .cloned()
            .collect();
        let behavioral = facty_gate::sense::behavioral_src_files(&diff, &src);
        println!("===DESC===");
        println!("{}", facty_gate::sense::description_prompt(&case)?);
        println!("===COV===");
        println!(
            "{}",
            facty_gate::sense::coverage_prompt(&case, &diff, &src, &tests, &behavioral)?
        );
        return Ok(());
    }
    let decision = gate_decision(
        &case,
        &ontology,
        Sources {
            cache: cache.as_deref(),
            repo_dir: repo_dir.as_deref(),
            history: history.as_deref(),
            inbox: inbox.as_deref(),
        },
        live,
        mechanical_only,
    )
    .map_err(anyhow::Error::msg)?;
    println!("{decision}");
    Ok(())
}

/// Where a decision draws evidence from, beyond the case directory itself.
///
/// Four optional places, in one value: a decision is a function of its inputs, and the
/// list of inputs is the thing worth naming rather than eight positional arguments.
#[derive(Debug, Clone, Copy, Default)]
pub(crate) struct Sources<'a> {
    /// Pinned claims, so a replay costs nothing.
    pub cache: Option<&'a std::path::Path>,
    /// The checkout to index: what the tests reach.
    pub repo_dir: Option<&'a std::path::Path>,
    /// A review store to cite as settled work.
    pub history: Option<&'a std::path::Path>,
    /// The inbox: answers in, questions out.
    pub inbox: Option<&'a std::path::Path>,
}

/// The decision for one changeset, as text.
///
/// The CLI prints it; the `gate` operation returns it to a model. One
/// implementation, because a tool that judged differently from the command a
/// person runs would be the worst of both.
pub(crate) fn gate_decision(
    case: &std::path::Path,
    ontology: &std::path::Path,
    sources: Sources<'_>,
    live: bool,
    mechanical_only: bool,
) -> Result<String, String> {
    let Sources {
        cache,
        repo_dir,
        history,
        inbox,
    } = sources;
    let onto = Ontology::load(ontology).map_err(|e| e.to_string())?;
    let sensed = if mechanical_only {
        None
    } else {
        let dir = cache.ok_or(
            "--cache <dir> is required for the sensed gate (or pass --mechanical-only)".to_string(),
        )?;
        let mut cache = SenseCache::new(dir);
        cache.live = live;
        cache.op = "gate".into();
        Some(cache)
    };
    let mut measured = index_facts(repo_dir, &onto);
    // Settled work the caller pointed at, as facts: the gate judges from facts, so a
    // precedent reaches it the same way a measurement does.
    if let Some(store) = history {
        measured.extend(facty_store::review::settled_facts(
            store,
            &jiff::Timestamp::now().to_string(),
        ));
    }
    // Answers a person gave to an earlier run's questions are evidence, and arrive the
    // same way a measurement does.
    if let Some(dir) = inbox {
        let store = facty_store::questions::QuestionStore::open(dir);
        measured.extend(store.facts().map_err(|e| e.to_string())?);
    }
    let decision = decide(case, &onto, sensed.as_ref(), &measured).map_err(|e| e.to_string())?;
    // The questions this run leaves behind. A claim it could read asks nothing, so a
    // clean verdict writes nothing at all.
    if let Some(dir) = inbox {
        let store = facty_store::questions::QuestionStore::open(dir);
        let asked =
            facty_gate::questions::raised_by(&decision, &jiff::Timestamp::now().to_string());
        let raised = store.raise(&asked).map_err(|e| e.to_string())?;
        if !raised.is_empty() {
            eprintln!(
                "{} question(s) waiting: `facty inbox {}`",
                raised.len(),
                dir.display()
            );
        }
    }
    serde_json::to_string_pretty(&decision).map_err(|e| e.to_string())
}

/// The arguments of `Adopt`, kept in a struct so no call site can
/// transpose two of its fields.
struct AdoptArgs {
    dir: PathBuf,
    remote: Option<String>,
    cache: Option<PathBuf>,
    live: bool,
    limit: u64,
    ratify: Option<String>,
}

fn adopt(args: AdoptArgs) -> Result<()> {
    let AdoptArgs {
        dir,
        remote,
        cache,
        live,
        limit,
        ratify,
    } = args;

    let ontology = induce_ontology(&dir)?;
    let calibration = match &remote {
        Some(repo) => {
            let forge = facty_forge::Forge::from_env();
            Some(calibrate::calibrate_repo(
                &forge,
                repo,
                &ontology,
                cache.as_deref(),
                live,
                limit,
            )?)
        }
        None => None,
    };
    let adopted = adopt::Adopted {
        dir: dir.display().to_string(),
        ontology,
        calibration,
    };
    let report = adopt::write_outputs(&adopted, &dir, ratify.as_deref())?;
    println!("{}", adopted.summary());
    println!("report: {}", report.display());
    println!(
        "next:   facty gate-pr <owner/repo> <number> --ontology {} --cache {} --comment",
        dir.join(".facty/ontology.json").display(),
        dir.join(".facty/claims").display()
    );
    if adopted
        .calibration
        .as_ref()
        .is_some_and(|cal| !cal.is_clean())
    {
        std::process::exit(2);
    }
    Ok(())
}

#[cfg(test)]
mod render_tests {
    use super::*;

    /// A decision with its sections filled the way the gate fills them, so these
    /// tests read the real document rather than a hand-built one.
    fn decision() -> facty_gate::Decision {
        let mut decision = facty_gate::Decision {
            verdict: "ready".into(),
            checks: vec![facty_gate::Check {
                rule: "hollow-test".into(),
                fired: false,
                detail: "1 test file(s), 2 assertion call(s)".into(),
                evaluated: true,
            }],
            trace: vec!["R1 examined the test files".into()],
            calls: 1,
            tokens: 1200,
            explanations: vec![facty_gate::Explanation {
                claim: "documentation-only changes ship without a test".into(),
                source: "facty-dev/facty#12".into(),
            }],
            ..Default::default()
        };
        decision.fill_sections(
            &facty_gate::judgment::DispositionPolicy::default(),
            facty_gate::judgment::Derived::default(),
        );
        decision
    }

    /// A comment is the only explanation most reviewers will ever read, so it
    /// carries the exemption that explains the verdict, what the verdict cost,
    /// and where the document itself is.
    #[test]
    fn the_comment_names_the_exemption_the_cost_and_the_document() {
        let path = std::path::Path::new(".facty/reviews/facty-dev-facty/38/record.json");
        let said = render_review(&decision(), Some(path));

        assert!(
            said.contains("documentation-only changes ship without a test"),
            "the exemption the verdict rests on: {said}"
        );
        assert!(
            said.contains("It explains the verdict; it does not decide it."),
            "an exemption is not a reason to pass: {said}"
        );
        assert!(
            said.contains("One claim was read from the model (1200 tokens)"),
            "{said}"
        );
        assert!(
            said.contains("reviews/facty-dev-facty/38/record.json"),
            "the comment says where the document lives: {said}"
        );
    }

    /// Re-gating does not carry `--experiment`; the attribution it found the
    /// first time has to survive the second.
    #[test]
    fn a_re_gate_keeps_the_slice_the_first_one_named() {
        let dir = std::env::temp_dir().join(format!("facty-attributed-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(&dir).expect("scratch");
        let store = facty_store::review::ReviewStore::open(&dir);
        store
            .save(
                &facty_store::review::ReviewRecord {
                    repo: "facty-dev/facty".into(),
                    number: 44,
                    head: None,
                    experiment: Some("EXP-5".into()),
                    at: "2026-12-13T20:01:55Z".into(),
                    decision: facty_gate::Decision {
                        verdict: "ready".into(),
                        summary: "Ready — no rule fired.".into(),
                        ..Default::default()
                    },
                },
                None,
            )
            .expect("seed a verdict");

        assert_eq!(
            attributed(&store, "facty-dev/facty", 44, None).as_deref(),
            Some("EXP-5"),
            "the second gate keeps the slice the first one named"
        );
        assert_eq!(
            attributed(&store, "facty-dev/facty", 44, Some("EXP-9".into())).as_deref(),
            Some("EXP-9"),
            "and an explicit name still wins"
        );
        assert_eq!(attributed(&store, "facty-dev/facty", 77, None), None);
    }

    #[test]
    fn a_mechanical_verdict_says_it_read_nothing() {
        let mut decision = decision();
        decision.calls = 0;
        decision.tokens = 0;
        let said = render_review(&decision, None);

        assert!(said.contains("No model call"), "{said}");
        assert!(said.contains("facty explain <decision.json>"));
    }
}
