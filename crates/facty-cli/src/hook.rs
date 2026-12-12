//! The hook handler: verification the harness invokes, not the agent.
//!
//! Wire protocol: JSON on stdin, exit 0 plus JSON on stdout, stderr for
//! diagnostics. Every path fails open — a hook that crashes must never block
//! the agent — so the only way out of here is `(0, json)`.
//!
//! - `pre_tool` edit: the old/new string pair must keep its delimiter balance.
//!   A mismatch means the post-edit file cannot parse, so the edit is denied
//!   before it touches disk. This is the precise invariant: zero false
//!   positives over three corpora when the port was built.
//! - `pre_tool` write: a whole-file balance check. It reports rather than
//!   denies, because the whole-file signal is noisier than the pair.
//! - `post_agent`: the mechanical layer over the turn's cumulative diff. A deny
//!   comes back as a retry message, so the agent must address the named rule.
//! - `session_start`: the adopted ontology's shape as agent context.

use serde_json::{Value, json};

/// Entry point: stdin text in, always `(0, response)` out.
pub fn run(stdin: &str) -> (i32, Value) {
    let payload: Value = match serde_json::from_str(stdin.trim()) {
        Ok(value) => value,
        // Not ours to judge; the harness fail-opens.
        Err(_) => return (0, json!({})),
    };
    let event = payload["hook_event_name"].as_str().unwrap_or("");
    let response = match event {
        "pre_tool" => {
            let tool = payload["tool_name"].as_str().unwrap_or("");
            if tool.contains("edit") {
                pre_tool_edit(&payload)
            } else if tool.contains("write") {
                pre_tool_write(&payload)
            } else {
                json!({})
            }
        }
        "post_agent" => post_agent(&payload),
        "session_start" => session_start(&payload),
        _ => json!({}),
    };
    (0, response)
}

fn tool_path(payload: &Value) -> String {
    let input = &payload["tool_input"];
    input["file_path"]
        .as_str()
        .or_else(|| input["path"].as_str())
        .unwrap_or_default()
        .to_string()
}

fn lang_for(path: &str) -> &'static str {
    if path.ends_with(".py") {
        "py"
    } else if path.ends_with(".rs") {
        "rust"
    } else if path.ends_with(".go") {
        "go"
    } else {
        "js"
    }
}

fn pre_tool_edit(payload: &Value) -> Value {
    let path = tool_path(payload);
    if !facty_gate::is_code_path(&path) {
        return json!({"decision": "allow"});
    }
    let input = &payload["tool_input"];
    let old = input["old_string"].as_str().unwrap_or("");
    let new = input["new_string"].as_str().unwrap_or("");
    if old.is_empty() || new.is_empty() || old == new {
        return json!({"decision": "allow"});
    }
    let lang = lang_for(&path);
    let added = facty_gate::delimiter_balance(lang, new);
    let deleted = facty_gate::delimiter_balance(lang, old);
    if added < 0 && added != deleted {
        return json!({
            "decision": "deny",
            "reason": format!(
                "unparseable-changeset: the edit orphans closers in {path}: delimiter delta {added} vs {deleted} — the post-edit file cannot parse. Fix the construct before writing it."
            ),
        });
    }
    json!({"decision": "allow"})
}

fn pre_tool_write(payload: &Value) -> Value {
    let path = tool_path(payload);
    if !facty_gate::is_code_path(&path) {
        return json!({"decision": "allow"});
    }
    let content = payload["tool_input"]["content"].as_str().unwrap_or("");
    let imbalance = facty_gate::delimiter_balance(lang_for(&path), content);
    if imbalance != 0 {
        return json!({
            "decision": "allow",
            "system_message": format!(
                "facty: {path} has a delimiter imbalance of {imbalance} — this content probably does not parse."
            ),
        });
    }
    json!({"decision": "allow"})
}

fn post_agent(payload: &Value) -> Value {
    let cwd = payload["cwd"].as_str().unwrap_or(".");
    let diff = git_diff_head(cwd);
    if diff.trim().is_empty() {
        return json!({"decision": "allow"});
    }
    let broken = facty_gate::orphans(&diff);
    if broken.is_empty() {
        return json!({"decision": "allow"});
    }
    let detail = broken
        .iter()
        .map(|d| format!("{}: added {} vs deleted {}", d.path, d.added, d.deleted))
        .collect::<Vec<_>>()
        .join("; ");
    json!({
        "decision": "deny",
        "reason": format!(
            "the changeset orphans closers and cannot parse ({detail}). Fix these files before finishing the turn."
        ),
    })
}

fn git_diff_head(cwd: &str) -> String {
    match std::process::Command::new("git")
        .args(["diff", "HEAD"])
        .current_dir(cwd)
        .output()
    {
        Ok(out) if out.status.success() => String::from_utf8_lossy(&out.stdout).into_owned(),
        _ => String::new(),
    }
}

/// The ontology that belongs to this checkout: `<owner>-<name>` from the git
/// remote first, then the adopted file, then a single named file. Picking the
/// first file alphabetically would hand a project someone else's conventions.
fn ontology_for(cwd: &str) -> Option<facty_gate::Ontology> {
    let dir = std::path::Path::new(cwd);
    if let Some(slug) = remote_slug(cwd)
        && let Some(onto) = load_ontology(&dir.join(format!(".facty/ontologies/{slug}.json")))
    {
        return Some(onto);
    }
    if let Some(onto) = load_ontology(&dir.join(".facty/ontology.json")) {
        return Some(onto);
    }
    let mut files: Vec<std::path::PathBuf> = std::fs::read_dir(dir.join(".facty/ontologies"))
        .ok()
        .into_iter()
        .flatten()
        .filter_map(|e| e.ok().map(|e| e.path()))
        .filter(|p| p.extension().and_then(|e| e.to_str()) == Some("json"))
        .collect();
    files.sort();
    match files.len() {
        1 => load_ontology(&files[0]),
        _ => None,
    }
}

/// `owner/name` from `git remote get-url origin`, as the `owner-name` slug.
fn remote_slug(cwd: &str) -> Option<String> {
    let out = std::process::Command::new("git")
        .args(["remote", "get-url", "origin"])
        .current_dir(cwd)
        .output()
        .ok()?;
    if !out.status.success() {
        return None;
    }
    let url = String::from_utf8_lossy(&out.stdout).trim().to_string();
    let tail = url.split([':', '/']).rev().take(2).collect::<Vec<_>>();
    if tail.len() < 2 {
        return None;
    }
    let name = tail[0].trim_end_matches(".git");
    let owner = tail[1];
    if owner.is_empty() || name.is_empty() {
        return None;
    }
    Some(format!("{owner}-{name}"))
}

fn load_ontology(path: &std::path::Path) -> Option<facty_gate::Ontology> {
    let text = std::fs::read_to_string(path).ok()?;
    facty_gate::Ontology::from_json(&text).ok()
}

fn session_start(payload: &Value) -> Value {
    // The ontology `adopt` wrote. Conventions stay out of sensing prompts;
    // this is the agent-facing layer.
    let cwd = payload["cwd"].as_str().unwrap_or(".");
    let Some(onto) = ontology_for(cwd) else {
        return json!({});
    };
    let mut ctx = format!(
        "Project conventions (measured, from {}):\n- source tree: {}; tests: {} ({})\n",
        onto.repo, onto.source.path_pattern, onto.tests.path_pattern, onto.tests.framework
    );
    if !onto.other.is_empty() {
        ctx.push_str(&format!("- other trees: {}\n", onto.other.join(", ")));
    }
    ctx.push_str(
        "Behaviour changes need covering test changes; the review gate blocks a changeset whose source changes are not accounted for by tests or by the described change.\n",
    );
    json!({"hook_specific_output": {"additional_context": ctx}})
}

#[cfg(test)]
mod tests {
    use super::*;

    fn payload(value: Value) -> String {
        value.to_string()
    }

    #[test]
    fn an_edit_that_orphans_a_closer_is_denied() {
        let (code, response) = run(&payload(json!({
            "hook_event_name": "pre_tool",
            "tool_name": "file_system.edit",
            "tool_input": {"file_path": "src/a.js", "old_string": "foo(function() {", "new_string": "}"}
        })));
        assert_eq!(code, 0);
        assert_eq!(response["decision"], "deny");
        assert!(response["reason"].as_str().unwrap().contains("src/a.js"));
        assert!(response["reason"].as_str().unwrap().contains("orphans"));
    }

    #[test]
    fn a_balanced_swap_is_allowed() {
        let (_, response) = run(&payload(json!({
            "hook_event_name": "pre_tool",
            "tool_name": "file_system.edit",
            "tool_input": {"file_path": "src/a.js", "old_string": "if (a) {", "new_string": "if (b) {"}
        })));
        assert_eq!(response["decision"], "allow");
    }

    #[test]
    fn non_code_edits_are_not_judged() {
        let (_, response) = run(&payload(json!({
            "hook_event_name": "pre_tool",
            "tool_name": "file_system.edit",
            "tool_input": {"file_path": "README.md", "old_string": "a", "new_string": "}{"}
        })));
        assert_eq!(response["decision"], "allow");
    }

    #[test]
    fn a_whole_file_write_reports_imbalance_but_allows() {
        let (_, response) = run(&payload(json!({
            "hook_event_name": "pre_tool",
            "tool_name": "file_system.write_file",
            "tool_input": {"file_path": "src/a.js", "content": "});"}
        })));
        assert_eq!(response["decision"], "allow");
        assert!(
            response["system_message"]
                .as_str()
                .unwrap()
                .contains("imbalance")
        );
    }

    #[test]
    fn session_start_injects_the_adopted_or_named_ontology() {
        let dir = std::env::temp_dir().join(format!("facty-hook-session-{}", std::process::id()));
        std::fs::create_dir_all(dir.join(".facty/ontologies")).unwrap();
        let onto = r#"{"repo":"o/r","source":{"path_pattern":"src/**","language":"python"},
            "tests":{"path_pattern":"tests/**","framework":"pytest"},
            "config":{"path_patterns":[]},"other":["tools/**"]}"#;
        std::fs::write(dir.join(".facty/ontologies/o-r.json"), onto).unwrap();
        let (_, response) = run(&payload(json!({
            "hook_event_name": "session_start",
            "cwd": dir.to_string_lossy()
        })));
        let ctx = response["hook_specific_output"]["additional_context"]
            .as_str()
            .unwrap_or_default();
        assert!(ctx.contains("src/**"), "{response}");
        assert!(ctx.contains("tools/**"), "{response}");
        std::fs::remove_dir_all(&dir).ok();
    }

    #[test]
    fn unknown_events_and_garbage_pass_through() {
        let (code, response) = run(&payload(json!({"hook_event_name": "notification"})));
        assert_eq!(code, 0);
        assert_eq!(response, json!({}));
        let (code, response) = run("not json at all");
        assert_eq!(code, 0);
        assert_eq!(response, json!({}));
    }

    #[test]
    fn a_post_agent_diff_that_orphans_is_denied_and_a_clean_one_allowed() {
        let dir = std::env::temp_dir().join(format!("facty-hook-{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        std::fs::write(dir.join("a.js"), "x = 1;\n").unwrap();
        let git = |args: &[&str]| {
            std::process::Command::new("git")
                .args(["-c", "user.name=t", "-c", "user.email=t@t"])
                .args(args)
                .current_dir(&dir)
                .output()
                .expect("git")
        };
        git(&["init", "-q"]);
        git(&["add", "-A"]);
        git(&["commit", "-qm", "init"]);

        std::fs::write(dir.join("a.js"), "x = 1;\n});\n").unwrap();
        let (_, response) = run(&payload(json!({
            "hook_event_name": "post_agent",
            "cwd": dir.to_string_lossy()
        })));
        assert_eq!(response["decision"], "deny");
        assert!(response["reason"].as_str().unwrap().contains("a.js"));

        std::fs::write(dir.join("a.js"), "x = 2;\n").unwrap();
        let (_, response) = run(&payload(json!({
            "hook_event_name": "post_agent",
            "cwd": dir.to_string_lossy()
        })));
        assert_eq!(response["decision"], "allow");
        std::fs::remove_dir_all(&dir).ok();
    }
}
