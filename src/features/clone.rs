use crate::git::RepoError;
use git2::build::RepoBuilder;
use git2::{Cred, FetchOptions, RemoteCallbacks};
use std::path::Path;

pub struct CloneService;

impl CloneService {
    /// Clone a repository. When `token` is provided, HTTPS clones authenticate
    /// as that GitHub (or compatible) Personal Access Token.
    pub fn clone(
        url: &str,
        dest: impl AsRef<Path>,
        token: Option<&str>,
    ) -> Result<(), RepoError> {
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

        let token = token.map(|s| s.to_string());
        let mut cbs = RemoteCallbacks::new();
        cbs.credentials(move |_url, username, allowed| {
            if allowed.contains(git2::CredentialType::SSH_KEY) {
                Cred::ssh_key_from_agent(username.unwrap_or("git"))
            } else if allowed.contains(git2::CredentialType::USER_PASS_PLAINTEXT) {
                if let Some(ref t) = token {
                    // GitHub HTTPS: username can be anything non-empty; token is the password.
                    Cred::userpass_plaintext(username.unwrap_or("git"), t)
                } else {
                    Cred::default()
                }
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
