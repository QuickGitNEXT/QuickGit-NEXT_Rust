use crate::git::{CommitInfo, OpenRepo, RepoError};

pub struct HistoryService;

impl HistoryService {
    pub fn log(repo: &OpenRepo, limit: usize) -> Result<Vec<CommitInfo>, RepoError> {
        repo.recent_commits(limit)
    }

    pub fn diff_commit(repo: &OpenRepo, commit_id: &str) -> Result<String, RepoError> {
        repo.diff_commit(commit_id)
    }

    pub fn revert(
        repo: &OpenRepo,
        commit_id: &str,
        name: Option<&str>,
        email: Option<&str>,
    ) -> Result<String, RepoError> {
        repo.revert_commit(commit_id, name, email)
    }

    pub fn cherry_pick(
        repo: &OpenRepo,
        commit_id: &str,
        name: Option<&str>,
        email: Option<&str>,
    ) -> Result<String, RepoError> {
        repo.cherry_pick(commit_id, name, email)
    }
}
