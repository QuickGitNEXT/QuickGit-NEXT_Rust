//! GUI startup with Linux fallbacks and a startup log.
//!
//! On Linux the windowing and GL libraries are loaded at runtime, so whether a
//! window appears depends on the compositor and driver of the user's machine.
//! Fedora defaults to a Wayland session; if that path fails we try XWayland,
//! then Mesa software rendering, and record every failure on disk (a launch
//! from the app menu has no visible stderr).

/// Start the GUI. Windows and macOS need no fallbacks.
#[cfg(not(target_os = "linux"))]
pub fn launch() -> Result<(), String> {
    super::run_gui().map_err(|e| e.to_string())
}

#[cfg(target_os = "linux")]
pub use linux::launch;

#[cfg(target_os = "linux")]
mod linux {
    use std::io::Write;
    use std::os::unix::process::CommandExt;
    use std::path::PathBuf;
    use std::time::{Duration, Instant};

    /// Carries the attempt number across re-executions of the binary.
    const STAGE_VAR: &str = "QUICKGIT_GUI_STAGE";

    /// A failure later than this is a crash during use, not a startup problem,
    /// so we must not silently relaunch the app under the user.
    const STARTUP_WINDOW: Duration = Duration::from_secs(10);

    const NATIVE: u8 = 0;
    const X11: u8 = 1;
    const SOFTWARE: u8 = 2;

    fn log_path() -> Option<PathBuf> {
        Some(dirs::cache_dir()?.join("quickgitnext").join("startup.log"))
    }

    /// Best effort: logging must never be the reason the app fails to start.
    fn log(line: &str) {
        eprintln!("{line}");
        let Some(path) = log_path() else { return };
        if let Some(dir) = path.parent() {
            let _ = std::fs::create_dir_all(dir);
        }
        if let Ok(mut f) = std::fs::OpenOptions::new()
            .create(true)
            .append(true)
            .open(path)
        {
            let _ = writeln!(f, "{line}");
        }
    }

    fn has_env(name: &str) -> bool {
        std::env::var_os(name).is_some_and(|v| !v.is_empty())
    }

    /// Which attempt to make after `stage` failed, if any.
    fn next_stage(stage: u8, wayland: bool, x11: bool) -> Option<u8> {
        match stage {
            // XWayland only helps if we were on Wayland and an X server exists.
            NATIVE if wayland && x11 => Some(X11),
            NATIVE | X11 => Some(SOFTWARE),
            _ => None,
        }
    }

    /// Replace this process with a fresh one configured for `stage`.
    ///
    /// A new process is required because winit allows only one event loop per
    /// process. Returns only if the exec itself failed.
    fn relaunch(stage: u8) -> std::io::Error {
        let exe = match std::env::current_exe() {
            Ok(p) => p,
            Err(e) => return e,
        };
        let mut cmd = std::process::Command::new(exe);
        cmd.args(std::env::args_os().skip(1))
            .env(STAGE_VAR, stage.to_string());
        // winit picks Wayland whenever these are set; removing them selects X11.
        // Without DISPLAY there is no X11 to fall back to, so keep them.
        if has_env("DISPLAY") {
            cmd.env_remove("WAYLAND_DISPLAY")
                .env_remove("WAYLAND_SOCKET");
        }
        if stage == SOFTWARE {
            cmd.env("LIBGL_ALWAYS_SOFTWARE", "1");
        }
        cmd.exec()
    }

    /// Start the GUI, falling back to safer display settings if startup fails.
    pub fn launch() -> Result<(), String> {
        let stage = std::env::var(STAGE_VAR)
            .ok()
            .and_then(|s| s.parse().ok())
            .unwrap_or(NATIVE);
        // Keep only the latest launch in the log.
        if stage == NATIVE {
            if let Some(path) = log_path() {
                let _ = std::fs::remove_file(path);
            }
        }

        let wayland = has_env("WAYLAND_DISPLAY") || has_env("WAYLAND_SOCKET");
        let x11 = has_env("DISPLAY");
        let started = Instant::now();

        // Missing libraries and some driver faults panic instead of returning
        // an error, so both have to be handled.
        let default_hook = std::panic::take_hook();
        std::panic::set_hook(Box::new(move |info| {
            log(&format!("panic: {info}"));
            default_hook(info);
        }));
        let failure = match std::panic::catch_unwind(crate::ui::run_gui) {
            Ok(Ok(())) => return Ok(()),
            Ok(Err(e)) => e.to_string(),
            Err(_) => "the GUI panicked".to_string(),
        };
        log(&format!(
            "GUI failed (stage {stage}, wayland={wayland}, x11={x11}): {failure}"
        ));

        if started.elapsed() < STARTUP_WINDOW {
            if let Some(next) = next_stage(stage, wayland, x11) {
                log(&format!("retrying with stage {next}"));
                let e = relaunch(next);
                log(&format!("relaunch failed: {e}"));
            }
        }
        Err(failure)
    }

    #[cfg(test)]
    mod tests {
        use super::*;

        #[test]
        fn fallback_order_terminates() {
            assert_eq!(next_stage(NATIVE, true, true), Some(X11));
            assert_eq!(next_stage(NATIVE, false, true), Some(SOFTWARE));
            assert_eq!(next_stage(X11, false, true), Some(SOFTWARE));
            assert_eq!(next_stage(SOFTWARE, false, true), None);
        }
    }
}
