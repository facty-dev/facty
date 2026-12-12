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
