use crate::git::{OpenRepo, RepoError};

pub struct DiffService;

impl DiffService {
    pub fn workdir(repo: &OpenRepo) -> Result<String, RepoError> {
        repo.diff_workdir()
    }
}
