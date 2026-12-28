//! Git LFS helpers (shells out to `git-lfs` / `git lfs`).
//! libgit2 does not apply LFS filters, so we invoke the official CLI when present.
//!
//! GUI apps often start with a minimal PATH (desktop / Start Menu), so we resolve
//! full paths to `git` and `git-lfs` and inject them into the child environment.

use crate::git::{OpenRepo, RepoError};
use std::ffi::{OsStr, OsString};
use std::fs;
use std::path::{Path, PathBuf};
use std::process::{Command, Stdio};
use std::sync::{Mutex, OnceLock, PoisonError};

/// Pinned for reproducible auto-install; bump intentionally with packaging.
const GIT_LFS_VERSION: &str = "3.6.1";

/// Cached `git` lookup: outer `None` = not searched yet, inner `None` = not found.
/// Misses are cached too, because a failed search starts PowerShell and
/// `where.exe`, which is too expensive to repeat on every call.
static GIT: Mutex<Option<Option<PathBuf>>> = Mutex::new(None);

/// Cached "is Git LFS usable?" answer: `None` = not probed yet.
static AVAILABLE: Mutex<Option<bool>> = Mutex::new(None);

/// Build a `Command` for a background helper process.
///
/// Release builds use the Windows GUI subsystem and so own no console. Windows
/// then opens a new console window for every console child (git, powershell,
/// where, tar) unless `CREATE_NO_WINDOW` is set. Children of `git`, including
/// `git-lfs`, share its hidden console.
fn hidden_command(program: impl AsRef<OsStr>) -> Command {
    let mut cmd = Command::new(program);
    // Nobody can answer a prompt from an invisible console, so fail instead.
    cmd.stdin(Stdio::null()).env("GIT_TERMINAL_PROMPT", "0");
    #[cfg(windows)]
    {
        use std::os::windows::process::CommandExt;
        const CREATE_NO_WINDOW: u32 = 0x0800_0000;
        cmd.creation_flags(CREATE_NO_WINDOW);
    }
    cmd
}

fn git_lfs_exe_name() -> &'static str {
    if cfg!(windows) {
        "git-lfs.exe"
    } else {
        "git-lfs"
    }
}

fn git_exe_name() -> &'static str {
    if cfg!(windows) {
        "git.exe"
    } else {
        "git"
    }
}

fn path_sep() -> &'static str {
    if cfg!(windows) {
        ";"
    } else {
        ":"
    }
}

fn config_lfs_dir() -> PathBuf {
    crate::prefs::Prefs::config_dir().join("bin")
}

/// Directories that may contain a bundled / local `git-lfs` binary.
fn candidate_lfs_dirs() -> Vec<PathBuf> {
    let mut dirs = Vec::new();

    if let Ok(exe) = std::env::current_exe() {
        let exe = fs::canonicalize(&exe).unwrap_or(exe);
        if let Some(parent) = exe.parent() {
            dirs.push(parent.to_path_buf());
            if let Some(usr) = parent.parent() {
                dirs.push(usr.join("lib").join("quickgitnext").join("bin"));
            }
        }
    }

    #[cfg(not(windows))]
    {
        dirs.push(PathBuf::from("/usr/lib/quickgitnext/bin"));
        dirs.push(PathBuf::from("/usr/local/lib/quickgitnext/bin"));
    }

    // Next to Git for Windows / system git (git looks here for git-lfs)
    if let Some(git) = find_git_binary() {
        if let Some(parent) = git.parent() {
            dirs.push(parent.to_path_buf());
            // Git for Windows: …/Git/cmd/git.exe → also …/Git/mingw64/bin
            if let Some(git_root) = parent.parent() {
                dirs.push(git_root.join("mingw64").join("bin"));
                dirs.push(git_root.join("usr").join("bin"));
            }
        }
    }

    dirs.push(config_lfs_dir());
    dirs
}

/// Locate a usable `git` executable (PATH is often incomplete for GUI launches).
fn find_git_binary() -> Option<PathBuf> {
    // The lock is held during discovery so concurrent callers do not search twice.
    let mut cache = GIT.lock().unwrap_or_else(PoisonError::into_inner);
    cache.get_or_insert_with(discover_git).clone()
}

fn discover_git() -> Option<PathBuf> {
    let name = git_exe_name();

    // 1) Process PATH
    if let Some(p) = which_in_path_env(name, std::env::var_os("PATH")) {
        if git_works(&p) {
            return Some(p);
        }
    }

    // 2) Windows: merge Machine + User PATH from the registry (GUI apps often miss these)
    #[cfg(windows)]
    {
        if let Some(reg_path) = windows_merged_path() {
            if let Some(p) = which_in_path_env(name, Some(OsString::from(reg_path))) {
                if git_works(&p) {
                    return Some(p);
                }
            }
        }
        // 3) where.exe (uses system resolution)
        if let Some(p) = windows_where(name) {
            if git_works(&p) {
                return Some(p);
            }
        }
    }

    // 4) Well-known install locations
    known_git_locations()
        .into_iter()
        .find(|p| p.is_file() && git_works(p))
}

fn git_works(path: &Path) -> bool {
    hidden_command(path)
        .args(["--version"])
        .output()
        .map(|o| o.status.success())
        .unwrap_or(false)
}

fn known_git_locations() -> Vec<PathBuf> {
    let mut candidates: Vec<PathBuf> = Vec::new();
    #[cfg(windows)]
    {
        let pf = std::env::var_os("ProgramFiles").map(PathBuf::from);
        let pf86 = std::env::var_os("ProgramFiles(x86)").map(PathBuf::from);
        let local = std::env::var_os("LOCALAPPDATA").map(PathBuf::from);
        let user = std::env::var_os("USERPROFILE").map(PathBuf::from);
        for base in [pf, pf86, local].into_iter().flatten() {
            candidates.push(base.join("Git").join("cmd").join("git.exe"));
            candidates.push(base.join("Git").join("bin").join("git.exe"));
        }
        candidates.push(PathBuf::from(r"C:\Program Files\Git\cmd\git.exe"));
        candidates.push(PathBuf::from(r"C:\Program Files (x86)\Git\cmd\git.exe"));
        // Scoop / Chocolatey / user tools
        if let Some(u) = user {
            candidates.push(u.join("scoop").join("shims").join("git.exe"));
            candidates.push(
                u.join("scoop")
                    .join("apps")
                    .join("git")
                    .join("current")
                    .join("cmd")
                    .join("git.exe"),
            );
            candidates.push(
                u.join("AppData")
                    .join("Local")
                    .join("Programs")
                    .join("Git")
                    .join("cmd")
                    .join("git.exe"),
            );
        }
        if let Some(l) = std::env::var_os("LOCALAPPDATA").map(PathBuf::from) {
            candidates.push(l.join("Programs").join("Git").join("cmd").join("git.exe"));
        }
    }
    #[cfg(not(windows))]
    {
        for p in [
            "/usr/bin/git",
            "/usr/local/bin/git",
            "/bin/git",
            "/opt/homebrew/bin/git",
            "/opt/local/bin/git",
        ] {
            candidates.push(PathBuf::from(p));
        }
    }
    // Last, so a user's own Git (with its config and updates) wins over ours.
    #[cfg(windows)]
    if let Some(dir) = std::env::current_exe()
        .ok()
        .and_then(|exe| exe.parent().map(Path::to_path_buf))
    {
        candidates.push(dir.join("git").join("cmd").join("git.exe"));
    }
    candidates
}

#[cfg(windows)]
fn windows_merged_path() -> Option<String> {
    // Machine + User PATH as Windows would after logon (GUI apps often miss User PATH).
    let mut parts: Vec<String> = Vec::new();
    if let Ok(p) = std::env::var("PATH") {
        parts.push(p);
    }
    // PowerShell expands REG_EXPAND_SZ correctly
    let ps = r#"
$m = [Environment]::GetEnvironmentVariable('Path','Machine');
$u = [Environment]::GetEnvironmentVariable('Path','User');
Write-Output $m;
Write-Output $u;
"#;
    if let Ok(out) = hidden_command("powershell.exe")
        .args(["-NoProfile", "-NonInteractive", "-Command", ps])
        .output()
    {
        if out.status.success() {
            let text = String::from_utf8_lossy(&out.stdout);
            for line in text.lines() {
                let line = line.trim();
                if !line.is_empty() {
                    parts.push(line.to_string());
                }
            }
        }
    }
    if parts.is_empty() {
        None
    } else {
        Some(parts.join(";"))
    }
}

#[cfg(windows)]
fn windows_where(name: &str) -> Option<PathBuf> {
    let out = hidden_command("where.exe").arg(name).output().ok()?;
    if !out.status.success() {
        return None;
    }
    let stdout = String::from_utf8_lossy(&out.stdout);
    let first = stdout.lines().next()?.trim();
    if first.is_empty() {
        return None;
    }
    let p = PathBuf::from(first);
    if p.is_file() {
        Some(p)
    } else {
        None
    }
}

fn which_in_path_env(name: &str, path: Option<OsString>) -> Option<PathBuf> {
    let path = path?;
    for dir in std::env::split_paths(&path) {
        let p = dir.join(name);
        if p.is_file() {
            return Some(p);
        }
    }
    None
}

fn which_in_path(name: &str) -> Option<PathBuf> {
    which_in_path_env(name, std::env::var_os("PATH"))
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
    // Also search PATH
    which_in_path(name)
}

fn binary_responds(path: &Path) -> bool {
    hidden_command(path)
        .arg("version")
        .output()
        .map(|o| o.status.success())
        .unwrap_or(false)
}

/// Build a PATH that includes git + git-lfs locations for child processes.
fn child_path_env() -> OsString {
    let mut dirs: Vec<PathBuf> = Vec::new();
    if let Some(lfs) = local_lfs_path() {
        if let Some(d) = lfs.parent() {
            dirs.push(d.to_path_buf());
        }
    }
    dirs.extend(candidate_lfs_dirs());
    if let Some(git) = find_git_binary() {
        if let Some(d) = git.parent() {
            dirs.push(d.to_path_buf());
        }
    }
    let sep = path_sep();
    let mut parts: Vec<String> = dirs.into_iter().map(|d| d.display().to_string()).collect();
    if let Some(cur) = std::env::var_os("PATH") {
        parts.push(cur.to_string_lossy().into_owned());
    }
    // Dedupe while preserving order
    let mut seen = std::collections::HashSet::new();
    let mut out = Vec::new();
    for p in parts {
        let key = if cfg!(windows) {
            p.to_ascii_lowercase()
        } else {
            p.clone()
        };
        if seen.insert(key) {
            out.push(p);
        }
    }
    OsString::from(out.join(sep))
}

fn git_command() -> Result<Command, RepoError> {
    let git = find_git_binary().ok_or_else(|| {
        RepoError::Msg(
            "Git was not found. Install Git and restart QuickGitNext \
(https://git-scm.com), or ensure `git` is on your PATH."
                .into(),
        )
    })?;
    let mut cmd = hidden_command(git);
    cmd.env("PATH", child_path_env());
    Ok(cmd)
}

fn system_lfs_available() -> bool {
    let Ok(mut cmd) = git_command() else {
        return false;
    };
    cmd.args(["lfs", "version"])
        .output()
        .map(|o| o.status.success())
        .unwrap_or(false)
}

/// Ensure local git-lfs is discoverable. Does not download (use [`install_lfs_local`]).
pub fn ensure_lfs_path() {
    static DONE: OnceLock<()> = OnceLock::new();
    let _ = DONE.get_or_init(|| {
        let _ = local_lfs_path();
        let _ = find_git_binary();
    });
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
    fs::create_dir_all(&tmp).map_err(|e| RepoError::Msg(format!("temp dir: {e}")))?;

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
        .set("User-Agent", "QuickGitNext")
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

    let status = if archive_name.ends_with(".zip") {
        hidden_command("tar")
            .args([
                "-xf",
                &archive_path.to_string_lossy(),
                "-C",
                &tmp.to_string_lossy(),
            ])
            .status()
    } else {
        hidden_command("tar")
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

/// Force a (re)download into the config bin. Returns version string or error.
pub fn install_lfs_local() -> Result<String, RepoError> {
    // Only the Windows-specific copy below reads `path`.
    #[cfg_attr(not(windows), allow(unused_variables))]
    let path = download_lfs_to_config()?;
    // Optionally copy next to Git for Windows so `git lfs` finds it without PATH tricks
    #[cfg(windows)]
    {
        if let Some(git) = find_git_binary() {
            if let Some(dir) = git.parent() {
                let sibling = dir.join("git-lfs.exe");
                if !sibling.exists() {
                    let _ = fs::copy(&path, &sibling);
                }
            }
        }
    }
    // Drop the earlier "not found" answer so the UI sees the new binary.
    lfs_reset_detection();
    lfs_available();
    lfs_version()
}

fn run_in(repo_path: &Path, args: &[&str]) -> Result<String, RepoError> {
    ensure_lfs_path();
    // Prefer ensuring we have an lfs binary before invoking
    if local_lfs_path().is_none() && !system_lfs_available() {
        return Err(RepoError::Msg(
            "Git LFS not found — open Status → Git LFS → Install Git LFS \
(or install from https://git-lfs.com)."
                .into(),
        ));
    }
    let mut cmd = git_command()?;
    let out = cmd
        .args(args)
        .current_dir(repo_path)
        .output()
        .map_err(|e| RepoError::Msg(format!("failed to run `git {}`: {e}", args.join(" "))))?;
    let stdout = String::from_utf8_lossy(&out.stdout).trim().to_string();
    let stderr = String::from_utf8_lossy(&out.stderr).trim().to_string();
    if out.status.success() {
        Ok(if stdout.is_empty() { stderr } else { stdout })
    } else {
        let msg = if stderr.is_empty() { stdout } else { stderr };
        // Common when git is found but git-lfs is not on its PATH
        if msg.to_lowercase().contains("is not a git command") || msg.to_lowercase().contains("lfs")
        {
            return Err(RepoError::Msg(format!(
                "{msg} — try Status → Git LFS → Install Git LFS"
            )));
        }
        Err(RepoError::Msg(format!(
            "git {} failed: {msg}",
            args.join(" ")
        )))
    }
}

/// Last known availability, without starting any process. Safe to call from
/// the UI thread on every frame; `None` means nobody has probed yet.
pub fn lfs_cached_availability() -> Option<bool> {
    *AVAILABLE.lock().unwrap_or_else(PoisonError::into_inner)
}

/// Forget cached lookups, e.g. after the user installs Git or Git LFS.
pub fn lfs_reset_detection() {
    *GIT.lock().unwrap_or_else(PoisonError::into_inner) = None;
    *AVAILABLE.lock().unwrap_or_else(PoisonError::into_inner) = None;
}

/// Whether `git lfs` is available (system, bundled, config).
///
/// The first call starts processes and can block; later calls are cached.
pub fn lfs_available() -> bool {
    if let Some(known) = lfs_cached_availability() {
        return known;
    }
    ensure_lfs_path();
    // Probe without holding the lock so the UI can keep reading the cache.
    let found = system_lfs_available()
        || local_lfs_path()
            .map(|p| binary_responds(&p))
            .unwrap_or(false);
    *AVAILABLE.lock().unwrap_or_else(PoisonError::into_inner) = Some(found);
    found
}

pub fn lfs_version() -> Result<String, RepoError> {
    ensure_lfs_path();
    if let Ok(mut cmd) = git_command() {
        if let Ok(out) = cmd.args(["lfs", "version"]).output() {
            if out.status.success() {
                return Ok(String::from_utf8_lossy(&out.stdout).trim().to_string());
            }
        }
    }
    if let Some(p) = local_lfs_path() {
        let out = hidden_command(&p)
            .arg("version")
            .output()
            .map_err(|e| RepoError::Msg(format!("git-lfs: {e}")))?;
        if out.status.success() {
            return Ok(String::from_utf8_lossy(&out.stdout).trim().to_string());
        }
    }
    Err(RepoError::Msg(
        "Git LFS is not available. Use Status → Git LFS → Install Git LFS, \
or install from https://git-lfs.com"
            .into(),
    ))
}

pub fn lfs_install(repo: &OpenRepo) -> Result<String, RepoError> {
    ensure_available()?;
    run_in(&repo.path, &["lfs", "install", "--local"])
}

pub fn lfs_pull(repo: &OpenRepo) -> Result<String, RepoError> {
    ensure_available()?;
    run_in(&repo.path, &["lfs", "pull"])
}

pub fn lfs_push(repo: &OpenRepo, remote: &str) -> Result<String, RepoError> {
    ensure_available()?;
    run_in(&repo.path, &["lfs", "push", "--all", remote])
}

/// Upload the LFS objects of one branch, for use right after `git push`.
///
/// Unlike [`lfs_push`] this leaves other branches alone. `--all` is still needed:
/// `git push` has already moved the remote-tracking ref, so without it Git LFS
/// concludes the remote has every object and uploads nothing.
pub fn lfs_push_branch(repo: &OpenRepo, remote: &str) -> Result<String, RepoError> {
    ensure_available()?;
    let branch = git2::Repository::open(&repo.path)?
        .head()?
        .shorthand()
        .ok_or_else(|| RepoError::Msg("cannot determine branch name".into()))?
        .to_string();
    run_in(&repo.path, &["lfs", "push", "--all", remote, &branch])
}

/// Whether this repository shows any sign of using Git LFS. Reads local files
/// only and starts no process. Answers `true` if the repository cannot be read,
/// so that an LFS upload is never skipped by mistake.
pub fn repo_uses_lfs(repo: &OpenRepo) -> bool {
    let Ok(git) = git2::Repository::open(&repo.path) else {
        return true;
    };
    let Ok(index) = git.index() else {
        return true;
    };

    // A linked worktree keeps shared data in the main repository's directory.
    let common = fs::read_to_string(git.path().join("commondir"))
        .map(|dir| git.path().join(dir.trim()))
        .unwrap_or_else(|_| git.path().to_path_buf());

    // Objects already stored locally.
    let objects = common.join("lfs").join("objects");
    if fs::read_dir(objects).is_ok_and(|mut entries| entries.next().is_some()) {
        return true;
    }

    // An LFS filter in any attributes file, tracked or not.
    let mut files = vec![
        common.join("info").join("attributes"),
        repo.path.join(".gitattributes"),
    ];
    for entry in index.iter() {
        let path = String::from_utf8_lossy(&entry.path).into_owned();
        if path.ends_with("/.gitattributes") {
            files.push(repo.path.join(path));
        }
    }
    files.iter().any(|file| {
        fs::read(file).is_ok_and(|text| String::from_utf8_lossy(&text).contains("filter=lfs"))
    })
}

pub fn lfs_ls_files(repo: &OpenRepo) -> Result<String, RepoError> {
    ensure_available()?;
    run_in(&repo.path, &["lfs", "ls-files"])
}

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
            "Git LFS not found — open Status → Git LFS → Install Git LFS \
(or install from https://git-lfs.com)."
                .into(),
        ))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn detects_whether_a_repo_uses_lfs() {
        let dir = tempfile::tempdir().unwrap();
        let repo = OpenRepo::init(dir.path()).unwrap();
        assert!(!repo_uses_lfs(&repo));

        fs::write(
            dir.path().join(".gitattributes"),
            "*.bin filter=lfs diff=lfs merge=lfs -text\n",
        )
        .unwrap();
        assert!(repo_uses_lfs(&repo));
    }
}
