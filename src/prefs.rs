use serde::{Deserialize, Serialize};
use std::fs;
use std::path::PathBuf;

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, Default)]
#[serde(rename_all = "snake_case")]
pub enum UiMode {
    #[default]
    Material,
    MaterialClassicA11,
    Chrome,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct Prefs {
    pub recent_repos: Vec<String>,
    pub ui_mode: UiMode,
    pub dark: bool,
    pub default_clone_dir: Option<String>,
    /// GitHub Personal Access Token (stored locally; treat config dir as sensitive).
    #[serde(default)]
    pub github_token: Option<String>,
    /// Cached GitHub username from last successful auth.
    #[serde(default)]
    pub github_username: Option<String>,
    /// Git author name used when committing (overrides missing git config).
    #[serde(default)]
    pub git_user_name: Option<String>,
    /// Git author email used when committing (overrides missing git config).
    #[serde(default)]
    pub git_user_email: Option<String>,
}

impl Default for Prefs {
    fn default() -> Self {
        Self {
            recent_repos: Vec::new(),
            ui_mode: UiMode::Material,
            dark: true,
            default_clone_dir: None,
            github_token: None,
            github_username: None,
            git_user_name: None,
            git_user_email: None,
        }
    }
}

impl Prefs {
    pub fn config_dir() -> PathBuf {
        dirs::config_dir()
            .unwrap_or_else(|| PathBuf::from("."))
            .join("QuickGitRust")
    }

    pub fn path() -> PathBuf {
        Self::config_dir().join("prefs.json")
    }

    pub fn load() -> Self {
        match fs::read_to_string(Self::path()) {
            Ok(s) => serde_json::from_str(&s).unwrap_or_default(),
            Err(_) => Self::default(),
        }
    }

    pub fn save(&self) -> std::io::Result<()> {
        fs::create_dir_all(Self::config_dir())?;
        fs::write(
            Self::path(),
            serde_json::to_string_pretty(self).unwrap_or_default(),
        )
    }

    pub fn remember_repo(&mut self, path: &str) {
        self.recent_repos.retain(|p| p != path);
        self.recent_repos.insert(0, path.to_string());
        self.recent_repos.truncate(30);
        let _ = self.save();
    }

    pub fn is_github_logged_in(&self) -> bool {
        self.github_token
            .as_ref()
            .map(|t| !t.trim().is_empty())
            .unwrap_or(false)
    }

    pub fn clear_github(&mut self) {
        self.github_token = None;
        self.github_username = None;
        let _ = self.save();
    }

    pub fn git_identity(&self) -> (Option<&str>, Option<&str>) {
        (
            self.git_user_name.as_deref().filter(|s| !s.trim().is_empty()),
            self.git_user_email
                .as_deref()
                .filter(|s| !s.trim().is_empty()),
        )
    }
}
