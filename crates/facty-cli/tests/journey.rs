//! One bet and one slice, added through the MCP tool surface.
//!
//! The harness does not type commands; it calls tools. This is the journey that
//! surface owes: with a stated outcome and a problem already in the tree, a
//! model may add a bet, add a slice with a signal, attach the evidence, and read
//! the slice back — and what it reads is what the engine wrote, not a mirror of
//! it.

use serde_json::{Value, json};

fn scratch(name: &str) -> std::path::PathBuf {
    let dir = std::env::temp_dir().join(format!("facty-mcp-journey-{}-{name}", std::process::id()));
    let _ = std::fs::remove_dir_all(&dir);
    std::fs::create_dir_all(dir.join(".facty")).expect("scratch");
    dir
}

/// Send a sequence of requests to one `facty mcp` process and return the replies
/// that carry an id, in order.
fn mcp(dir: &std::path::Path, requests: &[Value]) -> Vec<Value> {
    use std::io::Write as _;

    let binary = env!("CARGO_BIN_EXE_facty");
    let mut child = std::process::Command::new(binary)
        .arg("mcp")
        .current_dir(dir)
        .stdin(std::process::Stdio::piped())
        .stdout(std::process::Stdio::piped())
        .stderr(std::process::Stdio::null())
        .spawn()
        .expect("spawn facty mcp");
    {
        let stdin = child.stdin.as_mut().expect("stdin");
        for request in requests {
            writeln!(stdin, "{request}").expect("write a request");
        }
    }
    let out = child.wait_with_output().expect("wait for facty mcp");
    String::from_utf8_lossy(&out.stdout)
        .lines()
        .filter_map(|line| serde_json::from_str::<Value>(line).ok())
        .filter(|reply| reply.get("id").is_some())
        .collect()
}

fn text_of(reply: &Value) -> serde_json::Value {
    let text = reply["result"]["content"][0]["text"]
        .as_str()
        .expect("a content block");
    serde_json::from_str(text).unwrap_or_else(|_| Value::String(text.to_string()))
}

#[test]
fn a_bet_and_a_slice_enter_through_the_tool_surface() {
    let dir = scratch("whole");
    facty_store::strategy::StrategyStore::open(&dir)
        .edit(|tree| {
            tree.set_goal(
                "a maintainer trusts the merges they did not read",
                None,
                None,
            )?;
            tree.add_opportunity(
                "stating the tree is data entry",
                None,
                facty_model::ost::OpportunityStatus::Unproven,
            )?;
            Ok(())
        })
        .expect("seed the intent a person states");

    let replies = mcp(
        &dir,
        &[
            json!({"jsonrpc": "2.0", "id": 1, "method": "initialize", "params": {}}),
            json!({"jsonrpc": "2.0", "id": 2, "method": "tools/call", "params": {
                "name": "ost_solution_create",
                "arguments": {
                    "opportunity": "OPP-1",
                    "statement": "the app states the tree one node at a time",
                    "bet": "typing fewer ids means stating more of the tree"
                }
            }}),
            json!({"jsonrpc": "2.0", "id": 3, "method": "tools/call", "params": {
                "name": "ost_experiment_create",
                "arguments": {
                    "solution": "SOL-1",
                    "statement": "a statement can be corrected where it is shown",
                    "journey": "open a problem, fix the wording, see the tree agree",
                    "threshold": "at most 0",
                    "measure": "blocked verdicts on the pull request that lands it",
                    "source": "reviews:blocked"
                }
            }}),
            json!({"jsonrpc": "2.0", "id": 4, "method": "tools/call", "params": {
                "name": "ost_evidence_attach",
                "arguments": {
                    "node": "EXP-1",
                    "kind": "document",
                    "reference": "docs/research/product-strategy-ux-2026-12-12.md"
                }
            }}),
            json!({"jsonrpc": "2.0", "id": 5, "method": "tools/call", "params": {
                "name": "ost_slice",
                "arguments": {"experiment": "EXP-1"}
            }}),
        ],
    );

    assert_eq!(replies.len(), 5, "one reply per request: {replies:?}");
    for reply in &replies {
        assert!(
            reply.get("error").is_none(),
            "the tool surface answered with an error: {reply}"
        );
    }

    // What the engine wrote, read from the artifact rather than the reply.
    let tree = facty_store::strategy::StrategyStore::open(&dir)
        .load()
        .expect("load")
        .expect("a tree");
    assert_eq!(tree.solutions.len(), 1);
    assert_eq!(tree.solutions[0].id, "SOL-1");
    assert_eq!(tree.solutions[0].opportunity, "OPP-1");
    assert_eq!(tree.experiments.len(), 1);
    assert_eq!(tree.experiments[0].id, "EXP-1");
    assert_eq!(tree.experiments[0].solution, "SOL-1");
    assert!(tree.problems().is_empty(), "{:?}", tree.problems());

    // And the slice a harness reads back carries the journey, the signal and the
    // evidence, all through the reply.
    let slice = text_of(&replies[4]);
    let as_text = slice.to_string();
    assert!(
        as_text.contains("open a problem, fix the wording"),
        "{as_text}"
    );
    assert!(as_text.contains("reviews:blocked"), "{as_text}");
    assert!(as_text.contains("product-strategy-ux"), "{as_text}");
}
