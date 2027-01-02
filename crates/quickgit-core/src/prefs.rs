use serde::{Deserialize, Serialize};
use std::fs;
use std::path::PathBuf;

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct Prefs {
    pub recent_repos: Vec<String>,
    pub dark: bool,
    /// Use the Chromebook-style browser shell instead of the native Rust sidebar.
    /// Missing in older prefs files, so those continue to default to Rust Mode.
    #[serde(default)]
    pub chromebook_mode: bool,
    /// Layout shell: "classic" (Rust UI) | "chromebook" | "material".
    /// Material is the Kotlin M3 Expressive floating-nav layout (optional, not default).
    /// Older prefs without this field migrate from `chromebook_mode`.
    #[serde(default = "default_layout_mode")]
    pub layout_mode: String,
    /// True once the user has picked a layout; until then it follows screen size.
    #[serde(default)]
    pub layout_chosen: bool,
    /// Theme id as used by the Kotlin apps ("ACCENT", "NORD", ...).
    #[serde(default = "default_style")]
    pub color_style: String,
    pub default_clone_dir: Option<String>,
    /// GitHub Personal Access Token (stored locally; treat config dir as sensitive).
    #[serde(default)]
    pub github_token: Option<String>,
    /// Cached GitHub username from last successful auth.
    #[serde(default)]
    pub github_username: Option<String>,
    /// GitLab personal access token.
    #[serde(default)]
    pub gitlab_token: Option<String>,
    /// GitLab host origin (default https://gitlab.com).
    #[serde(default)]
    pub gitlab_host: Option<String>,
    /// Cached GitLab username.
    #[serde(default)]
    pub gitlab_username: Option<String>,
    /// Gerrit server origin, e.g. https://gerrit.example.com
    #[serde(default)]
    pub gerrit_host: Option<String>,
    /// Gerrit account username.
    #[serde(default)]
    pub gerrit_username: Option<String>,
    /// Gerrit HTTP password (not the account password).
    #[serde(default)]
    pub gerrit_password: Option<String>,
    /// Git author name used when committing (overrides missing git config).
    #[serde(default)]
    pub git_user_name: Option<String>,
    /// Git author email used when committing (overrides missing git config).
    #[serde(default)]
    pub git_user_email: Option<String>,
}

fn default_style() -> String {
    "ACCENT".to_string()
}

fn default_layout_mode() -> String {
    // Preserve historical defaults: Android ships Chromebook chrome; desktop is Classic.
    #[cfg(target_os = "android")]
    {
        "chromebook".to_string()
    }
    #[cfg(not(target_os = "android"))]
    {
        "classic".to_string()
    }
}

/// True when we can create (or already have) the directory tree under `path`.
fn can_create_under(path: &std::path::Path) -> bool {
    if path.exists() {
        return path.is_dir();
    }
    match fs::create_dir_all(path) {
        Ok(()) => true,
        Err(_) => false,
    }
}

impl Default for Prefs {
    fn default() -> Self {
        Self {
            recent_repos: Vec::new(),
            dark: true,
            #[cfg(not(target_os = "android"))]
            chromebook_mode: false,
            #[cfg(target_os = "android")]
            chromebook_mode: true,
            layout_mode: default_layout_mode(),
            layout_chosen: false,
            color_style: default_style(),
            default_clone_dir: None,
            github_token: None,
            github_username: None,
            gitlab_token: None,
            gitlab_host: None,
            gitlab_username: None,
            gerrit_host: None,
            gerrit_username: None,
            gerrit_password: None,
            git_user_name: None,
            git_user_email: None,
        }
    }
}

impl Prefs {
    /// Normalized layout mode id.
    pub fn layout_mode_id(&self) -> &str {
        match self.layout_mode.to_ascii_lowercase().as_str() {
            "material" | "next" | "tablet" => "material",
            // Material Classic (A11): Android 11 fixed bottom nav (not M3 floating).
            "material_classic" | "classic_a11" | "a11" | "compact" => "material_classic",
            "chromebook" | "chrome" => "chromebook",
            "classic" | "rust" => "classic",
            _ => "classic",
        }
    }

    /// M3 Expressive floating bottom nav.
    pub fn is_material_layout(&self) -> bool {
        matches!(self.layout_mode_id(), "material" | "material_classic")
    }

    /// Android 11-style fixed bottom navigation (Material Classic).
    pub fn is_material_classic_layout(&self) -> bool {
        self.layout_mode_id() == "material_classic"
    }

    pub fn is_chromebook_layout(&self) -> bool {
        self.layout_mode_id() == "chromebook"
    }

    /// Chromebook top-chrome or Material bottom-nav — both use chrome-style panels.
    pub fn uses_chrome_shell(&self) -> bool {
        matches!(
            self.layout_mode_id(),
            "chromebook" | "material" | "material_classic"
        ) || self.chromebook_mode
    }

    /// Apply a layout mode and keep `chromebook_mode` in sync for older code paths.
    pub fn set_layout_mode(&mut self, mode: &str) {
        let id = match mode.to_ascii_lowercase().as_str() {
            "material" | "next" | "tablet" => "material",
            "material_classic" | "classic_a11" | "a11" | "compact" => "material_classic",
            "chromebook" | "chrome" => "chromebook",
            "classic" | "rust" => "classic",
            _ => "classic",
        };
        self.layout_mode = id.to_string();
        // Rust classic uses native chrome; Material / Material Classic / Chromebook do not.
        self.chromebook_mode = id != "classic";
    }

    pub fn config_dir() -> PathBuf {
        dirs::config_dir()
            .unwrap_or_else(|| PathBuf::from("."))
            .join("QuickGitNext")
    }

    /// Writable base directory for clones when the user has not set one.
    /// Prefer Documents/Repos, then home/Repos — never the process CWD
    /// (GUI launches from Start Menu often start in Program Files → access denied).
    /// On Android, HOME is set to the app internal data path before prefs load.
    pub fn default_clone_base() -> PathBuf {
        if let Some(docs) = dirs::document_dir() {
            let p = docs.join("Repos");
            if can_create_under(&p) {
                return p;
            }
        }
        if let Some(home) = dirs::home_dir() {
            let p = home.join("Repos");
            if can_create_under(&p) {
                return p;
            }
        }
        // Last resort: config dir (Android internal storage when HOME is set).
        let fallback = Self::config_dir().join("clones");
        let _ = fs::create_dir_all(&fallback);
        fallback
    }

    /// Effective clone base: user preference if set and non-empty, else default_clone_base().
    pub fn effective_clone_base(&self) -> PathBuf {
        self.default_clone_dir
            .as_ref()
            .map(|s| s.trim())
            .filter(|s| !s.is_empty())
            .map(PathBuf::from)
            .unwrap_or_else(Self::default_clone_base)
    }

    /// Platform Downloads folder / QuickGitNext (created on demand).
    /// Windows: %USERPROFILE%\Downloads\QuickGitNext
    /// Linux:   ~/Downloads/QuickGitNext
    /// Android: public Download/QuickGitNext when writable, else app files.
    pub fn downloads_dir() -> PathBuf {
        #[cfg(target_os = "android")]
        {
            // Prefer the shared public Downloads directory so files show up in
            // the system Files / Downloads app.
            for base in [
                PathBuf::from("/storage/emulated/0/Download"),
                PathBuf::from("/sdcard/Download"),
                PathBuf::from("/storage/emulated/0/Downloads"),
            ] {
                let dir = base.join("QuickGitNext");
                if fs::create_dir_all(&dir).is_ok() {
                    // Confirm we can actually write (scoped storage may block).
                    let probe = dir.join(".quickgit_write_probe");
                    if fs::write(&probe, b"ok").is_ok() {
                        let _ = fs::remove_file(&probe);
                        return dir;
                    }
                }
            }
            // Fallback: app-specific external files (still under Downloads-like path).
            if let Some(home) = dirs::home_dir() {
                let dir = home.join("Download").join("QuickGitNext");
                let _ = fs::create_dir_all(&dir);
                return dir;
            }
        }

        let base = dirs::download_dir()
            .or_else(dirs::home_dir)
            .unwrap_or_else(|| PathBuf::from("."));
        let dir = base.join("QuickGitNext");
        let _ = fs::create_dir_all(&dir);
        dir
    }

    /// Full path for an in-app download with the given file name.
    pub fn download_path(file_name: &str) -> PathBuf {
        let name = PathBuf::from(file_name)
            .file_name()
            .map(|s| s.to_os_string())
            .unwrap_or_else(|| file_name.into());
        Self::downloads_dir().join(name)
    }

    pub fn path() -> PathBuf {
        Self::config_dir().join("prefs.json")
    }

    pub fn load() -> Self {
        let mut prefs = match fs::read_to_string(Self::path()) {
            Ok(s) => serde_json::from_str(&s).unwrap_or_default(),
            Err(_) => Self::default(),
        };
        // Migrate pre-layout_mode installs and keep chromebook_mode in sync.
        if prefs.layout_mode.trim().is_empty() {
            prefs.layout_mode = if prefs.chromebook_mode {
                "chromebook".into()
            } else {
                "classic".into()
            };
        }
        // Older desktop prefs may only have chromebook_mode=true.
        if prefs.chromebook_mode && prefs.layout_mode_id() == "classic" {
            prefs.layout_mode = "chromebook".into();
        }
        prefs.chromebook_mode = prefs.is_material_layout() || prefs.is_chromebook_layout();
        // Normalize stored spelling.
        prefs.layout_mode = prefs.layout_mode_id().to_string();
        prefs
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

    pub fn is_gitlab_logged_in(&self) -> bool {
        self.gitlab_token
            .as_ref()
            .map(|t| !t.trim().is_empty())
            .unwrap_or(false)
    }

    pub fn clear_gitlab(&mut self) {
        self.gitlab_token = None;
        self.gitlab_username = None;
        let _ = self.save();
    }

    pub fn gitlab_host_effective(&self) -> String {
        self.gitlab_host
            .as_ref()
            .map(|s| s.trim())
            .filter(|s| !s.is_empty())
            .unwrap_or("https://gitlab.com")
            .to_string()
    }

    pub fn is_gerrit_logged_in(&self) -> bool {
        let user = self
            .gerrit_username
            .as_ref()
            .map(|s| !s.trim().is_empty())
            .unwrap_or(false);
        let pass = self
            .gerrit_password
            .as_ref()
            .map(|s| !s.trim().is_empty())
            .unwrap_or(false);
        let host = self
            .gerrit_host
            .as_ref()
            .map(|s| !s.trim().is_empty())
            .unwrap_or(false);
        user && pass && host
    }

    pub fn clear_gerrit(&mut self) {
        self.gerrit_host = None;
        self.gerrit_username = None;
        self.gerrit_password = None;
        let _ = self.save();
    }

    pub fn git_identity(&self) -> (Option<&str>, Option<&str>) {
        (
            self.git_user_name
                .as_deref()
                .filter(|s| !s.trim().is_empty()),
            self.git_user_email
                .as_deref()
                .filter(|s| !s.trim().is_empty()),
        )
    }
}

#[cfg(test)]
mod tests {
    use super::Prefs;

    #[test]
    fn existing_preferences_default_to_rust_mode() {
        let prefs: Prefs =
            serde_json::from_str(r#"{"recent_repos":[],"dark":true,"default_clone_dir":null}"#)
                .expect("legacy preferences should deserialize");

        assert!(!prefs.chromebook_mode);
    }

    #[test]
    fn chromebook_mode_round_trips() {
        let prefs = Prefs {
            chromebook_mode: true,
            ..Prefs::default()
        };
        let encoded = serde_json::to_string(&prefs).expect("preferences should serialize");
        let decoded: Prefs =
            serde_json::from_str(&encoded).expect("preferences should deserialize");

        assert!(decoded.chromebook_mode);
    }
}
