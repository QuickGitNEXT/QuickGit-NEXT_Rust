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
pub mod theme;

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
