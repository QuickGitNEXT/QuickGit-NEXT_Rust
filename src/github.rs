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
struct WorkflowRunsResponse {
    workflow_runs: Vec<GitHubWorkflowRun>,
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
            .user_agent("QuickGitRust/0.3 (GitHub client)")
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
        self.get_json(&format!(
            "/users/{login}/followers?per_page=50&page={page}"
        ))
    }

    pub fn list_following(&self, login: &str, page: u32) -> Result<Vec<GitHubOwner>, GitHubError> {
        self.get_json(&format!(
            "/users/{login}/following?per_page=50&page={page}"
        ))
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
}
