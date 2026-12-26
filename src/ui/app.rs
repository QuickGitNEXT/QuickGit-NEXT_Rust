//! QuickGitRust graphical application — main windows and feature panels.

use crate::features::{
    BranchService, CloneService, CommitService, DiffService, HistoryService, RemoteService,
    StashService, StatusService, TagService,
};
use crate::git::{BranchInfo, CommitInfo, OpenRepo, RemoteInfo, StatusSnapshot, TagInfo};
use crate::prefs::{Prefs, UiMode};
use eframe::egui;
use std::path::PathBuf;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Panel {
    Repos,
    Status,
    Branches,
    Log,
    Diff,
    Remotes,
    Tags,
    Stash,
    Clone,
    Settings,
}

pub struct QuickGitApp {
    prefs: Prefs,
    panel: Panel,
    repo: Option<OpenRepo>,
    status: Option<StatusSnapshot>,
    branches: Vec<BranchInfo>,
    commits: Vec<CommitInfo>,
    remotes: Vec<RemoteInfo>,
    tags: Vec<TagInfo>,
    stashes: Vec<String>,
    diff_text: String,
    status_msg: String,
    error_msg: String,
    commit_message: String,
    new_branch_name: String,
    clone_url: String,
    clone_dest: String,
    log_limit: usize,
}

impl Default for QuickGitApp {
    fn default() -> Self {
        let prefs = Prefs::load();
        let mut app = Self {
            prefs,
            panel: Panel::Repos,
            repo: None,
            status: None,
            branches: Vec::new(),
            commits: Vec::new(),
            remotes: Vec::new(),
            tags: Vec::new(),
            stashes: Vec::new(),
            diff_text: String::new(),
            status_msg: "Open a repository to get started.".into(),
            error_msg: String::new(),
            commit_message: String::new(),
            new_branch_name: String::new(),
            clone_url: String::new(),
            clone_dest: String::new(),
            log_limit: 50,
        };
        // Auto-open most recent repo if it still exists
        if let Some(path) = app.prefs.recent_repos.first().cloned() {
            let _ = app.try_open_path(PathBuf::from(path));
        }
        app
    }
}

impl QuickGitApp {
    fn try_open_path(&mut self, path: PathBuf) -> bool {
        match OpenRepo::open(&path) {
            Ok(repo) => {
                self.prefs.remember_repo(&repo.path.display().to_string());
                self.repo = Some(repo);
                self.error_msg.clear();
                self.refresh_all();
                self.panel = Panel::Status;
                self.status_msg = format!("Opened {}", path.display());
                true
            }
            Err(e) => {
                self.error_msg = e.to_string();
                false
            }
        }
    }

    fn refresh_all(&mut self) {
        let Some(repo) = self.repo.clone() else {
            return;
        };
        match StatusService::snapshot(&repo) {
            Ok(s) => self.status = Some(s),
            Err(e) => self.error_msg = e.to_string(),
        }
        match BranchService::list(&repo, true) {
            Ok(b) => self.branches = b,
            Err(e) => self.error_msg = e.to_string(),
        }
        match HistoryService::log(&repo, self.log_limit) {
            Ok(c) => self.commits = c,
            Err(e) => self.error_msg = e.to_string(),
        }
        match RemoteService::list(&repo) {
            Ok(r) => self.remotes = r,
            Err(e) => self.error_msg = e.to_string(),
        }
        match TagService::list(&repo) {
            Ok(t) => self.tags = t,
            Err(e) => self.error_msg = e.to_string(),
        }
        match StashService::list(&repo) {
            Ok(s) => self.stashes = s,
            Err(e) => self.error_msg = e.to_string(),
        }
        match DiffService::workdir(&repo) {
            Ok(d) => self.diff_text = d,
            Err(e) => self.diff_text = format!("(diff error: {e})"),
        }
    }

    fn open_folder_dialog(&mut self) {
        if let Some(path) = rfd::FileDialog::new().set_title("Open Git repository").pick_folder()
        {
            self.try_open_path(path);
        }
    }
}

impl eframe::App for QuickGitApp {
    fn update(&mut self, ctx: &egui::Context, _frame: &mut eframe::Frame) {
        // Theme from prefs
        let visuals = if self.prefs.dark {
            egui::Visuals::dark()
        } else {
            egui::Visuals::light()
        };
        ctx.set_visuals(visuals);

        egui::TopBottomPanel::top("top").show(ctx, |ui| {
            ui.horizontal(|ui| {
                ui.heading("QuickGitRust");
                ui.separator();
                if ui.button("Open…").clicked() {
                    self.open_folder_dialog();
                }
                if ui.button("Refresh").clicked() {
                    self.refresh_all();
                    self.status_msg = "Refreshed.".into();
                }
                if let Some(repo) = &self.repo {
                    ui.separator();
                    ui.label(format!("{}  ·  {}", repo.name, repo.path.display()));
                    if let Some(st) = &self.status {
                        ui.label(format!("[{}]", st.branch));
                    }
                }
            });
            if !self.status_msg.is_empty() {
                ui.colored_label(egui::Color32::from_rgb(120, 180, 120), &self.status_msg);
            }
            if !self.error_msg.is_empty() {
                ui.colored_label(egui::Color32::from_rgb(220, 80, 80), &self.error_msg);
            }
        });

        egui::SidePanel::left("nav")
            .resizable(true)
            .default_width(160.0)
            .show(ctx, |ui| {
                ui.heading("Navigate");
                ui.separator();
                for (label, panel) in [
                    ("Repos", Panel::Repos),
                    ("Status", Panel::Status),
                    ("Branches", Panel::Branches),
                    ("Log", Panel::Log),
                    ("Diff", Panel::Diff),
                    ("Remotes", Panel::Remotes),
                    ("Tags", Panel::Tags),
                    ("Stash", Panel::Stash),
                    ("Clone", Panel::Clone),
                    ("Settings", Panel::Settings),
                ] {
                    let selected = self.panel == panel;
                    if ui.selectable_label(selected, label).clicked() {
                        self.panel = panel;
                        if panel != Panel::Repos && panel != Panel::Clone && panel != Panel::Settings
                        {
                            self.refresh_all();
                        }
                    }
                }
            });

        egui::CentralPanel::default().show(ctx, |ui| match self.panel {
            Panel::Repos => self.ui_repos(ui),
            Panel::Status => self.ui_status(ui),
            Panel::Branches => self.ui_branches(ui),
            Panel::Log => self.ui_log(ui),
            Panel::Diff => self.ui_diff(ui),
            Panel::Remotes => self.ui_remotes(ui),
            Panel::Tags => self.ui_tags(ui),
            Panel::Stash => self.ui_stash(ui),
            Panel::Clone => self.ui_clone(ui),
            Panel::Settings => self.ui_settings(ui),
        });
    }
}

impl QuickGitApp {
    fn ui_repos(&mut self, ui: &mut egui::Ui) {
        ui.heading("Repositories");
        ui.label("Open a local Git repository or pick from recent history.");
        ui.add_space(8.0);
        if ui.button("Open repository…").clicked() {
            self.open_folder_dialog();
        }
        ui.add_space(12.0);
        ui.heading("Recent");
        if self.prefs.recent_repos.is_empty() {
            ui.label("(none yet)");
        } else {
            let recent = self.prefs.recent_repos.clone();
            for path in recent {
                ui.horizontal(|ui| {
                    if ui.button("Open").clicked() {
                        self.try_open_path(PathBuf::from(&path));
                    }
                    ui.label(&path);
                });
            }
        }
    }

    fn ui_status(&mut self, ui: &mut egui::Ui) {
        ui.heading("Status / Changes");
        let Some(repo) = self.repo.clone() else {
            ui.label("No repository open.");
            return;
        };
        if let Some(st) = &self.status {
            ui.label(format!(
                "Branch: {}  ·  {} change(s)  ·  ahead {}  behind {}",
                st.branch,
                st.entries.len(),
                st.ahead,
                st.behind
            ));
            if let Some(u) = &st.upstream {
                ui.label(format!("Upstream: {u}"));
            }
            ui.separator();
            egui::ScrollArea::vertical().max_height(280.0).show(ui, |ui| {
                if st.entries.is_empty() {
                    ui.label("Working tree clean.");
                } else {
                    for e in &st.entries {
                        ui.monospace(format!("{:>4}  {}", e.status, e.path));
                    }
                }
            });
        }
        ui.separator();
        ui.horizontal(|ui| {
            if ui.button("Stage all").clicked() {
                match CommitService::stage_all(&repo) {
                    Ok(()) => {
                        self.status_msg = "Staged all.".into();
                        self.refresh_all();
                    }
                    Err(e) => self.error_msg = e.to_string(),
                }
            }
            if ui.button("Refresh").clicked() {
                self.refresh_all();
            }
        });
        ui.label("Commit message");
        ui.text_edit_singleline(&mut self.commit_message);
        if ui.button("Commit").clicked() {
            match CommitService::commit(&repo, &self.commit_message) {
                Ok(id) => {
                    self.status_msg = format!("Committed {id}");
                    self.commit_message.clear();
                    self.refresh_all();
                }
                Err(e) => self.error_msg = e.to_string(),
            }
        }
    }

    fn ui_branches(&mut self, ui: &mut egui::Ui) {
        ui.heading("Branches");
        let Some(repo) = self.repo.clone() else {
            ui.label("No repository open.");
            return;
        };
        ui.horizontal(|ui| {
            ui.text_edit_singleline(&mut self.new_branch_name);
            if ui.button("Create").clicked() && !self.new_branch_name.is_empty() {
                match BranchService::create(&repo, &self.new_branch_name) {
                    Ok(()) => {
                        self.status_msg = format!("Created {}", self.new_branch_name);
                        self.new_branch_name.clear();
                        self.refresh_all();
                    }
                    Err(e) => self.error_msg = e.to_string(),
                }
            }
        });
        ui.separator();
        egui::ScrollArea::vertical().show(ui, |ui| {
            for b in self.branches.clone() {
                ui.horizontal(|ui| {
                    let mark = if b.is_head { "●" } else { "○" };
                    let kind = if b.is_remote { "remote" } else { "local" };
                    ui.label(format!("{mark} [{kind}] {}", b.name));
                    if !b.is_head && !b.is_remote && ui.small_button("Checkout").clicked() {
                        match BranchService::checkout(&repo, &b.name) {
                            Ok(()) => {
                                self.status_msg = format!("Checked out {}", b.name);
                                self.refresh_all();
                            }
                            Err(e) => self.error_msg = e.to_string(),
                        }
                    }
                });
            }
        });
    }

    fn ui_log(&mut self, ui: &mut egui::Ui) {
        ui.heading("History");
        if self.repo.is_none() {
            ui.label("No repository open.");
            return;
        }
        ui.horizontal(|ui| {
            ui.label("Limit");
            ui.add(egui::DragValue::new(&mut self.log_limit).range(5..=500));
            if ui.button("Reload").clicked() {
                self.refresh_all();
            }
        });
        egui::ScrollArea::vertical().show(ui, |ui| {
            for c in &self.commits {
                ui.group(|ui| {
                    ui.monospace(format!("{}  {}", c.id, c.summary));
                    ui.label(format!("{} · {} · {}", c.author, c.email, c.time));
                });
            }
        });
    }

    fn ui_diff(&mut self, ui: &mut egui::Ui) {
        ui.heading("Diff (workdir)");
        if self.repo.is_none() {
            ui.label("No repository open.");
            return;
        }
        if ui.button("Reload diff").clicked() {
            self.refresh_all();
        }
        egui::ScrollArea::both().show(ui, |ui| {
            ui.monospace(&self.diff_text);
        });
    }

    fn ui_remotes(&mut self, ui: &mut egui::Ui) {
        ui.heading("Remotes");
        let Some(repo) = self.repo.clone() else {
            ui.label("No repository open.");
            return;
        };
        for r in self.remotes.clone() {
            ui.horizontal(|ui| {
                ui.strong(&r.name);
                ui.label(&r.url);
                if ui.small_button("Fetch").clicked() {
                    match RemoteService::fetch(&repo, &r.name) {
                        Ok(()) => {
                            self.status_msg = format!("Fetched {}", r.name);
                            self.refresh_all();
                        }
                        Err(e) => self.error_msg = e.to_string(),
                    }
                }
            });
        }
    }

    fn ui_tags(&mut self, ui: &mut egui::Ui) {
        ui.heading("Tags");
        if self.repo.is_none() {
            ui.label("No repository open.");
            return;
        }
        egui::ScrollArea::vertical().show(ui, |ui| {
            for t in &self.tags {
                ui.monospace(format!("{}\t{}", t.name, t.target));
            }
        });
    }

    fn ui_stash(&mut self, ui: &mut egui::Ui) {
        ui.heading("Stash");
        let Some(repo) = self.repo.clone() else {
            ui.label("No repository open.");
            return;
        };
        if ui.button("Stash push").clicked() {
            match StashService::push(&repo, Some("QuickGitRust stash")) {
                Ok(()) => {
                    self.status_msg = "Stash saved.".into();
                    self.refresh_all();
                }
                Err(e) => self.error_msg = e.to_string(),
            }
        }
        ui.separator();
        if self.stashes.is_empty() {
            ui.label("(no stashes)");
        } else {
            for s in &self.stashes {
                ui.label(s);
            }
        }
    }

    fn ui_clone(&mut self, ui: &mut egui::Ui) {
        ui.heading("Clone");
        ui.label("Clone URL");
        ui.text_edit_singleline(&mut self.clone_url);
        ui.label("Destination folder");
        ui.horizontal(|ui| {
            ui.text_edit_singleline(&mut self.clone_dest);
            if ui.button("Browse…").clicked() {
                if let Some(p) = rfd::FileDialog::new().pick_folder() {
                    self.clone_dest = p.display().to_string();
                }
            }
        });
        if ui.button("Clone").clicked() {
            let dest = if self.clone_dest.is_empty() {
                PathBuf::from(".")
            } else {
                PathBuf::from(&self.clone_dest)
            };
            match CloneService::clone(&self.clone_url, &dest) {
                Ok(()) => {
                    self.status_msg = format!("Cloned into {}", dest.display());
                    let _ = self.try_open_path(dest);
                }
                Err(e) => self.error_msg = e.to_string(),
            }
        }
    }

    fn ui_settings(&mut self, ui: &mut egui::Ui) {
        ui.heading("Settings");
        ui.label("Appearance");
        ui.horizontal(|ui| {
            if ui
                .selectable_label(self.prefs.dark, "Dark")
                .clicked()
            {
                self.prefs.dark = true;
                let _ = self.prefs.save();
            }
            if ui
                .selectable_label(!self.prefs.dark, "Light")
                .clicked()
            {
                self.prefs.dark = false;
                let _ = self.prefs.save();
            }
        });
        ui.add_space(8.0);
        ui.label("Layout mode preference (for future chrome parity)");
        for (label, mode) in [
            ("Material", UiMode::Material),
            ("Material Classic (A11)", UiMode::MaterialClassicA11),
            ("Chrome", UiMode::Chrome),
        ] {
            if ui
                .selectable_label(self.prefs.ui_mode == mode, label)
                .clicked()
            {
                self.prefs.ui_mode = mode;
                let _ = self.prefs.save();
            }
        }
        ui.add_space(12.0);
        ui.label(format!("Config: {}", Prefs::path().display()));
        ui.label(format!("Version: {}", env!("CARGO_PKG_VERSION")));
        ui.label("QuickGitRust — graphical rewrite foundation of QuickGit-NEXT.");
    }
}

pub fn run_gui() -> eframe::Result<()> {
    let options = eframe::NativeOptions {
        viewport: egui::ViewportBuilder::default()
            .with_inner_size([1100.0, 720.0])
            .with_title("QuickGitRust"),
        ..Default::default()
    };
    eframe::run_native(
        "QuickGitRust",
        options,
        Box::new(|_cc| Ok(Box::new(QuickGitApp::default()))),
    )
}
