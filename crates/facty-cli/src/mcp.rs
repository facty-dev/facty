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
    let op_name = op_name(name);
    match ops::find(op_name) {
        Some(op) if op.mcp => ops::run(op_name, args),
        _ => Err(format!("unknown tool: {name}")),
    }
}

/// The registry name behind a tool name.
fn op_name(tool: &str) -> &str {
    tool.strip_prefix("facty_").unwrap_or(tool)
}

/// How many model calls a session's tools may make before the server refuses.
///
/// Generous on purpose: this is a circuit breaker for a loop that has lost the
/// plot, not a budget. A session that needs more says so with
/// `FACTY_MAX_MODEL_CALLS`, and the refusal says the same thing back.
const CALL_LIMIT: u32 = 32;

/// One connection's state: how many of its tools reached a model.
///
/// The limit exists because a tool that spends is cheaper than a caller
/// reasoning the same proposal out inline, which makes it the easiest thing in
/// the server to loop on by accident. Nothing else lives here, so the protocol
/// stays a function of the request.
#[derive(Default)]
pub struct Session {
    spent: u32,
}

impl Session {
    fn limit(&self) -> u32 {
        std::env::var("FACTY_MAX_MODEL_CALLS")
            .ok()
            .and_then(|value| value.trim().parse().ok())
            .unwrap_or(CALL_LIMIT)
    }

    /// Run one tool, counting the ones that can reach a model.
    ///
    /// A refusal spends nothing: the check happens before the handler, so a
    /// session that has hit its limit learns the reason without paying for it.
    fn run(&mut self, name: &str, args: &Value) -> Result<String, String> {
        let spends = ops::find(op_name(name)).is_some_and(|op| op.mcp && op.spends());
        if spends && self.spent >= self.limit() {
            return Err(format!(
                "this session has used its {} model calls (FACTY_MAX_MODEL_CALLS); \
                 nothing was spent. Work from what you already have, or raise the limit.",
                self.limit()
            ));
        }
        let result = call_tool(name, args);
        if spends {
            // Counted whatever the outcome: an attempt that fails after the call
            // still costs, and a session retrying a broken key should stop too.
            self.spent += 1;
        }
        result
    }
}

/// One request in, at most one response out.
pub fn respond_with(session: &mut Session, request: &Value) -> Option<Value> {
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
            let result = match session.run(name, &args) {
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

impl Session {
    /// One request, answered by this session.
    pub fn respond(&mut self, request: &Value) -> Option<Value> {
        respond_with(self, request)
    }
}

/// Read requests from stdin until EOF, one JSON document per line.
pub fn serve() -> std::io::Result<()> {
    let stdin = std::io::stdin();
    let mut stdout = std::io::stdout();
    let mut session = Session::default();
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
        if let Some(reply) = session.respond(&request) {
            writeln!(stdout, "{reply}")?;
            stdout.flush()?;
        }
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    /// One request on a session of its own: the same code the server runs, with
    /// nothing carried between calls.
    fn respond(request: &Value) -> Option<Value> {
        Session::default().respond(request)
    }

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
                "facty_gate",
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

    /// A tool that can reach a model is the easiest thing here to loop on by
    /// accident, so a session stops at its limit and says why. The refusal costs
    /// nothing, and an operation that cannot spend is never refused.
    #[test]
    fn a_session_stops_after_its_model_calls() {
        let mut session = Session::default();
        let spending = json!({
            "jsonrpc": "2.0",
            "id": 5,
            "method": "tools/call",
            "params": {"name": "facty_ost_propose_slices", "arguments": {}}
        });
        for _ in 0..CALL_LIMIT {
            session
                .respond(&spending)
                .expect("each attempt is answered");
        }
        let refused = session.respond(&spending).expect("a refusal is an answer");
        let text = refused["result"]["content"][0]["text"].as_str().unwrap();
        assert!(text.contains("model calls"), "{text}");
        assert!(
            session
                .respond(&json!({"jsonrpc": "2.0", "id": 6, "method": "tools/list"}))
                .is_some(),
            "the limit covers spending, not the protocol"
        );
    }
}
