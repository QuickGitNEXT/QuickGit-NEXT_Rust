use crate::git::{OpenRepo, RemoteInfo, RepoError};

pub struct RemoteService;

impl RemoteService {
    pub fn list(repo: &OpenRepo) -> Result<Vec<RemoteInfo>, RepoError> {
        repo.remotes()
    }

    pub fn fetch(repo: &OpenRepo, name: &str) -> Result<(), RepoError> {
        repo.fetch(name)
    }
}
