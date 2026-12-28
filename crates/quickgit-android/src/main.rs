//! Desktop preview of the Android mobile UI.

#[cfg(feature = "desktop-preview")]
fn main() -> eframe::Result<()> {
    tracing_subscriber::fmt()
        .with_env_filter(
            tracing_subscriber::EnvFilter::try_from_default_env()
                .unwrap_or_else(|_| tracing_subscriber::EnvFilter::new("info")),
        )
        .init();

    let options = eframe::NativeOptions {
        viewport: egui::ViewportBuilder::default()
            .with_inner_size([390.0, 780.0])
            .with_min_inner_size([320.0, 560.0])
            .with_title("QuickGitNext (Android preview)"),
        ..Default::default()
    };
    eframe::run_native(
        "QuickGitNext Android",
        options,
        Box::new(|cc| Ok(Box::new(quickgit_android::MobileApp::new(cc)))),
    )
}

#[cfg(not(feature = "desktop-preview"))]
fn main() {
    eprintln!("Enable feature desktop-preview to run the mobile UI on desktop.");
}
