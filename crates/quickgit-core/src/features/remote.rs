use crate::git::{OpenRepo, RemoteInfo, RepoError};

pub struct RemoteService;

impl RemoteService {
    pub fn list(repo: &OpenRepo) -> Result<Vec<RemoteInfo>, RepoError> {
        repo.remotes()
    }

    pub fn add(repo: &OpenRepo, name: &str, url: &str) -> Result<(), RepoError> {
        repo.add_remote(name, url)
    }

    pub fn remove(repo: &OpenRepo, name: &str) -> Result<(), RepoError> {
        repo.remove_remote(name)
    }

    pub fn fetch(repo: &OpenRepo, name: &str) -> Result<(), RepoError> {
        repo.fetch(name)
    }

    pub fn fetch_with_token(
        repo: &OpenRepo,
        name: &str,
        token: Option<&str>,
    ) -> Result<(), RepoError> {
        repo.fetch_with_token(name, token)
    }

    pub fn push(repo: &OpenRepo, name: &str, token: Option<&str>) -> Result<(), RepoError> {
        repo.push(name, token)
    }

    pub fn push_force(repo: &OpenRepo, name: &str, token: Option<&str>) -> Result<(), RepoError> {
        repo.push_force(name, token)
    }

    pub fn push_force_with_lease(
        repo: &OpenRepo,
        name: &str,
        token: Option<&str>,
    ) -> Result<(), RepoError> {
        repo.push_force_with_lease(name, token)
    }

    pub fn push_rebase(
        repo: &OpenRepo,
        name: &str,
        token: Option<&str>,
    ) -> Result<String, RepoError> {
        repo.push_rebase(name, token)
    }

    pub fn pull(repo: &OpenRepo, name: &str, token: Option<&str>) -> Result<String, RepoError> {
        repo.pull(name, token)
    }

    pub fn pull_rebase(
        repo: &OpenRepo,
        name: &str,
        token: Option<&str>,
    ) -> Result<String, RepoError> {
        repo.pull_rebase(name, token)
    }

    pub fn pull_force(
        repo: &OpenRepo,
        name: &str,
        token: Option<&str>,
    ) -> Result<String, RepoError> {
        repo.pull_force(name, token)
    }
}
