use crate::git::RepoError;
use git2::build::RepoBuilder;
use git2::{Cred, FetchOptions, RemoteCallbacks};
use std::path::Path;

pub struct CloneService;

impl CloneService {
    pub fn clone(url: &str, dest: impl AsRef<Path>) -> Result<(), RepoError> {
        let dest = dest.as_ref();
        if dest.exists()
            && dest
                .read_dir()
                .map(|mut d| d.next().is_some())
                .unwrap_or(false)
        {
            return Err(RepoError::Msg(format!(
                "destination not empty: {}",
                dest.display()
            )));
        }
        let mut cbs = RemoteCallbacks::new();
        cbs.credentials(|_url, username, allowed| {
            if allowed.contains(git2::CredentialType::SSH_KEY) {
                Cred::ssh_key_from_agent(username.unwrap_or("git"))
            } else if allowed.contains(git2::CredentialType::USER_PASS_PLAINTEXT) {
                // Prefer credential helper / env in later revisions.
                Cred::default()
            } else {
                Cred::default()
            }
        });
        let mut fo = FetchOptions::new();
        fo.remote_callbacks(cbs);
        RepoBuilder::new().fetch_options(fo).clone(url, dest)?;
        Ok(())
    }
}
