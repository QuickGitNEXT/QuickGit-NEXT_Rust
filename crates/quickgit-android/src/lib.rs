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
    // Vendored OpenSSL has no system CA store on Android — install Mozilla CAs
    // before any HTTPS clone/fetch (avoids Certificate (-17)).
    quickgit_core::ensure_ssl();
    let insets_app = app.clone();

    let mut options = eframe::NativeOptions::default();
    options.event_loop_builder = Some(Box::new(move |builder| {
        builder.with_android_app(app);
    }));
    options.viewport = egui::ViewportBuilder::default()
        .with_title("QuickGitNEXT")
        .with_decorations(false); // Chromebook shell draws its own chrome

    let _ = eframe::run_native(
        "QuickGitNEXT",
        options,
        Box::new(move |cc| {
            let mut inner = quickgit_desktop::ui::QuickGitApp::new_for_android(cc);
            let clipboard_app = insets_app.clone();
            inner.set_clipboard_reader(Box::new(move || {
                clipboard_text(&clipboard_app).unwrap_or_else(|e| {
                    tracing::warn!("reading the clipboard failed: {e}");
                    None
                })
            }));
            let clipboard_write_app = insets_app.clone();
            inner.set_clipboard_writer(Box::new(move |text: &str| {
                if let Err(e) = clipboard_set_text(&clipboard_write_app, text) {
                    tracing::warn!("writing the clipboard failed: {e}");
                }
            }));
            let perm_check_app = insets_app.clone();
            inner.set_storage_access_checker(Box::new(move || {
                has_all_files_access_app(&perm_check_app)
            }));
            let perm_req_app = insets_app.clone();
            inner.set_storage_access_requester(Box::new(move || {
                if let Err(e) = request_all_files_access(&perm_req_app) {
                    tracing::warn!("requesting all-files access failed: {e}");
                }
            }));
            // MediaStore can list files that plain readdir hides without all-files access.
            let list_app = insets_app.clone();
            inner.set_device_dir_supplement(Box::new(move |dir: &std::path::Path| {
                media_store_list_dir(&list_app, dir).unwrap_or_else(|e| {
                    tracing::debug!("MediaStore list failed: {e}");
                    Vec::new()
                })
            }));
            let open_app = insets_app.clone();
            inner.set_url_opener(Box::new(move |url: &str| {
                if let Err(e) = open_url_in_app(&open_app, url) {
                    tracing::warn!("in-app browser failed: {e}");
                }
            }));
            let save_app = insets_app.clone();
            inner.set_download_saver(Box::new(move |name: &str, bytes: &[u8]| {
                save_to_downloads(&save_app, name, bytes).map_err(|e| e.to_string())
            }));
            Ok(Box::new(AndroidShell {
                android: insets_app,
                inner,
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
        // 8" and larger → desktop Chromebook layout; smaller → phone chrome.
        // Re-evaluated every frame so rotation between landscape/portrait is live.
        self.inner.apply_android_screen_class(ctx);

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
        // After widgets run: selection Copy / ctx.copy_text → system clipboard.
        self.inner.flush_clipboard_copy(ctx);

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

/// Write plain text to the primary clip via `ClipboardManager`.
///
/// NativeActivity has no egui/arboard clipboard backend, so Copy from a
/// TextEdit selection would otherwise stay inside egui only.
#[cfg(all(target_os = "android", feature = "android"))]
fn clipboard_set_text(app: &android_activity::AndroidApp, text: &str) -> jni::errors::Result<()> {
    use jni::objects::{JObject, JValue};

    let vm = unsafe { jni::JavaVM::from_raw(app.vm_as_ptr().cast()) }?;
    let activity = unsafe { JObject::from_raw(app.activity_as_ptr().cast()) };
    let mut env = vm.attach_current_thread()?;

    let result = env.with_local_frame(12, |env| -> jni::errors::Result<()> {
        let name = env.new_string("clipboard")?;
        let manager = env
            .call_method(
                &activity,
                "getSystemService",
                "(Ljava/lang/String;)Ljava/lang/Object;",
                &[JValue::Object(&name)],
            )?
            .l()?;
        let label = env.new_string("QuickGitNext")?;
        let body = env.new_string(text)?;
        // ClipData.newPlainText(CharSequence, CharSequence)
        let clip_class = env.find_class("android/content/ClipData")?;
        let clip = env
            .call_static_method(
                clip_class,
                "newPlainText",
                "(Ljava/lang/CharSequence;Ljava/lang/CharSequence;)Landroid/content/ClipData;",
                &[JValue::Object(&label), JValue::Object(&body)],
            )?
            .l()?;
        env.call_method(
            &manager,
            "setPrimaryClip",
            "(Landroid/content/ClipData;)V",
            &[JValue::Object(&clip)],
        )?;
        Ok(())
    });

    if result.is_err() {
        env.exception_clear()?;
    }
    result
}

/// The primary clip as plain text, via `ClipboardManager`.
///
/// Needed because a `NativeActivity` has no input connection: the keyboard's own
/// paste action delivers nothing, and egui has no Android clipboard backend.
#[cfg(all(target_os = "android", feature = "android"))]
fn clipboard_text(app: &android_activity::AndroidApp) -> jni::errors::Result<Option<String>> {
    use jni::objects::{JObject, JString, JValue};

    // SAFETY: as in `move_task_to_back`.
    let vm = unsafe { jni::JavaVM::from_raw(app.vm_as_ptr().cast()) }?;
    let activity = unsafe { JObject::from_raw(app.activity_as_ptr().cast()) };
    let mut env = vm.attach_current_thread()?;

    // The local frame frees every Java reference made below.
    let result = env.with_local_frame(8, |env| -> jni::errors::Result<Option<String>> {
        // Value of `Context.CLIPBOARD_SERVICE`.
        let name = env.new_string("clipboard")?;
        let manager = env
            .call_method(
                &activity,
                "getSystemService",
                "(Ljava/lang/String;)Ljava/lang/Object;",
                &[JValue::Object(&name)],
            )?
            .l()?;
        let clip = env
            .call_method(
                &manager,
                "getPrimaryClip",
                "()Landroid/content/ClipData;",
                &[],
            )?
            .l()?;
        // Null when the clipboard is empty.
        if clip.is_null() {
            return Ok(None);
        }
        let item = env
            .call_method(
                &clip,
                "getItemAt",
                "(I)Landroid/content/ClipData$Item;",
                &[JValue::Int(0)],
            )?
            .l()?;
        // Also handles clips that are a URI or styled text rather than a string.
        let chars = env
            .call_method(
                &item,
                "coerceToText",
                "(Landroid/content/Context;)Ljava/lang/CharSequence;",
                &[JValue::Object(&activity)],
            )?
            .l()?;
        if chars.is_null() {
            return Ok(None);
        }
        let string = env
            .call_method(&chars, "toString", "()Ljava/lang/String;", &[])?
            .l()?;
        let text = env.get_string(&JString::from(string))?.into();
        Ok(Some(text))
    });

    // A pending Java exception would abort the next JNI call.
    if result.is_err() {
        env.exception_clear()?;
    }
    result
}

/// List immediate children of `dir` via MediaStore (surfaces files readdir may hide).
#[cfg(all(target_os = "android", feature = "android"))]
fn media_store_list_dir(
    app: &android_activity::AndroidApp,
    dir: &std::path::Path,
) -> jni::errors::Result<Vec<(std::path::PathBuf, String, bool)>> {
    use jni::objects::{JObject, JString, JValue};
    use std::path::PathBuf;

    let dir_str = dir.to_string_lossy();
    // Normalize without trailing slash for LIKE prefix matching.
    let base = dir_str.trim_end_matches('/').to_string();
    if base.is_empty() {
        return Ok(Vec::new());
    }

    let vm = unsafe { jni::JavaVM::from_raw(app.vm_as_ptr().cast()) }?;
    let activity = unsafe { JObject::from_raw(app.activity_as_ptr().cast()) };
    let mut env = vm.attach_current_thread()?;

    let result = env.with_local_frame(32, |env| -> jni::errors::Result<Vec<(PathBuf, String, bool)>> {
        let resolver = env
            .call_method(
                &activity,
                "getContentResolver",
                "()Landroid/content/ContentResolver;",
                &[],
            )?
            .l()?;

        // MediaStore.Files.getContentUri("external")
        let files_class = env.find_class("android/provider/MediaStore$Files")?;
        let volume = env.new_string("external")?;
        let uri = env
            .call_static_method(
                files_class,
                "getContentUri",
                "(Ljava/lang/String;)Landroid/net/Uri;",
                &[JValue::Object(&volume)],
            )?
            .l()?;

        // _data, _display_name, media_type
        let col_data = env.new_string("_data")?;
        let col_name = env.new_string("_display_name")?;
        let col_type = env.new_string("media_type")?;
        let projection = env.new_object_array(3, "java/lang/String", &col_data)?;
        env.set_object_array_element(&projection, 0, &col_data)?;
        env.set_object_array_element(&projection, 1, &col_name)?;
        env.set_object_array_element(&projection, 2, &col_type)?;

        // Direct children only: _data LIKE 'base/%' AND _data NOT LIKE 'base/%/%'
        let like = format!("{base}/%");
        let not_like = format!("{base}/%/%");
        let selection = env.new_string("_data LIKE ? AND _data NOT LIKE ?")?;
        let arg0 = env.new_string(&like)?;
        let arg1 = env.new_string(&not_like)?;
        let args = env.new_object_array(2, "java/lang/String", &arg0)?;
        env.set_object_array_element(&args, 0, &arg0)?;
        env.set_object_array_element(&args, 1, &arg1)?;

        let cursor = env
            .call_method(
                &resolver,
                "query",
                "(Landroid/net/Uri;[Ljava/lang/String;Ljava/lang/String;[Ljava/lang/String;Ljava/lang/String;)Landroid/database/Cursor;",
                &[
                    JValue::Object(&uri),
                    JValue::Object(&JObject::from(projection)),
                    JValue::Object(&selection),
                    JValue::Object(&JObject::from(args)),
                    JValue::Object(&JObject::null()),
                ],
            )?
            .l()?;

        if cursor.is_null() {
            return Ok(Vec::new());
        }

        let mut out = Vec::new();
        loop {
            let moved = env
                .call_method(&cursor, "moveToNext", "()Z", &[])?
                .z()?;
            if !moved {
                break;
            }
            let data_idx = env
                .call_method(
                    &cursor,
                    "getColumnIndex",
                    "(Ljava/lang/String;)I",
                    &[JValue::Object(&col_data)],
                )?
                .i()?;
            let name_idx = env
                .call_method(
                    &cursor,
                    "getColumnIndex",
                    "(Ljava/lang/String;)I",
                    &[JValue::Object(&col_name)],
                )?
                .i()?;
            if data_idx < 0 {
                continue;
            }
            let data_j = env
                .call_method(&cursor, "getString", "(I)Ljava/lang/String;", &[JValue::Int(data_idx)])?
                .l()?;
            if data_j.is_null() {
                continue;
            }
            let data: String = env.get_string(&JString::from(data_j))?.into();
            let path = PathBuf::from(&data);
            let name = if name_idx >= 0 {
                let nj = env
                    .call_method(
                        &cursor,
                        "getString",
                        "(I)Ljava/lang/String;",
                        &[JValue::Int(name_idx)],
                    )?
                    .l()?;
                if nj.is_null() {
                    path.file_name()
                        .map(|s| s.to_string_lossy().into_owned())
                        .unwrap_or_else(|| data.clone())
                } else {
                    env.get_string(&JString::from(nj))?.into()
                }
            } else {
                path.file_name()
                    .map(|s| s.to_string_lossy().into_owned())
                    .unwrap_or_else(|| data.clone())
            };
            // media_type 0 / missing often means non-media file; directories rarely appear.
            let is_dir = path.is_dir();
            out.push((path, name, is_dir));
        }
        let _ = env.call_method(&cursor, "close", "()V", &[]);
        Ok(out)
    });

    if result.is_err() {
        env.exception_clear()?;
    }
    result
}

/// True when the app holds MANAGE_EXTERNAL_STORAGE (All files access).
#[cfg(all(target_os = "android", feature = "android"))]
fn has_all_files_access_app(app: &android_activity::AndroidApp) -> bool {
    let Ok(vm) = (unsafe { jni::JavaVM::from_raw(app.vm_as_ptr().cast()) }) else {
        return false;
    };
    let Ok(mut env) = vm.attach_current_thread() else {
        return false;
    };
    let result = env.with_local_frame(4, |env| -> jni::errors::Result<bool> {
        // android.os.Environment.isExternalStorageManager()
        let env_class = env.find_class("android/os/Environment")?;
        let granted = env
            .call_static_method(env_class, "isExternalStorageManager", "()Z", &[])?
            .z()?;
        Ok(granted)
    });
    if let Ok(v) = result {
        return v;
    }
    let _ = env.exception_clear();
    false
}

/// Open system Settings so the user can grant All files access for this package.
#[cfg(all(target_os = "android", feature = "android"))]
fn request_all_files_access(app: &android_activity::AndroidApp) -> jni::errors::Result<()> {
    use jni::objects::{JObject, JValue};

    let vm = unsafe { jni::JavaVM::from_raw(app.vm_as_ptr().cast()) }?;
    let activity = unsafe { JObject::from_raw(app.activity_as_ptr().cast()) };
    let mut env = vm.attach_current_thread()?;

    let result = env.with_local_frame(16, |env| -> jni::errors::Result<()> {
        // Intent(Settings.ACTION_MANAGE_APP_ALL_FILES_ACCESS_PERMISSION)
        let action = env.new_string("android.settings.MANAGE_APP_ALL_FILES_ACCESS_PERMISSION")?;
        let intent_class = env.find_class("android/content/Intent")?;
        let intent = env.new_object(
            intent_class,
            "(Ljava/lang/String;)V",
            &[JValue::Object(&action)],
        )?;
        // data = Uri.parse("package:" + packageName)
        let pkg = env
            .call_method(&activity, "getPackageName", "()Ljava/lang/String;", &[])?
            .l()?;
        let prefix = env.new_string("package:")?;
        let pkg_str = env
            .call_method(
                &prefix,
                "concat",
                "(Ljava/lang/String;)Ljava/lang/String;",
                &[JValue::Object(&pkg)],
            )?
            .l()?;
        let uri_class = env.find_class("android/net/Uri")?;
        let uri = env
            .call_static_method(
                uri_class,
                "parse",
                "(Ljava/lang/String;)Landroid/net/Uri;",
                &[JValue::Object(&pkg_str)],
            )?
            .l()?;
        env.call_method(
            &intent,
            "setData",
            "(Landroid/net/Uri;)Landroid/content/Intent;",
            &[JValue::Object(&uri)],
        )?;
        env.call_method(
            &activity,
            "startActivity",
            "(Landroid/content/Intent;)V",
            &[JValue::Object(&intent)],
        )?;
        Ok(())
    });
    if result.is_err() {
        env.exception_clear()?;
    }
    result
}

/// Open a URL with Chrome Custom Tabs (in-app browser) when available, else ACTION_VIEW.
#[cfg(all(target_os = "android", feature = "android"))]
fn open_url_in_app(app: &android_activity::AndroidApp, url: &str) -> jni::errors::Result<()> {
    use jni::objects::{JObject, JValue};

    let vm = unsafe { jni::JavaVM::from_raw(app.vm_as_ptr().cast()) }?;
    let activity = unsafe { JObject::from_raw(app.activity_as_ptr().cast()) };
    let mut env = vm.attach_current_thread()?;

    let result = env.with_local_frame(24, |env| -> jni::errors::Result<()> {
        let url_j = env.new_string(url)?;
        let uri_class = env.find_class("android/net/Uri")?;
        let uri = env
            .call_static_method(
                uri_class,
                "parse",
                "(Ljava/lang/String;)Landroid/net/Uri;",
                &[JValue::Object(&url_j)],
            )?
            .l()?;

        let intent_class = env.find_class("android/content/Intent")?;
        let action_view = env.new_string("android.intent.action.VIEW")?;
        let intent = env.new_object(
            intent_class,
            "(Ljava/lang/String;Landroid/net/Uri;)V",
            &[JValue::Object(&action_view), JValue::Object(&uri)],
        )?;

        // Prefer Chrome Custom Tabs so the page stays in our task stack.
        let extra_session = env.new_string("android.support.customtabs.extra.SESSION")?;
        // putExtra(SESSION, null) marks this as a Custom Tab intent.
        env.call_method(
            &intent,
            "putExtra",
            "(Ljava/lang/String;Landroid/os/IBinder;)Landroid/content/Intent;",
            &[
                JValue::Object(&extra_session),
                JValue::Object(&JObject::null()),
            ],
        )?;
        let extra_toolbar = env.new_string("android.support.customtabs.extra.TOOLBAR_COLOR")?;
        let color: i32 = 0xFF_1A_73_E8u32 as i32; // accent-ish blue
        env.call_method(
            &intent,
            "putExtra",
            "(Ljava/lang/String;I)Landroid/content/Intent;",
            &[JValue::Object(&extra_toolbar), JValue::Int(color)],
        )?;
        // Keep our package as the referring app.
        let pkg = env
            .call_method(&activity, "getPackageName", "()Ljava/lang/String;", &[])?
            .l()?;
        let extra_app = env.new_string("com.android.browser.application_id")?;
        env.call_method(
            &intent,
            "putExtra",
            "(Ljava/lang/String;Ljava/lang/String;)Landroid/content/Intent;",
            &[JValue::Object(&extra_app), JValue::Object(&pkg)],
        )?;

        env.call_method(
            &activity,
            "startActivity",
            "(Landroid/content/Intent;)V",
            &[JValue::Object(&intent)],
        )?;
        Ok(())
    });
    if result.is_err() {
        env.exception_clear()?;
    }
    result
}

/// Save bytes into the public Downloads folder via MediaStore so Files shows them.
#[cfg(all(target_os = "android", feature = "android"))]
fn save_to_downloads(
    app: &android_activity::AndroidApp,
    file_name: &str,
    bytes: &[u8],
) -> jni::errors::Result<std::path::PathBuf> {
    use jni::objects::{JObject, JValue};

    let vm = unsafe { jni::JavaVM::from_raw(app.vm_as_ptr().cast()) }?;
    let activity = unsafe { JObject::from_raw(app.activity_as_ptr().cast()) };
    let mut env = vm.attach_current_thread()?;

    let result = env.with_local_frame(64, |env| -> jni::errors::Result<std::path::PathBuf> {
        let resolver = env
            .call_method(
                &activity,
                "getContentResolver",
                "()Landroid/content/ContentResolver;",
                &[],
            )?
            .l()?;

        let values_class = env.find_class("android/content/ContentValues")?;
        let values = env.new_object(&values_class, "()V", &[])?;
        let put_string = |env: &mut jni::JNIEnv, values: &JObject, key: &str, val: &str| {
            let k = env.new_string(key)?;
            let v = env.new_string(val)?;
            env.call_method(
                values,
                "put",
                "(Ljava/lang/String;Ljava/lang/String;)V",
                &[JValue::Object(&k), JValue::Object(&v)],
            )?;
            Ok::<(), jni::errors::Error>(())
        };
        let put_int = |env: &mut jni::JNIEnv, values: &JObject, key: &str, val: i32| {
            let k = env.new_string(key)?;
            // ContentValues.put(String, Integer)
            let integer_class = env.find_class("java/lang/Integer")?;
            let boxed = env.call_static_method(
                integer_class,
                "valueOf",
                "(I)Ljava/lang/Integer;",
                &[JValue::Int(val)],
            )?;
            let boxed = boxed.l()?;
            env.call_method(
                values,
                "put",
                "(Ljava/lang/String;Ljava/lang/Integer;)V",
                &[JValue::Object(&k), JValue::Object(&boxed)],
            )?;
            Ok::<(), jni::errors::Error>(())
        };

        // Put the file in the top-level Download folder so the system Files app
        // lists it under Downloads without digging into a private subfolder.
        put_string(env, &values, "_display_name", file_name)?;
        put_string(env, &values, "mime_type", "text/plain")?;
        let _ = put_string(env, &values, "relative_path", "Download/");
        // IS_PENDING=1 until the stream is closed (API 29+); ignore failure on older.
        let _ = put_int(env, &values, "is_pending", 1);

        let volume = env.new_string("external")?;
        let downloads_uri = match env.call_static_method(
            "android/provider/MediaStore$Downloads",
            "getContentUri",
            "(Ljava/lang/String;)Landroid/net/Uri;",
            &[JValue::Object(&volume)],
        ) {
            Ok(v) => v.l()?,
            Err(_) => {
                let _ = env.exception_clear();
                env.call_static_method(
                    "android/provider/MediaStore$Files",
                    "getContentUri",
                    "(Ljava/lang/String;)Landroid/net/Uri;",
                    &[JValue::Object(&volume)],
                )?
                .l()?
            }
        };

        let inserted = env
            .call_method(
                &resolver,
                "insert",
                "(Landroid/net/Uri;Landroid/content/ContentValues;)Landroid/net/Uri;",
                &[JValue::Object(&downloads_uri), JValue::Object(&values)],
            )?
            .l()?;
        if inserted.is_null() {
            return Err(jni::errors::Error::NullPtr(
                "MediaStore insert returned null",
            ));
        }

        let stream = env
            .call_method(
                &resolver,
                "openOutputStream",
                "(Landroid/net/Uri;)Ljava/io/OutputStream;",
                &[JValue::Object(&inserted)],
            )?
            .l()?;
        if stream.is_null() {
            return Err(jni::errors::Error::NullPtr(
                "openOutputStream returned null",
            ));
        }

        const CHUNK: usize = 64 * 1024;
        let mut offset = 0usize;
        while offset < bytes.len() {
            let end = (offset + CHUNK).min(bytes.len());
            let slice = &bytes[offset..end];
            let arr = env.byte_array_from_slice(slice)?;
            env.call_method(&stream, "write", "([B)V", &[JValue::Object(&arr)])?;
            offset = end;
        }
        env.call_method(&stream, "flush", "()V", &[])?;
        env.call_method(&stream, "close", "()V", &[])?;

        // Clear IS_PENDING so Files / Downloads index the item.
        let done = env.new_object(&values_class, "()V", &[])?;
        let _ = put_int(env, &done, "is_pending", 0);
        let _ = env.call_method(
            &resolver,
            "update",
            "(Landroid/net/Uri;Landroid/content/ContentValues;Ljava/lang/String;[Ljava/lang/String;)I",
            &[
                JValue::Object(&inserted),
                JValue::Object(&done),
                JValue::Object(&JObject::null()),
                JValue::Object(&JObject::null()),
            ],
        );
        let _ = env.exception_clear();

        // Also try a media scan so older devices refresh the Downloads view.
        let path_str = format!("/storage/emulated/0/Download/{file_name}");
        let path_j = env.new_string(&path_str)?;
        let arr = env.new_object_array(1, "java/lang/String", &path_j)?;
        env.set_object_array_element(&arr, 0, &path_j)?;
        let arr_obj: JObject = arr.into();
        let _ = env.call_static_method(
            "android/media/MediaScannerConnection",
            "scanFile",
            "(Landroid/content/Context;[Ljava/lang/String;[Ljava/lang/String;Landroid/media/MediaScannerConnection$OnScanCompletedListener;)V",
            &[
                JValue::Object(&activity),
                JValue::Object(&arr_obj),
                JValue::Object(&JObject::null()),
                JValue::Object(&JObject::null()),
            ],
        );
        let _ = env.exception_clear();

        Ok(std::path::PathBuf::from(path_str))
    });
    if result.is_err() {
        let _ = env.exception_clear();
    }
    result
}
