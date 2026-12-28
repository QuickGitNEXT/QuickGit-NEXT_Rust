//! Android / mobile shell for QuickGitNext.
//!
//! Shares `quickgit-core` with the desktop app. UI is a phone-oriented egui shell
//! (bottom navigation) ported from the Kotlin Android destinations.

pub use quickgit_core::*;

pub mod ui;

pub use ui::mobile::MobileApp;

/// Native-activity entry used by `cargo-apk` / `eframe` on Android.
///
/// eframe 0.29 does not expose `NativeOptions::android_app`; the AndroidApp is
/// injected via `event_loop_builder` + winit's `EventLoopBuilderExtAndroid`.
#[cfg(all(target_os = "android", feature = "android"))]
#[no_mangle]
fn android_main(app: android_activity::AndroidApp) {
    use winit::platform::android::EventLoopBuilderExtAndroid;

    let mut options = eframe::NativeOptions::default();
    options.event_loop_builder = Some(Box::new(move |builder| {
        builder.with_android_app(app);
    }));
    options.viewport = egui::ViewportBuilder::default().with_title("QuickGitNext");

    let _ = eframe::run_native(
        "QuickGitNext",
        options,
        Box::new(|cc| Ok(Box::new(MobileApp::new(cc)) as Box<dyn eframe::App>)),
    );
}
