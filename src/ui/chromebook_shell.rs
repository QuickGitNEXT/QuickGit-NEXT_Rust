use eframe::egui;

use super::chrome_icons::{chrome_icon_button, ChromeIcon};
use super::theme::SurfacePalette;

#[derive(Debug, Clone)]
pub struct ChromebookTabItem {
    pub index: usize,
    pub label: String,
    pub selected: bool,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ChromebookAction {
    None,
    SelectTab(usize),
    CloseTab(usize),
    NewTab,
    GoHome,
    Refresh,
    OpenMenuSection(&'static str),
}

pub fn draw_chromebook_toolbar(
    ui: &mut egui::Ui,
    palette: SurfacePalette,
    tabs: &[ChromebookTabItem],
    has_repo: bool,
    in_repository: bool,
    action: &mut ChromebookAction,
) {
    let bar_height = 38.0_f32;
    ui.set_min_height(bar_height);

    ui.horizontal(|ui| {
        ui.spacing_mut().item_spacing = egui::vec2(6.0_f32, 0.0_f32);

        // Brand badge
        ui.label(
            egui::RichText::new("QuickGit")
                .strong()
                .size(13.5_f32)
                .color(palette.accent),
        );

        ui.separator();

        // Reserve space for right-side icon buttons dynamically
        let right_reserve = if has_repo { 148.0_f32 } else { 116.0_f32 };
        let tab_max_w = (ui.available_width() - right_reserve).max(96.0_f32);

        egui::ScrollArea::horizontal()
            .id_salt("chromebook_repo_tabs")
            .max_width(tab_max_w)
            .show(ui, |ui| {
                ui.horizontal(|ui| {
                    ui.spacing_mut().item_spacing = egui::vec2(4.0_f32, 0.0_f32);
                    for tab in tabs {
                        let fill = if tab.selected {
                            palette.tab_active
                        } else {
                            palette.tab_inactive
                        };
                        let stroke_color = if tab.selected {
                            palette.accent.gamma_multiply(0.65_f32)
                        } else {
                            palette.border
                        };

                        egui::Frame::none()
                            .fill(fill)
                            .rounding(egui::Rounding::same(7.0_f32))
                            .inner_margin(egui::Margin::symmetric(8.0_f32, 3.0_f32))
                            .stroke(egui::Stroke::new(1.0_f32, stroke_color))
                            .show(ui, |ui| {
                                ui.horizontal(|ui| {
                                    ui.spacing_mut().item_spacing = egui::vec2(4.0_f32, 0.0_f32);
                                    let text = egui::RichText::new(&tab.label).size(12.5_f32);
                                    let text = if tab.selected {
                                        text.strong().color(palette.accent)
                                    } else {
                                        text.color(palette.text)
                                    };
                                    if ui
                                        .add(
                                            egui::Label::new(text).sense(egui::Sense::click()),
                                        )
                                        .clicked()
                                    {
                                        *action = ChromebookAction::SelectTab(tab.index);
                                    }
                                    if chrome_icon_button(
                                        ui,
                                        ChromeIcon::Close,
                                        16.0_f32,
                                        "Close repository tab",
                                        false,
                                        true,
                                        palette.accent,
                                    )
                                    .clicked()
                                    {
                                        *action = ChromebookAction::CloseTab(tab.index);
                                    }
                                });
                            });
                    }
                });
            });

        ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
            ui.spacing_mut().item_spacing = egui::vec2(4.0_f32, 0.0_f32);

            let menu_resp = chrome_icon_button(
                ui,
                ChromeIcon::Menu,
                26.0_f32,
                "Navigation menu",
                false,
                true,
                palette.accent,
            );
            menu_resp.clone().context_menu(|ui| {
                draw_menu_items(ui, in_repository, action);
            });
            if menu_resp.clicked() {
                egui::Popup::toggle_id(ui.ctx(), ui.make_persistent_id("chromebook_nav_popup"));
            }

            if chrome_icon_button(
                ui,
                ChromeIcon::Home,
                26.0_f32,
                "Repositories",
                false,
                true,
                palette.accent,
            )
            .clicked()
            {
                *action = ChromebookAction::GoHome;
            }

            if has_repo
                && chrome_icon_button(
                    ui,
                    ChromeIcon::Refresh,
                    26.0_f32,
                    "Refresh current view",
                    false,
                    true,
                    palette.accent,
                )
                .clicked()
            {
                *action = ChromebookAction::Refresh;
            }

            if chrome_icon_button(
                ui,
                ChromeIcon::Plus,
                26.0_f32,
                "Open repository in a new tab",
                false,
                true,
                palette.accent,
            )
            .clicked()
            {
                *action = ChromebookAction::NewTab;
            }
        });
    });
}

fn draw_menu_items(ui: &mut egui::Ui, in_repository: bool, action: &mut ChromebookAction) {
    let sections: &[(&str, ChromeIcon, bool)] = &[
        ("home", ChromeIcon::Home, true),
        ("status", ChromeIcon::Status, in_repository),
        ("branches", ChromeIcon::Branches, in_repository),
        ("history", ChromeIcon::History, in_repository),
        ("remotes", ChromeIcon::Remotes, in_repository),
        ("files", ChromeIcon::Files, in_repository),
        ("issues", ChromeIcon::Issues, in_repository),
        ("pulls", ChromeIcon::Pulls, in_repository),
        ("actions", ChromeIcon::Actions, in_repository),
        ("releases", ChromeIcon::Releases, in_repository),
        ("wiki", ChromeIcon::Wiki, in_repository),
        ("settings", ChromeIcon::Settings, true),
    ];

    for (key, icon, enabled) in sections {
        let label = match *key {
            "home" => "Repositories",
            "status" => "Status & Commit",
            "branches" => "Branches & Stash",
            "history" => "History",
            "remotes" => "Remotes",
            "files" => "Files",
            "issues" => "Issues",
            "pulls" => "Pull Requests",
            "actions" => "Actions",
            "releases" => "Releases",
            "wiki" => "Wiki",
            "settings" => "Settings",
            _ => key,
        };
        ui.add_enabled_ui(*enabled, |ui| {
            ui.horizontal(|ui| {
                let (rect, _) = ui.allocate_exact_size(
                    egui::vec2(16.0_f32, 16.0_f32),
                    egui::Sense::hover(),
                );
                super::chrome_icons::paint_chrome_icon(
                    ui.painter(),
                    rect,
                    *icon,
                    ui.visuals().text_color(),
                );
                if ui.button(label).clicked() {
                    *action = ChromebookAction::OpenMenuSection(key);
                    ui.close_menu();
                }
            });
        });
    }
}

pub fn draw_floating_nav_bar(
    ctx: &egui::Context,
    palette: SurfacePalette,
    active_section: &str,
    in_repository: bool,
    action: &mut ChromebookAction,
) {
    if !in_repository {
        return;
    }

    let items: &[(&str, &str, ChromeIcon)] = &[
        ("status", "Status", ChromeIcon::Status),
        ("files", "Files", ChromeIcon::Files),
        ("history", "History", ChromeIcon::History),
        ("pulls", "PRs", ChromeIcon::Pulls),
        ("actions", "Actions", ChromeIcon::Actions),
    ];

    egui::Area::new(egui::Id::new("chromebook_floating_nav"))
        .anchor(egui::Align2::CENTER_BOTTOM, egui::vec2(0.0_f32, -16.0_f32))
        .order(egui::Order::Foreground)
        .show(ctx, |ui| {
            egui::Frame::none()
                .fill(palette.panel.gamma_multiply(0.96_f32))
                .rounding(egui::Rounding::same(18.0_f32))
                .inner_margin(egui::Margin::symmetric(10.0_f32, 6.0_f32))
                .stroke(egui::Stroke::new(1.0_f32, palette.border))
                .shadow(egui::Shadow {
                    offset: egui::vec2(0.0_f32, 4.0_f32),
                    blur: 12.0_f32,
                    spread: 0.0_f32,
                    color: egui::Color32::from_black_alpha(48),
                })
                .show(ui, |ui| {
                    ui.horizontal(|ui| {
                        ui.spacing_mut().item_spacing = egui::vec2(6.0_f32, 0.0_f32);
                        for (key, label, icon) in items {
                            let selected = active_section == *key;
                            let resp = chrome_icon_button(
                                ui,
                                *icon,
                                28.0_f32,
                                label,
                                selected,
                                true,
                                palette.accent,
                            );
                            if resp.clicked() {
                                *action = ChromebookAction::OpenMenuSection(key);
                            }
                        }
                    });
                });
        });
}
