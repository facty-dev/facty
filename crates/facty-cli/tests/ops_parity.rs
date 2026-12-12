//! Parity between the two surfaces, checked rather than promised.
//!
//! The registry in `src/ops.rs` is the single source: `facty mcp` renders
//! `tools/list` from it, the CLI dispatches through it, and `facty ops --json`
//! publishes it. These tests drive the built binary, so they see what a caller
//! sees and not what the code intends.
//!
//! The direction matters. An operation exposed over MCP must also be reachable
//! on the CLI; the reverse is deliberately unchecked, because merging a pull
//! request is a capability a model must not be able to call, and a test that
//! demanded symmetry would force it onto the tool list.

use std::io::Write;
use std::process::{Command, Stdio};

use serde_json::{Value, json};

fn facty() -> Command {
    Command::new(env!("CARGO_BIN_EXE_facty"))
}

fn registry() -> Vec<Value> {
    let out = facty()
        .args(["ops", "--json"])
        .output()
        .expect("run `facty ops --json`");
    assert!(
        out.status.success(),
        "facty ops failed: {}",
        String::from_utf8_lossy(&out.stderr)
    );
    let parsed: Value = serde_json::from_slice(&out.stdout).expect("the registry is JSON");
    parsed.as_array().cloned().expect("an array of operations")
}

/// Speak MCP to the binary the way a harness does: newline-delimited JSON on
/// stdin, one reply per request on stdout.
fn mcp(requests: &[Value]) -> Vec<Value> {
    let mut child = facty()
        .arg("mcp")
        .stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .stderr(Stdio::piped())
        .spawn()
        .expect("spawn facty mcp");
    {
        let mut stdin = child.stdin.take().expect("stdin");
        for request in requests {
            writeln!(stdin, "{request}").expect("write request");
        }
    }
    let out = child.wait_with_output().expect("wait for facty mcp");
    String::from_utf8_lossy(&out.stdout)
        .lines()
        .filter(|line| !line.trim().is_empty())
        .map(|line| serde_json::from_str(line).unwrap_or_else(|e| panic!("bad reply {line}: {e}")))
        .collect()
}

fn initialize() -> Value {
    json!({
        "jsonrpc": "2.0",
        "id": 1,
        "method": "initialize",
        "params": {"protocolVersion": "2024-11-05"}
    })
}

fn call_tool(id: u64, name: &str, args: Value) -> Value {
    json!({
        "jsonrpc": "2.0",
        "id": id,
        "method": "tools/call",
        "params": {"name": name, "arguments": args}
    })
}

#[test]
fn every_registered_operation_is_reachable_on_the_cli() {
    let ops = registry();
    assert!(!ops.is_empty(), "the registry must not be empty");
    for op in &ops {
        let path: Vec<&str> = op["cli"]
            .as_array()
            .expect("cli path")
            .iter()
            .map(|part| part.as_str().expect("path segment"))
            .collect();
        let out = facty()
            .args(&path)
            .arg("--help")
            .output()
            .expect("run the CLI path");
        assert!(
            out.status.success(),
            "{} is in the registry but `facty {} --help` failed",
            op["name"],
            path.join(" ")
        );
    }
}

#[test]
fn the_tool_list_is_exactly_the_registry_entries_marked_for_mcp() {
    let replies = mcp(&[
        initialize(),
        json!({"jsonrpc": "2.0", "id": 2, "method": "tools/list"}),
    ]);
    let listed: Vec<String> = replies
        .iter()
        .find(|reply| reply["id"] == 2)
        .and_then(|reply| reply["result"]["tools"].as_array())
        .expect("a tools/list reply")
        .iter()
        .map(|tool| tool["name"].as_str().expect("tool name").to_string())
        .collect();

    let declared: Vec<String> = registry()
        .iter()
        .filter(|op| op["mcp"] == true)
        .map(|op| op["tool"].as_str().expect("tool name").to_string())
        .collect();

    assert_eq!(listed, declared, "tools/list drifted from the registry");
    assert_eq!(
        listed.len(),
        declared.len(),
        "a tool is advertised twice or not at all"
    );
}

#[test]
fn both_surfaces_return_the_same_bytes_for_one_operation() {
    // `senses_list` needs no analyzer installed, so this holds on any machine.
    let cli = facty()
        .args(["senses", "list"])
        .output()
        .expect("run facty senses list");
    assert!(cli.status.success());
    let cli_text = String::from_utf8_lossy(&cli.stdout).trim_end().to_string();

    let replies = mcp(&[initialize(), call_tool(2, "facty_senses_list", json!({}))]);
    let mcp_text = replies
        .iter()
        .find(|reply| reply["id"] == 2)
        .map(|reply| {
            reply["result"]["content"][0]["text"]
                .as_str()
                .expect("text content")
                .to_string()
        })
        .expect("a tools/call reply");

    assert_eq!(
        cli_text, mcp_text,
        "the surfaces disagree about one operation"
    );
}

#[test]
fn a_tool_outside_the_registry_is_refused() {
    let replies = mcp(&[
        initialize(),
        call_tool(
            2,
            "facty_merge_pull_request",
            json!({"repo": "o/r", "number": 1}),
        ),
    ]);
    let reply = replies
        .iter()
        .find(|reply| reply["id"] == 2)
        .expect("a tools/call reply");
    assert_eq!(
        reply["result"]["isError"], true,
        "a capability outside the registry must not run"
    );
}

/// A harness may ask facty for proposals, and the answer comes back as the
/// typed document rather than as prose. This drives the real stdio server, so it
/// sees what the harness sees: the tool is on the list, and calling it without a
/// pinned answer fails with the flag that would fetch one, not with a shrug.
///
/// The judge itself is proven in `strategy`'s unit tests and was run live
/// against a real tree; what this checks is the wiring from MCP to that code.
#[test]
fn a_harness_can_ask_for_proposals_over_mcp() {
    let dir = std::env::temp_dir().join(format!("facty-mcp-propose-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&dir);
    std::fs::create_dir_all(&dir).expect("scratch");

    for args in [
        vec!["strategy", "goal-create", "a maintainer trusts the merge"],
        vec!["strategy", "opportunity-create", "the verdict is invisible"],
        vec!["strategy", "solution-create", "OPP-1", "keep the decision"],
    ] {
        let mut command = facty();
        command.args(&args).arg("--repo-dir").arg(&dir);
        assert!(command.output().expect("seed the tree").status.success());
    }

    let listed = mcp(&[
        initialize(),
        json!({"jsonrpc":"2.0","id":2,"method":"tools/list"}),
    ]);
    let tools = listed
        .iter()
        .find(|reply| reply["id"] == 2)
        .and_then(|reply| reply["result"]["tools"].as_array().cloned())
        .expect("a tools/list reply");
    assert!(
        tools
            .iter()
            .any(|tool| tool["name"] == "facty_ost_propose_slices"),
        "the tool a harness asks for is on the list"
    );

    let replies = mcp(&[
        initialize(),
        call_tool(
            2,
            "facty_ost_propose_slices",
            json!({"solution": "SOL-1", "repo": dir.to_str().unwrap()}),
        ),
    ]);
    let reply = replies
        .iter()
        .find(|reply| reply["id"] == 2)
        .expect("a tools/call reply");
    assert_eq!(reply["result"]["isError"], true, "{reply}");
    let said = reply["result"]["content"][0]["text"]
        .as_str()
        .unwrap_or_default();
    assert!(
        said.contains("--live") || said.contains("live=true"),
        "an unpinned question names the flag that fetches it: {said}"
    );
}
