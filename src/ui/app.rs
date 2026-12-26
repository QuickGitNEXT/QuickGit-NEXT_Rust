//! QuickGitRust graphical application — main windows and feature panels.

use crate::features::{
    BranchService, CloneService, CommitService, DiffService, HistoryService, RemoteService,
    StashService, StatusService, TagService,
};
use crate::git::{BranchInfo, CommitInfo, OpenRepo, RemoteInfo, StatusSnapshot, TagInfo};
use crate::github::{GitHubClient, GitHubOrg, GitHubRepo};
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
    Browse,
    Credentials,
    Settings,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum BrowseSource {
    Personal,
    Org,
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
    // Credentials
    cred_token_input: String,
    // Browse GitHub
    browse_source: BrowseSource,
    browse_orgs: Vec<GitHubOrg>,
    browse_selected_org: Option<String>,
    browse_repos: Vec<GitHubRepo>,
    browse_page: u32,
    browse_loading: bool,
    browse_filter: String,
    browse_clone_dest: String,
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
            cred_token_input: String::new(),
            browse_source: BrowseSource::Personal,
            browse_orgs: Vec::new(),
            browse_selected_org: None,
            browse_repos: Vec::new(),
            browse_page: 1,
            browse_loading: false,
            browse_filter: String::new(),
            browse_clone_dest: String::new(),
        };
        if let Some(dir) = app.prefs.default_clone_dir.clone() {
            app.clone_dest = dir.clone();
            app.browse_clone_dest = dir;
        }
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

    fn github_client(&self) -> Option<GitHubClient> {
        let token = self.prefs.github_token.as_ref()?.trim();
        if token.is_empty() {
            return None;
        }
        let mut client = GitHubClient::new(token);
        if let Some(u) = &self.prefs.github_username {
            client = client.with_username(u);
        }
        Some(client)
    }

    fn load_browse_repos(&mut self) {
        let Some(client) = self.github_client() else {
            self.error_msg = "Not logged in to GitHub. Open Credentials and enter a token.".into();
            return;
        };
        self.browse_loading = true;
        self.error_msg.clear();
        let result = match self.browse_source {
            BrowseSource::Personal => client.list_user_repos(self.browse_page),
            BrowseSource::Org => {
                if let Some(org) = &self.browse_selected_org {
                    client.list_org_repos(org, self.browse_page)
                } else {
                    self.browse_loading = false;
                    self.error_msg = "Select an organization first.".into();
                    return;
                }
            }
        };
        match result {
            Ok(repos) => {
                self.browse_repos = repos;
                self.status_msg = format!(
                    "Loaded {} repo(s) (page {}).",
                    self.browse_repos.len(),
                    self.browse_page
                );
            }
            Err(e) => {
                self.error_msg = format!("GitHub: {e}");
                self.browse_repos.clear();
            }
        }
        self.browse_loading = false;
    }

    fn load_orgs(&mut self) {
        let Some(client) = self.github_client() else {
            self.error_msg = "Not logged in to GitHub.".into();
            return;
        };
        match client.list_orgs() {
            Ok(orgs) => {
                self.browse_orgs = orgs;
                self.status_msg = format!("Found {} organization(s).", self.browse_orgs.len());
            }
            Err(e) => self.error_msg = format!("GitHub orgs: {e}"),
        }
    }

    fn token_opt(&self) -> Option<&str> {
        self.prefs.github_token.as_deref().filter(|t| !t.trim().is_empty())
    }
}

impl eframe::App for QuickGitApp {
    fn update(&mut self, ctx: &egui::Context, _frame: &mut eframe::Frame) {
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
                ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                    if self.prefs.is_github_logged_in() {
                        let label = self
                            .prefs
                            .github_username
                            .as_deref()
                            .unwrap_or("GitHub");
                        ui.colored_label(
                            egui::Color32::from_rgb(100, 180, 100),
                            format!("● {label}"),
                        );
                    } else {
                        ui.colored_label(egui::Color32::from_rgb(180, 140, 80), "○ GitHub");
                    }
                });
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
                    ("Browse GitHub", Panel::Browse),
                    ("Credentials", Panel::Credentials),
                    ("Settings", Panel::Settings),
                ] {
                    let selected = self.panel == panel;
                    if ui.selectable_label(selected, label).clicked() {
                        self.panel = panel;
                        if !matches!(
                            panel,
                            Panel::Repos
                                | Panel::Clone
                                | Panel::Settings
                                | Panel::Credentials
                                | Panel::Browse
                        ) {
                            self.refresh_all();
                        }
                        if panel == Panel::Browse && self.prefs.is_github_logged_in() {
                            if self.browse_orgs.is_empty() {
                                self.load_orgs();
                            }
                            if self.browse_repos.is_empty() {
                                self.load_browse_repos();
                            }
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
            Panel::Browse => self.ui_browse(ui),
            Panel::Credentials => self.ui_credentials(ui),
            Panel::Settings => self.ui_settings(ui),
        });
    }
}

impl QuickGitApp {
    fn ui_repos(&mut self, ui: &mut egui::Ui) {
        ui.heading("Local repositories");
        ui.label("Open a local Git repository or pick from recent history.");
        ui.add_space(8.0);
        ui.horizontal(|ui| {
            if ui.button("Open repository…").clicked() {
                self.open_folder_dialog();
            }
            if ui.button("Init new…").clicked() {
                if let Some(path) = rfd::FileDialog::new()
                    .set_title("Create new Git repository")
                    .pick_folder()
                {
                    match OpenRepo::init(&path) {
                        Ok(repo) => {
                            self.prefs.remember_repo(&repo.path.display().to_string());
                            self.repo = Some(repo);
                            self.refresh_all();
                            self.panel = Panel::Status;
                            self.status_msg = format!("Initialized {}", path.display());
                        }
                        Err(e) => self.error_msg = e.to_string(),
                    }
                }
            }
        });
        ui.add_space(12.0);
        ui.heading("Recent local repos");
        if self.prefs.recent_repos.is_empty() {
            ui.label("(none yet — open or clone a repository)");
        } else {
            let recent = self.prefs.recent_repos.clone();
            egui::ScrollArea::vertical().show(ui, |ui| {
                for path in recent {
                    let exists = PathBuf::from(&path).exists();
                    ui.horizontal(|ui| {
                        if ui
                            .add_enabled(exists, egui::Button::new("Open"))
                            .clicked()
                        {
                            self.try_open_path(PathBuf::from(&path));
                        }
                        if !exists {
                            ui.colored_label(
                                egui::Color32::from_rgb(180, 120, 80),
                                format!("(missing) {path}"),
                            );
                        } else {
                            ui.label(&path);
                        }
                        if ui.small_button("×").on_hover_text("Remove from list").clicked() {
                            self.prefs.recent_repos.retain(|p| p != &path);
                            let _ = self.prefs.save();
                        }
                    });
                }
            });
        }
        ui.add_space(16.0);
        ui.separator();
        ui.label("Tip: use Browse GitHub to find and clone remote repositories after logging in on the Credentials page.");
    }

    fn ui_credentials(&mut self, ui: &mut egui::Ui) {
        ui.heading("GitHub credentials");
        ui.label(
            "Sign in with a Personal Access Token (PAT). Create one at \
             GitHub → Settings → Developer settings → Personal access tokens.",
        );
        ui.label("Recommended scopes: repo (classic) or fine-grained repository access.");
        ui.add_space(12.0);

        if self.prefs.is_github_logged_in() {
            ui.horizontal(|ui| {
                ui.colored_label(
                    egui::Color32::from_rgb(100, 180, 100),
                    "● Logged in",
                );
                if let Some(u) = &self.prefs.github_username {
                    ui.strong(u);
                }
            });
            ui.add_space(8.0);
            if ui.button("Log out / clear token").clicked() {
                self.prefs.clear_github();
                self.cred_token_input.clear();
                self.browse_repos.clear();
                self.browse_orgs.clear();
                self.status_msg = "GitHub credentials cleared.".into();
            }
            ui.add_space(8.0);
            if ui.button("Re-validate token").clicked() {
                if let Some(client) = self.github_client() {
                    match client.whoami() {
                        Ok(user) => {
                            self.prefs.github_username = Some(user.login.clone());
                            let _ = self.prefs.save();
                            self.status_msg = format!("Token valid — hello, {}!", user.login);
                            self.error_msg.clear();
                        }
                        Err(e) => {
                            self.error_msg = format!("Token check failed: {e}");
                        }
                    }
                }
            }
        } else {
            ui.label("Paste your GitHub Personal Access Token:");
            ui.add(
                egui::TextEdit::singleline(&mut self.cred_token_input)
                    .password(true)
                    .desired_width(400.0)
                    .hint_text("ghp_… or github_pat_…"),
            );
            ui.add_space(8.0);
            if ui.button("Sign in").clicked() {
                let token = self.cred_token_input.trim().to_string();
                if token.is_empty() {
                    self.error_msg = "Token cannot be empty.".into();
                } else {
                    let client = GitHubClient::new(&token);
                    match client.whoami() {
                        Ok(user) => {
                            self.prefs.github_token = Some(token);
                            self.prefs.github_username = Some(user.login.clone());
                            let _ = self.prefs.save();
                            self.cred_token_input.clear();
                            self.status_msg = format!("Signed in as {}", user.login);
                            self.error_msg.clear();
                        }
                        Err(e) => {
                            self.error_msg = format!("Sign-in failed: {e}");
                        }
                    }
                }
            }
        }

        ui.add_space(16.0);
        ui.separator();
        ui.label(format!("Config file: {}", Prefs::path().display()));
        ui.colored_label(
            egui::Color32::from_rgb(180, 140, 80),
            "Token is stored in prefs.json. Keep that directory private.",
        );
        if ui.link("Open token settings on GitHub").clicked() {
            let _ = open::that("https://github.com/settings/tokens");
        }
    }

    fn ui_browse(&mut self, ui: &mut egui::Ui) {
        ui.heading("Browse GitHub");
        if !self.prefs.is_github_logged_in() {
            ui.label("You are not logged in.");
            if ui.button("Go to Credentials").clicked() {
                self.panel = Panel::Credentials;
            }
            return;
        }

        ui.horizontal(|ui| {
            if ui
                .selectable_label(self.browse_source == BrowseSource::Personal, "Personal / all")
                .clicked()
            {
                self.browse_source = BrowseSource::Personal;
                self.browse_page = 1;
                self.load_browse_repos();
            }
            if ui
                .selectable_label(self.browse_source == BrowseSource::Org, "Organization")
                .clicked()
            {
                self.browse_source = BrowseSource::Org;
                if self.browse_orgs.is_empty() {
                    self.load_orgs();
                }
            }
            if ui.button("↻ Reload").clicked() {
                if self.browse_source == BrowseSource::Org {
                    self.load_orgs();
                }
                self.load_browse_repos();
            }
        });

        if self.browse_source == BrowseSource::Org {
            ui.horizontal(|ui| {
                ui.label("Org:");
                egui::ComboBox::from_id_salt("org_picker")
                    .selected_text(
                        self.browse_selected_org
                            .as_deref()
                            .unwrap_or("(select org)"),
                    )
                    .show_ui(ui, |ui| {
                        for org in self.browse_orgs.clone() {
                            let selected = self.browse_selected_org.as_deref() == Some(&org.login);
                            if ui.selectable_label(selected, &org.login).clicked() {
                                self.browse_selected_org = Some(org.login.clone());
                                self.browse_page = 1;
                                self.load_browse_repos();
                            }
                        }
                    });
            });
        }

        ui.horizontal(|ui| {
            ui.label("Filter");
            ui.text_edit_singleline(&mut self.browse_filter);
            ui.label("Page");
            if ui.button("−").clicked() && self.browse_page > 1 {
                self.browse_page -= 1;
                self.load_browse_repos();
            }
            ui.label(format!("{}", self.browse_page));
            if ui.button("+").clicked() {
                self.browse_page += 1;
                self.load_browse_repos();
            }
        });

        ui.horizontal(|ui| {
            ui.label("Clone into");
            ui.text_edit_singleline(&mut self.browse_clone_dest);
            if ui.button("Browse…").clicked() {
                if let Some(p) = rfd::FileDialog::new().pick_folder() {
                    self.browse_clone_dest = p.display().to_string();
                }
            }
        });

        ui.separator();
        if self.browse_loading {
            ui.label("Loading…");
            return;
        }

        let filter = self.browse_filter.to_lowercase();
        let repos: Vec<_> = self
            .browse_repos
            .iter()
            .filter(|r| {
                filter.is_empty()
                    || r.full_name.to_lowercase().contains(&filter)
                    || r.description
                        .as_deref()
                        .unwrap_or("")
                        .to_lowercase()
                        .contains(&filter)
            })
            .cloned()
            .collect();

        if repos.is_empty() {
            ui.label("(no repositories — try another page or org, or check token scopes)");
            return;
        }

        egui::ScrollArea::vertical().show(ui, |ui| {
            for r in repos {
                ui.group(|ui| {
                    ui.horizontal(|ui| {
                        ui.strong(&r.full_name);
                        if r.private {
                            ui.colored_label(egui::Color32::from_rgb(200, 160, 80), "private");
                        }
                        if r.fork {
                            ui.label("fork");
                        }
                        if let Some(lang) = &r.language {
                            ui.label(lang);
                        }
                        if let Some(stars) = r.stargazers_count {
                            ui.label(format!("★ {stars}"));
                        }
                    });
                    if let Some(desc) = &r.description {
                        ui.label(desc);
                    }
                    ui.horizontal(|ui| {
                        if ui.button("Clone (HTTPS)").clicked() {
                            self.clone_github_repo(&r, false);
                        }
                        if ui.button("Clone (SSH)").clicked() {
                            self.clone_github_repo(&r, true);
                        }
                        if ui.small_button("Open on GitHub").clicked() {
                            let _ = open::that(&r.html_url);
                        }
                    });
                });
                ui.add_space(4.0);
            }
        });
    }

    fn clone_github_repo(&mut self, repo: &GitHubRepo, use_ssh: bool) {
        let base = if self.browse_clone_dest.trim().is_empty() {
            self.prefs
                .default_clone_dir
                .clone()
                .unwrap_or_else(|| ".".into())
        } else {
            self.browse_clone_dest.clone()
        };
        let dest = PathBuf::from(&base).join(&repo.name);
        let url = if use_ssh {
            repo.ssh_url.clone()
        } else {
            repo.clone_url.clone()
        };
        let token = self.token_opt();
        match CloneService::clone(&url, &dest, token) {
            Ok(()) => {
                self.status_msg = format!("Cloned {} → {}", repo.full_name, dest.display());
                self.error_msg.clear();
                let _ = self.try_open_path(dest);
            }
            Err(e) => self.error_msg = e.to_string(),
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
        if self.prefs.is_github_logged_in() {
            ui.label("HTTPS clones will use your saved GitHub token.");
        }
        if ui.button("Clone").clicked() {
            let dest = if self.clone_dest.is_empty() {
                PathBuf::from(".")
            } else {
                PathBuf::from(&self.clone_dest)
            };
            match CloneService::clone(&self.clone_url, &dest, self.token_opt()) {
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
        ui.label("Default clone directory");
        ui.horizontal(|ui| {
            let mut dir = self
                .prefs
                .default_clone_dir
                .clone()
                .unwrap_or_default();
            if ui.text_edit_singleline(&mut dir).changed() {
                self.prefs.default_clone_dir = if dir.is_empty() {
                    None
                } else {
                    Some(dir)
                };
                let _ = self.prefs.save();
            }
            if ui.button("Browse…").clicked() {
                if let Some(p) = rfd::FileDialog::new().pick_folder() {
                    self.prefs.default_clone_dir = Some(p.display().to_string());
                    self.browse_clone_dest = p.display().to_string();
                    self.clone_dest = p.display().to_string();
                    let _ = self.prefs.save();
                }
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
