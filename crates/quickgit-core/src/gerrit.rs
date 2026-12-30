//! Gerrit REST API client (self-hosted or googlesource-style).
//!
//! Auth: HTTP basic with username + HTTP password (account settings).
//! Responses often begin with the `)]}'` XSS prefix, which is stripped.

use serde::Deserialize;
use std::collections::BTreeMap;
use std::time::Duration;

#[derive(Debug, Clone)]
pub struct GerritClient {
    /// Origin without trailing slash, e.g. `https://gerrit.example.com`.
    host: String,
    username: String,
    password: String,
}

#[derive(Debug, Clone, Deserialize)]
pub struct GerritAccount {
    pub _account_id: Option<u64>,
    pub name: Option<String>,
    pub email: Option<String>,
    pub username: Option<String>,
}

#[derive(Debug, Clone, Deserialize)]
pub struct GerritProject {
    pub id: Option<String>,
    pub name: Option<String>,
    pub state: Option<String>,
    pub description: Option<String>,
    /// Present when listing with `d` (description) detail.
    #[serde(default)]
    pub web_links: Option<serde_json::Value>,
}

#[derive(Debug, Clone)]
pub enum GerritError {
    NotAuthenticated,
    Http(String),
    Api { status: u16, message: String },
    Msg(String),
}

impl std::fmt::Display for GerritError {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            Self::NotAuthenticated => write!(f, "Not signed in to Gerrit"),
            Self::Http(e) => write!(f, "Gerrit network error: {e}"),
            Self::Api { status, message } => write!(f, "Gerrit API {status}: {message}"),
            Self::Msg(m) => write!(f, "{m}"),
        }
    }
}

impl std::error::Error for GerritError {}

impl GerritClient {
    pub fn new(
        host: impl AsRef<str>,
        username: impl Into<String>,
        password: impl Into<String>,
    ) -> Self {
        let host = host.as_ref().trim().trim_end_matches('/').to_string();
        let host = if host.is_empty() {
            host
        } else if host.starts_with("http://") || host.starts_with("https://") {
            host
        } else {
            format!("https://{host}")
        };
        Self {
            host,
            username: username.into(),
            password: password.into(),
        }
    }

    fn agent() -> ureq::Agent {
        ureq::AgentBuilder::new()
            .timeout_read(Duration::from_secs(30))
            .timeout_write(Duration::from_secs(15))
            .user_agent("QuickGitNext/3.0 (Gerrit client)")
            .build()
    }

    fn strip_xss_prefix(body: &str) -> &str {
        let t = body.trim_start();
        t.strip_prefix(")]}'")
            .map(|s| s.trim_start_matches(['\r', '\n', ' ']))
            .unwrap_or(t)
    }

    fn get_json_raw(&self, path: &str) -> Result<(u16, String), GerritError> {
        if self.username.trim().is_empty() || self.password.trim().is_empty() {
            return Err(GerritError::NotAuthenticated);
        }
        if self.host.is_empty() {
            return Err(GerritError::Msg(
                "Set a Gerrit host (e.g. https://gerrit.example.com)".into(),
            ));
        }
        let url = format!("{}{path}", self.host);
        let resp = Self::agent()
            .get(&url)
            .set(
                "Authorization",
                &format!(
                    "Basic {}",
                    base64_basic(&self.username, &self.password)
                ),
            )
            .set("Accept", "application/json")
            .call()
            .map_err(|e| GerritError::Http(e.to_string()))?;
        let status = resp.status();
        let body = resp.into_string().unwrap_or_default();
        Ok((status, body))
    }

    fn get_json<T: for<'de> Deserialize<'de>>(&self, path: &str) -> Result<T, GerritError> {
        let (status, body) = self.get_json_raw(path)?;
        if status == 401 || status == 403 {
            return Err(GerritError::Api {
                status,
                message: body,
            });
        }
        if !(200..300).contains(&status) {
            return Err(GerritError::Api {
                status,
                message: body,
            });
        }
        let json = Self::strip_xss_prefix(&body);
        serde_json::from_str(json).map_err(|e| GerritError::Msg(e.to_string()))
    }

    pub fn whoami(&self) -> Result<GerritAccount, GerritError> {
        self.get_json("/a/accounts/self")
    }

    /// List projects (map of name → detail). Returns a flat sorted list.
    pub fn list_projects(&self) -> Result<Vec<GerritProject>, GerritError> {
        // `d` includes description; authenticated `/a/` prefix.
        let map: BTreeMap<String, GerritProject> = self.get_json("/a/projects/?d")?;
        let mut out: Vec<GerritProject> = map
            .into_iter()
            .map(|(name, mut p)| {
                if p.name.is_none() {
                    p.name = Some(name.clone());
                }
                if p.id.is_none() {
                    p.id = Some(name);
                }
                p
            })
            .collect();
        out.sort_by(|a, b| {
            a.name
                .as_deref()
                .unwrap_or("")
                .to_lowercase()
                .cmp(&b.name.as_deref().unwrap_or("").to_lowercase())
        });
        Ok(out)
    }

    pub fn host(&self) -> &str {
        &self.host
    }

    /// HTTPS clone URL heuristic for a project name.
    pub fn http_clone_url(&self, project: &str) -> String {
        let host = self.host.trim_end_matches('/');
        // Common pattern: https://host/project
        format!("{host}/{}", project.trim_start_matches('/'))
    }
}

fn base64_basic(user: &str, pass: &str) -> String {
    // Minimal base64 (std-only) for Basic auth.
    const T: &[u8] = b"ABCDEFGHIJKLMNOPQRSTUVWXYZabcdefghijklmnopqrstuvwxyz0123456789+/";
    let raw = format!("{user}:{pass}");
    let bytes = raw.as_bytes();
    let mut out = Vec::with_capacity((bytes.len() + 2) / 3 * 4);
    let mut i = 0;
    while i < bytes.len() {
        let b0 = bytes[i];
        let b1 = if i + 1 < bytes.len() { bytes[i + 1] } else { 0 };
        let b2 = if i + 2 < bytes.len() { bytes[i + 2] } else { 0 };
        let n = (u32::from(b0) << 16) | (u32::from(b1) << 8) | u32::from(b2);
        out.push(T[((n >> 18) & 63) as usize]);
        out.push(T[((n >> 12) & 63) as usize]);
        out.push(if i + 1 < bytes.len() {
            T[((n >> 6) & 63) as usize]
        } else {
            b'='
        });
        out.push(if i + 2 < bytes.len() {
            T[(n & 63) as usize]
        } else {
            b'='
        });
        i += 3;
    }
    String::from_utf8(out).unwrap_or_default()
}
