//! Git LFS helpers (shells out to `git-lfs` / `git lfs`).
//! libgit2 does not apply LFS filters, so we invoke the official CLI when present.
//!
//! Resolution order for the `git-lfs` binary:
//! 1. System `git lfs` already on PATH
//! 2. Bundled next to this executable (MSI / AppImage / portable)
//! 3. `/usr/lib/quickgit-rust/bin` (deb / rpm)
//! 4. User config `…/QuickGitRust/bin` (optional local install)

use crate::git::{OpenRepo, RepoError};
use std::path::{Path, PathBuf};
use std::process::Command;
use std::sync::OnceLock;

fn git_lfs_exe_name() -> &'static str {
    if cfg!(windows) {
        "git-lfs.exe"
    } else {
        "git-lfs"
    }
}

/// Directories that may contain a bundled `git-lfs` binary.
fn candidate_lfs_dirs() -> Vec<PathBuf> {
    let mut dirs = Vec::new();

    // 1) Same directory as this executable (MSI install dir, AppImage usr/bin, cargo target/)
    if let Ok(exe) = std::env::current_exe() {
        if let Some(parent) = exe.parent() {
            dirs.push(parent.to_path_buf());
            // AppImage layout: …/usr/bin/quickgit-rust → also try …/usr/lib/quickgit-rust/bin
            if let Some(usr) = parent.parent() {
                dirs.push(usr.join("lib").join("quickgit-rust").join("bin"));
            }
        }
    }

    // 2) Debian/RPM location
    #[cfg(not(windows))]
    {
        dirs.push(PathBuf::from("/usr/lib/quickgit-rust/bin"));
        dirs.push(PathBuf::from("/usr/local/lib/quickgit-rust/bin"));
    }

    // 3) Per-user config bin (optional drop-in)
    if let Some(cfg) = dirs::config_dir() {
        dirs.push(cfg.join("QuickGitRust").join("bin"));
    }

    dirs
}

/// Path to a bundled git-lfs binary if one exists on disk.
pub fn bundled_lfs_path() -> Option<PathBuf> {
    let name = git_lfs_exe_name();
    for dir in candidate_lfs_dirs() {
        let p = dir.join(name);
        if p.is_file() {
            return Some(p);
        }
    }
    None
}

/// Prepend `dir` to PATH for child processes if not already present.
fn prepend_path_env(dir: &Path) {
    let dir_s = dir.display().to_string();
    let key = "PATH";
    let sep = if cfg!(windows) { ";" } else { ":" };
    let cur = std::env::var_os(key).unwrap_or_default();
    let cur_s = cur.to_string_lossy();
    if cur_s.split(sep).any(|p| p == dir_s) {
        return;
    }
    let new_val = if cur_s.is_empty() {
        dir_s
    } else {
        format!("{dir_s}{sep}{cur_s}")
    };
    std::env::set_var(key, new_val);
}

/// Ensure a `git-lfs` binary is discoverable by `git lfs` (git looks up `git-lfs` on PATH).
/// Idempotent; safe to call often.
pub fn ensure_lfs_path() {
    static DONE: OnceLock<()> = OnceLock::new();
    let _ = DONE.get_or_init(|| {
        if system_lfs_available() {
            return;
        }
        if let Some(path) = bundled_lfs_path() {
            if let Some(dir) = path.parent() {
                prepend_path_env(dir);
            }
        }
    });
}

fn system_lfs_available() -> bool {
    Command::new("git")
        .args(["lfs", "version"])
        .output()
        .map(|o| o.status.success())
        .unwrap_or(false)
}

fn run_in(repo_path: &Path, args: &[&str]) -> Result<String, RepoError> {
    ensure_lfs_path();
    let out = Command::new("git")
        .args(args)
        .current_dir(repo_path)
        .output()
        .map_err(|e| {
            RepoError::Msg(format!(
                "failed to run `git {}`: {e} (is Git installed?)",
                args.first().unwrap_or(&"")
            ))
        })?;
    let stdout = String::from_utf8_lossy(&out.stdout).trim().to_string();
    let stderr = String::from_utf8_lossy(&out.stderr).trim().to_string();
    if out.status.success() {
        Ok(if stdout.is_empty() { stderr } else { stdout })
    } else {
        let msg = if stderr.is_empty() { stdout } else { stderr };
        Err(RepoError::Msg(format!(
            "git {} failed: {msg}",
            args.join(" ")
        )))
    }
}

/// Whether `git lfs` is available (system PATH or bundled next to the app).
pub fn lfs_available() -> bool {
    ensure_lfs_path();
    system_lfs_available()
}

pub fn lfs_version() -> Result<String, RepoError> {
    ensure_lfs_path();
    let out = Command::new("git")
        .args(["lfs", "version"])
        .output()
        .map_err(|e| RepoError::Msg(format!("git lfs: {e}")))?;
    if out.status.success() {
        Ok(String::from_utf8_lossy(&out.stdout).trim().to_string())
    } else {
        Err(RepoError::Msg(
            "Git LFS is not available. Reinstall QuickGitRust (packages ship git-lfs) \
or install from https://git-lfs.com"
                .into(),
        ))
    }
}

/// Install LFS filters in this repo (`git lfs install --local`).
pub fn lfs_install(repo: &OpenRepo) -> Result<String, RepoError> {
    ensure_available()?;
    run_in(&repo.path, &["lfs", "install", "--local"])
}

/// Fetch and checkout LFS objects for the current checkout.
pub fn lfs_pull(repo: &OpenRepo) -> Result<String, RepoError> {
    ensure_available()?;
    run_in(&repo.path, &["lfs", "pull"])
}

/// Push LFS objects for the current branch to `remote`.
pub fn lfs_push(repo: &OpenRepo, remote: &str) -> Result<String, RepoError> {
    ensure_available()?;
    run_in(&repo.path, &["lfs", "push", "--all", remote])
}

/// List tracked patterns (`git lfs ls-files`).
pub fn lfs_ls_files(repo: &OpenRepo) -> Result<String, RepoError> {
    ensure_available()?;
    run_in(&repo.path, &["lfs", "ls-files"])
}

/// Track a glob pattern (e.g. `*.psd`).
pub fn lfs_track(repo: &OpenRepo, pattern: &str) -> Result<String, RepoError> {
    ensure_available()?;
    let pattern = pattern.trim();
    if pattern.is_empty() {
        return Err(RepoError::Msg("LFS track pattern is empty".into()));
    }
    run_in(&repo.path, &["lfs", "track", pattern])
}

fn ensure_available() -> Result<(), RepoError> {
    if lfs_available() {
        Ok(())
    } else {
        Err(RepoError::Msg(
            "Git LFS not found — this build should ship git-lfs next to the app. \
Reinstall QuickGitRust, or install system git-lfs from https://git-lfs.com"
                .into(),
        ))
    }
}
