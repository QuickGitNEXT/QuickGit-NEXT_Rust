use crate::git::{CommitInfo, OpenRepo, RepoError};

pub struct HistoryService;

impl HistoryService {
    pub fn log(repo: &OpenRepo, limit: usize) -> Result<Vec<CommitInfo>, RepoError> {
        repo.recent_commits(limit)
    }
}
