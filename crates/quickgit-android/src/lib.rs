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

    // Android sets no usable HOME, which leaves settings, tokens and clones
    // pointing at the read-only root. Set it before anything reads prefs.
    if let Some(dir) = app.internal_data_path() {
        std::env::set_var("HOME", dir);
    }
    let insets_app = app.clone();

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
        Box::new(move |cc| {
            Ok(Box::new(AndroidShell {
                android: insets_app,
                inner: quickgit_desktop::ui::QuickGitApp::new_for_android(cc),
            }) as Box<dyn eframe::App>)
        }),
    );
}

/// The app, padded so that the system bars do not cover it.
#[cfg(all(target_os = "android", feature = "android"))]
struct AndroidShell {
    android: android_activity::AndroidApp,
    inner: quickgit_desktop::ui::QuickGitApp,
}

#[cfg(all(target_os = "android", feature = "android"))]
impl eframe::App for AndroidShell {
    fn update(&mut self, ctx: &egui::Context, frame: &mut eframe::Frame) {
        // The window spans the whole display; the content rect is the uncovered part.
        let rect = self.android.content_rect();
        if rect.right > rect.left && rect.bottom > rect.top {
            let scale = ctx.pixels_per_point();
            let screen = ctx.screen_rect();
            pad_system_bars(
                ctx,
                egui::Margin {
                    left: (rect.left as f32 / scale).max(0.0),
                    top: (rect.top as f32 / scale).max(0.0),
                    right: (screen.width() - rect.right as f32 / scale).max(0.0),
                    bottom: (screen.height() - rect.bottom as f32 / scale).max(0.0),
                },
            );
        }
        self.inner.update(ctx, frame);
    }
}

/// Reserve blank strips along the screen edges. Call before drawing any other panel.
pub fn pad_system_bars(ctx: &egui::Context, inset: egui::Margin) {
    let frame = egui::Frame::none().fill(ctx.style().visuals.panel_fill);
    for (id, height, top) in [
        ("inset_top", inset.top, true),
        ("inset_bottom", inset.bottom, false),
    ] {
        if height > 0.0 {
            let panel = if top {
                egui::TopBottomPanel::top(id)
            } else {
                egui::TopBottomPanel::bottom(id)
            };
            panel
                .exact_height(height)
                .frame(frame)
                .show_separator_line(false)
                .show(ctx, |_| {});
        }
    }
    for (id, width, left) in [
        ("inset_left", inset.left, true),
        ("inset_right", inset.right, false),
    ] {
        if width > 0.0 {
            let panel = if left {
                egui::SidePanel::left(id)
            } else {
                egui::SidePanel::right(id)
            };
            panel
                .exact_width(width)
                .resizable(false)
                .frame(frame)
                .show_separator_line(false)
                .show(ctx, |_| {});
        }
    }
}
