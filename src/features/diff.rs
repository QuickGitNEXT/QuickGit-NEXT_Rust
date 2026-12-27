use crate::git::{OpenRepo, RepoError};

pub struct DiffService;

impl DiffService {
    pub fn workdir(repo: &OpenRepo) -> Result<String, RepoError> {
        repo.diff_workdir()
    }

    pub fn commit(repo: &OpenRepo, commit_id: &str) -> Result<String, RepoError> {
        repo.diff_commit(commit_id)
    }
}
