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
        let repo = self.repo()?;
        let mut revwalk = repo.revwalk()?;
        if let Ok(head) = repo.head() {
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
                id: format!("{:.8}", oid),
                summary: commit.summary().unwrap_or("").to_string(),
                author: commit.author().name().unwrap_or("?").to_string(),
                email: commit.author().email().unwrap_or("").to_string(),
                time,
            });
        }
        Ok(commits)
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
        for p in paths {
            index.add_path(Path::new(p))?;
        }
        index.write()?;
        Ok(())
    }

    pub fn commit(&self, message: &str) -> Result<String, RepoError> {
        let repo = self.repo()?;
        let mut index = repo.index()?;
        let tree_id = index.write_tree()?;
        let tree = repo.find_tree(tree_id)?;
        let sig = repo.signature()?;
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
        let repo = self.repo()?;
        let mut remote = repo.find_remote(remote_name)?;
        let mut cbs = RemoteCallbacks::new();
        cbs.credentials(|_url, username, _| Cred::ssh_key_from_agent(username.unwrap_or("git")));
        let mut opts = FetchOptions::new();
        opts.remote_callbacks(cbs);
        remote.fetch(&[] as &[&str], Some(&mut opts), None)?;
        Ok(())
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
