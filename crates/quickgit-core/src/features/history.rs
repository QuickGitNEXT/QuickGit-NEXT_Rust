use crate::git::{CommitInfo, OpenRepo, RepoError};

pub struct HistoryService;

impl HistoryService {
    pub fn log(repo: &OpenRepo, limit: usize) -> Result<Vec<CommitInfo>, RepoError> {
        repo.recent_commits(limit)
    }

    pub fn log_ref(
        repo: &OpenRepo,
        start_ref: Option<&str>,
        limit: usize,
    ) -> Result<Vec<CommitInfo>, RepoError> {
        repo.commits_from_ref(start_ref, limit)
    }

    pub fn diff_commit(repo: &OpenRepo, commit_id: &str) -> Result<String, RepoError> {
        repo.diff_commit(commit_id)
    }

    pub fn list_changes(
        repo: &OpenRepo,
        commit_id: &str,
    ) -> Result<Vec<(String, String)>, RepoError> {
        repo.list_commit_changes(commit_id)
    }

    pub fn list_tree(
        repo: &OpenRepo,
        commit_id: &str,
        dir: &str,
    ) -> Result<Vec<(String, bool)>, RepoError> {
        repo.list_tree_at_commit(commit_id, dir)
    }

    pub fn read_file(repo: &OpenRepo, commit_id: &str, path: &str) -> Result<String, RepoError> {
        repo.read_blob_at_commit(commit_id, path)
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

    pub fn hard_reset(repo: &OpenRepo, commit_id: &str) -> Result<(), RepoError> {
        repo.hard_reset(commit_id)
    }

    pub fn soft_reset(repo: &OpenRepo, commit_id: &str) -> Result<(), RepoError> {
        repo.soft_reset(commit_id)
    }

    pub fn mixed_reset(repo: &OpenRepo, commit_id: &str) -> Result<(), RepoError> {
        repo.mixed_reset(commit_id)
    }
}
