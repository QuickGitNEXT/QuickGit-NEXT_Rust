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
}

impl Default for Prefs {
    fn default() -> Self {
        Self {
            recent_repos: Vec::new(),
            ui_mode: UiMode::Material,
            dark: true,
            default_clone_dir: None,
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
}
