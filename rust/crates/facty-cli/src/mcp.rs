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

/// The tools this server exposes. Kept short on purpose: every schema is
/// resident in the caller's context on every turn.
fn tools() -> Value {
    json!([
        {
            "name": "facty_senses_pmat",
            "description": "Deterministic sensing over a repository: function complexity and \
                            self-admitted debt, returned as typed facts. A parser counted these; \
                            no model was involved. Use before reasoning about a diff, and treat \
                            a missing sensor-census fact as 'not measured', not 'clean'.",
            "inputSchema": {
                "type": "object",
                "properties": {
                    "repo": {
                        "type": "string",
                        "description": "Repository directory to analyze"
                    },
                    "bin": {
                        "type": "string",
                        "description": "Analyzer binary path (default: FACTY_PMAT_BIN, then pmat on PATH)"
                    }
                },
                "required": ["repo"]
            }
        },
        {
            "name": "facty_senses_list",
            "description": "Which deterministic sensors this binary can reach, and whether the \
                            analyzer is installed.",
            "inputSchema": {"type": "object", "properties": {}}
        }
    ])
}

fn call_tool(name: &str, args: &Value) -> Result<String, String> {
    match name {
        "facty_senses_list" => {
            let pmat = facty_gate::pmat::Pmat::from_env();
            Ok(if pmat.available() {
                format!("pmat\tavailable\t{}", pmat.bin.display())
            } else {
                format!(
                    "pmat\tmissing\t{}\nhint: put pmat on PATH or set FACTY_PMAT_BIN",
                    pmat.bin.display()
                )
            })
        }
        "facty_senses_pmat" => {
            let repo = args
                .get("repo")
                .and_then(|v| v.as_str())
                .ok_or("`repo` is required")?;
            let pmat = match args.get("bin").and_then(|v| v.as_str()) {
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
            let facts = facty_gate::pmat::facts(&pmat, std::path::Path::new(repo))
                .map_err(|e| e.to_string())?;
            serde_json::to_string_pretty(&facts).map_err(|e| e.to_string())
        }
        other => Err(format!("unknown tool: {other}")),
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
    fn the_tool_list_names_both_sensors_with_a_schema() {
        let reply = respond(&json!({"jsonrpc": "2.0", "id": 2, "method": "tools/list"})).unwrap();
        let tools = reply["result"]["tools"].as_array().unwrap();
        let names: Vec<_> = tools.iter().map(|t| t["name"].as_str().unwrap()).collect();
        assert_eq!(names, ["facty_senses_pmat", "facty_senses_list"]);
        assert_eq!(tools[0]["inputSchema"]["required"][0], "repo");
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
