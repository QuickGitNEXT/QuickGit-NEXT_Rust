//! Git LFS helpers (shells out to `git-lfs` / `git lfs`).
//! libgit2 does not apply LFS filters, so we invoke the official CLI when present.
//!
//! Resolution order:
//! 1. System `git lfs` already on PATH
//! 2. Bundled next to this executable (MSI / AppImage / portable)
//! 3. `/usr/lib/quickgit-rust/bin` (deb / rpm)
//! 4. User config `…/QuickGitRust/bin` (previous auto-install)
//! 5. Auto-download official git-lfs into the config bin dir (once)

use crate::git::{OpenRepo, RepoError};
use std::fs;
use std::path::{Path, PathBuf};
use std::process::Command;
use std::sync::OnceLock;

/// Pinned for reproducible auto-install; bump intentionally with packaging.
const GIT_LFS_VERSION: &str = "3.6.1";

fn git_lfs_exe_name() -> &'static str {
    if cfg!(windows) {
        "git-lfs.exe"
    } else {
        "git-lfs"
    }
}

fn config_lfs_dir() -> PathBuf {
    crate::prefs::Prefs::config_dir().join("bin")
}

/// Directories that may contain a bundled / local `git-lfs` binary.
fn candidate_lfs_dirs() -> Vec<PathBuf> {
    let mut dirs = Vec::new();

    // 1) Same directory as this executable (MSI install dir, AppImage usr/bin, cargo target/)
    if let Ok(exe) = std::env::current_exe() {
        // Resolve symlinks when possible (AppImage / install wrappers)
        let exe = fs::canonicalize(&exe).unwrap_or(exe);
        if let Some(parent) = exe.parent() {
            dirs.push(parent.to_path_buf());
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

    // 3) Per-user config bin (auto-install target)
    dirs.push(config_lfs_dir());

    dirs
}

/// Path to a local git-lfs binary on disk (not necessarily on PATH yet).
pub fn local_lfs_path() -> Option<PathBuf> {
    let name = git_lfs_exe_name();
    for dir in candidate_lfs_dirs() {
        let p = dir.join(name);
        if p.is_file() {
            return Some(p);
        }
    }
    None
}

fn binary_responds(path: &Path) -> bool {
    Command::new(path)
        .arg("version")
        .output()
        .map(|o| o.status.success())
        .unwrap_or(false)
}

/// Prepend `dir` to PATH for child processes if not already present.
fn prepend_path_env(dir: &Path) {
    let dir_s = dir.display().to_string();
    let key = "PATH";
    let sep = if cfg!(windows) { ";" } else { ":" };
    let cur = std::env::var_os(key).unwrap_or_default();
    let cur_s = cur.to_string_lossy();
    // Case-insensitive compare on Windows
    let already = cur_s.split(sep).any(|p| {
        if cfg!(windows) {
            p.eq_ignore_ascii_case(&dir_s)
        } else {
            p == dir_s
        }
    });
    if already {
        return;
    }
    let new_val = if cur_s.is_empty() {
        dir_s
    } else {
        format!("{dir_s}{sep}{cur_s}")
    };
    // SAFETY: single-threaded GUI; only we mutate PATH for our children
    std::env::set_var(key, new_val);
}

fn system_lfs_available() -> bool {
    Command::new("git")
        .args(["lfs", "version"])
        .output()
        .map(|o| o.status.success())
        .unwrap_or(false)
}

/// Put a known git-lfs directory on PATH and verify `git lfs` works.
fn activate_local_lfs(path: &Path) -> bool {
    if let Some(dir) = path.parent() {
        prepend_path_env(dir);
    }
    // Direct binary check first
    if !binary_responds(path) {
        return false;
    }
    system_lfs_available() || binary_responds(path)
}

/// Download official git-lfs into the user config bin directory.
fn download_lfs_to_config() -> Result<PathBuf, RepoError> {
    let dest_dir = config_lfs_dir();
    fs::create_dir_all(&dest_dir)
        .map_err(|e| RepoError::Msg(format!("create LFS dir {}: {e}", dest_dir.display())))?;
    let dest = dest_dir.join(git_lfs_exe_name());
    if dest.is_file() && binary_responds(&dest) {
        return Ok(dest);
    }

    let tmp = dest_dir.join(format!(".git-lfs-dl-{}", std::process::id()));
    let _ = fs::remove_dir_all(&tmp);
    fs::create_dir_all(&tmp)
        .map_err(|e| RepoError::Msg(format!("temp dir: {e}")))?;

    let (url, archive_name) = if cfg!(windows) {
        (
            format!(
                "https://github.com/git-lfs/git-lfs/releases/download/v{GIT_LFS_VERSION}/git-lfs-windows-amd64-v{GIT_LFS_VERSION}.zip"
            ),
            format!("git-lfs-windows-amd64-v{GIT_LFS_VERSION}.zip"),
        )
    } else {
        (
            format!(
                "https://github.com/git-lfs/git-lfs/releases/download/v{GIT_LFS_VERSION}/git-lfs-linux-amd64-v{GIT_LFS_VERSION}.tar.gz"
            ),
            format!("git-lfs-linux-amd64-v{GIT_LFS_VERSION}.tar.gz"),
        )
    };

    let archive_path = tmp.join(&archive_name);
    let agent = ureq::AgentBuilder::new()
        .timeout_connect(std::time::Duration::from_secs(20))
        .timeout_read(std::time::Duration::from_secs(120))
        .build();
    let resp = agent
        .get(&url)
        .set("User-Agent", "QuickGitRust")
        .call()
        .map_err(|e| RepoError::Msg(format!("download git-lfs: {e}")))?;
    if !(200..300).contains(&resp.status()) {
        return Err(RepoError::Msg(format!(
            "download git-lfs HTTP {}",
            resp.status()
        )));
    }
    let mut reader = resp.into_reader();
    let mut file = fs::File::create(&archive_path)
        .map_err(|e| RepoError::Msg(format!("write archive: {e}")))?;
    std::io::copy(&mut reader, &mut file)
        .map_err(|e| RepoError::Msg(format!("save archive: {e}")))?;
    drop(file);

    // Extract with system tar (Windows 10+ tar handles zip)
    let status = if archive_name.ends_with(".zip") {
        Command::new("tar")
            .args(["-xf", &archive_path.to_string_lossy(), "-C", &tmp.to_string_lossy()])
            .status()
    } else {
        Command::new("tar")
            .args([
                "-xzf",
                &archive_path.to_string_lossy(),
                "-C",
                &tmp.to_string_lossy(),
            ])
            .status()
    }
    .map_err(|e| RepoError::Msg(format!("extract git-lfs (need tar): {e}")))?;
    if !status.success() {
        return Err(RepoError::Msg(
            "failed to extract git-lfs archive (is tar available?)".into(),
        ));
    }

    let name = git_lfs_exe_name();
    let found = find_file_named(&tmp, name)
        .ok_or_else(|| RepoError::Msg(format!("{name} not found in git-lfs archive")))?;
    fs::copy(&found, &dest).map_err(|e| RepoError::Msg(format!("install git-lfs: {e}")))?;
    #[cfg(unix)]
    {
        use std::os::unix::fs::PermissionsExt;
        let mut perms = fs::metadata(&dest)
            .map_err(|e| RepoError::Msg(e.to_string()))?
            .permissions();
        perms.set_mode(0o755);
        let _ = fs::set_permissions(&dest, perms);
    }
    let _ = fs::remove_dir_all(&tmp);

    if !binary_responds(&dest) {
        return Err(RepoError::Msg(
            "git-lfs installed but failed to run — check antivirus / permissions".into(),
        ));
    }
    Ok(dest)
}

fn find_file_named(root: &Path, name: &str) -> Option<PathBuf> {
    let mut stack = vec![root.to_path_buf()];
    while let Some(dir) = stack.pop() {
        let entries = fs::read_dir(&dir).ok()?;
        for ent in entries.flatten() {
            let p = ent.path();
            if p.is_dir() {
                stack.push(p);
            } else if p.file_name().and_then(|s| s.to_str()) == Some(name) {
                return Some(p);
            }
        }
    }
    None
}

/// Ensure git-lfs is on PATH (system, bundled, or previously installed in config).
/// Does not download; use [`install_lfs_local`] for that.
pub fn ensure_lfs_path() {
    static DONE: OnceLock<()> = OnceLock::new();
    let _ = DONE.get_or_init(|| {
        if system_lfs_available() {
            return;
        }
        if let Some(path) = local_lfs_path() {
            let _ = activate_local_lfs(&path);
        }
    });
}

/// Force a (re)download into the config bin. Returns version string or error.
pub fn install_lfs_local() -> Result<String, RepoError> {
    // Clear once-lock is not possible; still install and activate
    let path = download_lfs_to_config()?;
    if !activate_local_lfs(&path) {
        return Err(RepoError::Msg(
            "git-lfs installed but `git lfs` still not available".into(),
        ));
    }
    lfs_version()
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

/// Whether `git lfs` is available (system, bundled, config, or after auto-download).
pub fn lfs_available() -> bool {
    ensure_lfs_path();
    if system_lfs_available() {
        return true;
    }
    // Fallback: direct binary
    local_lfs_path()
        .map(|p| binary_responds(&p))
        .unwrap_or(false)
}

pub fn lfs_version() -> Result<String, RepoError> {
    ensure_lfs_path();
    if let Ok(out) = Command::new("git").args(["lfs", "version"]).output() {
        if out.status.success() {
            return Ok(String::from_utf8_lossy(&out.stdout).trim().to_string());
        }
    }
    if let Some(p) = local_lfs_path() {
        let out = Command::new(&p)
            .arg("version")
            .output()
            .map_err(|e| RepoError::Msg(format!("git-lfs: {e}")))?;
        if out.status.success() {
            return Ok(String::from_utf8_lossy(&out.stdout).trim().to_string());
        }
    }
    Err(RepoError::Msg(
        "Git LFS is not available. Use “Install Git LFS” in Status, or install from https://git-lfs.com"
            .into(),
    ))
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
            "Git LFS not found — click “Install Git LFS” on the Status page, or install from https://git-lfs.com"
                .into(),
        ))
    }
}
