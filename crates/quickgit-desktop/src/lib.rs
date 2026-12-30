//! Desktop GUI crate — re-exports core and owns the egui shell.

pub use quickgit_core::*;
pub use quickgit_core::{gerrit, github, gitlab, prefs, theme};

pub mod ui;
