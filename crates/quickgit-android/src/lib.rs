//! Android / mobile shell for QuickGitNext.
//!
//! Shares `quickgit-core` with the desktop app. UI is a phone-oriented egui shell
//! (bottom navigation) ported from the Kotlin Android destinations.

pub use quickgit_core::*;

pub mod ui;

pub use ui::mobile::MobileApp;
