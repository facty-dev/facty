//! Sensed claims, replayed from the disk cache.
//!
//! The gate's only model call is a narrow typed question; its answer is
//! cached on disk keyed by `sha256("<backend>|text|<prompt>")[:16]`, exactly
//! like `sensing.py`. Replaying the cache makes the full gate deterministic
//! and keyless — the same evidence in, the same verdict out — and it is what
//! lets the Rust arm run the bench corpora without a model call.

use std::path::{Path, PathBuf};

use regex::Regex;
use sha2::{Digest, Sha256};

use crate::GateError;

fn read_cache(path: &std::path::Path) -> Result<String, GateError> {
    let text = std::fs::read_to_string(path).map_err(|e| GateError::Io(path.to_path_buf(), e))?;
    let parsed: serde_json::Value = serde_json::from_str(&text)
        .map_err(|e| GateError::Ontology(format!("bad cache entry {}: {e}", path.display())))?;
    parsed
        .get("text")
        .and_then(|t| t.as_str())
        .map(str::to_string)
        .ok_or_else(|| GateError::Ontology(format!("cache entry has no text: {}", path.display())))
}

pub struct SenseCache {
    pub dir: PathBuf,
    pub backend: String,
    pub model: String,
    pub live: bool,
    pub api_key: Option<String>,
    /// Prompt + completion tokens paid by this process. A cache hit adds
    /// nothing: the decision costs no model call, whatever it cost to pin.
    tokens: std::sync::atomic::AtomicU64,
    /// Ask the provider for a JSON object reply. Off by default: the gate's
    /// claims are read as short text, and only a proposal needs a document.
    /// The cache key does not include it, because the prompt already says what
    /// shape the answer takes.
    pub json: bool,
}

impl SenseCache {
    pub fn new(dir: &Path) -> SenseCache {
        let backend = std::env::var("FACTY_SENSE_BACKEND").unwrap_or_else(|_| "pydantic".into());
        SenseCache {
            dir: dir.to_path_buf(),
            backend,
            model: model_from_project(),
            live: std::env::var("FACTY_SENSE")
                .map(|v| v == "live")
                .unwrap_or(false),
            api_key: api_key(),
            tokens: std::sync::atomic::AtomicU64::new(0),
            json: false,
        }
    }

    /// The same cache, asking for a JSON object reply.
    ///
    /// A provider that supports JSON mode then returns a parseable object or an
    /// error, instead of prose with a document somewhere inside it. It is a
    /// request, not a guarantee: the caller still validates the keys it needs,
    /// because a provider that ignores the flag is a provider, not a bug.
    pub fn json(&self) -> SenseCache {
        SenseCache {
            dir: self.dir.clone(),
            backend: self.backend.clone(),
            model: self.model.clone(),
            live: self.live,
            api_key: self.api_key.clone(),
            tokens: std::sync::atomic::AtomicU64::new(self.tokens()),
            json: true,
        }
    }

    /// Tokens this cache has paid for, prompt plus completion.
    pub fn tokens(&self) -> u64 {
        self.tokens.load(std::sync::atomic::Ordering::Relaxed)
    }

    /// Whether this claim is already on disk. The gate counts a model call
    /// only when the answer has to be fetched.
    pub fn is_cached(&self, prompt: &str) -> bool {
        self.cache_path(&format!("{}|text|{}", self.backend, prompt))
            .exists()
    }

    /// Pin a reply for a prompt, so the next read of it replays without a call.
    ///
    /// This is how a proposal gets agreed once and then costs nothing: the same
    /// prompt hashes to the same key, [`text`](Self::text) finds it, and the
    /// answer is the one somebody accepted rather than a new one. It is also how
    /// a test states what the model said without a network.
    pub fn remember(&self, prompt: &str, text: &str) -> Result<(), GateError> {
        let key = format!("{}|text|{}", self.backend, prompt);
        let path = self.cache_path(&key);
        let payload = serde_json::json!({"key": key, "text": text});
        std::fs::create_dir_all(&self.dir).map_err(|e| GateError::Io(self.dir.clone(), e))?;
        std::fs::write(&path, payload.to_string()).map_err(|e| GateError::Io(path, e))
    }

    /// Read the cached response, or fetch it when live sensing is enabled
    /// (writing the cache so the next run replays without a model call).
    pub fn text(&self, prompt: &str) -> Result<String, GateError> {
        let key = format!("{}|text|{}", self.backend, prompt);
        let path = self.cache_path(&key);
        if path.exists() {
            return read_cache(&path);
        }
        if !self.live {
            // Not an I/O accident: the claim is simply not pinned, and the
            // caller turns that into an "unproven" verdict.
            // The cache key names the claim without quoting case content.
            let key = path
                .file_stem()
                .and_then(|s| s.to_str())
                .unwrap_or("unknown")
                .to_string();
            return Err(GateError::Unpinned(key));
        }
        let text = self.fetch(prompt)?;
        let payload = serde_json::json!({"key": key, "text": text});
        std::fs::create_dir_all(&self.dir).map_err(|e| GateError::Io(self.dir.clone(), e))?;
        std::fs::write(&path, payload.to_string()).map_err(|e| GateError::Io(path.clone(), e))?;
        Ok(text)
    }

    fn cache_path(&self, key: &str) -> PathBuf {
        let mut hasher = Sha256::new();
        hasher.update(key.as_bytes());
        let digest = hasher.finalize();
        let hex: String = digest.iter().map(|b| format!("{b:02x}")).collect();
        self.dir.join(format!("{}.json", &hex[..16]))
    }

    /// The endpoint, overridable for a local or self-hosted provider.
    ///
    /// The shim's point is coherence, not fashion: facty's own typed calls should
    /// be made by the model the session is working with, so a proposal and the
    /// agent reading it do not disagree by accident. Provider choice beyond that
    /// is ADR-0026's open experiment; this is the one line that makes a local
    /// server possible today.
    fn endpoint(&self) -> String {
        std::env::var("FACTY_PROVIDER_BASE_URL")
            .unwrap_or_else(|_| "https://api.mistral.ai/v1".to_string())
    }

    /// The shared HTTP agent: one connection pool, a 240 s budget per call,
    /// and 4xx/5xx left as responses so the caller can quote the API's message.
    fn agent() -> ureq::Agent {
        ureq::Agent::config_builder()
            .timeout_global(Some(std::time::Duration::from_secs(240)))
            .http_status_as_error(false)
            .build()
            .into()
    }

    /// The request body. Separate from the call so a test can state what is sent
    /// without a network, which is the only way to know the flag is on.
    fn body(&self, prompt: &str, max_tokens: u64) -> serde_json::Value {
        let mut body = serde_json::json!({
            "model": self.model,
            "messages": [{"role": "user", "content": prompt}],
            "temperature": 0.0,
            "max_tokens": max_tokens,
            "reasoning_effort": "max",
        });
        if self.json {
            body["response_format"] = serde_json::json!({"type": "json_object"});
        }
        body
    }

    /// One narrow, typed chat call on the Mistral API, retrying with a larger
    /// budget when reasoning consumes the completion (deepseek reasons first).
    fn fetch(&self, prompt: &str) -> Result<String, GateError> {
        let key = self
            .api_key
            .as_deref()
            .ok_or_else(|| GateError::Sense("MISTRAL_API_KEY is not set".into()))?;
        let mut last = String::new();
        // Two rounds: reasoning occasionally runs to the end of the budget on
        // a prompt it could answer, and a second pass usually lands.
        for _round in 0..2 {
            for max_tokens in [8000u64, 16000, 32000, 64000] {
                let body = self.body(prompt, max_tokens);
                // Status codes are read below rather than turned into errors, so
                // the API's own message survives into ours (ureq 3's
                // `Error::StatusCode` carries the code only).
                let agent = Self::agent();
                let mut response = match agent
                    .post(format!("{}/chat/completions", self.endpoint()))
                    .header("Authorization", &format!("Bearer {key}"))
                    .header("Content-Type", "application/json")
                    .send_json(&body)
                {
                    Ok(response) => response,
                    Err(e) => return Err(GateError::Sense(e.to_string())),
                };
                let status = response.status().as_u16();
                let text = response
                    .body_mut()
                    .read_to_string()
                    .map_err(|e| GateError::Sense(e.to_string()))?;
                if status >= 300 {
                    return Err(GateError::Sense(format!(
                        "HTTP {status}: {}",
                        &text[..text.len().min(300)]
                    )));
                }
                let payload: serde_json::Value =
                    serde_json::from_str(&text).map_err(|e| GateError::Sense(e.to_string()))?;
                let used = payload["usage"]["prompt_tokens"].as_u64().unwrap_or(0)
                    + payload["usage"]["completion_tokens"].as_u64().unwrap_or(0);
                self.tokens
                    .fetch_add(used, std::sync::atomic::Ordering::Relaxed);
                let content = &payload["choices"][0]["message"]["content"];
                let text = match content {
                    serde_json::Value::String(s) => s.clone(),
                    serde_json::Value::Array(parts) => parts
                        .iter()
                        .filter_map(|p| p.get("text").and_then(|t| t.as_str()))
                        .collect::<Vec<_>>()
                        .join(""),
                    _ => String::new(),
                };
                if !text.trim().is_empty() {
                    return Ok(text);
                }
                last = "reasoning consumed the completion budget".into();
            }
        }
        Err(GateError::Sense(last))
    }

    /// The cached raw response for a prompt, or an error (a missing entry is
    /// a hard failure in cache mode, like the Python).
    pub fn read(&self, prompt: &str) -> Result<String, GateError> {
        let key = format!("{}|text|{}", self.backend, prompt);
        let mut hasher = Sha256::new();
        hasher.update(key.as_bytes());
        let digest = hasher.finalize();
        let hex: String = digest.iter().map(|b| format!("{b:02x}")).collect();
        let path = self.dir.join(format!("{}.json", &hex[..16]));
        read_cache(&path)
    }
}

fn evidence_text(case_dir: &Path, file: &str) -> Result<String, GateError> {
    let path = case_dir.join("evidence").join(file);
    crate::read_normalized(&path)
}

fn take_chars(text: &str, limit: usize) -> String {
    text.chars().take(limit).collect()
}

#[derive(Debug, Clone, PartialEq)]
pub struct DescriptionClaim {
    pub matched: bool,
    pub quote: String,
}

/// Parse the evidence-bearing description claim. A false verdict without a
/// verbatim quote is not actionable (it fires nothing) — the Python gate
/// accepted the bare boolean, which is how a false block could rest on a
/// single uncheckable read.
pub fn description_claim(text: &str) -> DescriptionClaim {
    static RE: std::sync::OnceLock<Regex> = std::sync::OnceLock::new();
    let re = RE
        .get_or_init(|| Regex::new(r#"(?is)"descriptionMatchesDiff"\s*:\s*(true|false)"#).unwrap());
    let matched = re
        .captures(text)
        .map(|c| c[1].eq_ignore_ascii_case("true"))
        .unwrap_or(true);
    static QUOTE: std::sync::OnceLock<Regex> = std::sync::OnceLock::new();
    let qre =
        QUOTE.get_or_init(|| Regex::new(r#"(?is)"quote"\s*:\s*"((?:[^"\\]|\\.)*)""#).unwrap());
    let quote = qre
        .captures(text)
        .map(|c| c[1].replace("\\n", " ").replace("\\\"", "\""))
        .unwrap_or_default();
    DescriptionClaim { matched, quote }
}

/// A second, independent check of a proposed contradiction: the quote is put
/// back against the body and the diff, and the model must confirm or refute it.
pub fn corroboration_prompt(case_dir: &Path, quote: &str) -> Result<String, GateError> {
    let diff = evidence_text(case_dir, "diff.patch")?;
    let diff = take_chars(&diff, 8000);
    Ok(format!(
        "Answer ONE question about this pull request. A previous check claimed the PR description contradicts the diff, quoting:\n\n\
\"{quote}\"\n\n\
Diff:\n{diff}\n\n\
Does that quoted text actually contradict what this diff does? If the quote is absent from the description, is a general statement the diff fulfils, or the diff is consistent with it, answer false.\n\n\
Answer with exactly this JSON: {{\"confirmed\": true | false}}"
    ))
}

pub fn corroborated(text: &str) -> bool {
    static RE: std::sync::OnceLock<Regex> = std::sync::OnceLock::new();
    let re = RE.get_or_init(|| Regex::new(r#"(?is)"confirmed"\s*:\s*(true|false)"#).unwrap());
    re.captures(text)
        .map(|c| c[1].eq_ignore_ascii_case("true"))
        .unwrap_or(false)
}

/// The coverage answer ANDed over the behavioral source files; a missing key
/// defaults to true (Python's `cov.get(p, True)`).
pub fn coverage_all(text: &str, behavioral: &[String]) -> bool {
    static BLOCK: std::sync::OnceLock<Regex> = std::sync::OnceLock::new();
    static PAIR: std::sync::OnceLock<Regex> = std::sync::OnceLock::new();
    let block = BLOCK.get_or_init(|| Regex::new(r#"(?s)"coverage"\s*:\s*\{(.*?)\}"#).unwrap());
    let pair = PAIR.get_or_init(|| Regex::new(r#""([^"]+)"\s*:\s*(true|false)"#).unwrap());
    let mut cov: std::collections::BTreeMap<String, bool> = std::collections::BTreeMap::new();
    if let Some(caps) = block.captures(text) {
        for p in pair.captures_iter(&caps[1]) {
            cov.insert(p[1].to_string(), p[2].eq_ignore_ascii_case("true"));
        }
    }
    behavioral
        .iter()
        .all(|p| cov.get(p).copied().unwrap_or(true))
}

/// The description prompt, verbatim from `_sense_description`.
pub fn description_prompt(case_dir: &Path) -> Result<String, GateError> {
    let title = evidence_text(case_dir, "title.txt")?.trim().to_string();
    let body = evidence_text(case_dir, "body.md")?;
    let diff = evidence_text(case_dir, "diff.patch")?;
    let body = if body.is_empty() {
        "(empty)".to_string()
    } else {
        take_chars(&body, 6000)
    };
    let diff = take_chars(&diff, 6000);
    Ok(format!(
        "Answer ONE question about this pull request.\n\n\
Does the PR description make any claim that the diff CONTRADICTS — does it say the change is one thing while the diff shows another? A terse or autogenerated description that merely omits detail is NOT a contradiction.\n\n\
PR title: {title}\n\n\
PR body:\n{body}\n\n\
Diff:\n{diff}\n\n\
If (and only if) it contradicts, quote the exact sentence(s) from the body that the diff contradicts. A claim you cannot quote from the body is not a contradiction.\n\n\
Answer with exactly this JSON: {{\"descriptionMatchesDiff\": true | false, \"quote\": \"<verbatim sentence(s) from the body, or empty>\"}}"
    ))
}

fn diff_blocks(diff: &str) -> Vec<&str> {
    static BLOCK: std::sync::OnceLock<Regex> = std::sync::OnceLock::new();
    let re = BLOCK.get_or_init(|| Regex::new(r"(?m)^diff --git a/\S+ b").unwrap());
    let starts: Vec<usize> = re.find_iter(diff).map(|m| m.start()).collect();
    let mut bounds = starts.clone();
    bounds.push(diff.len());
    bounds.windows(2).map(|w| &diff[w[0]..w[1]]).collect()
}

fn block_path(block: &str) -> Option<String> {
    static PATH: std::sync::OnceLock<Regex> = std::sync::OnceLock::new();
    let re = PATH.get_or_init(|| Regex::new(r"(?m)^diff --git a/\S+ b/(\S+)$").unwrap());
    let first = block.lines().next().unwrap_or("");
    re.captures(first).map(|c| c[1].to_string())
}

/// The hunks for the given files with a per-file budget — `_file_hunks`.
pub fn file_hunks(diff: &str, paths: &[String], per_file: usize, total: usize) -> String {
    let mut out = String::new();
    let mut spent = 0usize;
    for block in diff_blocks(diff) {
        let Some(path) = block_path(block) else {
            continue;
        };
        if !paths.contains(&path) {
            continue;
        }
        if spent >= total {
            out.push_str(&format!("(diff for {path} truncated: budget spent)\n"));
            continue;
        }
        let piece: String = block.chars().take(per_file).collect();
        spent += piece.chars().count();
        out.push_str(&piece);
    }
    out
}

/// Source files whose hunks contain actual code changes — `_behavioral_src_files`.
pub fn behavioral_src_files(diff: &str, src_files: &[String]) -> Vec<String> {
    let mut out = Vec::new();
    for block in diff_blocks(diff) {
        let Some(path) = block_path(block) else {
            continue;
        };
        if src_files.contains(&path) && has_behavioral_line(block) {
            out.push(path);
        }
    }
    out
}

/// Whether a block changes a line that does something. A blank line, a comment
/// and a `+++`/`---` header all change nothing a reader would call behaviour.
fn has_behavioral_line(block: &str) -> bool {
    block.lines().any(|line| {
        let Some(rest) = changed_line(line) else {
            return false;
        };
        let trimmed = rest.trim();
        !trimmed.is_empty() && !is_comment(trimmed)
    })
}

/// The content of an added or removed line; `None` for context and headers.
fn changed_line(line: &str) -> Option<&str> {
    if line.starts_with("+++") || line.starts_with("---") {
        return None;
    }
    line.strip_prefix('+').or_else(|| line.strip_prefix('-'))
}

fn is_comment(trimmed: &str) -> bool {
    trimmed.starts_with("//")
        || trimmed.starts_with("/*")
        || trimmed.starts_with('*')
        || trimmed.starts_with('#')
}

/// `json.dumps(list, indent=1)` — the byte shape the cached prompt used.
pub fn python_json_list(items: &[String]) -> String {
    if items.is_empty() {
        return "[]".into();
    }
    let mut out = String::from("[\n");
    for (i, item) in items.iter().enumerate() {
        let quoted = serde_json::to_string(item).expect("path serializes");
        out.push_str(&format!(" {quoted}"));
        if i + 1 < items.len() {
            out.push(',');
        }
        out.push('\n');
    }
    out.push(']');
    out
}

/// The coverage prompt, verbatim from `_sense_coverage`.
pub fn coverage_prompt(
    case_dir: &Path,
    diff: &str,
    src_files: &[String],
    test_files: &[String],
    behavioral: &[String],
) -> Result<String, GateError> {
    let title = evidence_text(case_dir, "title.txt")?.trim().to_string();
    let body = evidence_text(case_dir, "body.md")?;
    let body = if body.is_empty() {
        "(empty)".to_string()
    } else {
        take_chars(&body, 6000)
    };
    let src_hunks = {
        let h = file_hunks(diff, src_files, 1500, 6000);
        if h.is_empty() {
            "(no source hunks visible)".to_string()
        } else {
            h
        }
    };
    let test_hunks = {
        let h = file_hunks(diff, test_files, 1000, 4000);
        if h.is_empty() {
            "(no test hunks visible)".to_string()
        } else {
            h
        }
    };
    let _ = behavioral;
    Ok(format!(
        "Answer ONE question about this pull request. Answer only from the evidence.\n\n\
Here are the SOURCE changes from the diff (hunks for source files only):\n{src_hunks}\n\n\
Here are the TEST changes from the diff (hunks for test files only):\n{test_hunks}\n\n\
For EACH changed source file listed below, decide separately: is THIS file's change accounted for?\n\
Accounted for means EITHER the changed TEST files in this diff exercise or verify it, OR it is an implementation detail of the change the PR's description says it makes (a file the description's fix necessarily touches).\n\
A source file whose change is NOT exercised by any changed test AND is NOT part of the change the PR describes — an unrelated change the description does not mention — gets false.\n\n\
Changed source files:\n{src}\n\n\
PR title: {title}\n\n\
PR body:\n{body}\n\n\
Answer with exactly this JSON: {{\"coverage\": {{ \"<path>\": true | false, ... }} }} — one boolean per listed source file, keyed by path, no other keys.",
        src = python_json_list(src_files)
    ))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn claims_are_evidence_bearing() {
        let with_quote = description_claim(
            r#"{"descriptionMatchesDiff": false, "quote": "This PR removes the cache layer."}"#,
        );
        assert!(!with_quote.matched);
        assert!(with_quote.quote.contains("cache layer"));

        let bare = description_claim(r#"{"descriptionMatchesDiff": false}"#);
        assert!(!bare.matched);
        assert!(bare.quote.is_empty());

        let matched = description_claim(r#"{"descriptionMatchesDiff": true, "quote": ""}"#);
        assert!(matched.matched);
    }

    #[test]
    fn corroboration_is_parsed_strictly() {
        assert!(corroborated(r#"{"confirmed": true}"#));
        assert!(!corroborated(r#"{"confirmed": false}"#));
        assert!(!corroborated("no json here"));
    }
}

/// The key to call with: the environment, then the dotenv Vibe itself loads.
///
/// Measured 2026-12-12: an MCP child is spawned with twelve environment
/// variables and no `MISTRAL_API_KEY`, so a session that exported one still
/// leaves the server unable to call a model. Reading the file the tool that
/// spawns us already reads is what makes `facty mcp` able to sense or propose at
/// all. The value is never logged, echoed, or written anywhere.
pub fn api_key() -> Option<String> {
    if let Some(key) = non_empty(std::env::var("MISTRAL_API_KEY").ok()) {
        return Some(key);
    }
    dotenv_value(&vibe_home().join(".env"), "MISTRAL_API_KEY")
}

fn non_empty(value: Option<String>) -> Option<String> {
    value.filter(|value| !value.trim().is_empty())
}

fn vibe_home() -> std::path::PathBuf {
    match std::env::var("VIBE_HOME") {
        Ok(home) if !home.trim().is_empty() => std::path::PathBuf::from(home),
        _ => match std::env::var("HOME") {
            Ok(home) => std::path::PathBuf::from(home).join(".vibe"),
            Err(_) => std::path::PathBuf::from(".vibe"),
        },
    }
}

/// One `KEY=VALUE` out of a dotenv file: comments and blanks skipped, `export`
/// tolerated, surrounding quotes stripped. Anything fancier is a shell's job.
pub fn dotenv_value(path: &std::path::Path, key: &str) -> Option<String> {
    let text = std::fs::read_to_string(path).ok()?;
    text.lines().find_map(|line| {
        let line = line.trim();
        if line.is_empty() || line.starts_with('#') {
            return None;
        }
        let line = line.strip_prefix("export ").unwrap_or(line);
        let (name, value) = line.split_once('=')?;
        if name.trim() != key {
            return None;
        }
        let value = value.trim().trim_matches('"').trim_matches('\'').trim();
        match value.is_empty() {
            true => None,
            false => Some(value.to_string()),
        }
    })
}

/// The model to call: explicit, then the session's, then the built-in default.
///
/// `FACTY_MODEL` is the explicit override and wins. Without it, the project's
/// `.vibe/config.toml` names the model the harness is pinned to — read from the
/// file rather than the environment, because an MCP child does not inherit the
/// session's environment (measured 2026-12-12). Coherence between the typed call
/// and the agent is the reason to prefer the session's model over a default.
pub fn model_from_project() -> String {
    if let Ok(model) = std::env::var("FACTY_MODEL")
        && !model.trim().is_empty()
    {
        return model;
    }
    std::env::var("FACTY_ROOT")
        .ok()
        .and_then(|root| {
            std::fs::read_to_string(std::path::Path::new(&root).join(".vibe/config.toml")).ok()
        })
        .and_then(|text| active_model(&text))
        .unwrap_or_else(|| "deepseek-v4-1-flash-1017".to_string())
}

/// `active_model = "…"`, the one line of Vibe's config that names the model a
/// session runs on.
pub fn active_model(config: &str) -> Option<String> {
    config.lines().find_map(|line| {
        let rest = line.trim().strip_prefix("active_model")?.trim_start();
        let value = rest.strip_prefix('=')?.trim();
        let value = value.strip_prefix('"')?.split('"').next()?;
        match value.trim().is_empty() {
            true => None,
            false => Some(value.to_string()),
        }
    })
}

#[cfg(test)]
mod project_tests {
    use super::{active_model, dotenv_value};

    /// The dotenv Vibe loads is plain `KEY=VALUE`, and this reads exactly that —
    /// with quotes, `export`, comments and blanks tolerated, nothing evaluated.
    #[test]
    fn the_vibe_dotenv_is_read_as_a_plain_map() {
        let dir = std::env::temp_dir().join(format!("facty-dotenv-{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        let path = dir.join(".env");
        std::fs::write(
            &path,
            "# a comment\nexport MISTRAL_API_KEY=\"abc123\"\nOTHER=x\nEMPTY=\n",
        )
        .unwrap();

        assert_eq!(
            dotenv_value(&path, "MISTRAL_API_KEY").as_deref(),
            Some("abc123")
        );
        assert_eq!(dotenv_value(&path, "OTHER").as_deref(), Some("x"));
        assert_eq!(
            dotenv_value(&path, "EMPTY"),
            None,
            "an empty value is absent"
        );
        assert_eq!(dotenv_value(&path, "MISSING"), None);
        assert_eq!(dotenv_value(&dir.join("nope"), "MISTRAL_API_KEY"), None);
        std::fs::remove_dir_all(&dir).ok();
    }

    /// The session's model is one line of Vibe's config, and it is read from the
    /// file because a child process does not inherit the session's environment.
    #[test]
    fn the_sessions_model_is_read_from_its_config() {
        let config = "# a comment\nactive_model = \"deepseek-v4-1-flash-1017\"\n";
        assert_eq!(
            active_model(config).as_deref(),
            Some("deepseek-v4-1-flash-1017")
        );
        assert_eq!(active_model(""), None);
        assert_eq!(active_model("active_model = \"\""), None);
        assert_eq!(active_model("[models]\nname = \"x\""), None);
    }
}

#[cfg(test)]
mod body_tests {
    use super::SenseCache;

    fn cache(json: bool) -> SenseCache {
        let dir = std::env::temp_dir().join(format!("facty-sense-body-{}", std::process::id()));
        let mut cache = SenseCache::new(&dir);
        cache.json = json;
        cache
    }

    /// A claim is read as short text; only a proposal asks for a document. The
    /// gate's answers are sentences, and forcing JSON on them would change what
    /// the cache holds for every case already pinned.
    #[test]
    fn json_mode_is_asked_for_and_only_when_wanted() {
        assert!(
            cache(false)
                .body("p", 8000)
                .get("response_format")
                .is_none()
        );
        assert_eq!(
            cache(true).body("p", 8000)["response_format"]["type"],
            "json_object"
        );
    }

    /// The flag is not in the cache key, because the prompt already says what
    /// shape the answer takes and a pinned answer should keep replaying.
    #[test]
    fn asking_for_json_does_not_move_the_cache_key() {
        let plain = cache(false);
        let json = plain.json();
        assert_eq!(plain.backend, json.backend);
        assert!(json.json, "the copy is the one that asks");
        assert!(!plain.json, "the original is untouched");
    }
}
