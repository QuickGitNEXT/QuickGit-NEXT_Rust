//! Git LFS helpers (shells out to `git-lfs` / `git lfs`).
//! libgit2 does not apply LFS filters, so we invoke the official CLI when present.

use crate::git::{OpenRepo, RepoError};
use std::path::Path;
use std::process::Command;

fn run_in(repo_path: &Path, args: &[&str]) -> Result<String, RepoError> {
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

/// Whether `git lfs` is available on PATH.
pub fn lfs_available() -> bool {
    Command::new("git")
        .args(["lfs", "version"])
        .output()
        .map(|o| o.status.success())
        .unwrap_or(false)
}

pub fn lfs_version() -> Result<String, RepoError> {
    let out = Command::new("git")
        .args(["lfs", "version"])
        .output()
        .map_err(|e| RepoError::Msg(format!("git lfs: {e}")))?;
    if out.status.success() {
        Ok(String::from_utf8_lossy(&out.stdout).trim().to_string())
    } else {
        Err(RepoError::Msg(
            "Git LFS is not installed (install git-lfs and restart)".into(),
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

/// List tracked patterns (`git lfs track` without args shows status via env / ls-files).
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
            "Git LFS not found — install git-lfs (https://git-lfs.com) and ensure `git lfs` works in a terminal"
                .into(),
        ))
    }
}
