//! Shared foundations for QuickGitNext desktop and Android.
//!
//! - `git` / `features` — libgit2-backed repo operations
//! - `github` — GitHub REST client
//! - `prefs` — local preferences
//! - `theme` — palette data shared with the Kotlin apps

pub mod features;
pub mod git;
pub mod github;
pub mod prefs;
pub mod ssl;
pub mod theme;

/// Install the embedded CA bundle and configure libgit2 for HTTPS.
/// Call once at process start on Android (and optionally on other hosts).
pub use ssl::ensure_ssl;

pub use features::{
    BranchService, CloneService, CommitService, DiffService, HistoryService, RemoteService,
    StashService, StatusService, TagService,
};
pub use git::{
    BranchInfo, CommitInfo, FileStatusEntry, OpenRepo, RemoteInfo, RepoError, StatusSnapshot,
    TagInfo,
};
pub use github::{
    parse_github_owner_repo, GitHubClient, GitHubError, GitHubIssue, GitHubOrg, GitHubOwner,
    GitHubPull, GitHubRelease, GitHubRepo, GitHubUser, GitHubWorkflowRun,
};
pub use prefs::Prefs;
pub use theme::{current, resolve, Palette};
