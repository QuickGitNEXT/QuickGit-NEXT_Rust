use crate::git::{OpenRepo, RepoError};

pub struct CommitService;

impl CommitService {
    pub fn stage_all(repo: &OpenRepo) -> Result<(), RepoError> {
        repo.stage_all()
    }

    pub fn stage_paths(repo: &OpenRepo, paths: &[&str]) -> Result<(), RepoError> {
        repo.stage_paths(paths)
    }

    pub fn unstage_paths(repo: &OpenRepo, paths: &[&str]) -> Result<(), RepoError> {
        repo.unstage_paths(paths)
    }

    pub fn unstage_all(repo: &OpenRepo) -> Result<(), RepoError> {
        repo.unstage_all()
    }

    pub fn commit(
        repo: &OpenRepo,
        message: &str,
        name: Option<&str>,
        email: Option<&str>,
    ) -> Result<String, RepoError> {
        if message.trim().is_empty() {
            return Err(RepoError::Msg("commit message required".into()));
        }
        repo.commit(message, name, email)
    }
}
