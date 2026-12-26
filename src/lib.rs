//! QuickGitRust library — shared Git and feature APIs for the CLI and future GUI.

pub mod features;
pub mod git;
pub mod prefs;
pub mod ui;

pub use features::{
    BranchService, CloneService, CommitService, DiffService, HistoryService, RemoteService,
    StashService, StatusService, TagService,
};
pub use git::{OpenRepo, RepoError};
pub use prefs::{Prefs, UiMode};
