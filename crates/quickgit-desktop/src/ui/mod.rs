//! Native graphical shell (egui / eframe).

mod app;
mod glass;
pub use app::QuickGitApp;
pub mod launch;

pub use app::run_gui;

pub const APP_NAME: &str = "QuickGitNext";
pub const APP_TAGLINE: &str = "Native Git client — Rust rewrite of QuickGit";

/// Version shown in Settings / About.
/// Release CI can set `QUICKGIT_RELEASE_VERSION` so the binary matches the tag.
pub fn app_version() -> &'static str {
    option_env!("QUICKGIT_RELEASE_VERSION").unwrap_or(env!("CARGO_PKG_VERSION"))
}

pub mod chrome_icons;
pub mod chromebook_shell;

/// Theme lives in `quickgit-core` so Android shares the same palettes.
pub mod theme {
    pub use quickgit_core::theme::*;
}
