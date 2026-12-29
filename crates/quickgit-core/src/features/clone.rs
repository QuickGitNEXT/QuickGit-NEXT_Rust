use crate::git::RepoError;
use git2::build::RepoBuilder;
use git2::{Cred, FetchOptions, RemoteCallbacks};
use std::fs;
use std::path::Path;

pub struct CloneService;

impl CloneService {
    /// Clone a repository. When `token` is provided, HTTPS clones authenticate
    /// as that GitHub (or compatible) Personal Access Token.
    pub fn clone(url: &str, dest: impl AsRef<Path>, token: Option<&str>) -> Result<(), RepoError> {
        let dest = dest.as_ref();
        if dest.as_os_str().is_empty() {
            return Err(RepoError::Msg(
                "clone destination is empty — set a destination folder".into(),
            ));
        }

        // Ensure the parent exists so libgit2 is not left to create it under a
        // restricted path (e.g. Program Files when CWD was the install dir).
        if let Some(parent) = dest.parent() {
            if !parent.as_os_str().is_empty() && !parent.exists() {
                fs::create_dir_all(parent).map_err(|e| {
                    RepoError::Msg(format!(
                        "cannot create parent directory {}: {e} (choose a writable folder under your user profile, e.g. Documents\\Repos)",
                        parent.display()
                    ))
                })?;
            }
        }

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

        // If dest does not exist yet, create it empty so permission errors surface
        // clearly before git2 runs.
        if !dest.exists() {
            fs::create_dir_all(dest).map_err(|e| {
                RepoError::Msg(format!(
                    "cannot create directory {}: {e} — use a writable path (app storage / Documents/Repos), not a system folder",
                    dest.display()
                ))
            })?;
            // git2 prefers to create the directory itself for a fresh clone;
            // remove the empty shell and let RepoBuilder recreate it.
            let _ = fs::remove_dir(dest);
        }

        // Vendored OpenSSL on Android has no system CA store without this.
        crate::ssl::ensure_ssl();

        let token = token.map(|s| s.to_string());
        let mut cbs = RemoteCallbacks::new();
        crate::ssl::attach_certificate_check(&mut cbs);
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
        RepoBuilder::new()
            .fetch_options(fo)
            .clone(url, dest)
            .map_err(|e| {
                let msg = e.message().to_string();
                if msg.to_lowercase().contains("denied")
                    || msg.to_lowercase().contains("permission")
                    || msg.to_lowercase().contains("access")
                {
                    RepoError::Msg(format!(
                        "clone failed (permission): {msg} — destination {}",
                        dest.display()
                    ))
                } else {
                    RepoError::Git(e)
                }
            })?;
        Ok(())
    }
}
