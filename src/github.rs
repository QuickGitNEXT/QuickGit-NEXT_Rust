//! GitHub API client for browsing personal and organization repositories.
//!
//! Authentication uses a Personal Access Token (PAT) stored in prefs.
//! Required scopes: `repo` (or fine-grained read access to repositories).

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
    pub public_repos: Option<u32>,
    pub total_private_repos: Option<u32>,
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
    pub default_branch: Option<String>,
    pub language: Option<String>,
    pub stargazers_count: Option<u32>,
    pub updated_at: Option<String>,
    pub owner: Option<GitHubOwner>,
}

#[derive(Debug, Clone, Deserialize)]
pub struct GitHubOwner {
    pub login: String,
    pub avatar_url: Option<String>,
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
        resp.into_json().map_err(|e| GitHubError::Msg(e.to_string()))
    }

    /// Validate token and return the authenticated user.
    pub fn whoami(&self) -> Result<GitHubUser, GitHubError> {
        self.get_json("/user")
    }

    /// List organizations the authenticated user belongs to.
    pub fn list_orgs(&self) -> Result<Vec<GitHubOrg>, GitHubError> {
        self.get_json("/user/orgs?per_page=100")
    }

    /// List repositories for the authenticated user (owned + collaborator).
    pub fn list_user_repos(&self, page: u32) -> Result<Vec<GitHubRepo>, GitHubError> {
        let path = format!(
            "/user/repos?per_page=50&page={page}&sort=updated&affiliation=owner,collaborator,organization_member"
        );
        self.get_json(&path)
    }

    /// List repositories for a specific organization.
    pub fn list_org_repos(&self, org: &str, page: u32) -> Result<Vec<GitHubRepo>, GitHubError> {
        let path = format!("/orgs/{org}/repos?per_page=50&page={page}&sort=updated&type=all");
        self.get_json(&path)
    }
}
