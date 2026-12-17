//! Repository automation: `cargo xtask <task>`.
//!
//! These tasks used to live in a Makefile. They are Rust now because the SDLC
//! pipeline is real work: typed arguments instead of `FEATURE=` strings, a JSON
//! parser instead of a `jq` dependency, one language with the rest of the
//! repository, and no tab-sensitivity.
//!
//! Each task either runs a program and propagates its exit status, or does a
//! small amount of file work in process. Nothing here is clever on purpose.

use std::path::{Path, PathBuf};
use std::process::{Command, ExitCode};

use clap::{Parser, Subcommand, ValueEnum};

const GRAPH: &str = "assets/graph.json";
const AUDIT: &str = ".agentic/audit.jsonl";
const SERVE: &str = "crates/facty-serve";

#[derive(Parser)]
#[command(
    name = "xtask",
    about = "Facty repository tasks (invoke as `cargo xtask <task>`)",
    disable_help_subcommand = true
)]
struct Cli {
    #[command(subcommand)]
    task: Task,
}

#[derive(Subcommand)]
enum Task {
    /// Build the release binary
    Build,
    /// Test the workspace, excluding the dashboard (its tests need Postgres)
    Test,
    /// Check formatting, then run clippy with warnings as errors
    Lint,
    /// Apply formatting
    Fmt,
    /// Show the toolchain and the built binary's version
    Info,
    /// List the signed bundles
    Cases,
    /// Replay every signed bundle to its expected verdict
    Selftest,
    /// Run the launch path end to end, without network
    E2e,
    /// Run the slice lifecycle end to end, without network
    E2eSlice,
    /// Run the review gate on a case directory
    Gate {
        /// The case directory
        case: PathBuf,
        /// The ontology to judge against
        #[arg(long)]
        ontology: PathBuf,
    },
    /// Adopt a checkout: induce its ontology, calibrate, write a report
    Adopt {
        /// The repository checkout to adopt
        repo: PathBuf,
        /// The GitHub repository, as owner/repo
        #[arg(long)]
        remote: Option<String>,
    },
    /// The dashboard, crates/facty-serve
    #[command(subcommand)]
    Serve(Serve),
    /// The asset graph in assets/graph.json
    #[command(subcommand)]
    Asset(Asset),
    /// The git-native SDLC pipeline
    #[command(subcommand)]
    Sdlc(Sdlc),
    /// The append-only audit trail
    #[command(subcommand)]
    Audit(Audit),
}

#[derive(Subcommand)]
enum Serve {
    /// Start Postgres if it is not already running
    Db,
    /// Apply migrations to the configured database
    Migrate,
    /// Run the dashboard's tests
    Test,
    /// Serve the dashboard on http://127.0.0.1:8000
    Run,
    /// Project the committed tree and the review records into the database
    Sync,
    /// Seed the database: the demo user and the signed ontology pack
    Seed,
    /// Stop a running dashboard
    Stop,
}

#[derive(Subcommand)]
enum Asset {
    /// Create the graph, the audit trail and the message directories
    Init,
    /// Print the asset graph
    Status,
    /// Print one asset's lineage
    Lineage {
        /// The asset key
        key: String,
    },
    /// Derive assets/graph.json from merged SDLC branches
    Sync {
        /// Show sync status without writing
        #[arg(long)]
        status: bool,
        /// Validate the graph against the files on disk
        #[arg(long)]
        validate: bool,
    },
}

#[derive(Subcommand)]
enum Sdlc {
    /// Start a feature: create sdlc/ost/<slug>
    New {
        /// The feature slug
        feature: String,
    },
    /// Create a phase branch
    Branch {
        /// The phase
        #[arg(value_enum)]
        phase: Phase,
        /// The feature slug
        feature: String,
    },
    /// Merge a phase branch, with skip-ahead detection
    Merge {
        /// The phase
        #[arg(value_enum)]
        phase: Phase,
        /// The feature slug
        feature: String,
    },
    /// Add a file to a phase branch by hand
    Inject {
        /// The phase
        #[arg(value_enum)]
        phase: Phase,
        /// The feature slug
        feature: String,
        /// The file to add
        file: PathBuf,
    },
    /// Show a feature's progress, or every feature's
    Status {
        /// The feature slug, or omit for all
        feature: Option<String>,
    },
    /// List the SDLC branches
    List,
    /// Walk a whole feature through the pipeline's branch steps locally
    Simulate {
        /// The feature slug
        feature: String,
    },
}

#[derive(Clone, Copy, ValueEnum)]
enum Phase {
    Ost,
    Prd,
    Bdd,
    Impl,
}

impl Phase {
    fn as_str(self) -> &'static str {
        match self {
            Phase::Ost => "ost",
            Phase::Prd => "prd",
            Phase::Bdd => "bdd",
            Phase::Impl => "impl",
        }
    }
}

#[derive(Subcommand)]
enum Audit {
    /// Print the trail, one line per event
    Trail,
    /// Verify the trail's integrity
    Verify,
}

fn main() -> ExitCode {
    match run(Cli::parse().task) {
        Ok(()) => ExitCode::SUCCESS,
        Err(message) => {
            eprintln!("xtask: {message}");
            ExitCode::FAILURE
        }
    }
}

fn run(task: Task) -> Result<(), String> {
    match task {
        Task::Build => build(),
        // `FACTY_SENSE=cache` is not decoration: the run loop senses by default
        // when a key is present, and a test suite must never reach a provider —
        // no network, no spend, and the same answer on a machine with a key as
        // on one without.
        Task::Test => sh_env(
            "cargo",
            &["test", "--workspace", "--exclude", "facty-serve"],
            &[("FACTY_SENSE", "cache")],
        ),
        Task::Lint => {
            sh("cargo", &["fmt", "--all", "--check"])?;
            sh(
                "cargo",
                &["clippy", "--all-targets", "--", "-D", "warnings"],
            )?;
            // What clippy does not measure: per-function complexity and
            // self-admitted debt. `pmat verify` would repeat fmt, clippy and the
            // tests, so only the checks that are new are borrowed from it.
            sh(
                "pmat",
                &[
                    "analyze",
                    "complexity",
                    "-p",
                    "crates",
                    "--max-cyclomatic",
                    MAX_CYCLOMATIC,
                    "--max-cognitive",
                    MAX_COGNITIVE,
                    "--fail-on-violation",
                    "--format",
                    "summary",
                ],
            )?;
            sh(
                "pmat",
                &[
                    "analyze",
                    "satd",
                    "-p",
                    "crates",
                    "--include-tests",
                    "--format",
                    "summary",
                ],
            )
        }
        Task::Fmt => sh("cargo", &["fmt", "--all"]),
        Task::Info => info(),
        Task::Cases => sh("./facty", &["cases"]),
        Task::Selftest => {
            build()?;
            sh("./facty", &["selftest"])
        }
        Task::E2e => {
            build()?;
            sh("bash", &["scripts/e2e-rust.sh"])
        }
        Task::E2eSlice => {
            build()?;
            sh("bash", &["scripts/e2e-slice.sh"])
        }
        Task::Gate { case, ontology } => {
            let case = display(&case);
            let ontology = display(&ontology);
            sh("./facty", &["gate", &case, "--ontology", &ontology])
        }
        Task::Adopt { repo, remote } => {
            let mut args = vec!["adopt".to_string(), display(&repo)];
            if let Some(remote) = remote {
                args.push("--remote".into());
                args.push(remote);
            }
            sh("./facty", &refs(&args))
        }
        Task::Serve(serve) => run_serve(serve),
        Task::Asset(asset) => run_asset(asset),
        Task::Sdlc(sdlc) => run_sdlc(sdlc),
        Task::Audit(audit) => run_audit(audit),
    }
}

fn build() -> Result<(), String> {
    sh("cargo", &["build", "--release"])
}

fn info() -> Result<(), String> {
    println!("rustc:  {}", version_of("rustc", &["--version"]));
    println!("cargo:  {}", version_of("cargo", &["--version"]));
    println!(
        "facty:  {}",
        match version_of("./facty", &["--version"]) {
            v if v.starts_with("facty") => v,
            _ => "not built — run `cargo xtask build`".into(),
        }
    );
    Ok(())
}

/// The complexity ceiling the lint task holds.
///
/// These are the worst functions the tree has today, not the tool's recommended
/// thresholds (10 cyclomatic, 15 cognitive): a gate nobody can meet gets
/// ignored, and a ceiling nobody lowers is a comment. The four functions above
/// 12 cyclomatic or 24 cognitive are `main` in `facty-cli/src/main.rs`,
/// `condition_matches` in `facty-engine`, `run` in `facty-cli/src/run.rs` and
/// `fetch` in `facty-gate/src/sense.rs`. Lower these two numbers as they get
/// simpler, and do not raise one without saying why in the commit.
const MAX_CYCLOMATIC: &str = "15";
const MAX_COGNITIVE: &str = "30";

fn run_serve(serve: Serve) -> Result<(), String> {
    match serve {
        Serve::Db => {
            if !Command::new("pg_isready")
                .args(["-h", "127.0.0.1", "-p", "5432"])
                .output()
                .map(|o| o.status.success())
                .unwrap_or(false)
            {
                sh("brew", &["services", "start", "postgresql@17"])?;
            }
            let ready = Command::new("pg_isready")
                .args(["-h", "127.0.0.1", "-p", "5432"])
                .output()
                .map(|o| String::from_utf8_lossy(&o.stdout).trim().to_string())
                .unwrap_or_default();
            println!("postgres: {ready}");
            Ok(())
        }
        Serve::Migrate => in_serve(&["run", "--quiet", "--", "migrate"]),
        Serve::Test => in_serve(&["test"]),
        // The dashboard and the queue worker it dispatches to. Without the
        // worker, a button that asks for a model's draft ("Ask for slices")
        // queues a job that nothing ever runs, and the page waits for a draft
        // that cannot arrive.
        Serve::Run => {
            let dir = root().join(SERVE);
            let mut worker = Command::new("cargo")
                .args(["run", "--quiet", "--", "queue:work"])
                .current_dir(&dir)
                .spawn()
                .map_err(|e| format!("start the queue worker: {e}"))?;
            let served = sh_in(&dir, "cargo", &["run"]);
            let _ = worker.kill();
            let _ = worker.wait();
            served
        }
        Serve::Sync => in_serve(&["run", "--quiet", "--", "facty:sync"]),
        Serve::Seed => in_serve(&["run", "--quiet", "--", "db:seed"]),
        Serve::Stop => {
            let stopped = Command::new("pkill")
                .args(["-f", "target/debug/facty-serve"])
                .status()
                .map(|s| s.success())
                .unwrap_or(false);
            println!(
                "dashboard {}",
                if stopped { "stopped" } else { "not running" }
            );
            Ok(())
        }
    }
}

fn in_serve(args: &[&str]) -> Result<(), String> {
    let dir = root().join(SERVE);
    // The dashboard must start from its own directory: the framework's
    // APP_BASE_PATH defaults to "." (ADR-0023).
    sh_in(&dir, "cargo", args)
}

fn run_asset(asset: Asset) -> Result<(), String> {
    let root = root();
    match asset {
        Asset::Init => {
            for dir in [
                "assets/schemas",
                "assets/materialized",
                ".agentic/messages/decision-to-coding",
                ".agentic/messages/coding-to-decision",
                ".agentic/messages/human-review",
                ".agentic/rules",
            ] {
                std::fs::create_dir_all(root.join(dir))
                    .map_err(|e| format!("create {dir}: {e}"))?;
            }
            let graph = root.join(GRAPH);
            if graph.exists() {
                println!("asset graph already exists: {GRAPH}");
            } else {
                std::fs::write(
                    &graph,
                    "{\n  \"version\": \"1.0\",\n  \"nodes\": {},\n  \"edges\": []\n}\n",
                )
                .map_err(|e| format!("write {GRAPH}: {e}"))?;
                println!("initialized asset graph: {GRAPH}");
            }
            let audit = root.join(AUDIT);
            if audit.exists() {
                println!("audit trail already exists: {AUDIT}");
            } else {
                std::fs::write(&audit, "").map_err(|e| format!("write {AUDIT}: {e}"))?;
                println!("initialized audit trail: {AUDIT}");
            }
            Ok(())
        }
        Asset::Status => {
            let graph = read_graph()?;
            println!("{}", pretty(&graph));
            Ok(())
        }
        Asset::Lineage { key } => {
            let graph = read_graph()?;
            match graph.get("nodes").and_then(|nodes| nodes.get(&key)) {
                Some(node) => {
                    println!("{}", pretty(node));
                    Ok(())
                }
                None => Err(format!("no asset named `{key}` in {GRAPH}")),
            }
        }
        Asset::Sync { status, validate } => {
            let mut args = vec!["scripts/asset-sync.sh"];
            if status {
                args.push("--status");
            }
            if validate {
                args.push("--validate");
            }
            sh("bash", &args)
        }
    }
}

fn read_graph() -> Result<serde_json::Value, String> {
    let path = root().join(GRAPH);
    let text = std::fs::read_to_string(&path)
        .map_err(|e| format!("read {GRAPH}: {e} — run `cargo xtask asset init`"))?;
    serde_json::from_str(&text).map_err(|e| format!("parse {GRAPH}: {e}"))
}

fn run_sdlc(sdlc: Sdlc) -> Result<(), String> {
    let sdlc_sh = |args: &[&str]| {
        let mut all = vec!["scripts/sdlc-branch.sh"];
        all.extend_from_slice(args);
        sh("bash", &all)
    };
    match sdlc {
        Sdlc::New { feature } => sdlc_sh(&["start", &feature]),
        Sdlc::Branch { phase, feature } => sdlc_sh(&["branch", phase.as_str(), &feature]),
        Sdlc::Merge { phase, feature } => sdlc_sh(&["merge", phase.as_str(), &feature]),
        Sdlc::Inject {
            phase,
            feature,
            file,
        } => {
            let file = display(&file);
            sdlc_sh(&["inject", phase.as_str(), &feature, &file])
        }
        Sdlc::Status { feature } => match feature {
            Some(feature) => sdlc_sh(&["status", &feature]),
            None => sdlc_sh(&["status"]),
        },
        Sdlc::List => sdlc_sh(&["list"]),
        Sdlc::Simulate { feature } => {
            println!("=== simulating the SDLC for: {feature} ===");
            println!();
            sdlc_sh(&["start", &feature])?;
            for (step, phase) in [(1, "ost"), (2, "prd"), (3, "bdd"), (4, "impl")] {
                println!();
                println!("step {step}/5: the `{phase}` phase");
                println!("  branch: cargo xtask sdlc branch {phase} {feature}");
                println!("  work:   the decision agent writes the artifact for this phase");
                println!("  merge:  cargo xtask sdlc merge {phase} {feature}");
            }
            println!();
            println!("The agent steps are not simulated: each one is a real decision.");
            println!("See docs/GIT-NATIVE-PIPELINE.md.");
            Ok(())
        }
    }
}

fn run_audit(audit: Audit) -> Result<(), String> {
    let path = root().join(AUDIT);
    match audit {
        Audit::Trail => {
            let text = std::fs::read_to_string(&path)
                .map_err(|e| format!("read {AUDIT}: {e} — run `cargo xtask asset init`"))?;
            let mut shown = 0usize;
            for line in text.lines().filter(|line| !line.trim().is_empty()) {
                match serde_json::from_str::<serde_json::Value>(line) {
                    Ok(event) => {
                        println!("{}", summarise(&event));
                        shown += 1;
                    }
                    // An unparseable line is still part of the record; show it
                    // rather than dropping it.
                    Err(_) => println!("{line}"),
                }
            }
            println!();
            println!("{shown} events in {AUDIT}");
            Ok(())
        }
        Audit::Verify => Err(format!(
            "hash-chain verification is not implemented yet (PRD-004), so this \
             cannot report a pass. {AUDIT} is append-only, but nothing checks it."
        )),
    }
}

fn summarise(event: &serde_json::Value) -> String {
    // The shape AGENTS.md documents for an agent run, and the only shape the
    // trail actually holds: {timestamp, type, role, phase, exit_code, ...}.
    // Anything else still prints, with the fields it lacks left blank.
    let text = |name: &str| {
        event
            .get(name)
            .and_then(|v| v.as_str())
            .unwrap_or("-")
            .to_string()
    };
    let number = |name: &str| match event.get(name) {
        Some(serde_json::Value::Number(n)) => n.to_string(),
        _ => "-".to_string(),
    };

    let mut line = format!(
        "{} {:<12} role={} phase={}",
        text("timestamp"),
        text("type"),
        text("role"),
        text("phase")
    );
    if event.get("exit_code").is_some() {
        line.push_str(&format!(" exit={}", number("exit_code")));
    }
    if event.get("duration_s").is_some() {
        line.push_str(&format!(" {}s", number("duration_s")));
    }
    if event.get("model").is_some() {
        line.push_str(&format!(" model={}", text("model")));
    }
    line
}

fn pretty(value: &serde_json::Value) -> String {
    serde_json::to_string_pretty(value).unwrap_or_else(|_| value.to_string())
}

fn version_of(program: &str, args: &[&str]) -> String {
    Command::new(program)
        .args(args)
        .current_dir(root())
        .output()
        .ok()
        .filter(|out| out.status.success())
        .map(|out| String::from_utf8_lossy(&out.stdout).trim().to_string())
        .filter(|out| !out.is_empty())
        .unwrap_or_else(|| "not found".into())
}

fn root() -> PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR"))
        .join("../..")
        .canonicalize()
        .unwrap_or_else(|_| PathBuf::from("."))
}

fn display(path: &Path) -> String {
    path.display().to_string()
}

fn refs(args: &[String]) -> Vec<&str> {
    args.iter().map(String::as_str).collect()
}

fn sh(program: &str, args: &[&str]) -> Result<(), String> {
    sh_env(program, args, &[])
}

/// Run a command with extra environment, for the calls whose behaviour depends
/// on it rather than on an argument.
fn sh_env(program: &str, args: &[&str], env: &[(&str, &str)]) -> Result<(), String> {
    let root = root();
    let status = Command::new(program)
        .args(args)
        .envs(env.iter().copied())
        .current_dir(&root)
        .status()
        .map_err(|e| format!("run {program}: {e}"))?;

    if status.success() {
        Ok(())
    } else {
        Err(format!(
            "`{program} {}` exited with {}",
            args.join(" "),
            status.code().unwrap_or(1)
        ))
    }
}

fn sh_in(dir: &Path, program: &str, args: &[&str]) -> Result<(), String> {
    let status = Command::new(program)
        .args(args)
        .current_dir(dir)
        .status()
        .map_err(|e| format!("run {program}: {e}"))?;

    if status.success() {
        Ok(())
    } else {
        Err(format!(
            "`{program} {}` exited with {}",
            args.join(" "),
            status.code().unwrap_or(1)
        ))
    }
}
