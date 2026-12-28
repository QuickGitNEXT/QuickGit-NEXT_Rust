use crate::git::{OpenRepo, RepoError, StatusSnapshot};

pub struct StatusService;

impl StatusService {
    pub fn snapshot(repo: &OpenRepo) -> Result<StatusSnapshot, RepoError> {
        repo.status()
    }

    pub fn summary(repo: &OpenRepo) -> Result<String, RepoError> {
        let s = repo.status()?;
        Ok(format!(
            "branch {} · {} change(s) · ahead {} behind {}",
            s.branch,
            s.entries.len(),
            s.ahead,
            s.behind
        ))
    }
}
