use git2::{BranchType, Cred, FetchOptions, RemoteCallbacks, Repository, StatusOptions};
use std::path::{Path, PathBuf};
use thiserror::Error;

#[derive(Debug, Error)]
pub enum RepoError {
    #[error("git error: {0}")]
    Git(#[from] git2::Error),
    #[error("io error: {0}")]
    Io(#[from] std::io::Error),
    #[error("{0}")]
    Msg(String),
}

#[derive(Debug, Clone)]
pub struct OpenRepo {
    pub path: PathBuf,
    pub name: String,
}

#[derive(Debug, Clone)]
pub struct FileStatusEntry {
    pub path: String,
    pub status: String,
}

#[derive(Debug, Clone, Default)]
pub struct StatusSnapshot {
    pub branch: String,
    pub upstream: Option<String>,
    pub ahead: usize,
    pub behind: usize,
    pub entries: Vec<FileStatusEntry>,
}

#[derive(Debug, Clone)]
pub struct BranchInfo {
    pub name: String,
    pub is_head: bool,
    pub is_remote: bool,
}

#[derive(Debug, Clone)]
pub struct CommitInfo {
    pub id: String,
    pub summary: String,
    pub author: String,
    pub email: String,
    pub time: String,
}

#[derive(Debug, Clone)]
pub struct RemoteInfo {
    pub name: String,
    pub url: String,
}

#[derive(Debug, Clone)]
pub struct TagInfo {
    pub name: String,
    pub target: String,
}

impl OpenRepo {
    pub fn open(path: impl AsRef<Path>) -> Result<Self, RepoError> {
        let path = path.as_ref();
        let repo = Repository::discover(path)?;
        let workdir = repo
            .workdir()
            .map(|p| p.to_path_buf())
            .ok_or_else(|| RepoError::Msg("bare repository not supported".into()))?;
        let name = workdir
            .file_name()
            .map(|s| s.to_string_lossy().into_owned())
            .unwrap_or_else(|| workdir.display().to_string());
        Ok(Self {
            path: workdir,
            name,
        })
    }

    pub fn init(path: impl AsRef<Path>) -> Result<Self, RepoError> {
        let path = path.as_ref();
        Repository::init(path)?;
        Self::open(path)
    }

    fn repo(&self) -> Result<Repository, RepoError> {
        Ok(Repository::open(&self.path)?)
    }

    pub fn status(&self) -> Result<StatusSnapshot, RepoError> {
        let repo = self.repo()?;
        let branch = head_shorthand(&repo).unwrap_or_else(|| "(detached)".into());
        let (upstream, ahead, behind) = upstream_ahead_behind(&repo);
        let mut opts = StatusOptions::new();
        opts.include_untracked(true)
            .recurse_untracked_dirs(true)
            .include_ignored(false);
        let statuses = repo.statuses(Some(&mut opts))?;
        let mut entries = Vec::new();
        for entry in statuses.iter() {
            let path = entry.path().unwrap_or("?").to_string();
            entries.push(FileStatusEntry {
                path,
                status: status_label(entry.status()),
            });
        }
        Ok(StatusSnapshot {
            branch,
            upstream,
            ahead,
            behind,
            entries,
        })
    }

    pub fn branches(&self, remotes: bool) -> Result<Vec<BranchInfo>, RepoError> {
        let repo = self.repo()?;
        let mut out = Vec::new();
        let local = repo.branches(Some(BranchType::Local))?;
        for item in local {
            let (branch, _) = item?;
            let name = branch.name()?.unwrap_or("?").to_string();
            out.push(BranchInfo {
                name,
                is_head: branch.is_head(),
                is_remote: false,
            });
        }
        if remotes {
            let remote = repo.branches(Some(BranchType::Remote))?;
            for item in remote {
                let (branch, _) = item?;
                let name = branch.name()?.unwrap_or("?").to_string();
                out.push(BranchInfo {
                    name,
                    is_head: false,
                    is_remote: true,
                });
            }
        }
        out.sort_by(|a, b| {
            b.is_head
                .cmp(&a.is_head)
                .then(a.is_remote.cmp(&b.is_remote))
                .then(a.name.cmp(&b.name))
        });
        Ok(out)
    }

    pub fn recent_commits(&self, limit: usize) -> Result<Vec<CommitInfo>, RepoError> {
        self.commits_from_ref(None, limit)
    }

    /// Commit log starting at HEAD or a named branch / remote-tracking ref.
    pub fn commits_from_ref(
        &self,
        start_ref: Option<&str>,
        limit: usize,
    ) -> Result<Vec<CommitInfo>, RepoError> {
        let repo = self.repo()?;
        let mut revwalk = repo.revwalk()?;
        if let Some(r) = start_ref.map(str::trim).filter(|s| !s.is_empty()) {
            let obj = repo
                .revparse_single(r)
                .map_err(|e| RepoError::Msg(format!("unknown ref '{r}': {e}")))?;
            revwalk.push(obj.peel_to_commit()?.id())?;
        } else if let Ok(head) = repo.head() {
            if let Some(oid) = head.target() {
                revwalk.push(oid)?;
            }
        }
        revwalk.set_sorting(git2::Sort::TIME)?;
        let mut commits = Vec::new();
        for (i, oid) in revwalk.enumerate() {
            if i >= limit {
                break;
            }
            let oid = oid?;
            let commit = repo.find_commit(oid)?;
            let time = chrono::DateTime::from_timestamp(commit.time().seconds(), 0)
                .map(|dt| dt.format("%Y-%m-%d %H:%M").to_string())
                .unwrap_or_default();
            commits.push(CommitInfo {
                id: oid.to_string(),
                summary: commit.summary().unwrap_or("").to_string(),
                author: commit.author().name().unwrap_or("?").to_string(),
                email: commit.author().email().unwrap_or("").to_string(),
                time,
            });
        }
        Ok(commits)
    }

    /// Paths changed in a commit (vs first parent). `status` is A/M/D/R-style.
    pub fn list_commit_changes(&self, commit_id: &str) -> Result<Vec<(String, String)>, RepoError> {
        let repo = self.repo()?;
        let oid =
            git2::Oid::from_str(commit_id.trim()).map_err(|e| RepoError::Msg(e.to_string()))?;
        let commit = repo.find_commit(oid)?;
        let tree = commit.tree()?;
        let parent_tree = if commit.parent_count() > 0 {
            Some(commit.parent(0)?.tree()?)
        } else {
            None
        };
        let mut opts = git2::DiffOptions::new();
        let diff = repo.diff_tree_to_tree(parent_tree.as_ref(), Some(&tree), Some(&mut opts))?;
        let mut out = Vec::new();
        diff.foreach(
            &mut |delta, _| {
                let status = match delta.status() {
                    git2::Delta::Added => "A",
                    git2::Delta::Deleted => "D",
                    git2::Delta::Modified => "M",
                    git2::Delta::Renamed => "R",
                    git2::Delta::Copied => "C",
                    _ => "?",
                };
                let path = delta
                    .new_file()
                    .path()
                    .or_else(|| delta.old_file().path())
                    .map(|p| p.to_string_lossy().into_owned())
                    .unwrap_or_default();
                if !path.is_empty() {
                    out.push((status.to_string(), path));
                }
                true
            },
            None,
            None,
            None,
        )?;
        Ok(out)
    }

    /// Directory listing at a commit (`relative_dir` empty = repo root).
    pub fn list_tree_at_commit(
        &self,
        commit_id: &str,
        relative_dir: &str,
    ) -> Result<Vec<(String, bool)>, RepoError> {
        let repo = self.repo()?;
        let oid =
            git2::Oid::from_str(commit_id.trim()).map_err(|e| RepoError::Msg(e.to_string()))?;
        let commit = repo.find_commit(oid)?;
        let mut tree = commit.tree()?;
        let rel = relative_dir.trim().trim_matches('/');
        if !rel.is_empty() {
            let entry = tree
                .get_path(std::path::Path::new(rel))
                .map_err(|e| RepoError::Msg(format!("path '{rel}': {e}")))?;
            let obj = entry.to_object(&repo)?;
            tree = obj
                .into_tree()
                .map_err(|_| RepoError::Msg(format!("'{rel}' is not a directory")))?;
        }
        let mut out = Vec::new();
        for i in 0..tree.len() {
            if let Some(entry) = tree.get(i) {
                let name = entry.name().unwrap_or("?").to_string();
                let is_dir = matches!(entry.kind(), Some(git2::ObjectType::Tree));
                out.push((name, is_dir));
            }
        }
        out.sort_by(|a, b| match (a.1, b.1) {
            (true, false) => std::cmp::Ordering::Less,
            (false, true) => std::cmp::Ordering::Greater,
            _ => a.0.cmp(&b.0),
        });
        Ok(out)
    }

    /// Read a file blob at a commit (text; binary returns a short placeholder).
    pub fn read_blob_at_commit(
        &self,
        commit_id: &str,
        relative_path: &str,
    ) -> Result<String, RepoError> {
        let repo = self.repo()?;
        let oid =
            git2::Oid::from_str(commit_id.trim()).map_err(|e| RepoError::Msg(e.to_string()))?;
        let commit = repo.find_commit(oid)?;
        let tree = commit.tree()?;
        let path = relative_path.trim().trim_start_matches('/');
        let entry = tree
            .get_path(std::path::Path::new(path))
            .map_err(|e| RepoError::Msg(format!("file '{path}': {e}")))?;
        let obj = entry.to_object(&repo)?;
        let blob = obj
            .into_blob()
            .map_err(|_| RepoError::Msg(format!("'{path}' is not a file")))?;
        let data = blob.content();
        if data.contains(&0) {
            return Ok(format!("[binary file · {} bytes]", data.len()));
        }
        let text = String::from_utf8_lossy(data).into_owned();
        if text.len() > 400_000 {
            Ok(format!(
                "{}…\n\n[truncated · {} bytes total]",
                &text[..400_000],
                data.len()
            ))
        } else {
            Ok(text)
        }
    }

    pub fn hard_reset(&self, commit_id: &str) -> Result<(), RepoError> {
        self.reset_to(commit_id, git2::ResetType::Hard)
    }

    pub fn soft_reset(&self, commit_id: &str) -> Result<(), RepoError> {
        self.reset_to(commit_id, git2::ResetType::Soft)
    }

    pub fn mixed_reset(&self, commit_id: &str) -> Result<(), RepoError> {
        self.reset_to(commit_id, git2::ResetType::Mixed)
    }

    fn reset_to(&self, commit_id: &str, kind: git2::ResetType) -> Result<(), RepoError> {
        let repo = self.repo()?;
        let oid =
            git2::Oid::from_str(commit_id.trim()).map_err(|e| RepoError::Msg(e.to_string()))?;
        let obj = repo.find_object(oid, Some(git2::ObjectType::Commit))?;
        repo.reset(&obj, kind, None)?;
        Ok(())
    }

    pub fn remotes(&self) -> Result<Vec<RemoteInfo>, RepoError> {
        let repo = self.repo()?;
        let names = repo.remotes()?;
        let mut out = Vec::new();
        for name in names.iter().flatten() {
            if let Ok(remote) = repo.find_remote(name) {
                out.push(RemoteInfo {
                    name: name.to_string(),
                    url: remote.url().unwrap_or("").to_string(),
                });
            }
        }
        Ok(out)
    }

    pub fn tags(&self) -> Result<Vec<TagInfo>, RepoError> {
        let repo = self.repo()?;
        let mut out = Vec::new();
        repo.tag_foreach(|oid, name| {
            let name = String::from_utf8_lossy(name)
                .trim_start_matches("refs/tags/")
                .to_string();
            out.push(TagInfo {
                name,
                target: format!("{:.8}", oid),
            });
            true
        })?;
        out.sort_by(|a, b| a.name.cmp(&b.name));
        Ok(out)
    }

    pub fn stage_all(&self) -> Result<(), RepoError> {
        let repo = self.repo()?;
        let mut index = repo.index()?;
        index.add_all(["*"].iter(), git2::IndexAddOption::DEFAULT, None)?;
        index.write()?;
        Ok(())
    }

    pub fn stage_paths(&self, paths: &[&str]) -> Result<(), RepoError> {
        let repo = self.repo()?;
        let mut index = repo.index()?;
        // Paths from status are relative to the workdir. On Android (and any
        // host where process CWD is not the repo root), Path::exists() on a
        // relative path is wrong and would stage a deletion instead of an add.
        let workdir = self.path.as_path();
        for p in paths {
            let rel = Path::new(p);
            let abs = if rel.is_absolute() {
                rel.to_path_buf()
            } else {
                workdir.join(rel)
            };
            if abs.exists() {
                // git2 add_path expects a path relative to the workdir
                let for_index = if rel.is_absolute() {
                    abs.strip_prefix(workdir).unwrap_or(rel)
                } else {
                    rel
                };
                index.add_path(for_index)?;
            } else {
                // stage deletion (path relative to workdir)
                let for_index = if rel.is_absolute() {
                    abs.strip_prefix(workdir).unwrap_or(rel)
                } else {
                    rel
                };
                let _ = index.remove_path(for_index);
            }
        }
        index.write()?;
        Ok(())
    }

    /// Stage files that were just copied into the work tree.
    ///
    /// Ignored files that Git does not already track stay unstaged, so that
    /// uploading hidden files cannot silently commit something like `.env`.
    /// Returns how many were left out for that reason.
    pub fn stage_uploaded(&self, files: &[std::path::PathBuf]) -> Result<usize, RepoError> {
        let repo = self.repo()?;
        let mut index = repo.index()?;
        // The last commit counts as tracked too: a staged deletion has already
        // left the index, and re-uploading that file must bring it back.
        let head = repo.head().ok().and_then(|h| h.peel_to_tree().ok());
        let workdir = self.path.as_path();
        let mut ignored = 0;
        for file in files {
            // git2 requires a workdir-relative path. On Windows, temp paths can
            // mix short (RUNNER~1) and long forms so strip_prefix alone fails —
            // fall back to component-wise relative conversion.
            let rel_buf = relative_to_workdir(workdir, file);
            let rel = rel_buf.as_path();
            let tracked = index.get_path(rel, 0).is_some()
                || head.as_ref().is_some_and(|t| t.get_path(rel).is_ok());
            if !tracked && repo.is_path_ignored(rel)? {
                ignored += 1;
                continue;
            }
            index.add_path(rel)?;
        }
        index.write()?;
        Ok(ignored)
    }

    pub fn unstage_paths(&self, paths: &[&str]) -> Result<(), RepoError> {
        let repo = self.repo()?;
        match repo.revparse_single("HEAD") {
            Ok(obj) => {
                repo.reset_default(Some(&obj), paths)?;
            }
            Err(_) => {
                let mut index = repo.index()?;
                for p in paths {
                    let _ = index.remove_path(Path::new(p));
                }
                index.write()?;
            }
        }
        Ok(())
    }

    pub fn unstage_all(&self) -> Result<(), RepoError> {
        let repo = self.repo()?;
        match repo.revparse_single("HEAD") {
            Ok(obj) => {
                repo.reset_default(Some(&obj), &["."] as &[&str])?;
            }
            Err(_) => {
                let mut index = repo.index()?;
                index.clear()?;
                index.write()?;
            }
        }
        Ok(())
    }

    /// Resolve author/committer signature.
    /// Order: explicit name+email → repo/global git config → error with guidance.
    pub fn signature_with(
        &self,
        name: Option<&str>,
        email: Option<&str>,
    ) -> Result<git2::Signature<'static>, RepoError> {
        let repo = self.repo()?;
        if let (Some(n), Some(e)) = (name.map(str::trim), email.map(str::trim)) {
            if !n.is_empty() && !e.is_empty() {
                return git2::Signature::now(n, e).map_err(RepoError::from);
            }
        }
        match repo.signature() {
            Ok(sig) => {
                // Convert to owned 'static via now() with extracted values
                let name = sig.name().unwrap_or("unknown").to_string();
                let email = sig.email().unwrap_or("unknown").to_string();
                git2::Signature::now(&name, &email).map_err(RepoError::from)
            }
            Err(e) => {
                let msg = e.message().to_string();
                if msg.contains("user.name") || msg.contains("user.email") || msg.contains("config")
                {
                    Err(RepoError::Msg(
                        "Git user.name / user.email not set. \
                         Set them in Settings (Git identity), or run: \
                         git config --global user.name \"Your Name\" && \
                         git config --global user.email \"you@example.com\""
                            .into(),
                    ))
                } else {
                    Err(RepoError::Git(e))
                }
            }
        }
    }

    pub fn commit(
        &self,
        message: &str,
        name: Option<&str>,
        email: Option<&str>,
    ) -> Result<String, RepoError> {
        let repo = self.repo()?;
        let mut index = repo.index()?;
        let tree_id = index.write_tree()?;
        let tree = repo.find_tree(tree_id)?;
        let sig = self.signature_with(name, email)?;
        let parent = match repo.head() {
            Ok(h) => Some(h.peel_to_commit()?),
            Err(_) => None,
        };
        let parents: Vec<&git2::Commit> = parent.iter().collect();
        let oid = repo.commit(Some("HEAD"), &sig, &sig, message, &tree, &parents)?;
        Ok(format!("{:.8}", oid))
    }

    pub fn checkout_branch(&self, name: &str) -> Result<(), RepoError> {
        let repo = self.repo()?;
        let (object, reference) = repo.revparse_ext(name)?;
        repo.checkout_tree(&object, None)?;
        match reference {
            Some(r) => repo.set_head(r.name().unwrap_or(name))?,
            None => repo.set_head_detached(object.id())?,
        }
        Ok(())
    }

    pub fn create_branch(&self, name: &str) -> Result<(), RepoError> {
        let repo = self.repo()?;
        let commit = repo.head()?.peel_to_commit()?;
        repo.branch(name, &commit, false)?;
        Ok(())
    }

    pub fn fetch(&self, remote_name: &str) -> Result<(), RepoError> {
        self.fetch_with_token(remote_name, None)
    }

    pub fn fetch_with_token(
        &self,
        remote_name: &str,
        token: Option<&str>,
    ) -> Result<(), RepoError> {
        crate::ssl::ensure_ssl();
        let repo = self.repo()?;
        let mut remote = repo.find_remote(remote_name)?;
        let token_owned = token.map(|s| s.to_string());
        let mut cbs = RemoteCallbacks::new();
        crate::ssl::attach_certificate_check(&mut cbs);
        cbs.credentials(move |_url, username, allowed| {
            if allowed.contains(git2::CredentialType::SSH_KEY) {
                Cred::ssh_key_from_agent(username.unwrap_or("git"))
            } else if allowed.contains(git2::CredentialType::USER_PASS_PLAINTEXT) {
                if let Some(ref t) = token_owned {
                    Cred::userpass_plaintext(username.unwrap_or("git"), t)
                } else {
                    Cred::default()
                }
            } else {
                Cred::default()
            }
        });
        let mut opts = FetchOptions::new();
        opts.remote_callbacks(cbs);
        remote.fetch(&[] as &[&str], Some(&mut opts), None)?;
        Ok(())
    }

    /// Push the current branch to `remote_name` (e.g. origin).
    pub fn push(&self, remote_name: &str, token: Option<&str>) -> Result<(), RepoError> {
        self.push_inner(remote_name, token, false)
    }

    /// Force-push the current branch (`+refs/heads/…`).
    pub fn push_force(&self, remote_name: &str, token: Option<&str>) -> Result<(), RepoError> {
        self.push_inner(remote_name, token, true)
    }

    /// Force-push with lease via the system `git` CLI (libgit2 has no lease API).
    pub fn push_force_with_lease(
        &self,
        remote_name: &str,
        token: Option<&str>,
    ) -> Result<(), RepoError> {
        self.git_cli_push(remote_name, token, &["--force-with-lease"])
    }

    /// Pull with rebase, then push (safe rewrite workflow).
    pub fn push_rebase(&self, remote_name: &str, token: Option<&str>) -> Result<String, RepoError> {
        let msg = self.pull_rebase(remote_name, token)?;
        self.push(remote_name, token)?;
        Ok(format!("{msg} Then pushed."))
    }

    /// Fetch + rebase current branch onto upstream via system `git`.
    pub fn pull_rebase(&self, remote_name: &str, token: Option<&str>) -> Result<String, RepoError> {
        self.git_cli_pull(remote_name, token, &["--rebase"])
    }

    fn git_cli_push(
        &self,
        remote_name: &str,
        token: Option<&str>,
        extra: &[&str],
    ) -> Result<(), RepoError> {
        let repo = self.repo()?;
        let head = repo.head()?;
        if !head.is_branch() {
            return Err(RepoError::Msg(
                "detached HEAD — checkout a branch before push".into(),
            ));
        }
        let branch = head
            .shorthand()
            .ok_or_else(|| RepoError::Msg("cannot determine branch name".into()))?
            .to_string();
        let mut cmd = std::process::Command::new("git");
        cmd.arg("-C")
            .arg(&self.path)
            .arg("push")
            .args(extra)
            .arg(remote_name)
            .arg(&branch);
        if let Some(t) = token {
            // Prefer HTTPS token auth when remote is https; ignore for SSH.
            let _ = t;
        }
        let out = cmd
            .output()
            .map_err(|e| RepoError::Msg(format!("failed to run git push: {e}")))?;
        if out.status.success() {
            Ok(())
        } else {
            let err = String::from_utf8_lossy(&out.stderr);
            let stdout = String::from_utf8_lossy(&out.stdout);
            Err(RepoError::Msg(
                format!("git push failed: {} {}", err.trim(), stdout.trim())
                    .trim()
                    .into(),
            ))
        }
    }

    fn git_cli_pull(
        &self,
        remote_name: &str,
        token: Option<&str>,
        extra: &[&str],
    ) -> Result<String, RepoError> {
        let mut cmd = std::process::Command::new("git");
        cmd.arg("-C")
            .arg(&self.path)
            .arg("pull")
            .args(extra)
            .arg(remote_name);
        if let Some(t) = token {
            let _ = t;
        }
        let out = cmd
            .output()
            .map_err(|e| RepoError::Msg(format!("failed to run git pull: {e}")))?;
        let stdout = String::from_utf8_lossy(&out.stdout).trim().to_string();
        let stderr = String::from_utf8_lossy(&out.stderr).trim().to_string();
        if out.status.success() {
            Ok(if stdout.is_empty() {
                if stderr.is_empty() {
                    "Pull --rebase OK".into()
                } else {
                    stderr
                }
            } else {
                stdout
            })
        } else {
            Err(RepoError::Msg(format!(
                "git pull failed: {} {}",
                stderr, stdout
            )))
        }
    }

    fn push_inner(
        &self,
        remote_name: &str,
        token: Option<&str>,
        force: bool,
    ) -> Result<(), RepoError> {
        let repo = self.repo()?;
        let head = repo.head()?;
        if !head.is_branch() {
            return Err(RepoError::Msg(
                "detached HEAD — checkout a branch before push".into(),
            ));
        }
        let branch = head
            .shorthand()
            .ok_or_else(|| RepoError::Msg("cannot determine branch name".into()))?
            .to_string();
        let refspec = if force {
            format!("+refs/heads/{branch}:refs/heads/{branch}")
        } else {
            format!("refs/heads/{branch}:refs/heads/{branch}")
        };
        crate::ssl::ensure_ssl();
        let mut remote = repo.find_remote(remote_name)?;
        let token_owned = token.map(|s| s.to_string());
        let mut cbs = RemoteCallbacks::new();
        crate::ssl::attach_certificate_check(&mut cbs);
        cbs.credentials(move |_url, username, allowed| {
            if allowed.contains(git2::CredentialType::SSH_KEY) {
                Cred::ssh_key_from_agent(username.unwrap_or("git"))
            } else if allowed.contains(git2::CredentialType::USER_PASS_PLAINTEXT) {
                if let Some(ref t) = token_owned {
                    Cred::userpass_plaintext(username.unwrap_or("git"), t)
                } else {
                    Cred::default()
                }
            } else {
                Cred::default()
            }
        });
        let mut push_opts = git2::PushOptions::new();
        push_opts.remote_callbacks(cbs);
        remote.push(&[refspec.as_str()], Some(&mut push_opts))?;
        Ok(())
    }

    /// Fetch from remote then merge the upstream tracking branch into HEAD.
    pub fn pull(&self, remote_name: &str, token: Option<&str>) -> Result<String, RepoError> {
        self.fetch_with_token(remote_name, token)?;
        let repo = self.repo()?;
        let head = repo.head()?;
        if !head.is_branch() {
            return Err(RepoError::Msg("detached HEAD — cannot pull".into()));
        }
        let local_branch_name = head
            .shorthand()
            .ok_or_else(|| RepoError::Msg("cannot determine branch name".into()))?
            .to_string();
        let local_branch = repo.find_branch(&local_branch_name, BranchType::Local)?;
        let upstream = local_branch.upstream().map_err(|_| {
            RepoError::Msg(format!(
                "branch '{local_branch_name}' has no upstream — set upstream or push first"
            ))
        })?;
        let upstream_oid = upstream
            .get()
            .target()
            .ok_or_else(|| RepoError::Msg("upstream has no target".into()))?;
        let annotated = repo.find_annotated_commit(upstream_oid)?;
        let (analysis, _pref) = repo.merge_analysis(&[&annotated])?;
        if analysis.is_up_to_date() {
            return Ok("Already up to date.".into());
        }
        if analysis.is_fast_forward() {
            let refname = format!("refs/heads/{local_branch_name}");
            let mut reference = repo.find_reference(&refname)?;
            reference.set_target(upstream_oid, "pull: fast-forward")?;
            repo.set_head(&refname)?;
            repo.checkout_head(Some(git2::build::CheckoutBuilder::default().force()))?;
            return Ok(format!("Fast-forwarded {local_branch_name}."));
        }
        if analysis.is_normal() {
            repo.merge(&[&annotated], None, None)?;
            let mut index = repo.index()?;
            if index.has_conflicts() {
                return Err(RepoError::Msg(
                    "merge conflicts — resolve in the working tree, then commit".into(),
                ));
            }
            let tree_id = index.write_tree()?;
            let tree = repo.find_tree(tree_id)?;
            let sig = self.signature_with(None, None)?;
            let parent = repo.head()?.peel_to_commit()?;
            let merge_commit = repo.find_commit(upstream_oid)?;
            repo.commit(
                Some("HEAD"),
                &sig,
                &sig,
                &format!("Merge branch '{local_branch_name}' of {remote_name}"),
                &tree,
                &[&parent, &merge_commit],
            )?;
            repo.cleanup_state()?;
            return Ok(format!("Merged upstream into {local_branch_name}."));
        }
        Err(RepoError::Msg(
            "pull: unsupported merge analysis result".into(),
        ))
    }

    /// Force-pull: fetch, then hard-reset the current branch to its upstream.
    /// Discards local commits and uncommitted changes on the checked-out branch.
    pub fn pull_force(&self, remote_name: &str, token: Option<&str>) -> Result<String, RepoError> {
        self.fetch_with_token(remote_name, token)?;
        let repo = self.repo()?;
        let head = repo.head()?;
        if !head.is_branch() {
            return Err(RepoError::Msg("detached HEAD — cannot force-pull".into()));
        }
        let local_branch_name = head
            .shorthand()
            .ok_or_else(|| RepoError::Msg("cannot determine branch name".into()))?
            .to_string();
        let local_branch = repo.find_branch(&local_branch_name, BranchType::Local)?;
        let upstream = local_branch.upstream().map_err(|_| {
            RepoError::Msg(format!(
                "branch '{local_branch_name}' has no upstream — set upstream or push first"
            ))
        })?;
        let upstream_oid = upstream
            .get()
            .target()
            .ok_or_else(|| RepoError::Msg("upstream has no target".into()))?;
        let refname = format!("refs/heads/{local_branch_name}");
        let mut reference = repo.find_reference(&refname)?;
        reference.set_target(upstream_oid, "pull --force: hard reset to upstream")?;
        repo.set_head(&refname)?;
        repo.checkout_head(Some(git2::build::CheckoutBuilder::default().force()))?;
        Ok(format!(
            "Force-pulled {local_branch_name} (hard reset to upstream)."
        ))
    }

    pub fn diff_workdir(&self) -> Result<String, RepoError> {
        let repo = self.repo()?;
        let mut opts = git2::DiffOptions::new();
        let diff = repo.diff_index_to_workdir(None, Some(&mut opts))?;
        let mut buf = String::new();
        diff.print(git2::DiffFormat::Patch, |_d, _h, line| {
            let prefix = match line.origin() {
                '+' | '-' | ' ' => line.origin(),
                _ => ' ',
            };
            buf.push(prefix);
            buf.push_str(std::str::from_utf8(line.content()).unwrap_or(""));
            true
        })?;
        Ok(buf)
    }

    /// Diff for a single commit (against its first parent, or empty tree for root).
    pub fn diff_commit(&self, commit_id: &str) -> Result<String, RepoError> {
        let repo = self.repo()?;
        let oid =
            git2::Oid::from_str(commit_id.trim()).map_err(|e| RepoError::Msg(e.to_string()))?;
        let commit = repo.find_commit(oid)?;
        let tree = commit.tree()?;
        let parent_tree = if commit.parent_count() > 0 {
            Some(commit.parent(0)?.tree()?)
        } else {
            None
        };
        let mut opts = git2::DiffOptions::new();
        let diff = repo.diff_tree_to_tree(parent_tree.as_ref(), Some(&tree), Some(&mut opts))?;
        let mut buf = String::new();
        diff.print(git2::DiffFormat::Patch, |_d, _h, line| {
            let prefix = match line.origin() {
                '+' | '-' | ' ' => line.origin(),
                _ => ' ',
            };
            buf.push(prefix);
            buf.push_str(std::str::from_utf8(line.content()).unwrap_or(""));
            true
        })?;
        Ok(buf)
    }

    /// Create a revert commit for `commit_id` on HEAD.
    pub fn revert_commit(
        &self,
        commit_id: &str,
        name: Option<&str>,
        email: Option<&str>,
    ) -> Result<String, RepoError> {
        let repo = self.repo()?;
        let oid =
            git2::Oid::from_str(commit_id.trim()).map_err(|e| RepoError::Msg(e.to_string()))?;
        let commit = repo.find_commit(oid)?;
        let head = repo.head()?.peel_to_commit()?;
        let mut index = repo.revert_commit(&commit, &head, 0, None)?;
        if index.has_conflicts() {
            return Err(RepoError::Msg(
                "revert produced conflicts — resolve them manually, then commit".into(),
            ));
        }
        let tree_oid = index.write_tree_to(&repo)?;
        let tree = repo.find_tree(tree_oid)?;
        let sig = self.signature_with(name, email)?;
        let summary = commit.summary().unwrap_or(commit_id);
        let message = format!("Revert \"{}\"\n\nThis reverts commit {}.", summary, oid);
        // Update files and index before moving HEAD. The default (safe) checkout
        // fails rather than overwrite uncommitted changes.
        repo.checkout_tree(
            tree.as_object(),
            Some(git2::build::CheckoutBuilder::new().safe()),
        )?;
        let new_oid = repo.commit(Some("HEAD"), &sig, &sig, &message, &tree, &[&head])?;
        Ok(format!("{:.8}", new_oid))
    }

    /// Cherry-pick `commit_id` onto HEAD.
    pub fn cherry_pick(
        &self,
        commit_id: &str,
        name: Option<&str>,
        email: Option<&str>,
    ) -> Result<String, RepoError> {
        let repo = self.repo()?;
        let oid =
            git2::Oid::from_str(commit_id.trim()).map_err(|e| RepoError::Msg(e.to_string()))?;
        let commit = repo.find_commit(oid)?;
        let mut cherrypick_opts = git2::CherrypickOptions::new();
        repo.cherrypick(&commit, Some(&mut cherrypick_opts))?;
        let mut index = repo.index()?;
        if index.has_conflicts() {
            return Err(RepoError::Msg(
                "cherry-pick produced conflicts — resolve them manually, then commit".into(),
            ));
        }
        let tree_oid = index.write_tree()?;
        let tree = repo.find_tree(tree_oid)?;
        let head = repo.head()?.peel_to_commit()?;
        let sig = self.signature_with(name, email)?;
        let message = commit
            .message()
            .unwrap_or_else(|| commit.summary().unwrap_or("cherry-pick"))
            .to_string();
        let new_oid = repo.commit(Some("HEAD"), &sig, &sig, &message, &tree, &[&head])?;
        // Clear the cherrypick state
        let state_path = self.path.join(".git").join("CHERRY_PICK_HEAD");
        let _ = std::fs::remove_file(state_path);
        let merge_msg = self.path.join(".git").join("MERGE_MSG");
        let _ = std::fs::remove_file(merge_msg);
        Ok(format!("{:.8}", new_oid))
    }

    /// Add a named remote (e.g. a fork).
    pub fn add_remote(&self, name: &str, url: &str) -> Result<(), RepoError> {
        let name = name.trim();
        let url = url.trim();
        if name.is_empty() || url.is_empty() {
            return Err(RepoError::Msg("remote name and URL are required".into()));
        }
        let repo = self.repo()?;
        repo.remote(name, url)?;
        Ok(())
    }

    /// Remove a remote by name.
    pub fn remove_remote(&self, name: &str) -> Result<(), RepoError> {
        let repo = self.repo()?;
        repo.remote_delete(name.trim())?;
        Ok(())
    }
}

/// Path relative to `workdir` for git2 index APIs (must not be absolute).
/// Handles Windows short/long path prefix mismatches that break `strip_prefix`.
fn relative_to_workdir(workdir: &Path, file: &Path) -> PathBuf {
    if let Ok(rel) = file.strip_prefix(workdir) {
        return rel.to_path_buf();
    }
    // Normalize both sides and try again (Windows drive letter / UNC casing).
    let wd = workdir
        .canonicalize()
        .unwrap_or_else(|_| workdir.to_path_buf());
    let f = file.canonicalize().unwrap_or_else(|_| file.to_path_buf());
    if let Ok(rel) = f.strip_prefix(&wd) {
        return rel.to_path_buf();
    }
    // Last resort: if still absolute, use the file name only so we never feed
    // a drive-prefixed path to git2 (which panics on Windows).
    if f.is_absolute() {
        f.file_name()
            .map(PathBuf::from)
            .unwrap_or_else(|| f.to_path_buf())
    } else {
        f
    }
}

fn head_shorthand(repo: &Repository) -> Option<String> {
    let head = repo.head().ok()?;
    if head.is_branch() {
        head.shorthand().map(|s| s.to_string())
    } else {
        None
    }
}

fn upstream_ahead_behind(repo: &Repository) -> (Option<String>, usize, usize) {
    let head = match repo.head() {
        Ok(h) => h,
        Err(_) => return (None, 0, 0),
    };
    if !head.is_branch() {
        return (None, 0, 0);
    }
    let local = match head.target() {
        Some(t) => t,
        None => return (None, 0, 0),
    };
    let branch = match repo.find_branch(head.shorthand().unwrap_or(""), BranchType::Local) {
        Ok(b) => b,
        Err(_) => return (None, 0, 0),
    };
    let upstream = match branch.upstream() {
        Ok(u) => u,
        Err(_) => return (None, 0, 0),
    };
    let name = upstream.name().ok().flatten().map(|s| s.to_string());
    let remote_oid = match upstream.get().target() {
        Some(t) => t,
        None => return (name, 0, 0),
    };
    match repo.graph_ahead_behind(local, remote_oid) {
        Ok((a, b)) => (name, a, b),
        Err(_) => (name, 0, 0),
    }
}

fn status_label(st: git2::Status) -> String {
    let mut parts = Vec::new();
    if st.is_index_new() {
        parts.push("A");
    }
    if st.is_index_modified() {
        parts.push("M*");
    }
    if st.is_index_deleted() {
        parts.push("D*");
    }
    if st.is_wt_new() {
        parts.push("?");
    }
    if st.is_wt_modified() {
        parts.push("M");
    }
    if st.is_wt_deleted() {
        parts.push("D");
    }
    if st.is_conflicted() {
        parts.push("U");
    }
    if parts.is_empty() {
        "?".into()
    } else {
        parts.join("")
    }
}
