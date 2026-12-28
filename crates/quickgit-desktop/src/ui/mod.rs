//! Native graphical shell (egui / eframe).

mod app;
pub use app::QuickGitApp;
pub mod launch;

pub use app::run_gui;

pub const APP_NAME: &str = "QuickGitNext";
pub const APP_TAGLINE: &str = "Native Git client — Rust rewrite of QuickGit";
pub mod chrome_icons;
pub mod chromebook_shell;

/// Theme lives in `quickgit-core` so Android shares the same palettes.
pub mod theme {
    pub use quickgit_core::theme::*;
}
