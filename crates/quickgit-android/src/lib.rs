//! Android / mobile shell for QuickGitNext.
//!
//! Shares `quickgit-core` with the desktop app. UI is a phone-oriented egui shell
//! (bottom navigation) ported from the Kotlin Android destinations.

pub use quickgit_core::*;

pub mod ui;

pub use ui::mobile::MobileApp;

/// Native-activity entry used by `cargo-apk` / `eframe` on Android.
#[cfg(all(target_os = "android", feature = "android"))]
#[no_mangle]
fn android_main(app: android_activity::AndroidApp) {
    use eframe::NativeOptions;

    let mut options = NativeOptions::default();
    options.android_app = Some(app);
    options.viewport = egui::ViewportBuilder::default().with_title("QuickGitNext");

    let _ = eframe::run_native(
        "QuickGitNext",
        options,
        Box::new(|cc| Ok(Box::new(MobileApp::new(cc)) as Box<dyn eframe::App>)),
    );
}
