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
        "pre_agent" => pre_agent(&payload),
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
    // Inside a run — or a session steering one — measure what the turn touched.
    // Advisory: it never denies.
    if slice_id(cwd).is_some() {
        let _ = record_quality(cwd, &diff);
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

/// The reminder that opens every model call in a session that is working a
/// slice: the slice, where the product stands, and whatever the last turn's
/// measurement said.
///
/// `pre_agent` runs before each model call, so this is the cheapest place to
/// keep a long run grounded. It reads; it measures nothing, because the analyzer
/// runs once per turn in `post_agent` and leaves its answer behind.
fn pre_agent(payload: &Value) -> Value {
    let cwd = payload["cwd"].as_str().unwrap_or(".");
    let Some(id) = slice_id(cwd) else {
        return json!({});
    };
    let mut parts = vec![format!(
        "Still working {id}. The gate judges your diff, not your summary of it."
    )];
    if let Some(measured) = last_quality() {
        parts.push(measured);
    }
    json!({"hook_specific_output": {"additional_context": parts.join("\n")}})
}

/// Measure what the turn touched, once, and leave the answer where `pre_agent`
/// can repeat it.
///
/// This is deliberately not a gate: a function that was already over the
/// ceiling stays over it, and a retry loop cannot fix code it did not write.
/// The mechanical gate still denies; this only tells the agent what a parser
/// counted, so the next turn is not written blind.
fn record_quality(cwd: &str, diff: &str) -> Option<String> {
    let touched: Vec<String> = diff
        .lines()
        .filter(|line| line.starts_with("diff --git"))
        .filter_map(|line| line.split(" b/").last())
        .filter(|path| path.ends_with(".rs"))
        .map(str::to_string)
        .collect();
    if touched.is_empty() {
        return None;
    }
    let analyzer = facty_gate::pmat::Pmat::from_env();
    if !analyzer.available() {
        return None;
    }
    let output = std::process::Command::new(&analyzer.bin)
        .args(["analyze", "complexity", "--files"])
        .arg(touched.join(","))
        .arg("--format")
        .arg("json")
        .current_dir(cwd)
        .output()
        .ok()?;
    let text = String::from_utf8_lossy(&output.stdout).into_owned();
    let summary = quality_summary(&text, &touched);
    let path = std::path::Path::new(cwd).join(".facty/tmp/quality.json");
    if let Some(parent) = path.parent() {
        let _ = std::fs::create_dir_all(parent);
    }
    let _ = std::fs::write(
        &path,
        json!({"at": jiff::Timestamp::now().to_string(), "summary": summary}).to_string(),
    );
    Some(summary)
}

/// What a parser counted, in one line a model can act on.
///
/// Pure, so the awkward part — reading an analyzer's JSON without trusting it —
/// is testable without running the analyzer.
fn quality_summary(text: &str, files: &[String]) -> String {
    let violations = serde_json::from_str::<Value>(text)
        .ok()
        .and_then(|value| value["violations"].as_array().map(Vec::len))
        .unwrap_or(0);
    match violations {
        0 => format!(
            "Measured last turn: {} file(s) touched, no function over the complexity ceiling.",
            files.len()
        ),
        count => format!(
            "Measured last turn: {count} function(s) in {} touched file(s) are over the complexity ceiling. \
             Lower them or move the work; the merge path enforces the ceiling over the whole tree.",
            files.len()
        ),
    }
}

fn last_quality() -> Option<String> {
    let root = std::env::var("FACTY_ROOT").unwrap_or_else(|_| ".".into());
    let text = std::fs::read_to_string(std::path::Path::new(&root).join(".facty/tmp/quality.json"))
        .ok()?;
    let value: Value = serde_json::from_str(&text).ok()?;
    value["summary"].as_str().map(str::to_string)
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
    // The adopted file wins, because it is the one the gate is handed. A
    // per-repository file under `.facty/ontologies/` is for checkouts this
    // repository judges from the outside; letting it shadow the adopted one
    // told every session in this repo the conventions of a Python tree that was
    // deleted, which is exactly the failure this order prevents.
    if let Some(onto) = load_ontology(&dir.join(".facty/ontology.json")) {
        return Some(onto);
    }
    if let Some(slug) = remote_slug(cwd)
        && let Some(onto) = load_ontology(&dir.join(format!(".facty/ontologies/{slug}.json")))
    {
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
    let cwd = payload["cwd"].as_str().unwrap_or(".");
    let mut parts: Vec<String> = Vec::new();

    // The slice a run is working, when the harness says which: the stack above
    // it, so the session's goal is one slice and it does not lose the why.
    if let Some(id) = slice_id(cwd)
        && let Some(block) = slice_block(cwd, &id)
    {
        parts.push(block);
    }

    if let Some(conventions) = conventions(cwd) {
        parts.push(conventions);
    }
    parts.push(TOOLS.to_string());

    if parts.is_empty() {
        return json!({});
    }
    json!({"hook_specific_output": {"additional_context": parts.join("\n")}})
}

/// The deterministic tools this checkout serves, in the words an agent needs.
///
/// A reminder, not a substitute for the skill: the point is that the agent does
/// not have to guess at what the engine would say, and does not reason out an
/// answer the engine can give with an artifact attached.
const TOOLS: &str = "The deterministic tools you have, through the `facty` MCP server:
- `facty_ost_slice <EXP-n>` — why a slice exists: the outcome, the problems
  between it and the slice, the solution, the signal, the evidence, its stage.
- `facty_ost_tree` — the whole tree, when you need the neighbours.
- `facty_ost_spec_derive <EXP-n>` — what the slice entails in this repository.
- `facty_senses_pmat` — measured complexity and self-admitted debt, not opinion.
- `facty_why <decision.json>` — a verdict explained: claims, the evidence that
  retired them, the remedy.
- `facty_ost_propose_slices <SOL-n>` — candidate slices for a solution, judged by the
  tree before you see them.
- `facty_gate <case-dir> <ontology>` — judge a changeset before you hand it over:
  the same decision the gate reaches on a pull request, from the cache unless
  `live` says to pay for a miss.
Quote what one of them says rather than paraphrasing it. `facty gate` judges a
changeset; `facty why` explains the judgement. Neither is yours to overrule.
";

fn conventions(cwd: &str) -> Option<String> {
    // The ontology `adopt` wrote. Conventions stay out of sensing prompts; this
    // is the agent-facing layer.
    let onto = ontology_for(cwd)?;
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
    Some(ctx)
}

/// Which slice this session is working, if any.
///
/// The harness exports `FACTY_SLICE`; a person steering a run does not, so the
/// branch does the telling. Working a `facty/EXP-n` branch — in its worktree, or
/// after checking it out to steer — is the same statement as being handed that
/// brief, and it means a human session gets the same hooks an agent one does.
fn slice_id(cwd: &str) -> Option<String> {
    if let Ok(id) = std::env::var("FACTY_SLICE")
        && !id.trim().is_empty()
    {
        return Some(id.trim().to_string());
    }
    let branch = std::process::Command::new("git")
        .args(["rev-parse", "--abbrev-ref", "HEAD"])
        .current_dir(cwd)
        .output()
        .ok()?;
    slice_from_branch(&String::from_utf8_lossy(&branch.stdout))
}

/// `facty/EXP-7` is a slice; `main` is not.
fn slice_from_branch(branch: &str) -> Option<String> {
    let name = branch.trim();
    let id = name.strip_prefix("facty/")?;
    match id.starts_with("EXP-") && id.len() > 4 {
        true => Some(id.to_string()),
        false => None,
    }
}

/// The stack above one slice, as prose, when the tree states it.
fn slice_block(cwd: &str, id: &str) -> Option<String> {
    let tree = facty_store::strategy::StrategyStore::open(cwd)
        .load()
        .ok()
        .flatten()?;
    let lineage = crate::run::lineage(&tree, id);
    match lineage.trim().is_empty() {
        true => None,
        false => Some(format!("You are working one slice, {id}.\n\n{lineage}\n")),
    }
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

    /// Even with no ontology, a session is told which deterministic tools it
    /// has: the reminder is the point, and a checkout mid-adoption still has
    /// the engine.
    #[test]
    fn session_start_reminds_the_agent_of_the_deterministic_tools() {
        let dir = std::env::temp_dir().join(format!("facty-hook-tools-{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        let reply = run(&payload(json!({
            "hook_event_name": "session_start",
            "cwd": dir.to_str().unwrap(),
            "source": "startup",
        })));
        assert_eq!(reply.0, 0);
        let ctx = reply.1["hook_specific_output"]["additional_context"]
            .as_str()
            .unwrap_or_default();
        assert!(ctx.contains("facty_ost_slice"), "{ctx}");
        assert!(
            ctx.contains("yours to overrule"),
            "the reminder says the judgement is not the agent's: {ctx}"
        );
    }

    /// A run tells the hook which slice it is on, and the hook opens the session
    /// with the stack above it.
    #[test]
    fn a_named_slice_opens_the_session_with_its_stack() {
        let dir = std::env::temp_dir().join(format!("facty-hook-slice-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(&dir).unwrap();
        facty_store::strategy::StrategyStore::open(&dir)
            .edit(|tree| {
                tree.set_goal("a maintainer trusts the merge", None, None)?;
                tree.add_opportunity(
                    "the verdict is invisible",
                    None,
                    facty_model::ost::OpportunityStatus::Supported,
                )?;
                tree.add_solution("OPP-1", "keep the decision", None)?;
                tree.add_slice(
                    "SOL-1",
                    "a change names its slice",
                    None,
                    facty_model::ost::PassSignal {
                        measure: "pull requests naming a slice".into(),
                        threshold: facty_model::ost::Threshold::AtLeast(1.0),
                        source: "reviews:ready".into(),
                    },
                )?;
                Ok(())
            })
            .expect("seed a slice");

        let block = slice_block(dir.to_str().unwrap(), "EXP-1").expect("the stack");
        assert!(
            block.contains("You are working one slice, EXP-1"),
            "{block}"
        );
        assert!(block.contains("the verdict is invisible"), "{block}");
        assert!(
            slice_block(dir.to_str().unwrap(), "EXP-9").is_none(),
            "an unknown slice adds nothing"
        );
    }

    /// The analyzer's JSON, read for the one number a model can act on. A run
    /// reads an artifact, not an opinion, and a tool that answers something else
    /// entirely must not become a violation.
    #[test]
    fn the_quality_summary_counts_what_the_analyzer_reported() {
        let files = vec!["a.rs".to_string(), "b.rs".to_string()];
        let clean = quality_summary(r#"{"violations": []}"#, &files);
        assert!(clean.contains("no function over"), "{clean}");
        assert!(clean.contains("2 file(s)"), "{clean}");

        let two = quality_summary(
            r#"{"violations": [{"function": "a"}, {"function": "b"}]}"#,
            &files,
        );
        assert!(two.contains("2 function(s)"), "{two}");
        assert!(
            two.contains("merge path"),
            "it says where the ceiling is enforced: {two}"
        );

        let garbage = quality_summary("not json at all", &files);
        assert!(garbage.contains("no function over"), "{garbage}");
    }

    /// The reminder is only for a session that is working a slice: an ordinary
    /// session gets no extra context on every model call.
    #[test]
    fn the_turn_reminder_stays_quiet_outside_a_run() {
        let reply = run(&payload(json!({
            "hook_event_name": "pre_agent",
            "cwd": "/tmp",
            "agent_name": "default",
        })));
        assert_eq!(reply.0, 0);
        assert_eq!(reply.1, json!({}));
    }

    /// A branch is how a person says which slice they are steering: the harness
    /// exports an env var, and a human checks out the run's branch.
    #[test]
    fn a_run_branch_names_its_slice_and_anything_else_does_not() {
        assert_eq!(slice_from_branch("facty/EXP-7\n").as_deref(), Some("EXP-7"));
        assert_eq!(
            slice_from_branch("facty/EXP-12"),
            Some("EXP-12".to_string())
        );
        assert_eq!(slice_from_branch("main"), None);
        assert_eq!(slice_from_branch("facty/feature-1"), None);
        assert_eq!(slice_from_branch("facty/"), None);
    }

    /// The adopted ontology is the one the gate is handed, so it is the one a
    /// session is told about — even when a per-repository file with the same
    /// slug is sitting next to it. This repository had both, and the stale one
    /// described `src/**` and `tests/**` for a tree that is now `crates/**`.
    #[test]
    fn the_adopted_ontology_wins_over_a_slug_file() {
        let dir = std::env::temp_dir().join(format!("facty-hook-adopted-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(dir.join(".facty/ontologies")).unwrap();
        write_ontology(&dir.join(".facty/ontology.json"), "crates/**", "cargo test");
        write_ontology(
            &dir.join(".facty/ontologies/facty-dev-facty.corpus.json"),
            "src/**",
            "pytest",
        );

        let onto = ontology_for(dir.to_str().unwrap()).expect("an ontology");
        assert_eq!(onto.source.path_pattern, "crates/**");
        assert_eq!(onto.tests.framework, "cargo test");

        // With no adopted file, the single named one is still usable: that is
        // how a checkout judged from the outside is served.
        std::fs::remove_file(dir.join(".facty/ontology.json")).unwrap();
        let named = ontology_for(dir.to_str().unwrap()).expect("the named file");
        assert_eq!(named.source.path_pattern, "src/**");
        std::fs::remove_dir_all(&dir).ok();
    }

    fn write_ontology(path: &std::path::Path, source: &str, framework: &str) {
        let doc = json!({
            "repo": "facty-dev/facty",
            "source": {"path_pattern": source, "language": "rust"},
            "tests": {
                "path_pattern": "tests/**",
                "extra_patterns": [],
                "framework": framework,
                "assertion_tokens": ["assert!"]
            },
            "config": {"path_patterns": ["*.md"]},
            "other": []
        });
        std::fs::write(path, doc.to_string()).expect("write an ontology");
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
