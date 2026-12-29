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
        // Back arrives as F35 (see vendor/egui-winit). Handled before drawing so
        // the new screen shows in this same frame.
        if ctx.input_mut(|i| i.consume_key(egui::Modifiers::NONE, egui::Key::F35))
            && !self.inner.handle_back(ctx)
        {
            leave_app(&self.android);
        }
        self.inner.update(ctx, frame);

        // winit ignores Android's content-rect changes, and egui only redraws on
        // events, so the layout stayed short after the keyboard closed. Poll while
        // the keyboard is, or may be about to be, on screen.
        let covered = ctx.screen_rect().height()
            - self.android.content_rect().bottom as f32 / ctx.pixels_per_point();
        if ctx.wants_keyboard_input() || covered > KEYBOARD_MIN_HEIGHT {
            ctx.request_repaint_after(std::time::Duration::from_millis(200));
        }
    }
}

/// Bottom inset, in points, above which it is a keyboard and not a navigation bar.
#[cfg(all(target_os = "android", feature = "android"))]
const KEYBOARD_MIN_HEIGHT: f32 = 120.0;

/// Send the app to the background, as Back on a root screen normally does.
///
/// Deliberately not `ViewportCommand::Close`: that ends the winit event loop,
/// which cannot be created a second time if Android reuses the process.
#[cfg(all(target_os = "android", feature = "android"))]
fn leave_app(app: &android_activity::AndroidApp) {
    if let Err(e) = move_task_to_back(app) {
        tracing::warn!("moveTaskToBack failed: {e}");
    }
}

#[cfg(all(target_os = "android", feature = "android"))]
fn move_task_to_back(app: &android_activity::AndroidApp) -> jni::errors::Result<()> {
    use jni::objects::{JObject, JValue};

    // SAFETY: android-activity keeps both pointers valid while `app` is alive,
    // and neither wrapper frees what it points to when dropped.
    let vm = unsafe { jni::JavaVM::from_raw(app.vm_as_ptr().cast()) }?;
    let activity = unsafe { JObject::from_raw(app.activity_as_ptr().cast()) };
    let mut env = vm.attach_current_thread()?;
    // `true`: move the task even though this activity is its root.
    env.call_method(&activity, "moveTaskToBack", "(Z)Z", &[JValue::Bool(1)])?;
    Ok(())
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
