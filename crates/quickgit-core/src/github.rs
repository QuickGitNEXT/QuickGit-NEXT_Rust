//! GitHub API client for browsing personal and organization repositories,
//! profile, issues, PRs, actions, releases, and related data.
//!
//! Authentication uses a Personal Access Token (PAT) stored in prefs.

use serde::Deserialize;
use std::time::Duration;

#[derive(Debug, Clone)]
pub struct GitHubClient {
    token: String,
    username: Option<String>,
}

#[derive(Debug, Clone, Deserialize)]
pub struct GitHubUser {
    pub login: String,
    pub name: Option<String>,
    pub avatar_url: Option<String>,
    pub bio: Option<String>,
    pub html_url: Option<String>,
    pub company: Option<String>,
    pub location: Option<String>,
    pub blog: Option<String>,
    pub public_repos: Option<u32>,
    pub public_gists: Option<u32>,
    pub followers: Option<u32>,
    pub following: Option<u32>,
    pub total_private_repos: Option<u32>,
    pub created_at: Option<String>,
}

#[derive(Debug, Clone, Deserialize)]
pub struct GitHubOrg {
    pub login: String,
    pub description: Option<String>,
    pub avatar_url: Option<String>,
}

#[derive(Debug, Clone, Deserialize)]
pub struct GitHubRepo {
    pub id: u64,
    pub name: String,
    pub full_name: String,
    pub description: Option<String>,
    pub html_url: String,
    pub clone_url: String,
    pub ssh_url: String,
    pub private: bool,
    pub fork: bool,
    pub has_wiki: Option<bool>,
    pub has_issues: Option<bool>,
    pub default_branch: Option<String>,
    pub language: Option<String>,
    pub stargazers_count: Option<u32>,
    pub forks_count: Option<u32>,
    pub open_issues_count: Option<u32>,
    pub updated_at: Option<String>,
    pub owner: Option<GitHubOwner>,
}

#[derive(Debug, Clone, Deserialize)]
pub struct GitHubOwner {
    pub login: String,
    pub avatar_url: Option<String>,
}

#[derive(Debug, Clone, Deserialize)]
pub struct GitHubIssue {
    pub number: u64,
    pub title: String,
    pub state: String,
    pub html_url: String,
    pub user: Option<GitHubOwner>,
    pub comments: Option<u32>,
    pub created_at: Option<String>,
    pub updated_at: Option<String>,
    pub pull_request: Option<serde_json::Value>,
    pub labels: Option<Vec<GitHubLabel>>,
}

#[derive(Debug, Clone, Deserialize)]
pub struct GitHubLabel {
    pub name: String,
    pub color: Option<String>,
}

#[derive(Debug, Clone, Deserialize)]
pub struct GitHubPull {
    pub number: u64,
    pub title: String,
    pub state: String,
    pub html_url: String,
    pub user: Option<GitHubOwner>,
    pub draft: Option<bool>,
    pub merged_at: Option<String>,
    pub created_at: Option<String>,
    pub updated_at: Option<String>,
    pub head: Option<GitHubPullRef>,
    pub base: Option<GitHubPullRef>,
}

#[derive(Debug, Clone, Deserialize)]
pub struct GitHubPullRef {
    pub r#ref: Option<String>,
    pub label: Option<String>,
}

#[derive(Debug, Clone, Deserialize)]
pub struct GitHubRelease {
    pub id: u64,
    pub tag_name: String,
    pub name: Option<String>,
    pub body: Option<String>,
    pub draft: bool,
    pub prerelease: bool,
    pub html_url: String,
    pub published_at: Option<String>,
    pub created_at: Option<String>,
    pub author: Option<GitHubOwner>,
    #[serde(default)]
    pub assets: Option<Vec<GitHubReleaseAsset>>,
    pub tarball_url: Option<String>,
    pub zipball_url: Option<String>,
}

#[derive(Debug, Clone, Deserialize)]
pub struct GitHubReleaseAsset {
    pub id: u64,
    pub name: String,
    pub size: Option<u64>,
    pub content_type: Option<String>,
    pub browser_download_url: Option<String>,
    pub download_count: Option<u64>,
}

#[derive(Debug, Clone, Deserialize)]
pub struct GitHubWorkflowRun {
    pub id: u64,
    pub name: Option<String>,
    pub display_title: Option<String>,
    pub status: Option<String>,
    pub conclusion: Option<String>,
    pub html_url: String,
    pub head_branch: Option<String>,
    pub event: Option<String>,
    pub created_at: Option<String>,
    pub updated_at: Option<String>,
    pub run_number: Option<u64>,
}

#[derive(Debug, Clone, Deserialize)]
pub struct GitHubJob {
    pub id: u64,
    pub name: String,
    pub status: Option<String>,
    pub conclusion: Option<String>,
    pub html_url: Option<String>,
    pub started_at: Option<String>,
    pub completed_at: Option<String>,
    pub steps: Option<Vec<GitHubJobStep>>,
}

#[derive(Debug, Clone, Deserialize)]
pub struct GitHubJobStep {
    pub name: String,
    pub status: Option<String>,
    pub conclusion: Option<String>,
    pub number: Option<u64>,
}

#[derive(Debug, Clone, Deserialize)]
struct WorkflowRunsResponse {
    workflow_runs: Vec<GitHubWorkflowRun>,
}

#[derive(Debug, Clone, Deserialize)]
pub struct GitHubWorkflow {
    pub id: u64,
    pub name: String,
    pub path: String,
    pub state: Option<String>,
    pub html_url: Option<String>,
}

#[derive(Debug, Clone, Deserialize)]
struct WorkflowsResponse {
    workflows: Vec<GitHubWorkflow>,
}

#[derive(Debug, Clone, Deserialize)]
pub struct GitHubComment {
    pub id: u64,
    pub body: String,
    pub user: Option<GitHubOwner>,
    pub created_at: Option<String>,
    pub html_url: Option<String>,
}

#[derive(Debug, thiserror::Error)]
pub enum GitHubError {
    #[error("HTTP error: {0}")]
    Http(String),
    #[error("API error ({status}): {message}")]
    Api { status: u16, message: String },
    #[error("not authenticated")]
    NotAuthenticated,
    #[error("{0}")]
    Msg(String),
}

/// Parse `owner/repo` from a git remote URL (HTTPS or SSH).
pub fn parse_github_owner_repo(url: &str) -> Option<(String, String)> {
    let url = url.trim().trim_end_matches('/').trim_end_matches(".git");
    // git@github.com:owner/repo
    if let Some(rest) = url.strip_prefix("git@github.com:") {
        let mut parts = rest.splitn(2, '/');
        let owner = parts.next()?.to_string();
        let repo = parts.next()?.to_string();
        if !owner.is_empty() && !repo.is_empty() {
            return Some((owner, repo));
        }
    }
    // https://github.com/owner/repo
    for prefix in [
        "https://github.com/",
        "http://github.com/",
        "ssh://git@github.com/",
    ] {
        if let Some(rest) = url.strip_prefix(prefix) {
            let mut parts = rest.splitn(2, '/');
            let owner = parts.next()?.to_string();
            let repo = parts.next()?.split('/').next()?.to_string();
            if !owner.is_empty() && !repo.is_empty() {
                return Some((owner, repo));
            }
        }
    }
    None
}

impl GitHubClient {
    pub fn new(token: impl Into<String>) -> Self {
        Self {
            token: token.into(),
            username: None,
        }
    }

    pub fn with_username(mut self, username: impl Into<String>) -> Self {
        self.username = Some(username.into());
        self
    }

    fn agent() -> ureq::Agent {
        ureq::AgentBuilder::new()
            .timeout_read(Duration::from_secs(30))
            .timeout_write(Duration::from_secs(15))
            .user_agent("QuickGitNext/3.0 (GitHub client)")
            .build()
    }

    fn get_json<T: for<'de> Deserialize<'de>>(&self, path: &str) -> Result<T, GitHubError> {
        if self.token.is_empty() {
            return Err(GitHubError::NotAuthenticated);
        }
        let url = format!("https://api.github.com{path}");
        let resp = Self::agent()
            .get(&url)
            .set("Authorization", &format!("Bearer {}", self.token))
            .set("Accept", "application/vnd.github+json")
            .set("X-GitHub-Api-Version", "2022-11-28")
            .call()
            .map_err(|e| GitHubError::Http(e.to_string()))?;

        let status = resp.status();
        if status == 401 || status == 403 {
            let body = resp.into_string().unwrap_or_default();
            return Err(GitHubError::Api {
                status,
                message: body,
            });
        }
        if !(200..300).contains(&status) {
            let body = resp.into_string().unwrap_or_default();
            return Err(GitHubError::Api {
                status,
                message: body,
            });
        }
        resp.into_json()
            .map_err(|e| GitHubError::Msg(e.to_string()))
    }

    pub fn whoami(&self) -> Result<GitHubUser, GitHubError> {
        self.get_json("/user")
    }

    pub fn get_user(&self, login: &str) -> Result<GitHubUser, GitHubError> {
        self.get_json(&format!("/users/{login}"))
    }

    pub fn list_followers(&self, login: &str, page: u32) -> Result<Vec<GitHubOwner>, GitHubError> {
        self.get_json(&format!("/users/{login}/followers?per_page=50&page={page}"))
    }

    pub fn list_following(&self, login: &str, page: u32) -> Result<Vec<GitHubOwner>, GitHubError> {
        self.get_json(&format!("/users/{login}/following?per_page=50&page={page}"))
    }

    pub fn list_orgs(&self) -> Result<Vec<GitHubOrg>, GitHubError> {
        self.get_json("/user/orgs?per_page=100")
    }

    pub fn list_user_repos(&self, page: u32) -> Result<Vec<GitHubRepo>, GitHubError> {
        let path = format!(
            "/user/repos?per_page=50&page={page}&sort=updated&affiliation=owner,collaborator,organization_member"
        );
        self.get_json(&path)
    }

    pub fn list_user_public_repos(
        &self,
        login: &str,
        page: u32,
    ) -> Result<Vec<GitHubRepo>, GitHubError> {
        self.get_json(&format!(
            "/users/{login}/repos?per_page=50&page={page}&sort=updated"
        ))
    }

    pub fn list_org_repos(&self, org: &str, page: u32) -> Result<Vec<GitHubRepo>, GitHubError> {
        let path = format!("/orgs/{org}/repos?per_page=50&page={page}&sort=updated&type=all");
        self.get_json(&path)
    }

    pub fn get_repo(&self, owner: &str, repo: &str) -> Result<GitHubRepo, GitHubError> {
        self.get_json(&format!("/repos/{owner}/{repo}"))
    }

    /// Issues only (excludes PRs by filtering client-side).
    pub fn list_issues(
        &self,
        owner: &str,
        repo: &str,
        state: &str,
        page: u32,
    ) -> Result<Vec<GitHubIssue>, GitHubError> {
        let path = format!(
            "/repos/{owner}/{repo}/issues?state={state}&per_page=50&page={page}&filter=all"
        );
        let items: Vec<GitHubIssue> = self.get_json(&path)?;
        Ok(items
            .into_iter()
            .filter(|i| i.pull_request.is_none())
            .collect())
    }

    pub fn list_pulls(
        &self,
        owner: &str,
        repo: &str,
        state: &str,
        page: u32,
    ) -> Result<Vec<GitHubPull>, GitHubError> {
        self.get_json(&format!(
            "/repos/{owner}/{repo}/pulls?state={state}&per_page=50&page={page}"
        ))
    }

    pub fn list_releases(
        &self,
        owner: &str,
        repo: &str,
        page: u32,
    ) -> Result<Vec<GitHubRelease>, GitHubError> {
        self.get_json(&format!(
            "/repos/{owner}/{repo}/releases?per_page=30&page={page}"
        ))
    }

    pub fn list_workflow_runs(
        &self,
        owner: &str,
        repo: &str,
        page: u32,
    ) -> Result<Vec<GitHubWorkflowRun>, GitHubError> {
        let resp: WorkflowRunsResponse = self.get_json(&format!(
            "/repos/{owner}/{repo}/actions/runs?per_page=30&page={page}"
        ))?;
        Ok(resp.workflow_runs)
    }

    pub fn list_workflows(
        &self,
        owner: &str,
        repo: &str,
    ) -> Result<Vec<GitHubWorkflow>, GitHubError> {
        let resp: WorkflowsResponse = self.get_json(&format!(
            "/repos/{owner}/{repo}/actions/workflows?per_page=100"
        ))?;
        Ok(resp.workflows)
    }

    pub fn get_workflow_run(
        &self,
        owner: &str,
        repo: &str,
        run_id: u64,
    ) -> Result<GitHubWorkflowRun, GitHubError> {
        self.get_json(&format!("/repos/{owner}/{repo}/actions/runs/{run_id}"))
    }

    fn request_json<T: for<'de> Deserialize<'de>>(
        &self,
        method: &str,
        path: &str,
        body: Option<&serde_json::Value>,
    ) -> Result<T, GitHubError> {
        if self.token.is_empty() {
            return Err(GitHubError::NotAuthenticated);
        }
        let url = format!("https://api.github.com{path}");
        let agent = Self::agent();
        let builder = match method {
            "POST" => agent.post(&url),
            "PATCH" => agent.request("PATCH", &url),
            "PUT" => agent.put(&url),
            "DELETE" => agent.delete(&url),
            _ => agent.get(&url),
        };
        let req = builder
            .set("Authorization", &format!("Bearer {}", self.token))
            .set("Accept", "application/vnd.github+json")
            .set("X-GitHub-Api-Version", "2022-11-28");
        let resp = if let Some(b) = body {
            req.set("Content-Type", "application/json")
                .send_json(b)
                .map_err(|e| GitHubError::Http(e.to_string()))?
        } else {
            req.call().map_err(|e| GitHubError::Http(e.to_string()))?
        };
        let status = resp.status();
        if status == 204 {
            // empty body — caller should use a unit-friendly type or handle separately
            return serde_json::from_str("null").map_err(|e| GitHubError::Msg(e.to_string()));
        }
        if !(200..300).contains(&status) {
            let body = resp.into_string().unwrap_or_default();
            return Err(GitHubError::Api {
                status,
                message: body,
            });
        }
        resp.into_json()
            .map_err(|e| GitHubError::Msg(e.to_string()))
    }

    fn request_empty(
        &self,
        method: &str,
        path: &str,
        body: Option<&serde_json::Value>,
    ) -> Result<(), GitHubError> {
        if self.token.is_empty() {
            return Err(GitHubError::NotAuthenticated);
        }
        let url = format!("https://api.github.com{path}");
        let agent = Self::agent();
        let builder = match method {
            "POST" => agent.post(&url),
            "PATCH" => agent.request("PATCH", &url),
            "PUT" => agent.put(&url),
            "DELETE" => agent.delete(&url),
            _ => agent.get(&url),
        };
        let req = builder
            .set("Authorization", &format!("Bearer {}", self.token))
            .set("Accept", "application/vnd.github+json")
            .set("X-GitHub-Api-Version", "2022-11-28");
        let resp = if let Some(b) = body {
            req.set("Content-Type", "application/json")
                .send_json(b)
                .map_err(|e| GitHubError::Http(e.to_string()))?
        } else {
            req.call().map_err(|e| GitHubError::Http(e.to_string()))?
        };
        let status = resp.status();
        if !(200..300).contains(&status) {
            let body = resp.into_string().unwrap_or_default();
            return Err(GitHubError::Api {
                status,
                message: body,
            });
        }
        Ok(())
    }

    /// Dispatch a workflow by numeric id (requires `workflow_dispatch` trigger).
    /// `inputs` maps to the workflow's `workflow_dispatch.inputs` (e.g. version).
    pub fn dispatch_workflow(
        &self,
        owner: &str,
        repo: &str,
        workflow_id: u64,
        r#ref: &str,
        inputs: &[(String, String)],
    ) -> Result<(), GitHubError> {
        let mut body = serde_json::json!({ "ref": r#ref });
        if !inputs.is_empty() {
            let mut map = serde_json::Map::new();
            for (k, v) in inputs {
                if !k.trim().is_empty() {
                    map.insert(k.clone(), serde_json::Value::String(v.clone()));
                }
            }
            if !map.is_empty() {
                body["inputs"] = serde_json::Value::Object(map);
            }
        }
        self.request_empty(
            "POST",
            &format!("/repos/{owner}/{repo}/actions/workflows/{workflow_id}/dispatches"),
            Some(&body),
        )
    }

    pub fn get_workflow_yaml(
        &self,
        owner: &str,
        repo: &str,
        path: &str,
        r#ref: &str,
    ) -> Result<String, GitHubError> {
        #[derive(Deserialize)]
        struct Content {
            content: Option<String>,
            encoding: Option<String>,
            download_url: Option<String>,
        }
        let path_enc = path.trim_start_matches('/');
        let meta: Content = self.get_json(&format!(
            "/repos/{owner}/{repo}/contents/{path_enc}?ref={ref}",
            ref = r#ref
        ))?;
        if let Some(url) = meta.download_url {
            let resp = Self::agent()
                .get(&url)
                .set("Authorization", &format!("Bearer {}", self.token))
                .set("Accept", "application/vnd.github.raw")
                .call()
                .map_err(|e| GitHubError::Http(e.to_string()))?;
            return resp
                .into_string()
                .map_err(|e| GitHubError::Msg(e.to_string()));
        }
        if meta.encoding.as_deref() == Some("base64") {
            if let Some(b64) = meta.content {
                let cleaned: String = b64.chars().filter(|c| !c.is_whitespace()).collect();
                return decode_base64(&cleaned).map_err(GitHubError::Msg);
            }
        }
        Err(GitHubError::Msg("could not read workflow file".into()))
    }

    pub fn list_workflow_jobs(
        &self,
        owner: &str,
        repo: &str,
        run_id: u64,
    ) -> Result<Vec<GitHubJob>, GitHubError> {
        #[derive(Deserialize)]
        struct JobsResp {
            jobs: Vec<GitHubJob>,
        }
        let resp: JobsResp =
            self.get_json(&format!("/repos/{owner}/{repo}/actions/runs/{run_id}/jobs"))?;
        Ok(resp.jobs)
    }

    /// Download the raw log text for a workflow job.
    ///
    /// GitHub returns HTTP 404 until the runner has produced output (queued /
    /// just started). That is mapped to `Ok(None)` so live watch can keep
    /// polling without treating it as a hard failure — same as the Kotlin app.
    pub fn get_job_logs(
        &self,
        owner: &str,
        repo: &str,
        job_id: u64,
    ) -> Result<Option<String>, GitHubError> {
        if self.token.is_empty() {
            return Err(GitHubError::NotAuthenticated);
        }
        // Job logs can be large; allow a longer read timeout than JSON calls.
        let agent = ureq::AgentBuilder::new()
            .timeout_read(Duration::from_secs(120))
            .timeout_write(Duration::from_secs(15))
            .user_agent("QuickGitNext/3.0 (GitHub client)")
            .build();
        let url = format!("https://api.github.com/repos/{owner}/{repo}/actions/jobs/{job_id}/logs");
        let resp = match agent
            .get(&url)
            .set("Authorization", &format!("Bearer {}", self.token))
            .set("Accept", "application/vnd.github+json")
            .set("X-GitHub-Api-Version", "2022-11-28")
            .call()
        {
            Ok(r) => r,
            Err(ureq::Error::Status(404, _)) => return Ok(None),
            Err(ureq::Error::Status(status, resp)) => {
                let body = resp.into_string().unwrap_or_default();
                return Err(GitHubError::Api {
                    status: status as u16,
                    message: body,
                });
            }
            Err(e) => return Err(GitHubError::Http(e.to_string())),
        };
        let status = resp.status();
        if status == 404 {
            return Ok(None);
        }
        if status == 401 || status == 403 {
            let body = resp.into_string().unwrap_or_default();
            return Err(GitHubError::Api {
                status,
                message: body,
            });
        }
        if !(200..300).contains(&status) {
            let body = resp.into_string().unwrap_or_default();
            return Err(GitHubError::Api {
                status,
                message: body,
            });
        }
        let text = resp
            .into_string()
            .map_err(|e| GitHubError::Msg(e.to_string()))?;
        Ok(Some(text))
    }

    /// Cancel a workflow run (in_progress / queued).
    pub fn cancel_workflow_run(
        &self,
        owner: &str,
        repo: &str,
        run_id: u64,
    ) -> Result<(), GitHubError> {
        self.request_empty(
            "POST",
            &format!("/repos/{owner}/{repo}/actions/runs/{run_id}/cancel"),
            None,
        )
    }

    /// Re-run an entire workflow run.
    pub fn rerun_workflow_run(
        &self,
        owner: &str,
        repo: &str,
        run_id: u64,
    ) -> Result<(), GitHubError> {
        self.request_empty(
            "POST",
            &format!("/repos/{owner}/{repo}/actions/runs/{run_id}/rerun"),
            None,
        )
    }

    /// Re-run only failed jobs of a workflow run.
    pub fn rerun_failed_jobs(
        &self,
        owner: &str,
        repo: &str,
        run_id: u64,
    ) -> Result<(), GitHubError> {
        self.request_empty(
            "POST",
            &format!("/repos/{owner}/{repo}/actions/runs/{run_id}/rerun-failed-jobs"),
            None,
        )
    }

    pub fn create_issue(
        &self,
        owner: &str,
        repo: &str,
        title: &str,
        body: &str,
    ) -> Result<GitHubIssue, GitHubError> {
        let payload = serde_json::json!({ "title": title, "body": body });
        self.request_json(
            "POST",
            &format!("/repos/{owner}/{repo}/issues"),
            Some(&payload),
        )
    }

    pub fn update_issue_state(
        &self,
        owner: &str,
        repo: &str,
        number: u64,
        state: &str,
    ) -> Result<GitHubIssue, GitHubError> {
        let payload = serde_json::json!({ "state": state });
        self.request_json(
            "PATCH",
            &format!("/repos/{owner}/{repo}/issues/{number}"),
            Some(&payload),
        )
    }

    pub fn create_issue_comment(
        &self,
        owner: &str,
        repo: &str,
        number: u64,
        body: &str,
    ) -> Result<GitHubComment, GitHubError> {
        let payload = serde_json::json!({ "body": body });
        self.request_json(
            "POST",
            &format!("/repos/{owner}/{repo}/issues/{number}/comments"),
            Some(&payload),
        )
    }

    pub fn list_issue_comments(
        &self,
        owner: &str,
        repo: &str,
        number: u64,
    ) -> Result<Vec<GitHubComment>, GitHubError> {
        self.get_json(&format!(
            "/repos/{owner}/{repo}/issues/{number}/comments?per_page=50"
        ))
    }

    pub fn create_pull(
        &self,
        owner: &str,
        repo: &str,
        title: &str,
        head: &str,
        base: &str,
        body: &str,
    ) -> Result<GitHubPull, GitHubError> {
        let payload = serde_json::json!({
            "title": title,
            "head": head,
            "base": base,
            "body": body,
        });
        self.request_json(
            "POST",
            &format!("/repos/{owner}/{repo}/pulls"),
            Some(&payload),
        )
    }

    pub fn update_pull_state(
        &self,
        owner: &str,
        repo: &str,
        number: u64,
        state: &str,
    ) -> Result<GitHubPull, GitHubError> {
        let payload = serde_json::json!({ "state": state });
        self.request_json(
            "PATCH",
            &format!("/repos/{owner}/{repo}/pulls/{number}"),
            Some(&payload),
        )
    }

    /// Download a release asset by id into `dest` (file path).
    pub fn download_release_asset(
        &self,
        owner: &str,
        repo: &str,
        asset_id: u64,
        dest: &std::path::Path,
    ) -> Result<(), GitHubError> {
        if self.token.is_empty() {
            return Err(GitHubError::NotAuthenticated);
        }
        let url = format!("https://api.github.com/repos/{owner}/{repo}/releases/assets/{asset_id}");
        let resp = Self::agent()
            .get(&url)
            .set("Authorization", &format!("Bearer {}", self.token))
            .set("Accept", "application/octet-stream")
            .set("X-GitHub-Api-Version", "2022-11-28")
            .call()
            .map_err(|e| GitHubError::Http(e.to_string()))?;
        let status = resp.status();
        if !(200..300).contains(&status) {
            let body = resp.into_string().unwrap_or_default();
            return Err(GitHubError::Api {
                status,
                message: body,
            });
        }
        let mut reader = resp.into_reader();
        if let Some(parent) = dest.parent() {
            std::fs::create_dir_all(parent).map_err(|e| GitHubError::Msg(e.to_string()))?;
        }
        let mut file = std::fs::File::create(dest).map_err(|e| GitHubError::Msg(e.to_string()))?;
        std::io::copy(&mut reader, &mut file).map_err(|e| GitHubError::Msg(e.to_string()))?;
        Ok(())
    }

    /// Download zipball or tarball of a release/tag into dest file.
    pub fn download_url_to_file(
        &self,
        url: &str,
        dest: &std::path::Path,
    ) -> Result<(), GitHubError> {
        if self.token.is_empty() {
            return Err(GitHubError::NotAuthenticated);
        }
        let resp = Self::agent()
            .get(url)
            .set("Authorization", &format!("Bearer {}", self.token))
            .set("Accept", "application/vnd.github+json")
            .set("User-Agent", "QuickGitNext/3.0")
            .call()
            .map_err(|e| GitHubError::Http(e.to_string()))?;
        let status = resp.status();
        if !(200..300).contains(&status) {
            let body = resp.into_string().unwrap_or_default();
            return Err(GitHubError::Api {
                status,
                message: body,
            });
        }
        let mut reader = resp.into_reader();
        if let Some(parent) = dest.parent() {
            std::fs::create_dir_all(parent).map_err(|e| GitHubError::Msg(e.to_string()))?;
        }
        let mut file = std::fs::File::create(dest).map_err(|e| GitHubError::Msg(e.to_string()))?;
        std::io::copy(&mut reader, &mut file).map_err(|e| GitHubError::Msg(e.to_string()))?;
        Ok(())
    }

    #[allow(clippy::too_many_arguments)]
    pub fn create_release(
        &self,
        owner: &str,
        repo: &str,
        tag_name: &str,
        name: &str,
        body: &str,
        draft: bool,
        prerelease: bool,
        target_commitish: Option<&str>,
    ) -> Result<GitHubRelease, GitHubError> {
        let mut payload = serde_json::json!({
            "tag_name": tag_name,
            "name": name,
            "body": body,
            "draft": draft,
            "prerelease": prerelease,
        });
        if let Some(t) = target_commitish {
            payload["target_commitish"] = serde_json::json!(t);
        }
        self.request_json(
            "POST",
            &format!("/repos/{owner}/{repo}/releases"),
            Some(&payload),
        )
    }
}

fn decode_base64(input: &str) -> Result<String, String> {
    const TABLE: &[u8] = b"ABCDEFGHIJKLMNOPQRSTUVWXYZabcdefghijklmnopqrstuvwxyz0123456789+/";
    let mut buf = Vec::new();
    let mut val = 0u32;
    let mut val_b = -8i32;
    for c in input.bytes() {
        if c == b'=' {
            break;
        }
        let pos = TABLE
            .iter()
            .position(|&x| x == c)
            .ok_or_else(|| format!("invalid base64 byte {c}"))? as u32;
        val = (val << 6) + pos;
        val_b += 6;
        if val_b >= 0 {
            buf.push(((val >> val_b) & 0xFF) as u8);
            val_b -= 8;
        }
    }
    String::from_utf8(buf).map_err(|e| e.to_string())
}

/// Very small YAML scrape for `workflow_dispatch` input ids under `on:`.
pub fn parse_workflow_dispatch_inputs(yaml: &str) -> Vec<String> {
    let mut inputs = Vec::new();
    let mut in_wd = false;
    let mut in_inputs = false;
    for line in yaml.lines() {
        let trimmed = line.trim_end();
        let t = trimmed.trim_start();
        if t.starts_with('#') {
            continue;
        }
        if t.contains("workflow_dispatch") {
            in_wd = true;
            in_inputs = false;
            continue;
        }
        if in_wd {
            // left the workflow_dispatch block (another top-level key under on)
            if !line.starts_with(' ')
                && !line.starts_with('\t')
                && !t.is_empty()
                && !t.starts_with('#')
            {
                // top-level key — stop
                if !t.starts_with("on:") {
                    break;
                }
            }
            if t.starts_with("inputs:") {
                in_inputs = true;
                continue;
            }
            if in_inputs {
                // input id lines look like "  version:" at some indent under inputs
                if let Some(name) = t.strip_suffix(':') {
                    let name = name.trim();
                    if !name.is_empty()
                        && !matches!(
                            name,
                            "description"
                                | "required"
                                | "default"
                                | "type"
                                | "options"
                                | "workflow_dispatch"
                                | "inputs"
                        )
                        && !name.contains(' ')
                    {
                        // only treat as input id if indentation suggests a key under inputs
                        let indent = line.len() - line.trim_start().len();
                        if indent >= 2 && !inputs.contains(&name.to_string()) {
                            inputs.push(name.to_string());
                        }
                    }
                }
                // blank line with less structure — keep going
            }
            // if we hit another event like push: at same level as workflow_dispatch, stop inputs
            if t.ends_with(':')
                && matches!(
                    t.trim_end_matches(':').trim(),
                    "push" | "pull_request" | "schedule" | "release" | "workflow_call"
                )
            {
                break;
            }
        }
    }
    inputs
}
