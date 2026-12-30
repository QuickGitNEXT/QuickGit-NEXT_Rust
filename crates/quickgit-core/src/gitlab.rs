//! GitLab REST API client (gitlab.com or self-hosted).
//!
//! Auth: personal access token via `PRIVATE-TOKEN` header.

use serde::Deserialize;
use std::time::Duration;

#[derive(Debug, Clone)]
pub struct GitLabClient {
    /// Origin without trailing slash, e.g. `https://gitlab.com`.
    host: String,
    token: String,
}

#[derive(Debug, Clone, Deserialize)]
pub struct GitLabUser {
    pub id: u64,
    pub username: String,
    pub name: Option<String>,
    pub avatar_url: Option<String>,
    pub web_url: Option<String>,
    pub bio: Option<String>,
    pub organization: Option<String>,
    pub location: Option<String>,
    pub public_email: Option<String>,
    pub website_url: Option<String>,
    pub created_at: Option<String>,
}

#[derive(Debug, Clone, Deserialize)]
pub struct GitLabProject {
    pub id: u64,
    pub name: String,
    pub path_with_namespace: String,
    pub description: Option<String>,
    pub web_url: String,
    pub http_url_to_repo: Option<String>,
    pub ssh_url_to_repo: Option<String>,
    pub visibility: Option<String>,
    pub default_branch: Option<String>,
    pub star_count: Option<u32>,
    pub forks_count: Option<u32>,
    pub last_activity_at: Option<String>,
}

#[derive(Debug, Clone, Deserialize)]
pub struct GitLabGroup {
    pub id: u64,
    pub name: String,
    pub path: String,
    pub full_path: Option<String>,
    pub description: Option<String>,
    pub web_url: Option<String>,
    pub avatar_url: Option<String>,
}

#[derive(Debug, Clone)]
pub enum GitLabError {
    NotAuthenticated,
    Http(String),
    Api { status: u16, message: String },
    Msg(String),
}

impl std::fmt::Display for GitLabError {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            Self::NotAuthenticated => write!(f, "Not signed in to GitLab"),
            Self::Http(e) => write!(f, "GitLab network error: {e}"),
            Self::Api { status, message } => write!(f, "GitLab API {status}: {message}"),
            Self::Msg(m) => write!(f, "{m}"),
        }
    }
}

impl std::error::Error for GitLabError {}

impl GitLabClient {
    pub fn new(host: impl AsRef<str>, token: impl Into<String>) -> Self {
        let host = host.as_ref().trim().trim_end_matches('/').to_string();
        let host = if host.is_empty() {
            "https://gitlab.com".into()
        } else if host.starts_with("http://") || host.starts_with("https://") {
            host
        } else {
            format!("https://{host}")
        };
        Self {
            host,
            token: token.into(),
        }
    }

    fn agent() -> ureq::Agent {
        ureq::AgentBuilder::new()
            .timeout_read(Duration::from_secs(30))
            .timeout_write(Duration::from_secs(15))
            .user_agent("QuickGitNext/3.0 (GitLab client)")
            .build()
    }

    fn get_json<T: for<'de> Deserialize<'de>>(&self, path: &str) -> Result<T, GitLabError> {
        if self.token.trim().is_empty() {
            return Err(GitLabError::NotAuthenticated);
        }
        let url = format!("{}{path}", self.host);
        let resp = Self::agent()
            .get(&url)
            .set("PRIVATE-TOKEN", &self.token)
            .set("Accept", "application/json")
            .call()
            .map_err(|e| GitLabError::Http(e.to_string()))?;
        let status = resp.status();
        if status == 401 || status == 403 {
            let body = resp.into_string().unwrap_or_default();
            return Err(GitLabError::Api {
                status,
                message: body,
            });
        }
        if !(200..300).contains(&status) {
            let body = resp.into_string().unwrap_or_default();
            return Err(GitLabError::Api {
                status,
                message: body,
            });
        }
        resp.into_json()
            .map_err(|e| GitLabError::Msg(e.to_string()))
    }

    pub fn whoami(&self) -> Result<GitLabUser, GitLabError> {
        self.get_json("/api/v4/user")
    }

    pub fn get_user(&self, username: &str) -> Result<GitLabUser, GitLabError> {
        // Search then exact match.
        let users: Vec<GitLabUser> = self.get_json(&format!(
            "/api/v4/users?username={}",
            urlencoding_simple(username)
        ))?;
        users
            .into_iter()
            .find(|u| u.username.eq_ignore_ascii_case(username))
            .ok_or_else(|| GitLabError::Msg(format!("User @{username} not found")))
    }

    pub fn search_users(&self, query: &str) -> Result<Vec<GitLabUser>, GitLabError> {
        self.get_json(&format!(
            "/api/v4/users?search={}&per_page=30",
            urlencoding_simple(query)
        ))
    }

    pub fn list_projects(&self, page: u32) -> Result<Vec<GitLabProject>, GitLabError> {
        let page = page.max(1);
        self.get_json(&format!(
            "/api/v4/projects?membership=true&simple=true&order_by=last_activity_at&sort=desc&per_page=50&page={page}"
        ))
    }

    pub fn list_group_projects(
        &self,
        group: &str,
        page: u32,
    ) -> Result<Vec<GitLabProject>, GitLabError> {
        let page = page.max(1);
        let group = urlencoding_simple(group);
        self.get_json(&format!(
            "/api/v4/groups/{group}/projects?include_subgroups=true&simple=true&order_by=last_activity_at&sort=desc&per_page=50&page={page}"
        ))
    }

    pub fn list_groups(&self) -> Result<Vec<GitLabGroup>, GitLabError> {
        self.get_json("/api/v4/groups?min_access_level=10&per_page=100")
    }

    pub fn search_projects(&self, query: &str) -> Result<Vec<GitLabProject>, GitLabError> {
        self.get_json(&format!(
            "/api/v4/projects?search={}&simple=true&order_by=last_activity_at&sort=desc&per_page=30",
            urlencoding_simple(query)
        ))
    }

    pub fn host(&self) -> &str {
        &self.host
    }
}

fn urlencoding_simple(s: &str) -> String {
    let mut out = String::with_capacity(s.len());
    for b in s.bytes() {
        match b {
            b'A'..=b'Z' | b'a'..=b'z' | b'0'..=b'9' | b'-' | b'_' | b'.' | b'~' => {
                out.push(b as char);
            }
            b'/' => out.push_str("%2F"),
            _ => out.push_str(&format!("%{b:02X}")),
        }
    }
    out
}
