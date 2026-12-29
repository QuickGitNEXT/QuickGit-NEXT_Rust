//! Android shell for QuickGitNext.
//!
//! Uses the same egui UI as desktop, forced into Chromebook mode (title-bar
//! shell matching the Kotlin Chromebook experience).

pub use quickgit_core::*;

pub mod ui;

/// Native-activity entry used by `cargo-apk` / `eframe` on Android.
#[cfg(all(target_os = "android", feature = "android"))]
#[no_mangle]
fn android_main(app: android_activity::AndroidApp) {
    use winit::platform::android::EventLoopBuilderExtAndroid;

    let mut options = eframe::NativeOptions::default();
    options.event_loop_builder = Some(Box::new(move |builder| {
        builder.with_android_app(app);
    }));
    options.viewport = egui::ViewportBuilder::default()
        .with_title("QuickGitNext")
        .with_decorations(false); // Chromebook shell draws its own chrome

    let _ = eframe::run_native(
        "QuickGitNext",
        options,
        Box::new(|cc| {
            Ok(
                Box::new(quickgit_desktop::ui::QuickGitApp::new_for_android(cc))
                    as Box<dyn eframe::App>,
            )
        }),
    );
}
