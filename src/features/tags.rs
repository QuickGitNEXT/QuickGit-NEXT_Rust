use crate::git::{OpenRepo, RepoError, TagInfo};

pub struct TagService;

impl TagService {
    pub fn list(repo: &OpenRepo) -> Result<Vec<TagInfo>, RepoError> {
        repo.tags()
    }
}
