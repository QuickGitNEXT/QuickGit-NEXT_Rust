//! Chromebook shell, matching the Kotlin `ChromebookShell`: one title bar
//! (tabs, +, Home, menu, window buttons), a 2px accent edge and a watermark.

use eframe::egui::{self, Align2, Color32, FontId, Rounding, Sense, Stroke};

use super::chrome_icons::{paint_chrome_icon, ChromeIcon};
use super::theme;

pub const BAR_HEIGHT: f32 = 40.0;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ShellAction {
    Select(usize),
    Close(usize),
    NewTab,
    Home,
    Menu(usize),
    Back,
}

/// Optional promoted page header (workflow run, etc.) on the title bar line,
/// matching Kotlin `ChromePageHeaderController` in `ChromebookShell.kt`.
#[derive(Debug, Clone, Default)]
pub struct PageHeader {
    pub active: bool,
    pub title: String,
    pub subtitle: Option<String>,
    pub has_back: bool,
}

impl PageHeader {
    pub fn show(&mut self, title: impl Into<String>, subtitle: Option<String>, has_back: bool) {
        self.title = title.into();
        self.subtitle = subtitle;
        self.has_back = has_back;
        self.active = true;
    }

    pub fn clear(&mut self) {
        self.active = false;
        self.title.clear();
        self.subtitle = None;
        self.has_back = false;
    }
}

pub struct MenuItem {
    pub icon: ChromeIcon,
    pub label: &'static str,
    pub selected: bool,
}

#[derive(Clone, Copy)]
enum Glyph {
    Icon(ChromeIcon),
    Minimize,
    Maximize,
}

fn button(ui: &mut egui::Ui, glyph: Glyph, size: f32, icon: f32, hint: &str) -> egui::Response {
    let (rect, resp) = ui.allocate_exact_size(egui::vec2(size, size), Sense::click());
    let pal = theme::current();
    if resp.hovered() {
        ui.painter()
            .circle_filled(rect.center(), size / 2.0, pal.high);
    }
    let r = egui::Rect::from_center_size(rect.center(), egui::Vec2::splat(icon));
    let stroke = Stroke::new(1.5_f32, pal.text);
    match glyph {
        Glyph::Icon(i) => paint_chrome_icon(ui.painter(), r, i, pal.text),
        Glyph::Minimize => {
            ui.painter()
                .line_segment([r.left_center(), r.right_center()], stroke);
        }
        Glyph::Maximize => {
            ui.painter().rect_stroke(r.shrink(1.0), 1.0, stroke);
        }
    }
    resp.on_hover_text(hint)
}

/// One browser tab: rounded top corners, 120 to 220 wide, ellipsised title.
fn tab(ui: &mut egui::Ui, title: &str, selected: bool, i: usize, out: &mut Option<ShellAction>) {
    let pal = theme::current();
    let fg = if selected { pal.text } else { pal.muted };
    let font = FontId::proportional(13.0);
    let text_w = ui.fonts(|f| {
        f.layout_no_wrap(title.to_owned(), font.clone(), fg)
            .size()
            .x
    });
    let width = (text_w + 44.0).clamp(120.0, 220.0);
    let (rect, resp) = ui.allocate_exact_size(egui::vec2(width, 36.0), Sense::click());
    let fill = if selected {
        pal.panel
    } else {
        pal.high.gamma_multiply(0.65)
    };
    let rounding = Rounding {
        nw: 10.0,
        ne: 10.0,
        sw: 0.0,
        se: 0.0,
    };
    ui.painter().rect_filled(rect, rounding, fill);

    let mut job = egui::text::LayoutJob::simple_singleline(title.to_owned(), font, fg);
    job.wrap = egui::text::TextWrapping::truncate_at_width(width - 44.0);
    let galley = ui.fonts(|f| f.layout_job(job));
    let pos = egui::pos2(rect.left() + 12.0, rect.center().y - galley.size().y / 2.0);
    ui.painter().galley(pos, galley, fg);

    let close = egui::Rect::from_center_size(
        egui::pos2(rect.right() - 18.0, rect.center().y),
        egui::Vec2::splat(24.0),
    );
    let close_resp = ui.interact(close, resp.id.with("close"), Sense::click());
    if close_resp.hovered() {
        ui.painter().circle_filled(close.center(), 12.0, pal.high);
    }
    paint_chrome_icon(ui.painter(), close.shrink(6.0), ChromeIcon::Close, fg);

    if close_resp.clicked() || resp.middle_clicked() {
        *out = Some(ShellAction::Close(i));
    } else if resp.clicked() {
        *out = Some(ShellAction::Select(i));
    }
}

/// Draw the title bar. The window is undecorated, so this also handles
/// dragging, maximising and the window buttons.
#[allow(clippy::too_many_arguments)]
pub fn title_bar(
    ui: &mut egui::Ui,
    tabs: &[String],
    active: usize,
    header: &str,
    items: &[MenuItem],
    phone: bool,
    // When true (Material phone): tabs only — no Home / hamburger in the title bar.
    hide_side_controls: bool,
    // Material: Home control on the right end of the title bar (Repos / repos).
    show_home_after_tabs: bool,
) -> Option<ShellAction> {
    let pal = theme::current();
    let mut out = None;
    let width = ui.available_width();
    // The accent edge sits directly under the tabs, with no gap.
    ui.spacing_mut().item_spacing.y = 0.0;
    let height = if phone { 48.0 } else { BAR_HEIGHT };
    let (bar, _) = ui.allocate_exact_size(egui::vec2(width, height), Sense::hover());
    let maximized = ui.input(|i| i.viewport().maximized.unwrap_or(false));

    // Registered before the widgets so that they take clicks first.
    let drag = ui.interact(bar, ui.id().with("titlebar_drag"), Sense::click_and_drag());
    if phone {
        // There is no window to move or maximise.
    } else if drag.double_clicked() {
        ui.ctx()
            .send_viewport_cmd(egui::ViewportCommand::Maximized(!maximized));
    } else if drag.drag_started_by(egui::PointerButton::Primary) {
        ui.ctx().send_viewport_cmd(egui::ViewportCommand::StartDrag);
    }

    // Right cluster: optional Home/menu, then (desktop only) window buttons.
    // Material phone: hide Home + hamburger only — never remove desktop window buttons.
    let show_nav_btns = !hide_side_controls;
    let show_win_btns = !phone && !cfg!(target_os = "android");
    let right_width = {
        let mut w = 0.0_f32;
        if show_home_after_tabs {
            // Single Home control on the far right in Material mode.
            w += if phone { 44.0 } else { 40.0 };
        }
        if show_nav_btns {
            let nav_n = if show_home_after_tabs { 1.0 } else { 2.0 };
            w += if phone {
                44.0 * nav_n + 4.0
            } else {
                40.0 * nav_n + 4.0
            };
        }
        if show_win_btns {
            w += 36.0 * 3.0 + 2.0;
        }
        w
    };
    let right = egui::Rect::from_min_max(egui::pos2(bar.right() - right_width, bar.top()), bar.max);
    let target = if phone { 44.0 } else { 40.0 };
    let left = egui::Rect::from_min_max(
        // Phone rows are 40pt tall with the 36pt tab centred in them, so start
        // 38pt above the bottom to make the tab meet the accent edge.
        egui::pos2(
            bar.left() + 6.0,
            if phone {
                bar.bottom() - 38.0
            } else {
                bar.top() + 4.0
            },
        ),
        egui::pos2(
            if right_width > 0.0 {
                right.left() - 4.0
            } else {
                bar.right() - 6.0
            },
            bar.bottom(),
        ),
    );

    ui.allocate_new_ui(egui::UiBuilder::new().max_rect(left), |ui| {
        ui.set_clip_rect(left);
        egui::ScrollArea::horizontal()
            .id_salt("chromebook_tabs")
            .scroll_bar_visibility(egui::scroll_area::ScrollBarVisibility::AlwaysHidden)
            .show(ui, |ui| {
                ui.horizontal(|ui| {
                    ui.spacing_mut().item_spacing.x = 4.0;
                    for (i, title) in tabs.iter().enumerate() {
                        ui.push_id(i, |ui| tab(ui, title, i == active, i, &mut out));
                    }
                    if button(ui, Glyph::Icon(ChromeIcon::Plus), 32.0, 14.0, "New tab").clicked() {
                        out = Some(ShellAction::NewTab);
                    }
                });
            });
    });

    let layout = egui::Layout::left_to_right(egui::Align::Center);
    if right_width > 0.0 {
        ui.allocate_new_ui(
            egui::UiBuilder::new().max_rect(right).layout(layout),
            |ui| {
                ui.spacing_mut().item_spacing.x = 0.0;
                if show_home_after_tabs
                    && button(
                        ui,
                        Glyph::Icon(ChromeIcon::Home),
                        target,
                        18.0,
                        "Repositories",
                    )
                    .clicked()
                {
                    out = Some(ShellAction::Home);
                }
                if show_nav_btns {
                    // Chromebook shell Home (Material already places Home via show_home_after_tabs).
                    if !show_home_after_tabs
                        && button(
                            ui,
                            Glyph::Icon(ChromeIcon::Home),
                            target,
                            18.0,
                            "Repositories",
                        )
                        .clicked()
                    {
                        out = Some(ShellAction::Home);
                    }
                    let menu = button(ui, Glyph::Icon(ChromeIcon::Menu), target, 18.0, "Menu");
                    let popup = ui.make_persistent_id("chromebook_menu");
                    if menu.clicked() {
                        ui.memory_mut(|m| m.toggle_popup(popup));
                    }
                    egui::popup_below_widget(
                        ui,
                        popup,
                        &menu,
                        egui::PopupCloseBehavior::CloseOnClickOutside,
                        |ui| {
                            ui.set_min_width(180.0);
                            ui.label(egui::RichText::new(header).small().color(pal.muted));
                            for (i, item) in items.iter().enumerate() {
                                if menu_row(ui, item, if phone { 44.0 } else { 30.0 }).clicked() {
                                    out = Some(ShellAction::Menu(i));
                                }
                            }
                        },
                    );
                }
                // Window min/max/close — desktop only (never on Android / phone).
                if show_win_btns {
                    ui.add_space(4.0);
                    let ctx = ui.ctx().clone();
                    if button(ui, Glyph::Minimize, 36.0, 12.0, "Minimize").clicked() {
                        ctx.send_viewport_cmd(egui::ViewportCommand::Minimized(true));
                    }
                    if button(ui, Glyph::Maximize, 36.0, 12.0, "Maximize").clicked() {
                        ctx.send_viewport_cmd(egui::ViewportCommand::Maximized(!maximized));
                    }
                    if button(ui, Glyph::Icon(ChromeIcon::Close), 36.0, 12.0, "Close").clicked() {
                        ctx.send_viewport_cmd(egui::ViewportCommand::Close);
                    }
                }
            },
        );
    }

    // No accent underline under the title bar (avoids cyan outline strip).
    out
}

fn menu_row(ui: &mut egui::Ui, item: &MenuItem, height: f32) -> egui::Response {
    let pal = theme::current();
    let (rect, resp) = ui.allocate_exact_size(egui::vec2(180.0, height), Sense::click());
    if resp.hovered() {
        ui.painter().rect_filled(rect, 6.0, pal.high);
    }
    let (icon_color, text_color) = if item.selected {
        (pal.accent, pal.accent)
    } else {
        (pal.muted, pal.text)
    };
    let icon = egui::Rect::from_center_size(
        egui::pos2(rect.left() + 18.0, rect.center().y),
        egui::Vec2::splat(16.0),
    );
    paint_chrome_icon(ui.painter(), icon, item.icon, icon_color);
    ui.painter().text(
        egui::pos2(rect.left() + 36.0, rect.center().y),
        Align2::LEFT_CENTER,
        item.label,
        FontId::proportional(14.0),
        text_color,
    );
    resp
}

/// QuickGitNext + "rust" mark at low opacity, bottom centre, above the content.
pub fn watermark(ctx: &egui::Context) {
    // Bump id when the embedded asset changes so stale textures are not reused.
    let id = egui::Id::new("chromebook_watermark_rust_v3");
    let texture = match ctx.data(|d| d.get_temp::<egui::TextureHandle>(id)) {
        Some(t) => t,
        None => {
            // QuickGitNext mark with "rust" on the bottom of the logo (Rust branding).
            let bytes = include_bytes!("../../assets/icon-rust.png");
            let Ok(icon) = eframe::icon_data::from_png_bytes(bytes) else {
                return;
            };
            let size = [icon.width as usize, icon.height as usize];
            let image = egui::ColorImage::from_rgba_unmultiplied(size, &icon.rgba);
            let t = ctx.load_texture("watermark_rust_v3", image, egui::TextureOptions::LINEAR);
            ctx.data_mut(|d| d.insert_temp(id, t.clone()));
            t
        }
    };
    let screen = ctx.screen_rect();
    let rect = egui::Rect::from_center_size(
        egui::pos2(screen.center().x, screen.bottom() - 24.0 - 56.0),
        egui::Vec2::splat(112.0),
    );
    let uv = egui::Rect::from_min_max(egui::pos2(0.0, 0.0), egui::pos2(1.0, 1.0));
    // A painter, not a widget, so it never intercepts clicks.
    // Slightly higher alpha so the on-logo "rust" label remains readable.
    ctx.layer_painter(egui::LayerId::new(egui::Order::Middle, id))
        .image(texture.id(), rect, uv, Color32::from_white_alpha(40));
}

/// Undecorated windows have no resize borders, so provide them.
pub fn resize_edges(ctx: &egui::Context) {
    use egui::{CursorIcon as C, ResizeDirection as D};
    if ctx.input(|i| i.viewport().maximized.unwrap_or(false)) {
        return;
    }
    let Some(pos) = ctx.input(|i| i.pointer.hover_pos()) else {
        return;
    };
    let s = ctx.screen_rect();
    const M: f32 = 5.0;
    let (w, e) = (pos.x < s.left() + M, pos.x > s.right() - M);
    let (n, so) = (pos.y < s.top() + M, pos.y > s.bottom() - M);
    let (dir, cursor) = match (n, so, w, e) {
        (true, _, true, _) => (D::NorthWest, C::ResizeNorthWest),
        (true, _, _, true) => (D::NorthEast, C::ResizeNorthEast),
        (_, true, true, _) => (D::SouthWest, C::ResizeSouthWest),
        (_, true, _, true) => (D::SouthEast, C::ResizeSouthEast),
        (true, ..) => (D::North, C::ResizeNorth),
        (_, true, ..) => (D::South, C::ResizeSouth),
        (_, _, true, _) => (D::West, C::ResizeWest),
        (_, _, _, true) => (D::East, C::ResizeEast),
        _ => return,
    };
    ctx.set_cursor_icon(cursor);
    if ctx.input(|i| i.pointer.primary_pressed()) {
        ctx.send_viewport_cmd(egui::ViewportCommand::BeginResize(dir));
    }
}

/// Draw the title bar with an optional promoted `PageHeader` matching Kotlin `ChromebookShell`.
pub fn title_bar_with_header(
    ui: &mut egui::Ui,
    tabs: &[String],
    active: usize,
    header_label: &str,
    items: &[MenuItem],
    page_header: Option<&PageHeader>,
) -> Option<ShellAction> {
    if let Some(ph) = page_header {
        if ph.active {
            let pal = theme::current();
            let mut out = None;
            let width = ui.available_width();
            let (bar, _) = ui.allocate_exact_size(egui::vec2(width, BAR_HEIGHT), Sense::hover());
            let maximized = ui.input(|i| i.viewport().maximized.unwrap_or(false));

            let drag = ui.interact(
                bar,
                ui.id().with("titlebar_drag_ph"),
                Sense::click_and_drag(),
            );
            if drag.double_clicked() {
                ui.ctx()
                    .send_viewport_cmd(egui::ViewportCommand::Maximized(!maximized));
            } else if drag.drag_started_by(egui::PointerButton::Primary) {
                ui.ctx().send_viewport_cmd(egui::ViewportCommand::StartDrag);
            }

            const RIGHT: f32 = if cfg!(target_os = "android") {
                40.0 * 2.0 + 4.0
            } else {
                40.0 * 2.0 + 4.0 + 36.0 * 3.0 + 2.0
            };
            let right =
                egui::Rect::from_min_max(egui::pos2(bar.right() - RIGHT, bar.top()), bar.max);
            let left = egui::Rect::from_min_max(
                egui::pos2(bar.left() + 6.0, bar.top() + 4.0),
                egui::pos2(right.left() - 4.0, bar.bottom()),
            );

            ui.allocate_new_ui(
                egui::UiBuilder::new()
                    .max_rect(left)
                    .layout(egui::Layout::left_to_right(egui::Align::Center)),
                |ui| {
                    ui.set_clip_rect(left);
                    if ph.has_back
                        && crate::ui::chrome_icons::chrome_icon_button(
                            ui,
                            crate::ui::chrome_icons::ChromeIcon::Back,
                            28.0,
                            "Back",
                            false,
                            true,
                            pal.accent,
                        )
                        .clicked()
                    {
                        out = Some(ShellAction::Back);
                    }
                    ui.label(
                        egui::RichText::new(&ph.title)
                            .strong()
                            .size(13.5)
                            .color(pal.text),
                    );
                    if let Some(sub) = &ph.subtitle {
                        ui.add_space(6.0);
                        ui.label(egui::RichText::new(sub).size(12.0).color(pal.muted));
                    }
                },
            );

            let layout = egui::Layout::left_to_right(egui::Align::Center);
            ui.allocate_new_ui(
                egui::UiBuilder::new().max_rect(right).layout(layout),
                |ui| {
                    ui.spacing_mut().item_spacing.x = 0.0;
                    if button(
                        ui,
                        Glyph::Icon(ChromeIcon::Home),
                        40.0,
                        18.0,
                        "Repositories",
                    )
                    .clicked()
                    {
                        out = Some(ShellAction::Home);
                    }
                    let menu = button(ui, Glyph::Icon(ChromeIcon::Menu), 40.0, 18.0, "Menu");
                    let popup = ui.make_persistent_id("chromebook_menu");
                    if menu.clicked() {
                        ui.memory_mut(|m| m.toggle_popup(popup));
                    }
                    egui::popup_below_widget(
                        ui,
                        popup,
                        &menu,
                        egui::PopupCloseBehavior::CloseOnClickOutside,
                        |ui| {
                            ui.set_min_width(180.0);
                            ui.label(egui::RichText::new(header_label).small().color(pal.muted));
                            for (i, item) in items.iter().enumerate() {
                                if menu_row(ui, item, 30.0).clicked() {
                                    out = Some(ShellAction::Menu(i));
                                }
                            }
                        },
                    );
                    #[cfg(not(target_os = "android"))]
                    {
                        ui.add_space(4.0);
                        let ctx = ui.ctx().clone();
                        if button(ui, Glyph::Minimize, 36.0, 12.0, "Minimize").clicked() {
                            ctx.send_viewport_cmd(egui::ViewportCommand::Minimized(true));
                        }
                        if button(ui, Glyph::Maximize, 36.0, 12.0, "Maximize").clicked() {
                            ctx.send_viewport_cmd(egui::ViewportCommand::Maximized(!maximized));
                        }
                        if button(ui, Glyph::Icon(ChromeIcon::Close), 36.0, 12.0, "Close").clicked()
                        {
                            ctx.send_viewport_cmd(egui::ViewportCommand::Close);
                        }
                    }
                },
            );
            return out;
        }
    }
    title_bar(ui, tabs, active, header_label, items, false, false, false)
}

/// One destination in the Material (Kotlin NEXT) floating navigation bar.
pub struct MaterialNavItem {
    pub icon: ChromeIcon,
    pub label: &'static str,
    pub selected: bool,
}

/// Result of drawing the Material bottom chrome.
pub struct MaterialNavOutcome {
    pub main: Option<usize>,
    /// Settings FAB was tapped (right circle).
    pub more_clicked: bool,
}

/// Soft frosted-glass surface (translucent fill + multi-layer soft shadow).
/// egui has no real backdrop blur; layered alpha + shadow approximates Material blur UI.
pub(crate) fn paint_frosted_rect(
    painter: &egui::Painter,
    rect: egui::Rect,
    rounding: Rounding,
    fill: Color32,
) {
    // Shadow as rings *outside* the surface, so the blur never samples it.
    for i in 0..6 {
        painter.rect_stroke(
            rect.expand(0.75_f32 + 1.5_f32 * i as f32),
            Rounding::same(rounding.nw + 1.5_f32 * i as f32),
            egui::Stroke::new(1.5_f32, Color32::from_black_alpha(36 - 6 * i)),
        );
    }
    crate::ui::glass::backdrop(painter, rect, rounding.nw, fill);
}

/// Material Classic (A11): fixed full-width Android 11 bottom navigation.
/// Elevated surface, top divider, icon + label per tab, primary tint when selected.
/// No floating capsule / frosted pill — denser controls, restrained radii.
pub fn classic_a11_bottom_nav(
    ui: &mut egui::Ui,
    items: &[MaterialNavItem],
    accent: Color32,
) -> MaterialNavOutcome {
    let pal = theme::current();
    let bar_h = 56.0_f32;
    let mut outcome = MaterialNavOutcome {
        main: None,
        more_clicked: false,
    };
    let avail = ui.available_width().max(1.0_f32);
    let (bar_rect, _) = ui.allocate_exact_size(egui::vec2(avail, bar_h + 1.0_f32), Sense::hover());
    // Surface + soft elevation (opaque, not frosted floating).
    ui.painter()
        .rect_filled(bar_rect, Rounding::ZERO, pal.panel);
    // Top divider
    ui.painter().hline(
        bar_rect.x_range(),
        bar_rect.min.y,
        egui::Stroke::new(1.0_f32, pal.border.gamma_multiply(0.55_f32)),
    );
    // Soft upward shadow
    for i in 0..4 {
        let y = bar_rect.min.y - 1.0_f32 - i as f32;
        ui.painter().hline(
            bar_rect.x_range(),
            y,
            egui::Stroke::new(1.0_f32, Color32::from_black_alpha(28 - 6 * i)),
        );
    }
    let n = items.len().max(1) as f32;
    let slot_w = bar_rect.width() / n;
    for (i, item) in items.iter().enumerate() {
        let slot = egui::Rect::from_min_size(
            egui::pos2(bar_rect.min.x + slot_w * i as f32, bar_rect.min.y + 1.0_f32),
            egui::vec2(slot_w, bar_h),
        );
        let resp = ui.interact(slot, ui.id().with(("a11_nav", i)), Sense::click());
        if resp.clicked() {
            outcome.main = Some(i);
        }
        let content = if item.selected { accent } else { pal.muted };
        let icon_rect = egui::Rect::from_center_size(
            egui::pos2(slot.center().x, slot.min.y + 18.0_f32),
            egui::Vec2::splat(22.0_f32),
        );
        paint_chrome_icon(ui.painter(), icon_rect, item.icon, content);
        let label = if item.label == "Credentials" {
            "Creds"
        } else if item.label.len() > 9 {
            &item.label[..9]
        } else {
            item.label
        };
        ui.painter().text(
            egui::pos2(slot.center().x, slot.min.y + 42.0_f32),
            Align2::CENTER_CENTER,
            label,
            FontId::proportional(10.0_f32),
            content,
        );
    }
    outcome
}

/// Material 3 Expressive floating bottom nav — left-aligned pill + optional More FAB.
/// Blur-style surface (no outline stroke); green/accent highlight on the active item.
pub fn material_floating_nav(
    ui: &mut egui::Ui,
    items: &[MaterialNavItem],
    accent: Color32,
    show_more: bool,
    // When true the right FAB is Settings; otherwise the More (menu) icon.
    settings_fab: bool,
) -> MaterialNavOutcome {
    let pal = theme::current();
    let outer_h_pad = 12.0_f32;
    let outer_v_pad = 8.0_f32;
    let bar_h = 68.0_f32;
    let fab_size = 56.0_f32;
    let gap = 10.0_f32;
    let avail = ui.available_width();

    ui.add_space(outer_v_pad);
    let mut outcome = MaterialNavOutcome {
        main: None,
        more_clicked: false,
    };

    let fab_reserve = if show_more {
        fab_size + gap + outer_h_pad
    } else {
        outer_h_pad
    };
    let bar_w = (avail - outer_h_pad - fab_reserve).clamp(160.0_f32, 420.0_f32);

    ui.horizontal(|ui| {
        ui.add_space(outer_h_pad);
        let bar_rect = egui::Rect::from_min_size(ui.cursor().min, egui::vec2(bar_w, bar_h));

        // Frosted blur UI surface for Material floating navbar.
        let sum = u16::from(pal.bg.r()) + u16::from(pal.bg.g()) + u16::from(pal.bg.b());
        let fill = if sum < 380 {
            Color32::from_rgba_unmultiplied(pal.card.r(), pal.card.g(), pal.card.b(), 175)
        } else {
            Color32::from_rgba_unmultiplied(255, 255, 255, 175)
        };
        let rounding = Rounding::same(32.0_f32);
        paint_frosted_rect(ui.painter(), bar_rect, rounding, fill);

        let n = items.len().max(1) as f32;
        let slot_w = bar_w / n;
        for (i, item) in items.iter().enumerate() {
            let slot = egui::Rect::from_min_size(
                egui::pos2(bar_rect.min.x + slot_w * i as f32, bar_rect.min.y),
                egui::vec2(slot_w, bar_h),
            );
            let resp = ui.interact(slot, ui.id().with(("mat_nav", i)), Sense::click());
            if resp.clicked() {
                outcome.main = Some(i);
            }
            // Green / accent highlight on active destination.
            let content = if item.selected { accent } else { pal.muted };
            if item.selected {
                let x = ui.ctx().animate_value_with_time(
                    egui::Id::new("mat_nav_indicator"),
                    slot.center().x,
                    0.22,
                );
                ui.painter().rect_filled(
                    egui::Rect::from_center_size(
                        egui::pos2(x, slot.min.y + 22.0),
                        egui::vec2(64.0, 32.0),
                    ),
                    Rounding::same(16.0),
                    accent.gamma_multiply(0.32),
                );
            }
            let icon_rect = egui::Rect::from_center_size(
                egui::pos2(slot.center().x, slot.min.y + 22.0_f32),
                egui::Vec2::splat(18.0_f32),
            );
            paint_chrome_icon(ui.painter(), icon_rect, item.icon, content);
            ui.painter().text(
                egui::pos2(slot.center().x, slot.min.y + 48.0_f32),
                Align2::CENTER_CENTER,
                item.label,
                FontId::proportional(10.5_f32),
                content,
            );
        }
        ui.allocate_exact_size(egui::vec2(bar_w, bar_h), Sense::hover());

        if show_more {
            ui.add_space(gap);
            // Allocate a real clickable region (ui.interact alone is easy to miss on touch).
            let (fab_rect, fab_resp) =
                ui.allocate_exact_size(egui::vec2(fab_size, fab_size), Sense::click());
            // M3E FAB: rounded square rather than a circle.
            paint_frosted_rect(ui.painter(), fab_rect, Rounding::same(18.0), fill);
            let icon_rect =
                egui::Rect::from_center_size(fab_rect.center(), egui::Vec2::splat(22.0_f32));
            let fab_icon = if settings_fab {
                ChromeIcon::Settings
            } else {
                ChromeIcon::Menu
            };
            paint_chrome_icon(ui.painter(), icon_rect, fab_icon, accent);
            if fab_resp.clicked() {
                outcome.more_clicked = true;
            }
        }
    });
    ui.add_space(outer_v_pad);
    outcome
}
