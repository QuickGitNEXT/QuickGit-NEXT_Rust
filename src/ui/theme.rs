use eframe::egui;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct SurfacePalette {
    pub bg: egui::Color32,
    pub panel: egui::Color32,
    pub card: egui::Color32,
    pub tab_bar: egui::Color32,
    pub tab_active: egui::Color32,
    pub tab_inactive: egui::Color32,
    pub border: egui::Color32,
    pub text: egui::Color32,
    pub muted: egui::Color32,
    pub accent: egui::Color32,
    pub danger: egui::Color32,
}

impl SurfacePalette {
    pub fn from_mode(dark: bool, accent: egui::Color32) -> Self {
        if dark {
            Self {
                bg: egui::Color32::from_rgb(13, 15, 19),
                panel: egui::Color32::from_rgb(16, 18, 23),
                card: egui::Color32::from_rgb(24, 28, 35),
                tab_bar: egui::Color32::from_rgb(14, 16, 20),
                tab_active: egui::Color32::from_rgb(30, 35, 44),
                tab_inactive: egui::Color32::from_rgb(19, 22, 28),
                border: egui::Color32::from_rgb(40, 46, 56),
                text: egui::Color32::from_rgb(230, 235, 242),
                muted: egui::Color32::from_rgb(148, 158, 173),
                accent,
                danger: egui::Color32::from_rgb(235, 87, 87),
            }
        } else {
            Self {
                bg: egui::Color32::from_rgb(246, 248, 250),
                panel: egui::Color32::from_rgb(255, 255, 255),
                card: egui::Color32::from_rgb(240, 243, 247),
                tab_bar: egui::Color32::from_rgb(234, 238, 244),
                tab_active: egui::Color32::from_rgb(255, 255, 255),
                tab_inactive: egui::Color32::from_rgb(241, 244, 248),
                border: egui::Color32::from_rgb(220, 226, 234),
                text: egui::Color32::from_rgb(24, 28, 35),
                muted: egui::Color32::from_rgb(98, 108, 122),
                accent,
                danger: egui::Color32::from_rgb(200, 45, 45),
            }
        }
    }
}
