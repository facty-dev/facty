//! One operation registry, two surfaces.
//!
//! Every operation a caller can reach is declared here once: its name, its
//! one-line description, its parameters, the CLI path that reaches it, and the
//! function that runs it. `facty mcp` builds `tools/list` from this table and
//! the CLI dispatches the same entries, so a surface cannot quietly gain an
//! operation the other lacks — the failure mode the parity claim was written
//! for and, until now, only asserted.
//!
//! The rule the table enforces points one way. An operation marked `mcp` must
//! also be reachable on the CLI; the reverse is deliberately false, because
//! merging a pull request is something a model must not be able to call.
//!
//! Spending is not the line. A model may call an operation that makes one
//! bounded, typed, cached model call of its own — that is the point of
//! `ost_propose_slices`, and it is why a harness does not have to reason a
//! proposal out in its own context. It may not call something unbounded (a code
//! loop), something that publishes, or something that merges.
//! `facty ops` prints the table so a test can check both directions.

use serde_json::{Value, json};

/// One declared parameter. The JSON Schema in `tools/list` is generated from
/// this, so a tool's signature cannot drift from the argument the handler reads.
pub struct Param {
    pub name: &'static str,
    pub description: &'static str,
    pub required: bool,
    /// JSON Schema type: "string", "boolean" or "number".
    pub kind: &'static str,
}

pub struct Op {
    /// Stable machine name. The MCP tool is `facty_<name>`.
    pub name: &'static str,
    /// The CLI path, as clap renders it.
    pub cli: &'static [&'static str],
    pub summary: &'static str,
    pub params: &'static [Param],
    /// Whether this operation may be called by a model.
    pub mcp: bool,
    pub run: fn(&Value) -> Result<String, String>,
}

impl Op {
    /// Whether running this operation can reach a model.
    ///
    /// Stated as a function rather than a field on every entry so the list of
    /// operations that cost money is one place a reader can look, and so adding
    /// an operation cannot quietly claim not to spend. The MCP server counts
    /// these against a per-session limit; the CLI counts nothing, because a
    /// person typing a command is the limit.
    pub fn spends(&self) -> bool {
        matches!(self.name, "ost_propose_slices" | "gate")
    }
}

pub const OPS: &[Op] = &[
    Op {
        name: "senses_pmat",
        cli: &["senses", "pmat"],
        summary: "Deterministic sensing over a repository: function complexity and self-admitted \
                  debt, returned as typed facts. A parser counted these; no model was involved. \
                  Use before reasoning about a diff, and treat a missing sensor-census fact as \
                  'not measured', not 'clean'.",
        params: &[
            Param {
                name: "repo",
                description: "Repository directory to analyze",
                required: true,
                kind: "string",
            },
            Param {
                name: "bin",
                description: "Analyzer binary path (default: FACTY_PMAT_BIN, then pmat on PATH)",
                required: false,
                kind: "string",
            },
        ],
        mcp: true,
        run: senses_pmat,
    },
    Op {
        name: "senses_list",
        cli: &["senses", "list"],
        summary: "Which deterministic sensors this binary can reach, and whether the analyzer is \
                  installed.",
        params: &[],
        mcp: true,
        run: senses_list,
    },
    Op {
        name: "ost_tree",
        cli: &["strategy", "tree"],
        summary: "The project's intent tree: the outcome it serves, the problems in the way, the \
                  bets, and the slices that test them. A problem with no evidence attached reads \
                  as unproven. Read-only.",
        params: &[
            Param {
                name: "repo",
                description: "The checkout holding strategy/tree.json (default: the current directory)",
                required: false,
                kind: "string",
            },
            Param {
                name: "json",
                description: "The committed document rather than a reading of it",
                required: false,
                kind: "boolean",
            },
        ],
        mcp: true,
        run: ost_tree,
    },
    Op {
        name: "ost_opportunity_create",
        cli: &["strategy", "opportunity-create"],
        summary: "Add a problem to the tree, in the words of whoever has it. Not callable by a \
                  model: what is in the way is the person's account of their own situation.",
        params: &[
            Param {
                name: "statement",
                description: "The problem, as the person who has it would say it",
                required: true,
                kind: "string",
            },
            Param {
                name: "parent",
                description: "The id of the problem this one sits under",
                required: false,
                kind: "string",
            },
            Param {
                name: "status",
                description: "supported, validated or retired (default: supported)",
                required: false,
                kind: "string",
            },
        ],
        mcp: false,
        run: ost_opportunity_create,
    },
    Op {
        name: "ost_goal_create",
        cli: &["strategy", "goal-create"],
        summary: "State the outcome the project serves. One per tree, and not callable by a \
                  model: this is where intent enters.",
        params: &[
            Param {
                name: "statement",
                description: "The outcome, in one sentence",
                required: true,
                kind: "string",
            },
            Param {
                name: "measure",
                description: "How the outcome would be recognised",
                required: false,
                kind: "string",
            },
            Param {
                name: "horizon",
                description: "When it should be true",
                required: false,
                kind: "string",
            },
        ],
        mcp: false,
        run: ost_goal_create,
    },
    Op {
        name: "ost_solution_create",
        cli: &["strategy", "solution-create"],
        summary: "Propose a bet against a problem. A model may propose one because the bet is \
                  falsifiable: the pass signal decides, not the proposal.",
        params: &[
            Param {
                name: "opportunity",
                description: "The id of the problem this answers",
                required: true,
                kind: "string",
            },
            Param {
                name: "statement",
                description: "The solution, in one sentence",
                required: true,
                kind: "string",
            },
            Param {
                name: "bet",
                description: "What this is betting will change",
                required: false,
                kind: "string",
            },
        ],
        mcp: true,
        run: ost_solution_create,
    },
    Op {
        name: "ost_experiment_create",
        cli: &["strategy", "experiment-create"],
        summary: "State an experiment: a hypothesis, and a signal naming a measure, a threshold \
                  and the committed artifact that carries the value. Pass or fail is decided by \
                  reading that artifact.",
        params: &[
            Param {
                name: "solution",
                description: "The id of the bet this tests",
                required: true,
                kind: "string",
            },
            Param {
                name: "statement",
                description: "The hypothesis, stated so it can fail",
                required: true,
                kind: "string",
            },
            Param {
                name: "threshold",
                description: "As in `at most 0`, `at least 0.8` or `exactly clean`",
                required: true,
                kind: "string",
            },
            Param {
                name: "measure",
                description: "What is being measured",
                required: true,
                kind: "string",
            },
            Param {
                name: "source",
                description: "The committed artifact that carries the current value",
                required: true,
                kind: "string",
            },
            Param {
                name: "journey",
                description: "The happy path a person walks",
                required: false,
                kind: "string",
            },
        ],
        mcp: true,
        run: ost_experiment_create,
    },
    Op {
        name: "ost_evidence_attach",
        cli: &["strategy", "evidence-attach"],
        summary: "Attach evidence to any node in the tree. A problem with none reads as unproven, \
                  so this is the operation that turns an assertion into a claim.",
        params: &[
            Param {
                name: "node",
                description: "The node id: GOAL-1, OPP-2, SOL-1, EXP-3",
                required: true,
                kind: "string",
            },
            Param {
                name: "kind",
                description: "fact, pull-request, decision, incident or document",
                required: true,
                kind: "string",
            },
            Param {
                name: "reference",
                description: "A fact id, `owner/repo#42`, a decision document, or a path",
                required: true,
                kind: "string",
            },
            Param {
                name: "note",
                description: "Why this is evidence, in one sentence",
                required: false,
                kind: "string",
            },
        ],
        mcp: true,
        run: ost_evidence_attach,
    },
    Op {
        name: "ost_run",
        cli: &["run"],
        summary: "Work a slice: derive its spec if it has none, make a worktree and a branch, then \
                  loop a command of your choosing until the repository's own tests pass, and \
                  commit what did. Stops on attempts or on rounds that change nothing. \
                  Publishing is a separate step: `--push` moves the branch and `--open-pr` \
                  opens the pull request, and neither happens because a loop went green. Not \
                  callable by a model, because it spends a budget and writes code.",
        params: &[
            Param {
                name: "experiment",
                description: "The experiment id, as in EXP-1",
                required: true,
                kind: "string",
            },
            Param {
                name: "proposer",
                description: "The command that does the work: brief on stdin, the worktree as cwd",
                required: true,
                kind: "string",
            },
            Param {
                name: "test",
                description: "The command that decides (default: the ontology's test framework)",
                required: false,
                kind: "string",
            },
            Param {
                name: "max_attempts",
                description: "How many attempts before the loop gives up (default 3)",
                required: false,
                kind: "number",
            },
            Param {
                name: "max_stalled",
                description: "Consecutive rounds with unchanged failures before stopping (default 2)",
                required: false,
                kind: "number",
            },
            Param {
                name: "repo",
                description: "The checkout holding strategy/tree.json (default: the current directory)",
                required: false,
                kind: "string",
            },
        ],
        mcp: false,
        run: ost_run,
    },
    Op {
        name: "ost_slice",
        cli: &["strategy", "slice"],
        summary: "Why one slice exists, as JSON: the outcome it serves, the problems \
                  between it and the slice, the bet, the happy path, the pass signal and \
                  where its value is read, the evidence attached, the stage and mode it \
                  has reached, the runs that tried it and the pull requests that served \
                  it. Read it before deciding a change is out of scope; nothing here \
                  judges, and a closed or refused answer is still the tree's answer.",
        params: &[
            Param {
                name: "experiment",
                description: "The experiment id, as in EXP-1",
                required: true,
                kind: "string",
            },
            Param {
                name: "repo",
                description: "The checkout holding strategy/tree.json (default: the current directory)",
                required: false,
                kind: "string",
            },
        ],
        mcp: true,
        run: ost_slice,
    },
    Op {
        name: "ost_spec_derive",
        cli: &["strategy", "spec"],
        summary: "Derive the code spec for a slice: the problem it serves, the bet, the happy \
                  path a person walks, what passes, and what a well-formed change to this \
                  repository looks like — read from its induced ontology. Refuses a slice with no \
                  happy path, because a slice nobody can walk is not falsifiable.",
        params: &[
            Param {
                name: "experiment",
                description: "The experiment id, as in EXP-1",
                required: true,
                kind: "string",
            },
            Param {
                name: "ontology",
                description: "The repository's induced ontology (default .facty/ontology.json)",
                required: false,
                kind: "string",
            },
            Param {
                name: "repo",
                description: "The checkout holding strategy/tree.json (default: the current directory)",
                required: false,
                kind: "string",
            },
        ],
        mcp: true,
        run: ost_spec_derive,
    },
    Op {
        name: "ost_propose_slices",
        cli: &["strategy", "propose-slices"],
        summary: "Ask a model for candidate slices that test a bet; the tree refuses any without \
                  a measure or with a threshold that is not a comparison. Returns typed JSON: \
                  accepted, refused with the reason, and wrote:false. Pinned by prompt, so the \
                  same question replays free. Call this instead of reasoning the slices out in \
                  your own context: it is a bounded call and the answer is cached.",
        params: &[
            Param {
                name: "solution",
                description: "The bet's id, as in SOL-1",
                required: true,
                kind: "string",
            },
            Param {
                name: "live",
                description: "Pay for the answer if it is not pinned yet (default false)",
                required: false,
                kind: "boolean",
            },
            Param {
                name: "cache",
                description: "Where pinned answers live (default .facty/claims)",
                required: false,
                kind: "string",
            },
            Param {
                name: "repo",
                description: "The checkout holding strategy/tree.json (default: the current directory)",
                required: false,
                kind: "string",
            },
        ],
        mcp: true,
        run: ost_propose_slices,
    },
    Op {
        name: "ost_experiment_evaluate",
        cli: &["strategy", "experiment-evaluate"],
        summary: "Read an experiment's pass signal from the artifact it names and record met, \
                  missed or inconclusive. No model call: the measurement belongs to the artifact, \
                  and not to the party being measured.",
        params: &[
            Param {
                name: "experiment",
                description: "The experiment id, as in EXP-1",
                required: true,
                kind: "string",
            },
            Param {
                name: "repo",
                description: "The checkout holding strategy/tree.json (default: the current directory)",
                required: false,
                kind: "string",
            },
        ],
        mcp: false,
        run: ost_experiment_evaluate,
    },
    Op {
        name: "gate",
        cli: &["gate"],
        summary: "Judge one changeset against a repository's ontology and return the decision: the \
                  verdict, the claims behind it, the evidence that retired each one, and the remedy \
                  a person can act on. Sensing replays from the cache; a miss without `live` is \
                  reported as unproven, never guessed. This judges and does not merge: a model may \
                  learn whether its own diff would pass, and the merge stays where the policy puts \
                  it.",
        params: &[
            Param {
                name: "case",
                description: "The case directory holding evidence/ (title.txt, body.md, diff.patch)",
                required: true,
                kind: "string",
            },
            Param {
                name: "ontology",
                description: "The ontology json to judge against (for this repository: \
                              .facty/ontology.json)",
                required: true,
                kind: "string",
            },
            Param {
                name: "cache",
                description: "Where pinned answers live (default: .facty/claims)",
                required: false,
                kind: "string",
            },
            Param {
                name: "live",
                description: "Fetch cache misses from the provider. Off by default: a replay is \
                              free and a miss is unproven",
                required: false,
                kind: "boolean",
            },
            Param {
                name: "mechanical_only",
                description: "Skip sensing entirely: what a parser can count, and nothing inferred",
                required: false,
                kind: "boolean",
            },
        ],
        mcp: true,
        run: gate_decision,
    },
    Op {
        name: "why",
        cli: &["why"],
        summary: "Explain a case in plain language: the verdict, the chain of conclusions that \
                  produced it, and the questions still worth asking. Read-only; the same \
                  artifacts always print the same words.",
        params: &[
            Param {
                name: "case",
                description: "Case id",
                required: true,
                kind: "string",
            },
            Param {
                name: "phase",
                description: "Investigation phase (default 1)",
                required: false,
                kind: "string",
            },
            Param {
                name: "store",
                description: "Case store directory (default .facty-store)",
                required: false,
                kind: "string",
            },
        ],
        mcp: true,
        run: why,
    },
    Op {
        name: "diagnose",
        cli: &["diagnose"],
        summary: "Why a rule did not fire: per rule, how many facts matched each of its \
                  conditions. The feedback an authoring loop needs to fix a pack.",
        params: &[
            Param {
                name: "case",
                description: "Case id",
                required: true,
                kind: "string",
            },
            Param {
                name: "phase",
                description: "Investigation phase (default 1)",
                required: false,
                kind: "string",
            },
            Param {
                name: "store",
                description: "Case store directory (default .facty-store)",
                required: false,
                kind: "string",
            },
        ],
        mcp: true,
        run: diagnose,
    },
];

pub fn find(name: &str) -> Option<&'static Op> {
    OPS.iter().find(|op| op.name == name)
}

/// Run one operation by its machine name, with the same argument object the
/// MCP surface receives.
pub fn run(name: &str, args: &Value) -> Result<String, String> {
    let op = find(name).ok_or_else(|| format!("unknown operation: {name}"))?;
    (op.run)(args)
}

/// The table as data: what `facty ops --json` prints and what the parity test
/// reads.
pub fn index() -> Value {
    json!(
        OPS.iter()
            .map(|op| json!({
                "name": op.name,
                "tool": format!("facty_{}", op.name),
                "cli": op.cli,
                "mcp": op.mcp,
                "spends": op.spends(),
                "params": op.params.iter().map(|p| json!({
                    "name": p.name,
                    "kind": p.kind,
                    "required": p.required,
                    "description": p.description,
                })).collect::<Vec<_>>(),
            }))
            .collect::<Vec<_>>()
    )
}

/// The registry as a table a terminal reads: the path, whether a model may call
/// it, whether it spends, and the machine name.
///
/// Rendered from [`index`] rather than from the entries, so the table and the
/// JSON cannot drift: one document, two spellings.
pub fn table() -> String {
    index()
        .as_array()
        .cloned()
        .unwrap_or_default()
        .iter()
        .map(|op| {
            let path = op["cli"]
                .as_array()
                .map(|parts| {
                    parts
                        .iter()
                        .filter_map(|part| part.as_str())
                        .collect::<Vec<_>>()
                        .join(" ")
                })
                .unwrap_or_default();
            let mcp = if op["mcp"] == true { "mcp" } else { "-" };
            let spends = if op["spends"] == true {
                "model call"
            } else {
                "-"
            };
            format!(
                "facty {path}\t{mcp}\t{spends}\t{}",
                op["name"].as_str().unwrap_or("")
            )
        })
        .collect::<Vec<_>>()
        .join("\n")
}

fn text_arg(args: &Value, name: &str) -> Result<String, String> {
    args.get(name)
        .and_then(|v| v.as_str())
        .map(str::to_string)
        .ok_or_else(|| format!("`{name}` is required"))
}

fn optional_arg(args: &Value, name: &str) -> Option<String> {
    args.get(name).and_then(|v| v.as_str()).map(str::to_string)
}

fn senses_list(_: &Value) -> Result<String, String> {
    let pmat = facty_gate::pmat::Pmat::from_env();
    Ok(if pmat.available() {
        format!("pmat\tavailable\t{}", pmat.bin.display())
    } else {
        format!(
            "pmat\tmissing\t{}\nhint: put pmat on PATH or set FACTY_PMAT_BIN; \
             without it the mechanical sensor returns no facts",
            pmat.bin.display()
        )
    })
}

fn senses_pmat(args: &Value) -> Result<String, String> {
    let repo = text_arg(args, "repo")?;
    let pmat = match optional_arg(args, "bin") {
        Some(bin) => facty_gate::pmat::Pmat::with_bin(bin),
        None => facty_gate::pmat::Pmat::from_env(),
    };
    if !pmat.available() {
        return Err(format!(
            "{} is not runnable: no facts produced (the sensor is not installed, \
             which is not the same as a clean tree)",
            pmat.bin.display()
        ));
    }
    let facts =
        facty_gate::pmat::facts(&pmat, std::path::Path::new(&repo)).map_err(|e| e.to_string())?;
    serde_json::to_string_pretty(&facts).map_err(|e| e.to_string())
}

/// Load a case and run one phase in memory, without committing anything.
fn run_case(
    args: &Value,
) -> Result<
    (
        facty_engine::Pack,
        facty_engine::State,
        facty_engine::RunResult,
    ),
    String,
> {
    let case = text_arg(args, "case")?;
    let phase = optional_arg(args, "phase").unwrap_or_else(|| "1".to_string());
    let store_dir = optional_arg(args, "store").unwrap_or_else(|| ".facty-store".to_string());
    let store =
        facty_store::Store::open(std::path::Path::new(&store_dir)).map_err(|e| e.to_string())?;
    let files = store.read_case(&case).map_err(|e| e.to_string())?;
    let mut state = files.state();
    let result = facty_engine::run_phase(&files.pack, &mut state, &case, &phase);
    Ok((files.pack, state, result))
}

fn repo_root(args: &Value) -> std::path::PathBuf {
    optional_arg(args, "repo")
        .map(std::path::PathBuf::from)
        .unwrap_or_else(|| std::path::PathBuf::from("."))
}

fn ost_tree(args: &Value) -> Result<String, String> {
    let json = args.get("json").and_then(Value::as_bool).unwrap_or(false);
    crate::strategy::tree(&repo_root(args), json)
}

fn ost_goal_create(args: &Value) -> Result<String, String> {
    crate::strategy::goal_create(
        &repo_root(args),
        &text_arg(args, "statement")?,
        optional_arg(args, "measure"),
        optional_arg(args, "horizon"),
    )
}

fn ost_opportunity_create(args: &Value) -> Result<String, String> {
    crate::strategy::opportunity_create(
        &repo_root(args),
        &text_arg(args, "statement")?,
        optional_arg(args, "parent"),
        optional_arg(args, "status"),
    )
}

fn ost_solution_create(args: &Value) -> Result<String, String> {
    crate::strategy::solution_create(
        &repo_root(args),
        &text_arg(args, "opportunity")?,
        &text_arg(args, "statement")?,
        optional_arg(args, "bet"),
    )
}

fn ost_experiment_create(args: &Value) -> Result<String, String> {
    crate::strategy::experiment_create(
        &repo_root(args),
        &text_arg(args, "solution")?,
        &text_arg(args, "statement")?,
        &text_arg(args, "threshold")?,
        &text_arg(args, "measure")?,
        &text_arg(args, "source")?,
        optional_arg(args, "journey"),
    )
}

fn ost_evidence_attach(args: &Value) -> Result<String, String> {
    crate::strategy::evidence_attach(
        &repo_root(args),
        &text_arg(args, "node")?,
        &text_arg(args, "kind")?,
        &text_arg(args, "reference")?,
        optional_arg(args, "note"),
    )
}

fn ost_run(args: &Value) -> Result<String, String> {
    let root = repo_root(args);
    let ontology = optional_arg(args, "ontology")
        .map(std::path::PathBuf::from)
        .unwrap_or_else(|| root.join(".facty/ontology.json"));
    let number = |name: &str, default: usize| -> usize {
        args.get(name)
            .and_then(Value::as_u64)
            .map(|value| value as usize)
            .unwrap_or(default)
    };
    let run = crate::run::run(
        &root,
        &ontology,
        &crate::run::RunOptions {
            experiment: text_arg(args, "experiment")?,
            proposer: text_arg(args, "proposer")?,
            test: optional_arg(args, "test"),
            max_attempts: number("max_attempts", 3).max(1),
            max_stalled: number("max_stalled", 2),
            sense: crate::run::senses(std::env::var("FACTY_SENSE").ok().as_deref()),
        },
    )?;
    Ok(match (&run.committed, run.green, run.stalled) {
        (Some(sha), _, _) => format!(
            "{}: the tests pass after {} attempts; committed {sha} on {}",
            run.experiment, run.attempts, run.branch
        ),
        (None, false, true) => format!(
            "{}: stopped after {} attempts with nothing changing; see {}",
            run.experiment, run.attempts, run.worktree
        ),
        (None, _, _) => format!(
            "{}: not green after {} attempts; see {}",
            run.experiment, run.attempts, run.worktree
        ),
    })
}

fn ost_slice(args: &Value) -> Result<String, String> {
    crate::strategy::why_slice(&repo_root(args), &text_arg(args, "experiment")?)
}

fn ost_propose_slices(args: &Value) -> Result<String, String> {
    let root = repo_root(args);
    let cache = optional_arg(args, "cache")
        .map(std::path::PathBuf::from)
        .unwrap_or_else(|| root.join(".facty/claims"));
    let live = args.get("live").and_then(Value::as_bool).unwrap_or(false);
    crate::strategy::propose_slices_json(&root, &text_arg(args, "solution")?, &cache, live)
}

fn ost_spec_derive(args: &Value) -> Result<String, String> {
    let ontology = optional_arg(args, "ontology")
        .map(std::path::PathBuf::from)
        .unwrap_or_else(|| std::path::PathBuf::from(".facty/ontology.json"));
    facty_store::spec::derive(&repo_root(args), &text_arg(args, "experiment")?, &ontology)
}

fn ost_experiment_evaluate(args: &Value) -> Result<String, String> {
    crate::strategy::experiment_evaluate(
        &repo_root(args),
        &text_arg(args, "experiment")?,
        &jiff::Timestamp::now().to_string(),
    )
}

/// The decision for one changeset, as the CLI prints it and the tool returns it.
///
/// One implementation for both surfaces: the CLI's `gate` reads its arguments
/// off the command line and calls this, and the MCP tool reads the same fields
/// out of an argument object. A cache miss without `live` is an error the caller
/// sees rather than a verdict it did not earn.
fn gate_decision(args: &Value) -> Result<String, String> {
    let case = std::path::PathBuf::from(text_arg(args, "case")?);
    let ontology = std::path::PathBuf::from(text_arg(args, "ontology")?);
    let cache = optional_arg(args, "cache")
        .map(std::path::PathBuf::from)
        .unwrap_or_else(|| std::path::PathBuf::from(".facty/claims"));
    let live = args.get("live").and_then(Value::as_bool).unwrap_or(false);
    let mechanical_only = args
        .get("mechanical_only")
        .and_then(Value::as_bool)
        .unwrap_or(false);
    // The tool answers about a case directory it was given; the checkout is the
    // workspace the caller is in, and a rule that needs the index says nothing when
    // there is none.
    let repo_dir = optional_arg(args, "repo_dir").map(std::path::PathBuf::from);
    let history = optional_arg(args, "history").map(std::path::PathBuf::from);
    let inbox = optional_arg(args, "inbox").map(std::path::PathBuf::from);
    crate::gate_decision(
        &case,
        &ontology,
        crate::Sources {
            cache: Some(&cache),
            repo_dir: repo_dir.as_deref(),
            history: history.as_deref(),
            inbox: inbox.as_deref(),
        },
        live,
        mechanical_only,
    )
}

fn why(args: &Value) -> Result<String, String> {
    let (pack, state, result) = run_case(args)?;
    Ok(crate::render::why(&pack, &state, &result))
}

fn diagnose(args: &Value) -> Result<String, String> {
    let (pack, state, _) = run_case(args)?;
    Ok(crate::render::diagnose(&pack, &state))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn every_operation_has_a_cli_path_and_a_unique_name() {
        let mut seen = std::collections::BTreeSet::new();
        for op in OPS {
            assert!(seen.insert(op.name), "duplicate op name: {}", op.name);
            assert!(!op.cli.is_empty(), "{} has no CLI path", op.name);
            assert!(!op.summary.is_empty(), "{} has no summary", op.name);
        }
    }

    #[test]
    fn an_mcp_operation_declares_its_required_arguments_first() {
        for op in OPS.iter().filter(|op| op.mcp) {
            let required = op.params.iter().filter(|p| p.required).count();
            let leading = op.params.iter().take_while(|p| p.required).count();
            assert_eq!(
                required, leading,
                "{} lists an optional before a required",
                op.name
            );
        }
    }

    #[test]
    fn an_unknown_operation_is_an_error() {
        assert!(run("no_such_op", &json!({})).is_err());
    }

    #[test]
    fn the_index_names_every_mcp_tool() {
        let index = index();
        let tools: Vec<_> = index
            .as_array()
            .unwrap()
            .iter()
            .filter(|op| op["mcp"] == true)
            .map(|op| op["tool"].as_str().unwrap().to_string())
            .collect();
        assert!(tools.contains(&"facty_senses_pmat".to_string()));
        assert!(tools.contains(&"facty_senses_list".to_string()));
    }
}
