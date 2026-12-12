//! An MCP server on stdio: newline-delimited JSON-RPC, tools backed by the
//! same functions the CLI calls.
//!
//! One operation, one implementation. A tool here does not re-implement a
//! check; it calls `facty_gate::pmat`, which is what `facty senses pmat` calls
//! too. That keeps the parity rule in ADR-0010 honest: the surfaces differ in
//! transport, not in behaviour.
//!
//! Protocol notes: stdio MCP is newline-delimited JSON, one message per line,
//! and a message without an `id` is a notification that takes no reply.
//! Everything a tool can fail at is reported inside the result (`isError`),
//! because a JSON-RPC error tells the client the transport broke rather than
//! the analysis.

use std::io::{BufRead, Write};

use serde_json::{Value, json};

use crate::ops;

/// The tools this server exposes, generated from the operation registry.
///
/// Every schema here is resident in the caller's context on every turn, so the
/// list stays short by policy: operations a model may call. The registry decides
/// which those are; this file only renders them. A listed operation may spend one
/// bounded, cached model call of its own — cheaper than the caller reasoning the
/// same thing out inline — but never publishes, merges or runs an unbounded loop.
fn tools() -> Value {
    let tools: Vec<Value> = ops::OPS
        .iter()
        .filter(|op| op.mcp)
        .map(|op| {
            let properties: serde_json::Map<String, Value> = op
                .params
                .iter()
                .map(|p| {
                    (
                        p.name.to_string(),
                        json!({"type": p.kind, "description": p.description}),
                    )
                })
                .collect();
            let required: Vec<&str> = op
                .params
                .iter()
                .filter(|p| p.required)
                .map(|p| p.name)
                .collect();
            json!({
                "name": format!("facty_{}", op.name),
                "description": op.summary,
                "inputSchema": {
                    "type": "object",
                    "properties": properties,
                    "required": required,
                }
            })
        })
        .collect();
    json!(tools)
}

/// Run a tool through the registry, so this server and the CLI share one
/// handler per operation rather than one each.
fn call_tool(name: &str, args: &Value) -> Result<String, String> {
    let op_name = name.strip_prefix("facty_").unwrap_or(name);
    match ops::find(op_name) {
        Some(op) if op.mcp => ops::run(op_name, args),
        _ => Err(format!("unknown tool: {name}")),
    }
}

/// One request in, at most one response out. Pure, so the protocol is testable
/// without a pipe.
pub fn respond(request: &Value) -> Option<Value> {
    let id = request.get("id").cloned();
    let method = request.get("method").and_then(|v| v.as_str()).unwrap_or("");
    let params = request.get("params").cloned().unwrap_or_else(|| json!({}));

    // A message with no id is a notification: handle, never answer.
    let reply = |result: Value| Some(json!({"jsonrpc": "2.0", "id": id.clone(), "result": result}));

    match method {
        "initialize" => reply(json!({
            "protocolVersion": params
                .get("protocolVersion")
                .and_then(|v| v.as_str())
                .unwrap_or("2024-11-05"),
            "capabilities": {"tools": {}},
            "serverInfo": {"name": "facty", "version": env!("CARGO_PKG_VERSION")}
        })),
        "notifications/initialized" | "initialized" => None,
        "ping" => reply(json!({})),
        "tools/list" => reply(json!({"tools": tools()})),
        "tools/call" => {
            let name = params.get("name").and_then(|v| v.as_str()).unwrap_or("");
            let args = params
                .get("arguments")
                .cloned()
                .unwrap_or_else(|| json!({}));
            let result = match call_tool(name, &args) {
                Ok(text) => json!({
                    "content": [{"type": "text", "text": text}],
                    "isError": false
                }),
                Err(message) => json!({
                    "content": [{"type": "text", "text": message}],
                    "isError": true
                }),
            };
            reply(result)
        }
        _ => Some(json!({
            "jsonrpc": "2.0",
            "id": id,
            "error": {"code": -32601, "message": format!("method not found: {method}")}
        })),
    }
}

/// Read requests from stdin until EOF, one JSON document per line.
pub fn serve() -> std::io::Result<()> {
    let stdin = std::io::stdin();
    let mut stdout = std::io::stdout();
    for line in stdin.lock().lines() {
        let line = line?;
        if line.trim().is_empty() {
            continue;
        }
        let request: Value = match serde_json::from_str(&line) {
            Ok(value) => value,
            Err(error) => {
                // Unparseable input still gets an answer: the client is waiting.
                let reply = json!({
                    "jsonrpc": "2.0",
                    "id": Value::Null,
                    "error": {"code": -32700, "message": format!("parse error: {error}")}
                });
                writeln!(stdout, "{reply}")?;
                stdout.flush()?;
                continue;
            }
        };
        if let Some(reply) = respond(&request) {
            writeln!(stdout, "{reply}")?;
            stdout.flush()?;
        }
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn initialize_reports_tools_and_a_version() {
        let reply = respond(&json!({
            "jsonrpc": "2.0",
            "id": 1,
            "method": "initialize",
            "params": {"protocolVersion": "2024-11-05"}
        }))
        .expect("a reply");
        assert_eq!(reply["result"]["protocolVersion"], "2024-11-05");
        assert_eq!(reply["result"]["capabilities"]["tools"], json!({}));
        assert!(reply["result"]["serverInfo"]["version"].is_string());
    }

    #[test]
    fn the_tool_list_is_rendered_from_the_registry() {
        let reply = respond(&json!({"jsonrpc": "2.0", "id": 2, "method": "tools/list"})).unwrap();
        let tools = reply["result"]["tools"].as_array().unwrap();
        let names: Vec<_> = tools.iter().map(|t| t["name"].as_str().unwrap()).collect();
        assert_eq!(
            names,
            [
                "facty_senses_pmat",
                "facty_senses_list",
                "facty_ost_tree",
                "facty_ost_solution_create",
                "facty_ost_experiment_create",
                "facty_ost_evidence_attach",
                "facty_ost_slice",
                "facty_ost_spec_derive",
                "facty_ost_propose_slices",
                "facty_why",
                "facty_diagnose"
            ]
        );
        // A human-only operation is absent by construction, not by omission
        // from this list: the goal and the problem are where intent enters.
        assert!(
            !names.contains(&"facty_ost_goal_create")
                && !names.contains(&"facty_ost_opportunity_create"),
            "a model may propose a bet, not decide what is in the way"
        );
        // The schema comes from the declared parameters, not from this file, and
        // it is looked up by name: an index breaks every time the list grows.
        let required = |name: &str| -> Value {
            tools
                .iter()
                .find(|tool| tool["name"] == name)
                .unwrap_or_else(|| panic!("{name} is not on the list"))["inputSchema"]["required"]
                .clone()
        };
        assert_eq!(required("facty_senses_pmat"), json!(["repo"]));
        assert_eq!(required("facty_ost_tree"), json!([]));
        assert_eq!(required("facty_ost_slice"), json!(["experiment"]));
        assert_eq!(required("facty_why"), json!(["case"]));
    }

    #[test]
    fn a_notification_gets_no_reply() {
        assert!(
            respond(&json!({"jsonrpc": "2.0", "method": "notifications/initialized"})).is_none()
        );
    }

    #[test]
    fn an_unknown_method_is_a_protocol_error_not_a_tool_error() {
        let reply =
            respond(&json!({"jsonrpc": "2.0", "id": 3, "method": "does/not/exist"})).unwrap();
        assert_eq!(reply["error"]["code"], -32601);
    }

    #[test]
    fn a_missing_argument_reports_inside_the_result() {
        let reply = respond(&json!({
            "jsonrpc": "2.0",
            "id": 4,
            "method": "tools/call",
            "params": {"name": "facty_senses_pmat", "arguments": {}}
        }))
        .unwrap();
        assert_eq!(reply["result"]["isError"], true);
        assert!(
            reply["result"]["content"][0]["text"]
                .as_str()
                .unwrap()
                .contains("repo")
        );
    }
}
