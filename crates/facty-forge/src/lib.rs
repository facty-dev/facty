//! The forge adapter: the hands of the review gate.
//!
//! Everything here is I/O against a forge API, kept in one crate so the gate
//! itself stays free of the network (the purity test enforces that). The
//! default base is GitHub's REST API; the read path works unauthenticated,
//! writes need a token.
//!
//! The merge rule is the point of the crate: `merge_if_ready` refuses anything
//! but `ready`, so a caller cannot merge a blocked or unproven verdict by
//! accident.

use std::time::Duration;

use serde::Deserialize;
use thiserror::Error;

/// A pull request, the subset the gate needs.
#[derive(Debug, Clone, Deserialize, PartialEq)]
pub struct PullRequest {
    pub number: u64,
    pub title: String,
    #[serde(default)]
    pub body: Option<String>,
    #[serde(default)]
    pub draft: bool,
    pub state: String,
    /// The list endpoint reports `merged_at`; the single-PR endpoint also has
    /// a `merged` boolean. Either means merged.
    #[serde(default)]
    pub merged: bool,
    #[serde(default)]
    pub merged_at: Option<String>,
    #[serde(default)]
    pub html_url: Option<String>,
    /// The head commit, needed to read the repository's own checks.
    #[serde(default)]
    pub head: Option<Head>,
}

#[derive(Debug, Clone, Deserialize, PartialEq)]
pub struct Head {
    pub sha: String,
}

impl PullRequest {
    pub fn is_merged(&self) -> bool {
        self.merged || self.merged_at.is_some()
    }

    pub fn is_open(&self) -> bool {
        self.state == "open" && !self.is_merged()
    }

    /// The PR description as the gate reads it: title and body are separate
    /// files in a case directory, so this keeps them separate here too.
    pub fn description(&self) -> (&str, &str) {
        (self.title.as_str(), self.body.as_deref().unwrap_or(""))
    }
}

#[derive(Debug, Error)]
pub enum ForgeError {
    #[error("{0}")]
    Http(String),
    #[error("HTTP {status} from {url}: {body}")]
    Status {
        status: u16,
        url: String,
        body: String,
    },
    #[error("bad JSON from {url}: {source}")]
    Json {
        url: String,
        #[source]
        source: serde_json::Error,
    },
    #[error("no token: set GITHUB_TOKEN or GH_TOKEN to comment, label or merge")]
    NoToken,
    #[error("refusing to merge #{number}: verdict is {verdict}, not ready")]
    NotReady { number: u64, verdict: String },
}

/// A GitHub REST client. `base` is overridable so tests point at a local server.
pub struct Forge {
    base: String,
    token: Option<String>,
    agent: ureq::Agent,
}

/// The body a pull request is opened with.
///
/// Separate from the call so the shape is testable without a network: the
/// fields GitHub requires are `title`, `head` and `base`, and a body is very
/// nearly required in practice — a pull request that says nothing is one a
/// reviewer has to reconstruct.
pub fn pull_request_payload(head: &str, base: &str, title: &str, body: &str) -> serde_json::Value {
    serde_json::json!({ "title": title, "head": head, "base": base, "body": body })
}

impl Forge {
    pub fn new(base: impl Into<String>, token: Option<String>) -> Forge {
        let agent: ureq::Agent = ureq::Agent::config_builder()
            .timeout_global(Some(Duration::from_secs(30)))
            .http_status_as_error(false)
            .build()
            .into();
        Forge {
            base: base.into().trim_end_matches('/').to_string(),
            token,
            agent,
        }
    }

    /// The client the CLI uses: `GITHUB_API_URL` (for a GHES host), else
    /// api.github.com; token from `GITHUB_TOKEN` or `GH_TOKEN`.
    pub fn from_env() -> Forge {
        let base = std::env::var("GITHUB_API_URL")
            .unwrap_or_else(|_| "https://api.github.com".to_string());
        let token = std::env::var("GITHUB_TOKEN")
            .or_else(|_| std::env::var("GH_TOKEN"))
            .ok()
            .filter(|t| !t.trim().is_empty());
        Forge::new(base, token)
    }

    pub fn has_token(&self) -> bool {
        self.token.is_some()
    }

    fn url(&self, path: &str) -> String {
        format!("{}/{}", self.base, path.trim_start_matches('/'))
    }

    /// Send a prepared request and return (status, body). Status is returned
    /// rather than turned into an error so the caller can decide what a 404
    /// means.
    fn finish(
        &self,
        response: Result<ureq::http::Response<ureq::Body>, ureq::Error>,
    ) -> Result<(u16, String), ForgeError> {
        let mut response = response.map_err(|e| ForgeError::Http(e.to_string()))?;
        let status = response.status().as_u16();
        let text = response
            .body_mut()
            .read_to_string()
            .map_err(|e| ForgeError::Http(e.to_string()))?;
        Ok((status, text))
    }

    fn auth<T>(&self, request: ureq::RequestBuilder<T>) -> ureq::RequestBuilder<T> {
        let request = request
            .header("X-GitHub-Api-Version", "2022-11-28")
            .header("User-Agent", "facty");
        match &self.token {
            Some(token) => request.header("Authorization", &format!("Bearer {token}")),
            None => request,
        }
    }

    fn get(&self, path: &str, accept: &str) -> Result<String, ForgeError> {
        let url = self.url(path);
        let (status, text) = self.finish(
            self.auth(self.agent.get(&url))
                .header("Accept", accept)
                .call(),
        )?;
        if status >= 300 {
            return Err(ForgeError::Status {
                status,
                url,
                body: text.chars().take(300).collect(),
            });
        }
        Ok(text)
    }

    fn write(&self, method: &str, path: &str, body: &str) -> Result<(), ForgeError> {
        if !self.has_token() {
            return Err(ForgeError::NoToken);
        }
        let url = self.url(path);
        let accept = "application/vnd.github+json";
        let request = match method {
            "POST" => self
                .auth(self.agent.post(&url))
                .header("Accept", accept)
                .send(body),
            "PUT" => self
                .auth(self.agent.put(&url))
                .header("Accept", accept)
                .send(body),
            "PATCH" => self
                .auth(self.agent.patch(&url))
                .header("Accept", accept)
                .send(body),
            other => {
                return Err(ForgeError::Http(format!("unsupported method {other}")));
            }
        };
        let (status, text) = self.finish(request)?;
        if status >= 300 {
            return Err(ForgeError::Status {
                status,
                url,
                body: text.chars().take(300).collect(),
            });
        }
        Ok(())
    }

    /// Open a pull request for `head` against `base`, and answer with its
    /// number. A pull request that already exists is an error from the forge
    /// rather than something this retries: opening one twice is a decision for
    /// a person, not a recovery.
    pub fn open_pull(
        &self,
        repo: &str,
        head: &str,
        base: &str,
        title: &str,
        body: &str,
    ) -> Result<u64, ForgeError> {
        let text = self.write_read(
            "POST",
            &format!("/repos/{repo}/pulls"),
            &pull_request_payload(head, base, title, body).to_string(),
        )?;
        let created: serde_json::Value =
            serde_json::from_str(&text).map_err(|source| ForgeError::Json {
                url: self.url(&format!("/repos/{repo}/pulls")),
                source,
            })?;
        created["number"]
            .as_u64()
            .ok_or_else(|| ForgeError::Http(format!("the forge answered without a number: {text}")))
    }

    /// A write whose answer matters: the same request shape as `write`, but the
    /// body comes back, because creating a pull request is only useful if you
    /// learn which one you created.
    fn write_read(&self, method: &str, path: &str, body: &str) -> Result<String, ForgeError> {
        if !self.has_token() {
            return Err(ForgeError::NoToken);
        }
        let url = self.url(path);
        let accept = "application/vnd.github+json";
        let request = match method {
            "POST" => self
                .auth(self.agent.post(&url))
                .header("Accept", accept)
                .send(body),
            other => return Err(ForgeError::Http(format!("unsupported method {other}"))),
        };
        let (status, text) = self.finish(request)?;
        if status >= 300 {
            return Err(ForgeError::Status {
                status,
                url,
                body: text.chars().take(300).collect(),
            });
        }
        Ok(text)
    }

    /// A write with no body (label removal).
    fn delete(&self, path: &str) -> Result<(), ForgeError> {
        if !self.has_token() {
            return Err(ForgeError::NoToken);
        }
        let url = self.url(path);
        let request = self
            .auth(self.agent.delete(&url))
            .header("Accept", "application/vnd.github+json")
            .call();
        let (status, text) = self.finish(request)?;
        if status >= 300 {
            return Err(ForgeError::Status {
                status,
                url,
                body: text.chars().take(300).collect(),
            });
        }
        Ok(())
    }

    /// The open pull request whose head is this branch, when there is one.
    ///
    /// A run pushes a branch and opens a pull request; the branch name is the
    /// only handle the dashboard has afterwards. Asking by head is one request
    /// and spares the operator copying a number out of a log.
    pub fn pull_for_branch(
        &self,
        repo: &str,
        head: &str,
    ) -> Result<Option<PullRequest>, ForgeError> {
        let owner = repo.split('/').next().unwrap_or_default();
        let path = format!("/repos/{repo}/pulls?state=open&head={owner}:{head}");
        let text = self.get(&path, "application/vnd.github+json")?;
        let pulls: Vec<PullRequest> =
            serde_json::from_str(&text).map_err(|source| ForgeError::Json {
                url: self.url(&path),
                source,
            })?;
        Ok(pulls.into_iter().next())
    }

    pub fn pull(&self, repo: &str, number: u64) -> Result<PullRequest, ForgeError> {
        let path = format!("/repos/{repo}/pulls/{number}");
        let text = self.get(&path, "application/vnd.github+json")?;
        serde_json::from_str(&text).map_err(|source| ForgeError::Json {
            url: self.url(&path),
            source,
        })
    }

    /// The repository's most recently created merged pull requests. The gate's
    /// own calibration sample: every one of these shipped, so every `blocked`
    /// on them is a false rejection.
    ///
    /// Sorted by creation and newest first, deliberately: a sort by "updated"
    /// put a 2014 pull request in a 2026 sample because a bot had touched it,
    /// and calibrating against a decade-old convention measures the wrong
    /// thing.
    pub fn merged_pulls(&self, repo: &str, limit: u64) -> Result<Vec<PullRequest>, ForgeError> {
        // Closed PRs include ones abandoned without a merge, so a single page
        // can be entirely unmerged. Page until the sample is full.
        let mut out = Vec::new();
        let mut page = 1u64;
        while out.len() < limit as usize && page <= 5 {
            let path = format!(
                "/repos/{repo}/pulls?state=closed&sort=created&direction=desc&per_page={}&page={page}",
                limit.clamp(1, 100)
            );
            let text = self.get(&path, "application/vnd.github+json")?;
            let pulls: Vec<PullRequest> =
                serde_json::from_str(&text).map_err(|source| ForgeError::Json {
                    url: self.url(&path),
                    source,
                })?;
            if pulls.is_empty() {
                break;
            }
            out.extend(pulls.into_iter().filter(PullRequest::is_merged));
            page += 1;
        }
        out.truncate(limit as usize);
        Ok(out)
    }

    /// The unified diff, which is the evidence the gate reads.
    pub fn diff(&self, repo: &str, number: u64) -> Result<String, ForgeError> {
        self.get(
            &format!("/repos/{repo}/pulls/{number}"),
            "application/vnd.github.v3.diff",
        )
    }

    pub fn comment(&self, repo: &str, number: u64, body: &str) -> Result<(), ForgeError> {
        let payload = serde_json::json!({ "body": body }).to_string();
        self.write(
            "POST",
            &format!("/repos/{repo}/issues/{number}/comments"),
            &payload,
        )
    }

    /// Replace the facty labels with this verdict's label. Labels the gate did
    /// not set are left alone.
    pub fn label(&self, repo: &str, number: u64, verdict: &str) -> Result<(), ForgeError> {
        let ours = ["facty:ready", "facty:blocked", "facty:unproven"];
        if let Ok(text) = self.get(
            &format!("/repos/{repo}/issues/{number}/labels"),
            "application/vnd.github+json",
        ) {
            let current: Vec<serde_json::Value> = serde_json::from_str(&text).unwrap_or_default();
            for label in current {
                let name = label["name"].as_str().unwrap_or("");
                if ours.contains(&name) {
                    let _ = self.delete(&format!(
                        "/repos/{repo}/issues/{number}/labels/{}",
                        urlencode(name)
                    ));
                }
            }
        }
        let payload = serde_json::json!({ "labels": [format!("facty:{verdict}")] }).to_string();
        self.write(
            "POST",
            &format!("/repos/{repo}/issues/{number}/labels"),
            &payload,
        )
    }

    /// What the repository's own CI says about a commit. Two endpoints: check
    /// runs (GitHub Actions, apps) and the legacy commit statuses.
    pub fn checks(&self, repo: &str, sha: &str) -> Result<CiState, ForgeError> {
        let runs = self.get(
            &format!("/repos/{repo}/commits/{sha}/check-runs?per_page=100"),
            "application/vnd.github+json",
        )?;
        let status = self.get(
            &format!("/repos/{repo}/commits/{sha}/status"),
            "application/vnd.github+json",
        )?;
        let runs: serde_json::Value =
            serde_json::from_str(&runs).map_err(|source| ForgeError::Json {
                url: self.url(&format!("/repos/{repo}/commits/{sha}/check-runs")),
                source,
            })?;
        let status: serde_json::Value =
            serde_json::from_str(&status).map_err(|source| ForgeError::Json {
                url: self.url(&format!("/repos/{repo}/commits/{sha}/status")),
                source,
            })?;
        Ok(classify_checks(&runs, &status))
    }

    /// Merge, but only on a `ready` verdict. This is the one function that
    /// changes a target repository, so the check lives here rather than in a
    /// caller that might forget it.
    pub fn merge_if_ready(
        &self,
        repo: &str,
        number: u64,
        verdict: &str,
    ) -> Result<bool, ForgeError> {
        if verdict != "ready" {
            return Err(ForgeError::NotReady {
                number,
                verdict: verdict.to_string(),
            });
        }
        let payload = serde_json::json!({ "merge_method": "squash" }).to_string();
        self.write(
            "PUT",
            &format!("/repos/{repo}/pulls/{number}/merge"),
            &payload,
        )?;
        Ok(true)
    }
}

/// Percent-encode the characters a label name can carry and a path cannot.
fn urlencode(name: &str) -> String {
    name.replace('%', "%25")
        .replace(':', "%3A")
        .replace(' ', "%20")
        .replace('#', "%23")
}

/// Whether this repository has opted out of auto-merge.
///
/// Merging is on by default: a repository that adopts the gate wants the gate's
/// verdict to mean something. `.facty/auto-merge.json` turns it off with
/// `{"enabled": false}`; a file that cannot be parsed also disables it, because
/// a switch that cannot be read is a switch you cannot trust.
pub fn auto_merge_enabled(repo_dir: &std::path::Path) -> bool {
    auto_merge_policy(repo_dir).is_some()
}

/// The policy layer that licenses merging in this repository, if there is one.
///
/// ADR-0036 §7 makes a merge the one verb a pack may never license: it is
/// irreversible, so only a policy — or the constitution — may. That turns the old
/// on/off flag into a licence, and with it the default: **no policy file means no
/// licence**, which is the opposite of what the flag did. A file that cannot be read
/// is not a licence either, and neither is one that names no `by`: a policy nobody
/// stands behind is a switch somebody forgot.
///
/// ```json
/// { "enabled": true, "licence": "policy:auto-merge@1", "by": "chart" }
/// ```
pub fn auto_merge_policy(repo_dir: &std::path::Path) -> Option<AutoMergePolicy> {
    let path = repo_dir.join(".facty/auto-merge.json");
    let text = std::fs::read_to_string(&path).ok()?;
    let value: serde_json::Value = serde_json::from_str(&text).ok()?;
    if !value["enabled"].as_bool().unwrap_or(false) {
        return None;
    }
    let by = value["by"].as_str().unwrap_or_default().trim().to_string();
    if by.is_empty() {
        return None;
    }
    Some(AutoMergePolicy {
        licence: value["licence"]
            .as_str()
            .filter(|licence| !licence.trim().is_empty())
            .unwrap_or(DEFAULT_AUTO_MERGE_LICENCE)
            .to_string(),
        by,
    })
}

/// The licence a repository gets when it opts in without naming one.
pub const DEFAULT_AUTO_MERGE_LICENCE: &str = "policy:auto-merge@1";

/// A repository's own decision to let the gate merge: a licence, and the person behind
/// it.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct AutoMergePolicy {
    pub licence: String,
    pub by: String,
}

/// What the repository's own CI says about the head commit.
#[derive(Debug, Clone, Default, PartialEq)]
pub struct CiState {
    pub failing: Vec<String>,
    pub pending: Vec<String>,
}

impl CiState {
    pub fn is_green(&self) -> bool {
        self.failing.is_empty() && self.pending.is_empty()
    }

    /// Why the gate should not merge, in one line, or None when CI is green.
    pub fn refusal(&self) -> Option<String> {
        if !self.failing.is_empty() {
            return Some(format!(
                "the repository's own checks are failing: {}",
                self.failing.join(", ")
            ));
        }
        if !self.pending.is_empty() {
            return Some(format!(
                "the repository's own checks are still running: {}",
                self.pending.join(", ")
            ));
        }
        None
    }
}

/// Classify a `check-runs` payload and a legacy `status` payload. Split out so
/// the rule can be tested without the network.
pub fn classify_checks(check_runs: &serde_json::Value, status: &serde_json::Value) -> CiState {
    let mut state = CiState::default();
    if let Some(runs) = check_runs["check_runs"].as_array() {
        for run in runs {
            let name = run["name"].as_str().unwrap_or("check").to_string();
            match run["status"].as_str().unwrap_or("") {
                "completed" => match run["conclusion"].as_str().unwrap_or("") {
                    "failure" | "cancelled" | "timed_out" | "action_required"
                    | "startup_failure" => {
                        state.failing.push(name);
                    }
                    _ => {}
                },
                _ => state.pending.push(name),
            }
        }
    }
    if let Some(statuses) = status["statuses"].as_array() {
        for entry in statuses {
            let name = entry["context"].as_str().unwrap_or("status").to_string();
            match entry["state"].as_str().unwrap_or("") {
                "failure" | "error" => state.failing.push(name),
                "pending" => state.pending.push(name),
                _ => {}
            }
        }
    }
    state
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_pull_request_payload_carries_the_three_fields_the_forge_requires() {
        let payload = pull_request_payload("facty/EXP-1", "main", "feat(EXP-1): a slice", "why");

        assert_eq!(payload["head"], "facty/EXP-1");
        assert_eq!(payload["base"], "main");
        assert_eq!(payload["title"], "feat(EXP-1): a slice");
        assert_eq!(payload["body"], "why");
        assert_eq!(
            payload.as_object().map(|object| object.len()),
            Some(4),
            "no extra fields: the forge rejects what it does not know"
        );
    }

    #[test]
    fn a_draft_or_merged_pr_is_not_open() {
        let base = PullRequest {
            number: 1,
            title: "t".into(),
            body: None,
            draft: false,
            state: "open".into(),
            merged: false,
            merged_at: None,
            html_url: None,
            head: None,
        };
        assert!(base.is_open());
        let mut draft = base.clone();
        draft.draft = true;
        assert!(
            draft.is_open(),
            "draft is a policy question, not an open one"
        );
        let mut merged = base.clone();
        merged.merged = true;
        assert!(!merged.is_open());
        let mut closed = base;
        closed.state = "closed".into();
        assert!(!closed.is_open());
    }

    #[test]
    fn description_splits_title_and_body() {
        let pr = PullRequest {
            number: 7,
            title: "fix(parser): handle empty input".into(),
            body: Some("## Summary\n- guard the empty case".into()),
            draft: false,
            state: "open".into(),
            merged: false,
            merged_at: None,
            html_url: None,
            head: None,
        };
        assert_eq!(pr.description().0, "fix(parser): handle empty input");
        assert!(pr.description().1.contains("guard the empty case"));
    }

    #[test]
    fn merging_anything_but_ready_is_refused_before_any_request() {
        // No token and no server: the refusal must happen first, which proves
        // the guard is not downstream of the network.
        let forge = Forge::new("http://127.0.0.1:1", None);
        for verdict in ["blocked", "unproven", ""] {
            let err = forge
                .merge_if_ready("o/r", 12, verdict)
                .expect_err("must refuse");
            assert!(matches!(err, ForgeError::NotReady { .. }), "{err}");
        }
    }

    #[test]
    fn writing_without_a_token_says_so() {
        let forge = Forge::new("http://127.0.0.1:1", None);
        let err = forge.comment("o/r", 1, "hi").expect_err("no token");
        assert!(matches!(err, ForgeError::NoToken), "{err}");
    }

    /// Opting in is the only way in. The old flag was on unless a repository opted out,
    /// which meant a repository that never read the docs was merged without asking — the
    /// opposite of what ADR-0036 §7 licenses.
    #[test]
    fn merging_needs_a_policy_that_names_who_stands_behind_it() {
        let dir = std::env::temp_dir().join(format!("facty-flag-{}", std::process::id()));
        std::fs::create_dir_all(dir.join(".facty")).unwrap();
        // no file: no licence
        assert!(auto_merge_policy(&dir).is_none());
        // explicit opt-out: no licence
        std::fs::write(dir.join(".facty/auto-merge.json"), r#"{"enabled": false}"#).unwrap();
        assert!(auto_merge_policy(&dir).is_none());
        // a policy that cannot be read is not a policy
        std::fs::write(dir.join(".facty/auto-merge.json"), "{not json").unwrap();
        assert!(auto_merge_policy(&dir).is_none());
        // a policy nobody stands behind is a switch somebody forgot
        std::fs::write(dir.join(".facty/auto-merge.json"), r#"{"enabled": true}"#).unwrap();
        assert!(auto_merge_policy(&dir).is_none());
        // named, it licenses
        std::fs::write(
            dir.join(".facty/auto-merge.json"),
            r#"{"enabled": true, "licence": "policy:auto-merge@2", "by": "chart"}"#,
        )
        .unwrap();
        let policy = auto_merge_policy(&dir).expect("a named policy");
        assert_eq!(policy.licence, "policy:auto-merge@2");
        assert_eq!(policy.by, "chart");
        // and an opt-in that names no licence gets the default one
        std::fs::write(
            dir.join(".facty/auto-merge.json"),
            r#"{"enabled": true, "by": "chart"}"#,
        )
        .unwrap();
        assert_eq!(
            auto_merge_policy(&dir).expect("licensed").licence,
            DEFAULT_AUTO_MERGE_LICENCE
        );
        std::fs::remove_dir_all(&dir).ok();
    }

    #[test]
    fn the_repositorys_own_checks_decide_whether_to_merge() {
        let green = classify_checks(
            &serde_json::json!({"check_runs": [
                {"name": "test", "status": "completed", "conclusion": "success"},
                {"name": "lint", "status": "completed", "conclusion": "skipped"}]}),
            &serde_json::json!({"statuses": [{"context": "ci/legacy", "state": "success"}]}),
        );
        assert!(green.is_green());
        assert!(green.refusal().is_none());

        let failing = classify_checks(
            &serde_json::json!({"check_runs": [
                {"name": "test", "status": "completed", "conclusion": "failure"}]}),
            &serde_json::json!({"statuses": []}),
        );
        assert!(failing.refusal().unwrap().contains("test"));

        let running = classify_checks(
            &serde_json::json!({"check_runs": [
                {"name": "test", "status": "in_progress"}]}),
            &serde_json::json!({"statuses": [{"context": "legacy", "state": "pending"}]}),
        );
        assert!(running.refusal().unwrap().contains("still running"));
        assert!(!running.is_green());
    }

    #[test]
    fn urls_are_joined_without_doubling_the_slash() {
        let forge = Forge::new("https://api.github.com/", None);
        assert_eq!(
            forge.url("/repos/o/r/pulls/1"),
            "https://api.github.com/repos/o/r/pulls/1"
        );
    }
}

/// Where a pull request is read by a person, as opposed to by the API.
///
/// Two forges, one shape: GitHub puts a pull request at `/pull/{n}`, GitLab at
/// `/-/merge_requests/{n}`. The host comes from `FACTY_FORGE_HOST` so a target
/// repository on GitLab links to GitLab, and the default is GitHub because that
/// is what every bundle and every calibration run here has been read from.
pub mod web {
    /// A forge that hosts pull requests.
    #[derive(Debug, Clone, Copy, PartialEq, Eq)]
    pub enum Host {
        Github,
        Gitlab,
    }

    impl Host {
        /// The host a setting names, if it names one we can build a link for.
        pub fn from_host(host: &str) -> Option<Host> {
            let host = host.trim().trim_end_matches('/');
            // A URL is not a host, and guessing from one is how a wrong link
            // ends up printed on a page.
            if host.contains("://") {
                return None;
            }
            match host.to_ascii_lowercase().as_str() {
                "github.com" | "www.github.com" => Some(Host::Github),
                "gitlab.com" | "www.gitlab.com" => Some(Host::Gitlab),
                // A self-hosted forge is `gitlab.<company>.com`, which does not
                // end with `gitlab.com`; the name in the host is the signal.
                host if host.contains("gitlab") => Some(Host::Gitlab),
                host if host.contains("github") => Some(Host::Github),
                _ => None,
            }
        }

        /// The page a person opens to read the pull request.
        pub fn pull(self, repo: &str, number: u64) -> String {
            match self {
                Host::Github => format!("https://github.com/{repo}/pull/{number}"),
                Host::Gitlab => format!("https://gitlab.com/{repo}/-/merge_requests/{number}"),
            }
        }
    }

    /// The host this process is configured for, defaulting to GitHub.
    pub fn host() -> Host {
        std::env::var("FACTY_FORGE_HOST")
            .ok()
            .and_then(|host| Host::from_host(&host))
            .unwrap_or(Host::Github)
    }

    /// The page for a pull request, or nothing when the configuration names a
    /// host we cannot build a link for — a wrong link is worse than none.
    pub fn pull_url(repo: &str, number: u64) -> Option<String> {
        match std::env::var("FACTY_FORGE_HOST") {
            Ok(host) => Host::from_host(&host).map(|host| host.pull(repo, number)),
            Err(_) => Some(Host::Github.pull(repo, number)),
        }
    }
}

#[cfg(test)]
mod web_tests {
    use super::web::Host;

    #[test]
    fn each_forge_puts_its_pull_requests_where_it_does() {
        assert_eq!(
            Host::Github.pull("facty-dev/facty", 38),
            "https://github.com/facty-dev/facty/pull/38"
        );
        assert_eq!(
            Host::Gitlab.pull("group/project", 7),
            "https://gitlab.com/group/project/-/merge_requests/7"
        );
    }

    #[test]
    fn a_host_is_read_the_way_people_write_it() {
        assert_eq!(Host::from_host("github.com"), Some(Host::Github));
        assert_eq!(Host::from_host("https://gitlab.com"), None); // a URL is not a host
        assert_eq!(Host::from_host("gitlab.example.com"), Some(Host::Gitlab));
        assert_eq!(Host::from_host("bitbucket.org"), None);
    }
}
