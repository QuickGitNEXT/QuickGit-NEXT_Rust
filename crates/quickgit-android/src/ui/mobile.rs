//! Mobile-first shell mirroring the Kotlin Android app's primary destinations.
//!
//! Navigation model (phone / NEXT mode):
//!   Repos · Status · History · Branches · More
//!
//! Foundations (open repo, status, commit, history, branches, remotes, clone, GitHub)
//! reuse the desktop Rust services under `crate::{git,features,github,prefs}`.

use egui::{self, Align, Color32, Layout, RichText, ScrollArea, Vec2};
use quickgit_core::features::{
    BranchService, CloneService, CommitService, HistoryService, RemoteService, StatusService,
};
use quickgit_core::git::{FileStatusEntry, OpenRepo};
use quickgit_core::github::GitHubClient;
use quickgit_core::prefs::Prefs;
use quickgit_core::theme::Palette;
use std::path::PathBuf;

#[derive(Clone, Copy, PartialEq, Eq)]
enum Tab {
    Repos,
    Status,
    History,
    Branches,
    More,
}

#[derive(Clone, Copy, PartialEq, Eq)]
enum MorePage {
    Menu,
    Clone,
    Credentials,
    Settings,
    Browse,
}

pub struct MobileApp {
    prefs: Prefs,
    tab: Tab,
    more: MorePage,
    repo: Option<OpenRepo>,
    repo_path: Option<PathBuf>,
    status: Vec<FileStatusEntry>,
    history: Vec<quickgit_core::git::CommitInfo>,
    branches: Vec<quickgit_core::git::BranchInfo>,
    commit_msg: String,
    status_msg: String,
    error_msg: String,
    clone_url: String,
    clone_dest: String,
    open_path_buf: String,
    token_edit: String,
    _busy: bool,
}

impl MobileApp {
    pub fn new(_cc: &eframe::CreationContext<'_>) -> Self {
        let prefs = Prefs::load();
        let mut app = Self {
            prefs,
            tab: Tab::Repos,
            more: MorePage::Menu,
            repo: None,
            repo_path: None,
            status: Vec::new(),
            history: Vec::new(),
            branches: Vec::new(),
            commit_msg: String::new(),
            status_msg: String::new(),
            error_msg: String::new(),
            clone_url: String::new(),
            clone_dest: String::new(),
            open_path_buf: String::new(),
            token_edit: String::new(),
            _busy: false,
        };
        // Re-open last recent repo if it still exists.
        if let Some(p) = app.prefs.recent_repos.first().cloned() {
            let path = PathBuf::from(&p);
            if path.exists() {
                let _ = app.try_open(path);
            }
        }
        app.token_edit = app.prefs.github_token.clone().unwrap_or_default();
        app.clone_dest = app
            .prefs
            .effective_clone_base()
            .to_string_lossy()
            .into_owned();
        app
    }

    fn pal(&self) -> Palette {
        quickgit_core::theme::resolve(&self.prefs.color_style, self.prefs.dark, false)
    }

    fn try_open(&mut self, path: PathBuf) -> Result<(), String> {
        match OpenRepo::open(&path) {
            Ok(repo) => {
                self.repo_path = Some(path.clone());
                self.repo = Some(repo);
                self.prefs.remember_repo(&path.to_string_lossy());
                self.refresh_all();
                self.tab = Tab::Status;
                self.status_msg = format!("Opened {}", path.display());
                self.error_msg.clear();
                Ok(())
            }
            Err(e) => {
                self.error_msg = e.to_string();
                Err(e.to_string())
            }
        }
    }

    fn refresh_all(&mut self) {
        let Some(repo) = self.repo.as_ref() else {
            self.status.clear();
            self.history.clear();
            self.branches.clear();
            return;
        };
        match StatusService::snapshot(repo) {
            Ok(s) => self.status = s.entries,
            Err(e) => self.error_msg = e.to_string(),
        }
        match HistoryService::log(repo, 80) {
            Ok(h) => self.history = h,
            Err(e) => self.error_msg = e.to_string(),
        }
        match BranchService::list(repo, false) {
            Ok(b) => self.branches = b,
            Err(e) => self.error_msg = e.to_string(),
        }
    }

    fn stage_all_and_commit(&mut self) {
        let Some(repo) = self.repo.as_ref() else {
            self.error_msg = "No repository open.".into();
            return;
        };
        if self.commit_msg.trim().is_empty() {
            self.error_msg = "Commit message is empty.".into();
            return;
        }
        if let Err(e) = CommitService::stage_all(repo) {
            self.error_msg = e.to_string();
            return;
        }
        match CommitService::commit(
            repo,
            self.commit_msg.trim(),
            Some("QuickGitNext"),
            Some("quickgit@local"),
        ) {
            Ok(id) => {
                self.status_msg = format!("Committed {}", &id[..id.len().min(8)]);
                self.commit_msg.clear();
                self.error_msg.clear();
                self.refresh_all();
            }
            Err(e) => self.error_msg = e.to_string(),
        }
    }

    fn pull_origin(&mut self) {
        let Some(repo) = self.repo.as_ref() else {
            return;
        };
        let token = self.prefs.github_token.as_deref();
        match RemoteService::pull(repo, "origin", token) {
            Ok(msg) => {
                self.status_msg = msg;
                self.refresh_all();
            }
            Err(e) => self.error_msg = e.to_string(),
        }
    }

    fn push_origin(&mut self) {
        let Some(repo) = self.repo.as_ref() else {
            return;
        };
        let token = self.prefs.github_token.as_deref();
        match RemoteService::push(repo, "origin", token) {
            Ok(_) => {
                self.status_msg = "Push OK".into();
                self.refresh_all();
            }
            Err(e) => self.error_msg = e.to_string(),
        }
    }
}

impl eframe::App for MobileApp {
    fn update(&mut self, ctx: &egui::Context, _frame: &mut eframe::Frame) {
        let pal = self.pal();
        apply_mobile_style(ctx, &pal, self.prefs.dark);

        // Top status strip
        egui::TopBottomPanel::top("top")
            .exact_height(48.0)
            .frame(
                egui::Frame::none()
                    .fill(pal.panel)
                    .inner_margin(egui::Margin::symmetric(12.0, 8.0)),
            )
            .show(ctx, |ui| {
                ui.horizontal(|ui| {
                    ui.heading(RichText::new("QuickGitNEXT").color(pal.text).size(18.0));
                    ui.label(RichText::new("NEXT").color(pal.accent).size(14.0).strong());
                    ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                        if let Some(p) = &self.repo_path {
                            let name = p
                                .file_name()
                                .map(|s| s.to_string_lossy().into_owned())
                                .unwrap_or_else(|| p.display().to_string());
                            ui.label(RichText::new(name).color(pal.muted).size(13.0));
                        }
                    });
                });
            });

        // Bottom nav (phone NEXT mode)
        egui::TopBottomPanel::bottom("nav")
            .exact_height(64.0)
            .frame(
                egui::Frame::none()
                    .fill(pal.panel)
                    .stroke(egui::Stroke::new(1.0_f32, pal.border.gamma_multiply(0.4)))
                    .inner_margin(egui::Margin::symmetric(4.0, 6.0)),
            )
            .show(ctx, |ui| {
                ui.columns(5, |cols| {
                    nav_item(&mut cols[0], &pal, "Repos", self.tab == Tab::Repos, || {
                        self.tab = Tab::Repos
                    });
                    nav_item(
                        &mut cols[1],
                        &pal,
                        "Status",
                        self.tab == Tab::Status,
                        || {
                            self.tab = Tab::Status;
                            self.refresh_all();
                        },
                    );
                    nav_item(
                        &mut cols[2],
                        &pal,
                        "History",
                        self.tab == Tab::History,
                        || {
                            self.tab = Tab::History;
                            self.refresh_all();
                        },
                    );
                    nav_item(
                        &mut cols[3],
                        &pal,
                        "Branches",
                        self.tab == Tab::Branches,
                        || {
                            self.tab = Tab::Branches;
                            self.refresh_all();
                        },
                    );
                    nav_item(&mut cols[4], &pal, "More", self.tab == Tab::More, || {
                        self.tab = Tab::More;
                        self.more = MorePage::Menu;
                    });
                });
            });

        egui::CentralPanel::default()
            .frame(
                egui::Frame::none()
                    .fill(pal.bg)
                    .inner_margin(egui::Margin::same(12.0)),
            )
            .show(ctx, |ui| {
                if !self.error_msg.is_empty() {
                    ui.colored_label(Color32::from_rgb(220, 80, 80), &self.error_msg);
                    ui.add_space(6.0);
                }
                if !self.status_msg.is_empty() {
                    ui.label(RichText::new(&self.status_msg).color(pal.muted).size(12.5));
                    ui.add_space(6.0);
                }

                match self.tab {
                    Tab::Repos => self.ui_repos(ui, &pal),
                    Tab::Status => self.ui_status(ui, &pal),
                    Tab::History => self.ui_history(ui, &pal),
                    Tab::Branches => self.ui_branches(ui, &pal),
                    Tab::More => self.ui_more(ui, &pal),
                }
            });
    }
}

impl MobileApp {
    fn ui_repos(&mut self, ui: &mut egui::Ui, pal: &Palette) {
        ui.label(
            RichText::new("Repositories")
                .size(20.0)
                .strong()
                .color(pal.text),
        );
        ui.add_space(8.0);

        ui.horizontal(|ui| {
            if touch_button(ui, pal, "Open path…") {
                // Path field below; on real Android you'd use SAF / document picker.
            }
            if touch_button(ui, pal, "Clone") {
                self.tab = Tab::More;
                self.more = MorePage::Clone;
            }
        });
        ui.add_space(8.0);
        ui.label(RichText::new("Path").size(12.0).color(pal.muted));
        ui.add(
            egui::TextEdit::singleline(&mut self.open_path_buf)
                .desired_width(f32::INFINITY)
                .hint_text("/sdcard/… or /data/…"),
        );
        if touch_button(ui, pal, "Open") {
            let p = self.open_path_buf.trim().to_string();
            if !p.is_empty() {
                let _ = self.try_open(PathBuf::from(p));
            }
        }

        ui.add_space(16.0);
        ui.label(RichText::new("Recent").size(14.0).strong().color(pal.text));
        ui.add_space(6.0);
        ScrollArea::vertical().show(ui, |ui| {
            let recent = self.prefs.recent_repos.clone();
            if recent.is_empty() {
                ui.label(RichText::new("No recent repositories yet.").color(pal.muted));
            }
            for path in recent {
                let exists = PathBuf::from(&path).exists();
                let name = PathBuf::from(&path)
                    .file_name()
                    .map(|s| s.to_string_lossy().into_owned())
                    .unwrap_or_else(|| path.clone());
                egui::Frame::none()
                    .fill(pal.panel)
                    .rounding(12.0)
                    .inner_margin(egui::Margin::symmetric(12.0, 10.0))
                    .show(ui, |ui| {
                        ui.horizontal(|ui| {
                            ui.vertical(|ui| {
                                ui.label(RichText::new(&name).strong().color(pal.text));
                                ui.label(RichText::new(&path).size(11.0).color(pal.muted));
                                if !exists {
                                    ui.colored_label(
                                        Color32::from_rgb(200, 140, 60),
                                        "missing on disk",
                                    );
                                }
                            });
                            ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                                if touch_button(ui, pal, "Open") && exists {
                                    let _ = self.try_open(PathBuf::from(&path));
                                }
                            });
                        });
                    });
                ui.add_space(8.0);
            }
        });
    }

    fn ui_status(&mut self, ui: &mut egui::Ui, pal: &Palette) {
        if self.repo.is_none() {
            ui.label(RichText::new("Open a repository from Repos.").color(pal.muted));
            return;
        }
        ui.horizontal(|ui| {
            ui.label(RichText::new("Status").size(20.0).strong().color(pal.text));
            ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                if touch_button(ui, pal, "Refresh") {
                    self.refresh_all();
                }
            });
        });
        ui.add_space(8.0);
        ui.horizontal_wrapped(|ui| {
            if touch_button(ui, pal, "⬇ Pull") {
                self.pull_origin();
            }
            if touch_button(ui, pal, "⬆ Push") {
                self.push_origin();
            }
            if touch_button(ui, pal, "Stage all") {
                if let Some(repo) = self.repo.as_ref() {
                    match CommitService::stage_all(repo) {
                        Ok(()) => {
                            self.status_msg = "Staged all".into();
                            self.refresh_all();
                        }
                        Err(e) => self.error_msg = e.to_string(),
                    }
                }
            }
        });
        ui.add_space(10.0);
        ui.label(RichText::new("Commit message").size(12.0).color(pal.muted));
        ui.add(
            egui::TextEdit::multiline(&mut self.commit_msg)
                .desired_width(f32::INFINITY)
                .desired_rows(3)
                .hint_text("Summary"),
        );
        if touch_button(ui, pal, "Commit") {
            self.stage_all_and_commit();
        }
        ui.add_space(12.0);
        ui.label(
            RichText::new(format!("{} changed file(s)", self.status.len()))
                .color(pal.muted)
                .size(12.5),
        );
        ScrollArea::vertical().show(ui, |ui| {
            for e in &self.status {
                let mark = status_mark(&e.status);
                ui.horizontal(|ui| {
                    ui.label(RichText::new(mark).color(pal.accent).monospace());
                    ui.label(RichText::new(&e.path).color(pal.text));
                });
            }
        });
    }

    fn ui_history(&mut self, ui: &mut egui::Ui, pal: &Palette) {
        if self.repo.is_none() {
            ui.label(RichText::new("Open a repository from Repos.").color(pal.muted));
            return;
        }
        ui.label(RichText::new("History").size(20.0).strong().color(pal.text));
        ui.add_space(8.0);
        ScrollArea::vertical().show(ui, |ui| {
            for c in &self.history {
                egui::Frame::none()
                    .fill(pal.panel)
                    .rounding(10.0)
                    .inner_margin(egui::Margin::symmetric(12.0, 8.0))
                    .show(ui, |ui| {
                        ui.label(RichText::new(&c.summary).strong().color(pal.text));
                        ui.label(
                            RichText::new(format!("{} · {}", &c.id[..c.id.len().min(8)], c.author))
                                .size(11.5)
                                .color(pal.muted),
                        );
                    });
                ui.add_space(6.0);
            }
        });
    }

    fn ui_branches(&mut self, ui: &mut egui::Ui, pal: &Palette) {
        if self.repo.is_none() {
            ui.label(RichText::new("Open a repository from Repos.").color(pal.muted));
            return;
        }
        ui.label(
            RichText::new("Branches")
                .size(20.0)
                .strong()
                .color(pal.text),
        );
        ui.add_space(8.0);
        let branches = self.branches.clone();
        let mut checkout_name: Option<String> = None;
        ScrollArea::vertical().show(ui, |ui| {
            for b in &branches {
                let label = if b.is_head {
                    format!("● {}", b.name)
                } else {
                    format!("○ {}", b.name)
                };
                let color = if b.is_head { pal.accent } else { pal.text };
                if ui
                    .add(
                        egui::Button::new(RichText::new(label).color(color))
                            .fill(pal.panel)
                            .min_size(Vec2::new(ui.available_width(), 40.0)),
                    )
                    .clicked()
                {
                    checkout_name = Some(b.name.clone());
                }
                ui.add_space(4.0);
            }
        });
        if let Some(name) = checkout_name {
            if let Some(repo) = self.repo.as_ref() {
                match BranchService::checkout(repo, &name) {
                    Ok(()) => {
                        self.status_msg = format!("Checked out {name}");
                        self.refresh_all();
                    }
                    Err(e) => self.error_msg = e.to_string(),
                }
            }
        }
    }

    fn ui_more(&mut self, ui: &mut egui::Ui, pal: &Palette) {
        match self.more {
            MorePage::Menu => {
                ui.label(RichText::new("More").size(20.0).strong().color(pal.text));
                ui.add_space(10.0);
                for (label, page) in [
                    ("Clone repository", MorePage::Clone),
                    ("Credentials", MorePage::Credentials),
                    ("Browse GitHub", MorePage::Browse),
                    ("Settings", MorePage::Settings),
                ] {
                    if touch_row(ui, pal, label) {
                        self.more = page;
                    }
                    ui.add_space(6.0);
                }
            }
            MorePage::Clone => {
                if back_row(ui, pal, "Clone") {
                    self.more = MorePage::Menu;
                }
                ui.add_space(8.0);
                ui.label(RichText::new("URL").size(12.0).color(pal.muted));
                ui.add(
                    egui::TextEdit::singleline(&mut self.clone_url)
                        .desired_width(f32::INFINITY)
                        .hint_text("https://github.com/org/repo.git"),
                );
                ui.label(
                    RichText::new("Destination folder")
                        .size(12.0)
                        .color(pal.muted),
                );
                ui.add(
                    egui::TextEdit::singleline(&mut self.clone_dest).desired_width(f32::INFINITY),
                );
                if touch_button(ui, pal, "Clone now") {
                    let url = self.clone_url.trim().to_string();
                    let dest = PathBuf::from(self.clone_dest.trim());
                    let name = url
                        .trim_end_matches(".git")
                        .rsplit('/')
                        .next()
                        .unwrap_or("repo");
                    let target = dest.join(name);
                    let token = self.prefs.github_token.as_deref();
                    match CloneService::clone(&url, &target, token) {
                        Ok(()) => {
                            self.status_msg = format!("Cloned → {}", target.display());
                            let _ = self.try_open(target);
                        }
                        Err(e) => self.error_msg = e.to_string(),
                    }
                }
            }
            MorePage::Credentials => {
                if back_row(ui, pal, "Credentials") {
                    self.more = MorePage::Menu;
                }
                ui.add_space(8.0);
                ui.label(
                    RichText::new("GitHub personal access token")
                        .size(12.0)
                        .color(pal.muted),
                );
                ui.add(
                    egui::TextEdit::singleline(&mut self.token_edit)
                        .desired_width(f32::INFINITY)
                        .password(true)
                        .hint_text("ghp_…"),
                );
                if touch_button(ui, pal, "Save token") {
                    let t = self.token_edit.trim();
                    self.prefs.github_token = if t.is_empty() {
                        None
                    } else {
                        Some(t.to_string())
                    };
                    let _ = self.prefs.save();
                    self.status_msg = "Credentials saved.".into();
                }
                if touch_button(ui, pal, "Test GitHub") {
                    let Some(token) = self.prefs.github_token.as_deref() else {
                        self.error_msg = "No token saved.".into();
                        return;
                    };
                    let client = GitHubClient::new(token.to_string());
                    match client.whoami() {
                        Ok(u) => {
                            self.status_msg = format!("Signed in as {}", u.login);
                            self.error_msg.clear();
                        }
                        Err(e) => self.error_msg = e.to_string(),
                    }
                }
            }
            MorePage::Browse => {
                if back_row(ui, pal, "Browse GitHub") {
                    self.more = MorePage::Menu;
                }
                ui.add_space(8.0);
                ui.label(
                    RichText::new(
                        "Use Credentials to sign in, then open a repo URL from Clone. \
Full org/user browse can be expanded here (Kotlin BrowseGitHubScreen parity).",
                    )
                    .color(pal.muted)
                    .size(13.0),
                );
            }
            MorePage::Settings => {
                if back_row(ui, pal, "Settings") {
                    self.more = MorePage::Menu;
                }
                ui.add_space(8.0);
                let mut dark = self.prefs.dark;
                if ui.checkbox(&mut dark, "Dark mode").changed() {
                    self.prefs.dark = dark;
                    let _ = self.prefs.save();
                }
                ui.label(
                    RichText::new(format!("Style: {}", self.prefs.color_style))
                        .color(pal.muted)
                        .size(12.5),
                );
                ui.label(
                    RichText::new(
                        "Mobile layout: bottom navigation (NEXT mode). \
Tablet / Chromebook chrome modes can share the desktop chromebook_shell patterns.",
                    )
                    .color(pal.muted)
                    .size(12.5),
                );
            }
        }
    }
}

fn status_mark(s: &str) -> &str {
    match s {
        "M" | "modified" => "M",
        "A" | "added" | "new" => "A",
        "D" | "deleted" => "D",
        "R" | "renamed" => "R",
        "?" | "untracked" => "?",
        _ => "·",
    }
}

fn nav_item(ui: &mut egui::Ui, pal: &Palette, label: &str, selected: bool, on: impl FnOnce()) {
    let color = if selected { pal.accent } else { pal.muted };
    let resp = ui.add(
        egui::Button::new(RichText::new(label).size(12.0).color(color))
            .fill(Color32::TRANSPARENT)
            .min_size(Vec2::new(ui.available_width(), 48.0)),
    );
    if resp.clicked() {
        on();
    }
}

fn touch_button(ui: &mut egui::Ui, pal: &Palette, label: &str) -> bool {
    ui.add(
        egui::Button::new(RichText::new(label).color(pal.text))
            .fill(pal.panel)
            .stroke(egui::Stroke::new(1.0_f32, pal.border.gamma_multiply(0.5)))
            .min_size(Vec2::new(0.0, 40.0)),
    )
    .clicked()
}

fn touch_row(ui: &mut egui::Ui, pal: &Palette, label: &str) -> bool {
    ui.add(
        egui::Button::new(RichText::new(label).color(pal.text))
            .fill(pal.panel)
            .min_size(Vec2::new(ui.available_width(), 48.0)),
    )
    .clicked()
}

fn back_row(ui: &mut egui::Ui, pal: &Palette, title: &str) -> bool {
    let mut back = false;
    ui.horizontal(|ui| {
        if ui
            .add(egui::Button::new(RichText::new("←").color(pal.accent)).fill(Color32::TRANSPARENT))
            .clicked()
        {
            back = true;
        }
        ui.label(RichText::new(title).size(18.0).strong().color(pal.text));
    });
    back
}

fn apply_mobile_style(ctx: &egui::Context, pal: &Palette, dark: bool) {
    let mut style = (*ctx.style()).clone();
    style.spacing.item_spacing = Vec2::new(8.0, 8.0);
    style.spacing.button_padding = Vec2::new(14.0, 10.0);
    style.interaction.interact_radius = 8.0;
    ctx.set_style(style);
    let mut visuals = if dark {
        egui::Visuals::dark()
    } else {
        egui::Visuals::light()
    };
    visuals.panel_fill = pal.panel;
    visuals.window_fill = pal.bg;
    visuals.override_text_color = Some(pal.text);
    visuals.widgets.inactive.bg_fill = pal.panel;
    visuals.widgets.hovered.bg_fill = pal.panel.gamma_multiply(1.15);
    visuals.selection.bg_fill = pal.accent.gamma_multiply(0.35);
    ctx.set_visuals(visuals);
}
