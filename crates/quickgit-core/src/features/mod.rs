//! High-level feature services mirroring QuickGit-NEXT capabilities.

mod branches;
mod clone;
mod commit;
mod diff;
mod history;
mod remote;
mod stash;
mod status;
mod tags;
pub mod upload;

pub use branches::BranchService;
pub use clone::CloneService;
pub use commit::CommitService;
pub use diff::DiffService;
pub use history::HistoryService;
pub use remote::RemoteService;
pub use stash::StashService;
pub use status::StatusService;
pub use tags::TagService;
