//! QuickGitRust library — shared Git and feature APIs for the CLI and future GUI.

pub mod features;
pub mod git;
pub mod github;
pub mod prefs;
pub mod ui;

pub use features::{
    BranchService, CloneService, CommitService, DiffService, HistoryService, RemoteService,
    StashService, StatusService, TagService,
};
pub use git::{OpenRepo, RepoError};
pub use github::{
    parse_github_owner_repo, GitHubClient, GitHubError, GitHubIssue, GitHubOrg, GitHubOwner,
    GitHubPull, GitHubRelease, GitHubRepo, GitHubUser, GitHubWorkflowRun,
};
pub use prefs::{Prefs, UiMode};
