//! Runtime theming. Colours come from `theme_data.rs`, generated from Kotlin.

use std::cell::Cell;

use egui::{self, Color32, Stroke};

mod data;

pub use data::CHOICES;
use data::{CHROME, CINNAMON, MATE, PLASMA, UBUNTU, WINDOWS};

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

/// Short blurb shown under the theme name (ported from Kotlin SharedThemePicker).
pub fn theme_description(id: &str) -> &'static str {
    match id {
        "ACCENT" => "Use the colours supplied by your device",
        "AMOLED" => "Deep black surfaces for OLED displays",
        "BLUE" => "A clean, confident blue interface",
        "SOLARIZED" => "Balanced, low-glare classic palette",
        "NORD" => "Cool arctic blues and soft greys",
        "DRACULA" => "Dark surfaces with vivid accents",
        "CATPPUCCIN" => "Soft pastel accents with gentle contrast",
        "GRUVBOX" => "Warm retro colours and earthy contrast",
        "TOKYO_NIGHT" => "Midnight navy with neon city accents",
        "ONE_DARK" => "A familiar balanced editor-inspired look",
        "ROSE_PINE" => "Muted rose, pine and lavender tones",
        "EVERFOREST" => "Soft forest greens and natural warmth",
        "KANAGAWA" => "Japanese ink, wave and moss tones",
        "MONOKAI" => "High-contrast classic coding colours",
        "GITHUB" => "Familiar GitHub light and dark styling",
        "AYU" => "Warm amber accents with restrained surfaces",
        "NIGHT_OWL" => "Deep blue with clear, bright syntax tones",
        "SYNTHWAVE" => "Retro neon pink and cyan",
        "PALENIGHT" => "Dusky violet and cool blue accents",
        "COBALT2" => "Deep ocean blue and golden highlights",
        "HORIZON" => "Warm sunset reds and soft purples",
        "ZENBURN" => "Quiet, muted colours for long sessions",
        "ICEBERG" => "Cool blue-grey with subtle natural accents",
        "POIMANDRES" => "Soft cyan, sea-glass and lavender",
        "OXOCARBON" => "Monochrome surfaces with electric accents",
        "FLEXOKI" => "Paper-inspired neutrals and earthy accents",
        "TOMORROW" => "Classic understated editor palette",
        "SHADES_OF_PURPLE" => "Rich purple with bright contrast",
        "MIDNIGHT_BLUE" => "Quiet navy surfaces and clear blue accents",
        "DEEP_OCEAN" => "Teal depths with bright sea-glass highlights",
        "PINE_FOREST" => "Grounded evergreen greens",
        "AUTUMN_LEAVES" => "Warm amber, bark and russet tones",
        "LAVENDER_DREAM" => "Airy lavender with soft blue and rose",
        "CRIMSON_NOIR" => "Deep charcoal with elegant crimson accents",
        "EMERALD_CITY" => "Jewel greens with cool aqua highlights",
        "SAKURA_BLOSSOM" => "Cherry blossom pink and pale blue",
        "MOCHA" => "Coffee, oat and muted sage colours",
        "SANDSTONE" => "Soft stone neutrals and sunlit accents",
        "ARCTIC_FROST" => "Glacial blue with mint details",
        "CYBERPUNK" => "Neon magenta and cyan on dark plum",
        "OBSIDIAN" => "Minimal graphite with restrained highlights",
        "COPPER" => "Warm metallic accents over dark umber",
        "MINT" => "Fresh mint surfaces with blue accents",
        "PAPERWHITE" => "Bright paper surfaces with ink-like text",
        "AMBER_GLOW" => "Golden amber with olive-green details",
        "SLATE" => "Professional slate blue and cool grey",
        "MOSS" => "Soft moss greens and natural neutrals",
        "PEACH" => "Gentle peach, coral and golden tones",
        "NORDIC_MIST" => "Quiet blue-grey tones inspired by winter skies",
        "OCEAN_BREEZE" => "Fresh turquoise with deep coastal blues",
        "CORAL_REEF" => "Warm coral paired with tropical teal",
        "BERRY_SMOOTHIE" => "Juicy berry shades and soft violet",
        "BLUEBERRY" => "Rich indigo with cool periwinkle accents",
        "LILAC_FIELDS" => "Gentle lilac, mauve and spring green",
        "ROSE_GOLD" => "Elegant rose metal and champagne neutrals",
        "CHERRY_COLA" => "Dark cola browns with cherry red accents",
        "MATCHA" => "Calm tea greens with creamy neutrals",
        "JADE_GARDEN" => "Jade green with cool mineral accents",
        "DESERT_DUSK" => "Terracotta, sand and dusky plum",
        "SAHARA" => "Sunlit sand with rich desert ochre",
        "VOLCANIC" => "Basalt charcoal with molten orange highlights",
        "LAVA_LAMP" => "Deep plum with glowing orange and pink",
        "GALAXY" => "Cosmic indigo with starlight violet accents",
        "AURORA" => "Northern-light green, cyan and violet",
        "STARLIGHT" => "Midnight blue with pale silver highlights",
        "MOONSTONE" => "Soft mineral grey with blue-violet accents",
        "GRAPHITE" => "Clean graphite surfaces and crisp blue",
        "CARBON_FIBER" => "Near-black surfaces with vivid lime details",
        "CHALKBOARD" => "Classic slate with chalky mint and coral",
        "PARCHMENT" => "Warm archival paper and ink colours",
        "VANILLA_SKY" => "Creamy ivory with airy blue accents",
        "CITRUS" => "Lemon yellow, lime and fresh orange",
        "TANGERINE" => "Bright orange with leafy green contrast",
        "WATERMELON" => "Juicy pink and refreshing green",
        "BLUE_STEEL" => "Professional steel blue and cool silver",
        "INDIGO_DYE" => "Traditional indigo with muted gold details",
        "PLUM_WINE" => "Deep plum with soft rose and gold accents",
        "ORCHID" => "Vibrant orchid purple and cool aqua",
        "PEACOCK" => "Deep teal with jewel-toned blue and green",
        "RIVER_STONE" => "Balanced stone neutrals with river blue",
        "RAINY_DAY" => "Muted storm blues and gentle lavender",
        "SPRING_MEADOW" => "Fresh meadow greens and sky blue",
        "AUTUMN_GROVE" => "Olive, amber and woodland brown",
        "FROSTED_MINT" => "Pale mint with crisp icy blue",
        "CANDY_FLOSS" => "Pastel pink and blue with soft violet",
        "NEON_TOKYO" => "Electric magenta and cyan city lights",
        "RETRO_ARCADE" => "Arcade purple, electric blue and lime",
        "SOLAR_FLARE" => "Golden sunlight with vivid orange-red",
        "BLACK_PEARL" => "Inky blue-black with a pearly sheen",
        "ESPRESSO" => "Dark roast browns with crema highlights",
        "BURGUNDY" => "Deep wine red with muted gold",
        "HONEYCOMB" => "Honey gold on dark wax",
        "CINNAMON" => "Spiced reds and toasted tan",
        "PERSIMMON" => "Ripe orange with leaf green",
        "MARIGOLD" => "Bright marigold with garden teal",
        "TERRACOTTA" => "Fired clay with olive accents",
        "ADOBE" => "Sun-baked earth and turquoise",
        "GINGERBREAD" => "Ginger browns with icing white",
        "FLAMINGO" => "Hot pink with lagoon blue",
        "RUBY" => "Gemstone red on near-black",
        "CEDAR" => "Red cedar wood and forest shade",
        "FERN" => "Lush fern greens",
        "BAMBOO" => "Pale cane and quiet green",
        "EUCALYPTUS" => "Silvery grey-green",
        "OLIVE_GROVE" => "Olive and sunlit stone",
        "RAINFOREST" => "Canopy green with orchid pops",
        "ALPINE" => "Mountain air, fir and snow",
        "LICHEN" => "Soft sage over wet rock",
        "LAGOON" => "Clear tropical water",
        "SAPPHIRE" => "Rich jewel blue",
        "COBALT_NIGHT" => "Electric cobalt after dark",
        "GLACIER" => "Pale ice blue and slate",
        "TWILIGHT" => "Blue hour with a last pink glow",
        "STORM_CLOUD" => "Heavy greys with a flash of yellow",
        "ABYSS" => "Deepest sea with bioluminescence",
        "DENIM" => "Washed indigo and stitch orange",
        "ULTRAVIOLET" => "Saturated violet and acid green",
        "BUBBLEGUM" => "Playful pink and sky blue",
        "LASER_LIME" => "Sharp lime on black",
        "MIAMI" => "Sunset pink and ocean cyan",
        "FIESTA" => "Festive red, turquoise and gold",
        "ONYX" => "Neutral black with soft white",
        "PEWTER" => "Brushed metal greys",
        "LINEN" => "Undyed fabric and soft ink",
        "INK" => "Writing ink on cool paper",
        "FOG" => "Low-contrast mist tones",
        "MONOCHROME" => "Pure greys, no colour",
        "TYPEWRITER" => "Ribbon black and red on cream",
        _ => "Colour style for the app chrome and surfaces",
    }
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
    // Soft borders only — no cyan/accent outlines on windows or widgets.
    v.window_stroke = Stroke::NONE;
    v.extreme_bg_color = p.bg;
    v.faint_bg_color = p.card;
    v.code_bg_color = p.card;
    v.hyperlink_color = p.accent;
    v.error_fg_color = p.danger;
    v.selection.bg_fill = p.accent.gamma_multiply(0.3);
    v.selection.stroke = Stroke::NONE;

    let widgets = &mut v.widgets;
    for (w, fill) in [
        (&mut widgets.noninteractive, p.panel),
        (&mut widgets.inactive, p.card),
        (&mut widgets.hovered, p.high),
        (&mut widgets.active, p.high),
        (&mut widgets.open, p.card),
    ] {
        w.bg_fill = fill;
        w.weak_bg_fill = fill;
        w.bg_stroke = Stroke::NONE;
        w.fg_stroke.color = p.text;
        w.rounding = egui::Rounding::same(8.0);
    }
    ctx.set_visuals(v);
    ctx.style_mut(|s| {
        s.spacing.item_spacing = egui::vec2(8.0, 8.0);
        s.spacing.button_padding = egui::vec2(12.0, 6.0);
    });
}
