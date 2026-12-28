use crate::git::{OpenRepo, RepoError};

pub struct StashService;

impl StashService {
    /// List stashes via libgit2 stash foreach.
    pub fn list(repo: &OpenRepo) -> Result<Vec<String>, RepoError> {
        let mut repo = git2::Repository::open(&repo.path)?;
        let mut out = Vec::new();
        let _ = repo.stash_foreach(|index, message, _oid| {
            out.push(format!("stash@{{{index}}}: {message}"));
            true
        });
        Ok(out)
    }

    pub fn push(repo: &OpenRepo, message: Option<&str>) -> Result<(), RepoError> {
        let mut repo = git2::Repository::open(&repo.path)?;
        let sig = repo.signature()?;
        let msg = message.unwrap_or("QuickGitNext stash");
        repo.stash_save(&sig, msg, None)?;
        Ok(())
    }
}
