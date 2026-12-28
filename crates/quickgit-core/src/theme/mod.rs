//! Runtime theming. Colours come from `theme_data.rs`, generated from Kotlin.

use std::cell::Cell;

use egui::{self, Color32, Stroke};

pub use super::data::CHOICES;
use super::data::{CHROME, CINNAMON, MATE, PLASMA, UBUNTU, WINDOWS};

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Palette {
    pub bg: Color32,
    pub panel: Color32,
    pub card: Color32,
    pub high: Color32,
    pub text: Color32,
    pub muted: Color32,
    pub border: Color32,
    pub accent: Color32,
    pub on_accent: Color32,
    pub secondary: Color32,
    pub danger: Color32,
}

pub struct ThemeChoice {
    pub id: &'static str,
    pub name: &'static str,
    pub category: &'static str,
    pub dark_only: bool,
    pub light_only: bool,
    /// (dark, light). `None` means "System accent": use the desktop's scheme.
    pub colors: Option<(Palette, Palette)>,
}

const fn c(v: u32) -> Color32 {
    Color32::from_rgb((v >> 16) as u8, (v >> 8) as u8, v as u8)
}

/// Field order matches `FIELDS` in scripts/gen-themes.py.
pub const fn p(v: [u32; 11]) -> Palette {
    Palette {
        bg: c(v[0]),
        panel: c(v[1]),
        card: c(v[2]),
        high: c(v[3]),
        text: c(v[4]),
        muted: c(v[5]),
        border: c(v[6]),
        accent: c(v[7]),
        on_accent: c(v[8]),
        secondary: c(v[9]),
        danger: c(v[10]),
    }
}

thread_local! {
    // egui draws on one thread; this spares threading a palette through every helper.
    static CURRENT: Cell<Palette> = const { Cell::new(UBUNTU.0) };
}

pub fn current() -> Palette {
    CURRENT.with(Cell::get)
}

/// Accent at low opacity, for selected rows and chips.
pub fn tint(alpha: u8) -> Color32 {
    let a = current().accent;
    Color32::from_rgba_unmultiplied(a.r(), a.g(), a.b(), alpha)
}

/// Mirrors `detectDesktopPlatformStyle` in Theme.kt.
fn platform() -> (Palette, Palette) {
    if cfg!(windows) {
        return WINDOWS;
    }
    let desktop = [
        "XDG_CURRENT_DESKTOP",
        "DESKTOP_SESSION",
        "XDG_SESSION_DESKTOP",
        "GDMSESSION",
    ]
    .iter()
    .filter_map(|k| std::env::var(k).ok())
    .collect::<Vec<_>>()
    .join(":")
    .to_lowercase();
    if desktop.contains("cinnamon") {
        CINNAMON
    } else if desktop.contains("mate") {
        MATE
    } else if desktop.contains("kde") || desktop.contains("plasma") {
        PLASMA
    } else {
        UBUNTU
    }
}

pub fn resolve(style: &str, dark: bool, chromebook: bool) -> Palette {
    let pair = CHOICES
        .iter()
        .find(|t| t.id == style)
        .and_then(|t| t.colors)
        // As in Kotlin, Chromebook mode's base scheme is the Chrome browser one.
        .unwrap_or_else(|| if chromebook { CHROME } else { platform() });
    if dark {
        pair.0
    } else {
        pair.1
    }
}

/// Make `p` the active palette and restyle egui's widgets to match.
pub fn apply(ctx: &egui::Context, p: Palette, dark: bool) {
    CURRENT.with(|cell| cell.set(p));
    let mut v = if dark {
        egui::Visuals::dark()
    } else {
        egui::Visuals::light()
    };
    v.override_text_color = Some(p.text);
    v.panel_fill = p.bg;
    v.window_fill = p.panel;
    v.window_stroke = Stroke::new(1.0_f32, p.border);
    v.extreme_bg_color = p.bg;
    v.faint_bg_color = p.card;
    v.code_bg_color = p.card;
    v.hyperlink_color = p.accent;
    v.error_fg_color = p.danger;
    v.selection.bg_fill = p.accent.gamma_multiply(0.3);
    v.selection.stroke = Stroke::new(1.0_f32, p.accent);

    let widgets = &mut v.widgets;
    for (w, fill, edge) in [
        (&mut widgets.noninteractive, p.panel, p.border),
        (&mut widgets.inactive, p.card, p.border),
        (&mut widgets.hovered, p.high, p.accent),
        (&mut widgets.active, p.high, p.accent),
        (&mut widgets.open, p.card, p.accent),
    ] {
        w.bg_fill = fill;
        w.weak_bg_fill = fill;
        w.bg_stroke = Stroke::new(1.0_f32, edge);
        w.fg_stroke.color = p.text;
        w.rounding = egui::Rounding::same(8.0);
    }
    ctx.set_visuals(v);
    ctx.style_mut(|s| {
        s.spacing.item_spacing = egui::vec2(8.0, 8.0);
        s.spacing.button_padding = egui::vec2(12.0, 6.0);
    });
}
