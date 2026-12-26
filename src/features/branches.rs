use crate::git::{BranchInfo, OpenRepo, RepoError};

pub struct BranchService;

impl BranchService {
    pub fn list(repo: &OpenRepo, include_remotes: bool) -> Result<Vec<BranchInfo>, RepoError> {
        repo.branches(include_remotes)
    }

    pub fn create(repo: &OpenRepo, name: &str) -> Result<(), RepoError> {
        repo.create_branch(name)
    }

    pub fn checkout(repo: &OpenRepo, name: &str) -> Result<(), RepoError> {
        repo.checkout_branch(name)
    }
}
