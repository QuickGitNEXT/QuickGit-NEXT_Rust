//! QuickGitRust graphical application — main windows and feature panels.

use crate::features::{
    BranchService, CloneService, CommitService, DiffService, HistoryService, RemoteService,
    StashService, StatusService, TagService,
};
use crate::git::{
    install_lfs_local, lfs_available, lfs_cached_availability, lfs_install, lfs_ls_files, lfs_pull,
    lfs_push, lfs_reset_detection, lfs_track, BranchInfo, CommitInfo, OpenRepo, RemoteInfo,
    RepoError, StatusSnapshot, TagInfo,
};
use crate::github::{
    parse_github_owner_repo, parse_workflow_dispatch_inputs, GitHubClient, GitHubIssue, GitHubJob,
    GitHubOrg, GitHubOwner, GitHubPull, GitHubRelease, GitHubRepo, GitHubUser, GitHubWorkflow,
    GitHubWorkflowRun,
};
use crate::prefs::Prefs;
use eframe::egui;
use std::collections::{HashMap, HashSet};
use std::fs;
use std::path::{Path, PathBuf};
use std::sync::mpsc::{self, Receiver, TryRecvError};
use std::time::{Duration, Instant};

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Panel {
    /// Landing: list of local repos + links to app-level tools.
    Home,
    Clone,
    Browse,
    Credentials,
    Profile,
    Settings,
    AppLog, // application log (app menu)
    // Shown only when a repository is open:
    Status,
    Branches,
    History, // commit log + workdir diff
    Remotes,
    Files,
    Issues,
    Pulls,
    Actions,
    Releases,
    Wiki,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum BrowseSource {
    Personal,
    Org,
}

#[derive(Debug, Clone)]
struct FmEntry {
    name: String,
    path: PathBuf,
    is_dir: bool,
    #[allow(dead_code)]
    size: u64,
}

/// Per-open-repo UI/git state so tabs can switch without losing work.
#[derive(Clone, Default)]
struct RepoSession {
    status: Option<StatusSnapshot>,
    branches: Vec<BranchInfo>,
    commits: Vec<CommitInfo>,
    remotes: Vec<RemoteInfo>,
    tags: Vec<TagInfo>,
    stashes: Vec<String>,
    diff_text: String,
    commit_message: String,
    new_branch_name: String,
    fm_rel: PathBuf,
    fm_entries: Vec<FmEntry>,
    fm_selected: HashSet<PathBuf>,
    fm_preview: String,
    file_edit_path: Option<PathBuf>,
    file_edit_buf: String,
    file_edit_dirty: bool,
    wiki_dir: Option<PathBuf>,
    wiki_pages: Vec<String>,
    wiki_current: Option<String>,
    wiki_buf: String,
    wiki_dirty: bool,
    wiki_new_name: String,
    gh_owner: Option<String>,
    gh_name: Option<String>,
    gh_repo_meta: Option<GitHubRepo>,
    issues: Vec<GitHubIssue>,
    pulls: Vec<GitHubPull>,
    actions: Vec<GitHubWorkflowRun>,
    releases: Vec<GitHubRelease>,
    hosted_state: String,
    hosted_page: u32,
    issue_title: String,
    issue_body: String,
    issue_comment: String,
    issue_selected: Option<u64>,
    issue_comments: Vec<crate::github::GitHubComment>,
    pr_title: String,
    pr_body: String,
    pr_head: String,
    pr_base: String,
    pr_comment: String,
    pr_selected: Option<u64>,
    release_tag: String,
    release_name: String,
    release_body: String,
    release_draft: bool,
    release_prerelease: bool,
    workflows: Vec<GitHubWorkflow>,
    workflow_selected: Option<u64>,
    workflow_ref: String,
    watched_run_id: Option<u64>,
    watched_run: Option<GitHubWorkflowRun>,
    watched_jobs: Vec<GitHubJob>,
    workflow_inputs: Vec<(String, String)>,
    status_loaded: bool,
    branches_loaded: bool,
    commits_loaded: bool,
    remotes_loaded: bool,
    tags_loaded: bool,
    stash_loaded: bool,
    diff_loaded: bool,
    fm_loaded: bool,
    issues_loaded: bool,
    pulls_loaded: bool,
    actions_loaded: bool,
    releases_loaded: bool,
}

/// Results from background network work (keeps the UI thread responsive).
enum BgEvent {
    WorkflowPoll {
        run_id: u64,
        run: Result<GitHubWorkflowRun, String>,
        jobs: Result<Vec<GitHubJob>, String>,
    },
}

/// A Git LFS task running off the UI thread.
struct LfsJob {
    /// Shown next to the spinner while the task runs.
    label: &'static str,
    /// Whether the task can change the worktree, so panels need a reload.
    refresh: bool,
    /// `None` is a silent result (availability probe).
    rx: Receiver<Option<Result<String, String>>>,
}

/// Network git op (push / pull / fetch) running off the UI thread.
/// Without this, Windows freezes the window for the whole network round-trip.
struct GitNetJob {
    label: String,
    refresh: bool,
    rx: Receiver<Result<String, String>>,
}

struct QuickGitApp {
    /// Git LFS work running on a worker thread; at most one at a time.
    lfs_job: Option<LfsJob>,
    /// Push / pull / fetch running off the UI thread (keeps Windows responsive).
    git_net_job: Option<GitNetJob>,
    prefs: Prefs,
    panel: Panel,
    repo: Option<OpenRepo>,
    /// All open repositories (tabs). `repo` mirrors the active tab.
    open_tabs: Vec<OpenRepo>,
    active_tab: Option<usize>,
    /// Saved session state for each open path (including the active one on switch).
    tab_sessions: HashMap<PathBuf, RepoSession>,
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
    /// Selected commit id (full SHA) in History panel for viewing diff / revert / cherry-pick.
    history_selected_id: Option<String>,
    /// Diff of the selected commit (not workdir).
    history_commit_diff: String,
    /// Form fields for adding a remote (e.g. a fork).
    new_remote_name: String,
    new_remote_url: String,
    // Credentials
    cred_username_input: String,
    cred_token_input: String,
    cred_git_name_input: String,
    cred_git_email_input: String,
    // Browse GitHub
    browse_source: BrowseSource,
    browse_orgs: Vec<GitHubOrg>,
    browse_selected_org: Option<String>,
    browse_repos: Vec<GitHubRepo>,
    browse_page: u32,
    browse_loading: bool,
    browse_filter: String,
    browse_clone_dest: String,
    // In-repo file manager
    fm_rel: PathBuf,
    fm_entries: Vec<FmEntry>,
    fm_selected: HashSet<PathBuf>,
    fm_preview: String,
    // In-app code editor
    file_edit_path: Option<PathBuf>,
    file_edit_buf: String,
    file_edit_dirty: bool,
    // Wiki editor (local clone of *.wiki.git)
    wiki_dir: Option<PathBuf>,
    wiki_pages: Vec<String>,
    wiki_current: Option<String>,
    wiki_buf: String,
    wiki_dirty: bool,
    wiki_new_name: String,
    // GitHub profile
    profile_user: Option<GitHubUser>,
    profile_repos: Vec<GitHubRepo>,
    profile_followers: Vec<GitHubOwner>,
    profile_following: Vec<GitHubOwner>,
    profile_tab: usize, // 0 repos 1 followers 2 following
    profile_page: u32,
    // Hosted repo features (owner/name from remote)
    gh_owner: Option<String>,
    gh_name: Option<String>,
    gh_repo_meta: Option<GitHubRepo>,
    issues: Vec<GitHubIssue>,
    pulls: Vec<GitHubPull>,
    actions: Vec<GitHubWorkflowRun>,
    releases: Vec<GitHubRelease>,
    hosted_state: String, // open | closed | all
    hosted_page: u32,
    // Create / interact forms
    issue_title: String,
    issue_body: String,
    issue_comment: String,
    issue_selected: Option<u64>,
    issue_comments: Vec<crate::github::GitHubComment>,
    pr_title: String,
    pr_body: String,
    pr_head: String,
    pr_base: String,
    pr_comment: String,
    pr_selected: Option<u64>,
    release_tag: String,
    release_name: String,
    release_body: String,
    release_draft: bool,
    release_prerelease: bool,
    workflows: Vec<GitHubWorkflow>,
    workflow_selected: Option<u64>,
    workflow_ref: String,
    watched_run_id: Option<u64>,
    watched_run: Option<GitHubWorkflowRun>,
    watch_last_poll: Option<Instant>,
    watched_jobs: Vec<GitHubJob>,
    /// Background network results (workflow watch, etc.).
    bg_rx: Option<Receiver<BgEvent>>,
    /// True while a background workflow poll is in flight.
    bg_watch_busy: bool,
    // workflow_dispatch input key/value rows
    workflow_inputs: Vec<(String, String)>,
    // in-app log ring buffer
    app_log: Vec<String>,
    // Cache flags — avoid re-running git/API work on every panel switch
    status_loaded: bool,
    branches_loaded: bool,
    commits_loaded: bool,
    remotes_loaded: bool,
    tags_loaded: bool,
    stash_loaded: bool,
    diff_loaded: bool,
    fm_loaded: bool,
    issues_loaded: bool,
    pulls_loaded: bool,
    actions_loaded: bool,
    releases_loaded: bool,
    profile_loaded: bool,
    browse_loaded: bool,
    lfs_track_pattern: String,
    /// Avoid re-applying visuals every frame (major scroll stutter source).
    theme_applied_dark: Option<bool>,
}

impl Default for QuickGitApp {
    fn default() -> Self {
        let prefs = Prefs::load();
        let mut app = Self {
            prefs,
            panel: Panel::Home,
            repo: None,
            open_tabs: Vec::new(),
            active_tab: None,
            tab_sessions: HashMap::new(),
            status: None,
            branches: Vec::new(),
            commits: Vec::new(),
            remotes: Vec::new(),
            tags: Vec::new(),
            stashes: Vec::new(),
            diff_text: String::new(),
            status_msg: "Select a repository from Home, or open one.".into(),
            error_msg: String::new(),
            commit_message: String::new(),
            new_branch_name: String::new(),
            clone_url: String::new(),
            clone_dest: String::new(),
            log_limit: 50,
            history_selected_id: None,
            history_commit_diff: String::new(),
            new_remote_name: String::new(),
            new_remote_url: String::new(),
            cred_username_input: String::new(),
            cred_token_input: String::new(),
            cred_git_name_input: String::new(),
            cred_git_email_input: String::new(),
            browse_source: BrowseSource::Personal,
            browse_orgs: Vec::new(),
            browse_selected_org: None,
            browse_repos: Vec::new(),
            browse_page: 1,
            browse_loading: false,
            browse_filter: String::new(),
            browse_clone_dest: String::new(),
            fm_rel: PathBuf::new(),
            fm_entries: Vec::new(),
            fm_selected: HashSet::new(),
            fm_preview: String::new(),
            file_edit_path: None,
            file_edit_buf: String::new(),
            file_edit_dirty: false,
            wiki_dir: None,
            wiki_pages: Vec::new(),
            wiki_current: None,
            wiki_buf: String::new(),
            wiki_dirty: false,
            wiki_new_name: String::new(),
            profile_user: None,
            profile_repos: Vec::new(),
            profile_followers: Vec::new(),
            profile_following: Vec::new(),
            profile_tab: 0,
            profile_page: 1,
            gh_owner: None,
            gh_name: None,
            gh_repo_meta: None,
            issues: Vec::new(),
            pulls: Vec::new(),
            actions: Vec::new(),
            releases: Vec::new(),
            hosted_state: "open".into(),
            hosted_page: 1,
            issue_title: String::new(),
            issue_body: String::new(),
            issue_comment: String::new(),
            issue_selected: None,
            issue_comments: Vec::new(),
            pr_title: String::new(),
            pr_body: String::new(),
            pr_head: String::new(),
            pr_base: "main".into(),
            pr_comment: String::new(),
            pr_selected: None,
            release_tag: String::new(),
            release_name: String::new(),
            release_body: String::new(),
            release_draft: false,
            release_prerelease: false,
            workflows: Vec::new(),
            workflow_selected: None,
            workflow_ref: "main".into(),
            watched_run_id: None,
            watched_run: None,
            watch_last_poll: None,
            watched_jobs: Vec::new(),
            bg_rx: None,
            bg_watch_busy: false,
            workflow_inputs: Vec::new(),
            app_log: Vec::new(),
            status_loaded: false,
            branches_loaded: false,
            commits_loaded: false,
            remotes_loaded: false,
            tags_loaded: false,
            stash_loaded: false,
            diff_loaded: false,
            fm_loaded: false,
            issues_loaded: false,
            pulls_loaded: false,
            actions_loaded: false,
            releases_loaded: false,
            profile_loaded: false,
            browse_loaded: false,
            lfs_track_pattern: String::new(),
            lfs_job: None,
            git_net_job: None,
            theme_applied_dark: None,
        };
        // Always seed a writable clone base (never process CWD / Program Files).
        let base = app.prefs.effective_clone_base().display().to_string();
        app.browse_clone_dest = base.clone();
        if app.clone_dest.trim().is_empty() {
            app.clone_dest = base;
        }
        if let Some(u) = app.prefs.github_username.clone() {
            app.cred_username_input = u;
        }
        if let Some(n) = app.prefs.git_user_name.clone() {
            app.cred_git_name_input = n;
        }
        if let Some(e) = app.prefs.git_user_email.clone() {
            app.cred_git_email_input = e;
        }
        // Stay on Home; user opens a repo explicitly so repo tools stay hidden until then.
        app.app_log_push("QuickGitRust started");
        app
    }
}

impl QuickGitApp {
    fn capture_session(&self) -> RepoSession {
        RepoSession {
            status: self.status.clone(),
            branches: self.branches.clone(),
            commits: self.commits.clone(),
            remotes: self.remotes.clone(),
            tags: self.tags.clone(),
            stashes: self.stashes.clone(),
            diff_text: self.diff_text.clone(),
            commit_message: self.commit_message.clone(),
            new_branch_name: self.new_branch_name.clone(),
            fm_rel: self.fm_rel.clone(),
            fm_entries: self.fm_entries.clone(),
            fm_selected: self.fm_selected.clone(),
            fm_preview: self.fm_preview.clone(),
            file_edit_path: self.file_edit_path.clone(),
            file_edit_buf: self.file_edit_buf.clone(),
            file_edit_dirty: self.file_edit_dirty,
            wiki_dir: self.wiki_dir.clone(),
            wiki_pages: self.wiki_pages.clone(),
            wiki_current: self.wiki_current.clone(),
            wiki_buf: self.wiki_buf.clone(),
            wiki_dirty: self.wiki_dirty,
            wiki_new_name: self.wiki_new_name.clone(),
            gh_owner: self.gh_owner.clone(),
            gh_name: self.gh_name.clone(),
            gh_repo_meta: self.gh_repo_meta.clone(),
            issues: self.issues.clone(),
            pulls: self.pulls.clone(),
            actions: self.actions.clone(),
            releases: self.releases.clone(),
            hosted_state: self.hosted_state.clone(),
            hosted_page: self.hosted_page,
            issue_title: self.issue_title.clone(),
            issue_body: self.issue_body.clone(),
            issue_comment: self.issue_comment.clone(),
            issue_selected: self.issue_selected,
            issue_comments: self.issue_comments.clone(),
            pr_title: self.pr_title.clone(),
            pr_body: self.pr_body.clone(),
            pr_head: self.pr_head.clone(),
            pr_base: self.pr_base.clone(),
            pr_comment: self.pr_comment.clone(),
            pr_selected: self.pr_selected,
            release_tag: self.release_tag.clone(),
            release_name: self.release_name.clone(),
            release_body: self.release_body.clone(),
            release_draft: self.release_draft,
            release_prerelease: self.release_prerelease,
            workflows: self.workflows.clone(),
            workflow_selected: self.workflow_selected,
            workflow_ref: self.workflow_ref.clone(),
            watched_run_id: self.watched_run_id,
            watched_run: self.watched_run.clone(),
            watched_jobs: self.watched_jobs.clone(),
            workflow_inputs: self.workflow_inputs.clone(),
            status_loaded: self.status_loaded,
            branches_loaded: self.branches_loaded,
            commits_loaded: self.commits_loaded,
            remotes_loaded: self.remotes_loaded,
            tags_loaded: self.tags_loaded,
            stash_loaded: self.stash_loaded,
            diff_loaded: self.diff_loaded,
            fm_loaded: self.fm_loaded,
            issues_loaded: self.issues_loaded,
            pulls_loaded: self.pulls_loaded,
            actions_loaded: self.actions_loaded,
            releases_loaded: self.releases_loaded,
        }
    }

    fn apply_session(&mut self, s: RepoSession) {
        self.status = s.status;
        self.branches = s.branches;
        self.commits = s.commits;
        self.remotes = s.remotes;
        self.tags = s.tags;
        self.stashes = s.stashes;
        self.diff_text = s.diff_text;
        self.commit_message = s.commit_message;
        self.new_branch_name = s.new_branch_name;
        self.fm_rel = s.fm_rel;
        self.fm_entries = s.fm_entries;
        self.fm_selected = s.fm_selected;
        self.fm_preview = s.fm_preview;
        self.file_edit_path = s.file_edit_path;
        self.file_edit_buf = s.file_edit_buf;
        self.file_edit_dirty = s.file_edit_dirty;
        self.wiki_dir = s.wiki_dir;
        self.wiki_pages = s.wiki_pages;
        self.wiki_current = s.wiki_current;
        self.wiki_buf = s.wiki_buf;
        self.wiki_dirty = s.wiki_dirty;
        self.wiki_new_name = s.wiki_new_name;
        self.gh_owner = s.gh_owner;
        self.gh_name = s.gh_name;
        self.gh_repo_meta = s.gh_repo_meta;
        self.issues = s.issues;
        self.pulls = s.pulls;
        self.actions = s.actions;
        self.releases = s.releases;
        self.hosted_state = s.hosted_state;
        self.hosted_page = s.hosted_page;
        self.issue_title = s.issue_title;
        self.issue_body = s.issue_body;
        self.issue_comment = s.issue_comment;
        self.issue_selected = s.issue_selected;
        self.issue_comments = s.issue_comments;
        self.pr_title = s.pr_title;
        self.pr_body = s.pr_body;
        self.pr_head = s.pr_head;
        self.pr_base = s.pr_base;
        self.pr_comment = s.pr_comment;
        self.pr_selected = s.pr_selected;
        self.release_tag = s.release_tag;
        self.release_name = s.release_name;
        self.release_body = s.release_body;
        self.release_draft = s.release_draft;
        self.release_prerelease = s.release_prerelease;
        self.workflows = s.workflows;
        self.workflow_selected = s.workflow_selected;
        self.workflow_ref = s.workflow_ref;
        self.watched_run_id = s.watched_run_id;
        self.watched_run = s.watched_run;
        self.watched_jobs = s.watched_jobs;
        self.workflow_inputs = s.workflow_inputs;
        self.status_loaded = s.status_loaded;
        self.branches_loaded = s.branches_loaded;
        self.commits_loaded = s.commits_loaded;
        self.remotes_loaded = s.remotes_loaded;
        self.tags_loaded = s.tags_loaded;
        self.stash_loaded = s.stash_loaded;
        self.diff_loaded = s.diff_loaded;
        self.fm_loaded = s.fm_loaded;
        self.issues_loaded = s.issues_loaded;
        self.pulls_loaded = s.pulls_loaded;
        self.actions_loaded = s.actions_loaded;
        self.releases_loaded = s.releases_loaded;
        self.watch_last_poll = None;
    }

    fn clear_active_workspace(&mut self) {
        self.apply_session(RepoSession {
            hosted_state: "open".into(),
            hosted_page: 1,
            pr_base: "main".into(),
            workflow_ref: "main".into(),
            ..Default::default()
        });
        self.history_selected_id = None;
        self.history_commit_diff.clear();
    }

    /// Persist the currently active tab's session into `tab_sessions`.
    fn stash_active_session(&mut self) {
        if let Some(repo) = self.repo.clone() {
            let session = self.capture_session();
            self.tab_sessions.insert(repo.path, session);
        }
    }

    fn activate_tab(&mut self, idx: usize) {
        if idx >= self.open_tabs.len() {
            return;
        }
        if self.active_tab == Some(idx) {
            // Already active — still treat as "looked at"
            self.repo = Some(self.open_tabs[idx].clone());
            return;
        }
        self.stash_active_session();
        let tab = self.open_tabs[idx].clone();
        self.active_tab = Some(idx);
        self.repo = Some(tab.clone());
        if let Some(session) = self.tab_sessions.get(&tab.path).cloned() {
            self.apply_session(session);
        } else {
            self.clear_active_workspace();
            self.refresh_status();
            self.refresh_remotes();
            self.resolve_github_remote();
        }
        // If user is on a repo panel, stay; otherwise leave as-is.
        if matches!(
            self.panel,
            Panel::Home
                | Panel::Clone
                | Panel::Browse
                | Panel::Credentials
                | Panel::Profile
                | Panel::Settings
                | Panel::AppLog
        ) {
            self.panel = Panel::Status;
        }
        self.set_status(format!("Switched to {}", tab.name));
    }

    fn try_open_path(&mut self, path: PathBuf) -> bool {
        match OpenRepo::open(&path) {
            Ok(repo) => {
                self.prefs.remember_repo(&repo.path.display().to_string());
                self.error_msg.clear();
                // If already open, just switch to that tab (last looked-at).
                if let Some(i) = self.open_tabs.iter().position(|t| t.path == repo.path) {
                    self.activate_tab(i);
                    self.panel = Panel::Status;
                    self.set_status(format!("Switched to {}", repo.name));
                    return true;
                }
                self.stash_active_session();
                self.open_tabs.push(repo.clone());
                let idx = self.open_tabs.len() - 1;
                self.active_tab = Some(idx);
                self.repo = Some(repo.clone());
                self.clear_active_workspace();
                self.fm_rel = PathBuf::new();
                self.fm_selected.clear();
                self.fm_preview.clear();
                self.invalidate_git_cache();
                self.refresh_status();
                self.refresh_remotes();
                self.resolve_github_remote();
                // Seed session cache
                let session = self.capture_session();
                self.tab_sessions.insert(repo.path.clone(), session);
                self.panel = Panel::Status;
                self.set_status(format!("Opened {}", path.display()));
                true
            }
            Err(e) => {
                self.error_msg = e.to_string();
                false
            }
        }
    }

    /// Close the active tab (or a specific index).
    fn close_tab_at(&mut self, idx: usize) {
        if idx >= self.open_tabs.len() {
            return;
        }
        let closed = self.open_tabs.remove(idx);
        self.tab_sessions.remove(&closed.path);
        if self.open_tabs.is_empty() {
            self.active_tab = None;
            self.repo = None;
            self.clear_active_workspace();
            self.panel = Panel::Home;
            self.set_status(format!("Closed {}", closed.name));
            return;
        }
        // Choose new active: prefer neighbour to the right, else left.
        let new_idx = if idx >= self.open_tabs.len() {
            self.open_tabs.len() - 1
        } else {
            idx
        };
        self.active_tab = None; // force activate_tab to load
        self.repo = None;
        self.activate_tab(new_idx);
        self.set_status(format!("Closed {}", closed.name));
    }

    fn close_repo(&mut self) {
        if let Some(idx) = self.active_tab {
            self.close_tab_at(idx);
        } else {
            self.repo = None;
            self.clear_active_workspace();
            self.panel = Panel::Home;
            self.status_msg = "Repository closed.".into();
        }
    }

    /// Full refresh — only for open-repo / explicit Refresh, not every panel switch.
    fn refresh_status(&mut self) {
        let Some(repo) = self.repo.as_ref() else {
            return;
        };
        match StatusService::snapshot(repo) {
            Ok(s) => {
                self.status = Some(s);
                self.status_loaded = true;
            }
            Err(e) => self.set_error(e.to_string()),
        }
    }

    fn refresh_branches(&mut self) {
        let Some(repo) = self.repo.as_ref() else {
            return;
        };
        match BranchService::list(repo, true) {
            Ok(b) => {
                self.branches = b;
                self.branches_loaded = true;
            }
            Err(e) => self.set_error(e.to_string()),
        }
    }

    fn refresh_log(&mut self) {
        let Some(repo) = self.repo.as_ref() else {
            return;
        };
        match HistoryService::log(repo, self.log_limit) {
            Ok(c) => {
                self.commits = c;
                self.commits_loaded = true;
            }
            Err(e) => self.set_error(e.to_string()),
        }
    }

    fn refresh_remotes(&mut self) {
        let Some(repo) = self.repo.as_ref() else {
            return;
        };
        match RemoteService::list(repo) {
            Ok(r) => {
                self.remotes = r;
                self.remotes_loaded = true;
            }
            Err(e) => self.set_error(e.to_string()),
        }
    }

    fn refresh_tags(&mut self) {
        let Some(repo) = self.repo.as_ref() else {
            return;
        };
        match TagService::list(repo) {
            Ok(t) => {
                self.tags = t;
                self.tags_loaded = true;
            }
            Err(e) => self.set_error(e.to_string()),
        }
    }

    fn refresh_stash(&mut self) {
        let Some(repo) = self.repo.as_ref() else {
            return;
        };
        match StashService::list(repo) {
            Ok(s) => {
                self.stashes = s;
                self.stash_loaded = true;
            }
            Err(e) => self.set_error(e.to_string()),
        }
    }

    fn refresh_diff(&mut self) {
        let Some(repo) = self.repo.as_ref() else {
            return;
        };
        match DiffService::workdir(repo) {
            Ok(d) => {
                // Cap size so the History panel stays responsive on large changes.
                self.diff_text = if d.len() > 400_000 {
                    let mut t = d[..400_000].to_string();
                    t.push_str(
                        "

… [diff truncated for performance] …",
                    );
                    t
                } else {
                    d
                };
                self.diff_loaded = true;
            }
            Err(e) => {
                self.diff_text = format!("(diff error: {e})");
                self.diff_loaded = true;
            }
        }
    }

    /// Lightweight refresh after stage/commit — status + diff only.
    fn refresh_after_worktree_change(&mut self) {
        self.refresh_status();
        self.refresh_diff();
    }

    /// Ensure panel data exists without re-fetching when already loaded.
    fn ensure_panel_data(&mut self, panel: Panel) {
        match panel {
            Panel::Status => {
                if !self.status_loaded {
                    self.refresh_status();
                }
                if !self.stash_loaded {
                    self.refresh_stash();
                }
            }
            Panel::Branches if !self.branches_loaded => self.refresh_branches(),
            Panel::History => {
                if !self.commits_loaded {
                    self.refresh_log();
                }
                if !self.diff_loaded {
                    self.refresh_diff();
                }
            }
            Panel::Remotes if !self.remotes_loaded => self.refresh_remotes(),
            Panel::Files if !self.fm_loaded => {
                self.refresh_fm();
                self.fm_loaded = true;
            }
            Panel::Issues if !self.issues_loaded => {
                self.load_issues();
                self.issues_loaded = true;
            }
            Panel::Pulls if !self.pulls_loaded => {
                self.load_pulls();
                self.pulls_loaded = true;
            }
            Panel::Actions if !self.actions_loaded => {
                self.load_actions();
                self.actions_loaded = true;
            }
            Panel::Releases => {
                if !self.releases_loaded {
                    self.load_releases();
                    self.releases_loaded = true;
                }
                if !self.tags_loaded {
                    self.refresh_tags();
                }
            }
            Panel::Browse if self.prefs.is_github_logged_in() && !self.browse_loaded => {
                if self.browse_orgs.is_empty() {
                    self.load_orgs();
                }
                self.load_browse_repos();
                self.browse_loaded = true;
            }
            Panel::Profile if self.prefs.is_github_logged_in() && !self.profile_loaded => {
                self.load_profile();
                self.profile_loaded = true;
            }
            _ => {}
        }
    }

    fn invalidate_git_cache(&mut self) {
        self.status_loaded = false;
        self.branches_loaded = false;
        self.commits_loaded = false;
        self.remotes_loaded = false;
        self.tags_loaded = false;
        self.stash_loaded = false;
        self.diff_loaded = false;
        self.fm_loaded = false;
    }

    fn open_folder_dialog(&mut self) {
        if let Some(path) = rfd::FileDialog::new()
            .set_title("Open Git repository")
            .pick_folder()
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

    fn set_status(&mut self, msg: impl Into<String>) {
        let m = msg.into();
        self.app_log_push(format!("OK: {m}"));
        self.status_msg = m;
    }

    fn set_error(&mut self, msg: impl Into<String>) {
        let m = msg.into();
        self.app_log_push(format!("ERR: {m}"));
        self.error_msg = m;
    }

    fn app_log_push(&mut self, msg: impl AsRef<str>) {
        let ts = chrono::Local::now().format("%H:%M:%S");
        let line = format!("[{ts}] {}", msg.as_ref());
        self.app_log.push(line);
        if self.app_log.len() > 500 {
            let drain = self.app_log.len() - 500;
            self.app_log.drain(0..drain);
        }
    }

    fn token_opt(&self) -> Option<&str> {
        self.prefs
            .github_token
            .as_deref()
            .filter(|t| !t.trim().is_empty())
    }

    fn resolve_github_remote(&mut self) {
        self.gh_owner = None;
        self.gh_name = None;
        self.gh_repo_meta = None;
        for r in &self.remotes {
            if let Some((o, n)) = parse_github_owner_repo(&r.url) {
                self.gh_owner = Some(o);
                self.gh_name = Some(n);
                break;
            }
        }
        if self.gh_owner.is_some() {
            if let Some(client) = self.github_client() {
                if let (Some(o), Some(n)) = (self.gh_owner.clone(), self.gh_name.clone()) {
                    match client.get_repo(&o, &n) {
                        Ok(meta) => self.gh_repo_meta = Some(meta),
                        Err(e) => tracing::warn!("github repo meta: {e}"),
                    }
                }
            }
        }
    }

    fn load_profile(&mut self) {
        let Some(client) = self.github_client() else {
            self.error_msg = "Not logged in to GitHub.".into();
            return;
        };
        match client.whoami() {
            Ok(u) => {
                let login = u.login.clone();
                self.profile_user = Some(u);
                self.prefs.github_username = Some(login.clone());
                let _ = self.prefs.save();
                match client.list_user_repos(self.profile_page) {
                    Ok(r) => self.profile_repos = r,
                    Err(e) => self.error_msg = format!("repos: {e}"),
                }
                match client.list_followers(&login, self.profile_page) {
                    Ok(f) => self.profile_followers = f,
                    Err(e) => self.error_msg = format!("followers: {e}"),
                }
                match client.list_following(&login, self.profile_page) {
                    Ok(f) => self.profile_following = f,
                    Err(e) => self.error_msg = format!("following: {e}"),
                }
                self.status_msg = format!("Loaded profile for {login}");
            }
            Err(e) => self.error_msg = format!("profile: {e}"),
        }
    }

    fn load_issues(&mut self) {
        let (Some(o), Some(n), Some(client)) = (
            self.gh_owner.clone(),
            self.gh_name.clone(),
            self.github_client(),
        ) else {
            self.error_msg = "GitHub remote or login required.".into();
            return;
        };
        match client.list_issues(&o, &n, &self.hosted_state, self.hosted_page) {
            Ok(v) => {
                self.issues = v;
                self.status_msg = format!("Loaded {} issue(s).", self.issues.len());
            }
            Err(e) => self.error_msg = e.to_string(),
        }
    }

    fn load_pulls(&mut self) {
        let (Some(o), Some(n), Some(client)) = (
            self.gh_owner.clone(),
            self.gh_name.clone(),
            self.github_client(),
        ) else {
            self.error_msg = "GitHub remote or login required.".into();
            return;
        };
        match client.list_pulls(&o, &n, &self.hosted_state, self.hosted_page) {
            Ok(v) => {
                self.pulls = v;
                self.status_msg = format!("Loaded {} pull request(s).", self.pulls.len());
            }
            Err(e) => self.error_msg = e.to_string(),
        }
    }

    fn load_actions(&mut self) {
        let (Some(o), Some(n), Some(client)) = (
            self.gh_owner.clone(),
            self.gh_name.clone(),
            self.github_client(),
        ) else {
            self.error_msg = "GitHub remote or login required.".into();
            return;
        };
        match client.list_workflows(&o, &n) {
            Ok(w) => self.workflows = w,
            Err(e) => self.error_msg = format!("workflows: {e}"),
        }
        match client.list_workflow_runs(&o, &n, self.hosted_page) {
            Ok(v) => {
                self.actions = v;
                self.status_msg = format!("Loaded {} workflow run(s).", self.actions.len());
            }
            Err(e) => self.error_msg = e.to_string(),
        }
    }

    /// Run Git LFS work on a worker thread. These tasks download files and wait
    /// on child processes, which would freeze the window if run in `update()`.
    fn start_lfs_job(
        &mut self,
        ctx: &egui::Context,
        label: &'static str,
        refresh: bool,
        work: impl FnOnce() -> Option<Result<String, RepoError>> + Send + 'static,
    ) {
        if self.lfs_job.is_some() {
            return;
        }
        let (tx, rx) = mpsc::channel();
        let ctx = ctx.clone();
        std::thread::spawn(move || {
            let _ = tx.send(work().map(|r| r.map_err(|e| e.to_string())));
            // egui sleeps when idle; wake it so the result is picked up.
            ctx.request_repaint();
        });
        self.lfs_job = Some(LfsJob { label, refresh, rx });
    }

    /// Apply a finished Git LFS job, if any (non-blocking).
    fn poll_lfs_job(&mut self) {
        let Some(job) = self.lfs_job.as_ref() else {
            return;
        };
        let refresh = job.refresh;
        let result = match job.rx.try_recv() {
            Err(TryRecvError::Empty) => return,
            Ok(result) => result,
            Err(TryRecvError::Disconnected) => {
                Some(Err("Git LFS task stopped unexpectedly".into()))
            }
        };
        self.lfs_job = None;
        match result {
            Some(Ok(msg)) => {
                self.set_status(msg);
                if refresh {
                    self.refresh_after_worktree_change();
                }
            }
            Some(Err(e)) => self.set_error(e),
            None => {}
        }
    }

    /// Run a network git op (push/pull/fetch) on a worker thread so the UI
    /// does not freeze on Windows during the network round-trip.
    fn start_git_net_job(
        &mut self,
        ctx: &egui::Context,
        label: impl Into<String>,
        refresh: bool,
        work: impl FnOnce() -> Result<String, String> + Send + 'static,
    ) {
        if self.git_net_job.is_some() {
            self.set_error("Another network git operation is already running.");
            return;
        }
        // Also avoid overlapping with an LFS job that mutates the worktree.
        if self.lfs_job.is_some() {
            self.set_error("Wait for the Git LFS task to finish first.");
            return;
        }
        let (tx, rx) = mpsc::channel();
        let ctx = ctx.clone();
        let label = label.into();
        std::thread::spawn(move || {
            let _ = tx.send(work());
            ctx.request_repaint();
        });
        self.git_net_job = Some(GitNetJob { label, refresh, rx });
        self.status_msg = format!("{}…", self.git_net_job.as_ref().unwrap().label);
    }

    fn poll_git_net_job(&mut self) {
        let Some(job) = self.git_net_job.as_ref() else {
            return;
        };
        let refresh = job.refresh;
        let result = match job.rx.try_recv() {
            Err(TryRecvError::Empty) => return,
            Ok(result) => result,
            Err(TryRecvError::Disconnected) => Err("Network git task stopped unexpectedly".into()),
        };
        self.git_net_job = None;
        match result {
            Ok(msg) => {
                self.set_status(msg);
                if refresh {
                    self.refresh_after_worktree_change();
                    self.refresh_remotes();
                    self.refresh_log();
                }
            }
            Err(e) => self.set_error(e),
        }
    }

    fn poll_watched_run(&mut self, ctx: &egui::Context) {
        // Apply any finished background poll first (non-blocking).
        if let Some(rx) = self.bg_rx.as_ref() {
            match rx.try_recv() {
                Ok(BgEvent::WorkflowPoll { run_id, run, jobs }) => {
                    self.bg_watch_busy = false;
                    if self.watched_run_id != Some(run_id) {
                        // User stopped watching or switched runs.
                    } else {
                        match run {
                            Ok(run) => {
                                let done = run.status.as_deref() == Some("completed");
                                let conclusion = run.conclusion.clone().unwrap_or_default();
                                self.watched_run = Some(run);
                                if done {
                                    self.set_status(format!(
                                        "Workflow run {run_id} completed ({conclusion})."
                                    ));
                                    // Stop further polling — keeps UI idle.
                                    self.watch_last_poll = Some(Instant::now());
                                }
                            }
                            Err(e) => self.set_error(format!("watch: {e}")),
                        }
                        match jobs {
                            Ok(j) => self.watched_jobs = j,
                            Err(e) => self.app_log_push(format!("jobs: {e}")),
                        }
                    }
                }
                Err(TryRecvError::Empty) => {}
                Err(TryRecvError::Disconnected) => {
                    self.bg_rx = None;
                    self.bg_watch_busy = false;
                }
            }
        }

        let Some(run_id) = self.watched_run_id else {
            return;
        };

        // Do not hammer the API after completion.
        if self.watched_run.as_ref().and_then(|r| r.status.as_deref()) == Some("completed") {
            return;
        }

        if self.bg_watch_busy {
            // Still waiting on the worker — schedule a light wake-up.
            ctx.request_repaint_after(Duration::from_millis(250));
            return;
        }

        let should = match self.watch_last_poll {
            None => true,
            Some(t) => t.elapsed() >= Duration::from_secs(3),
        };
        if !should {
            ctx.request_repaint_after(Duration::from_secs(1));
            return;
        }

        let (Some(o), Some(n), Some(client)) = (
            self.gh_owner.clone(),
            self.gh_name.clone(),
            self.github_client(),
        ) else {
            return;
        };

        let (tx, rx) = mpsc::channel();
        self.bg_rx = Some(rx);
        self.bg_watch_busy = true;
        self.watch_last_poll = Some(Instant::now());

        std::thread::spawn(move || {
            let run = client
                .get_workflow_run(&o, &n, run_id)
                .map_err(|e| e.to_string());
            let jobs = client
                .list_workflow_jobs(&o, &n, run_id)
                .map_err(|e| e.to_string());
            let _ = tx.send(BgEvent::WorkflowPoll { run_id, run, jobs });
        });
        // Wake UI soon to pick up the result.
        ctx.request_repaint_after(Duration::from_millis(300));
    }

    fn load_workflow_inputs_for_selected(&mut self) {
        let (Some(o), Some(n), Some(client)) = (
            self.gh_owner.clone(),
            self.gh_name.clone(),
            self.github_client(),
        ) else {
            return;
        };
        let Some(wid) = self.workflow_selected else {
            return;
        };
        let Some(wf) = self.workflows.iter().find(|w| w.id == wid).cloned() else {
            return;
        };
        let r#ref = if self.workflow_ref.trim().is_empty() {
            "main"
        } else {
            self.workflow_ref.trim()
        };
        match client.get_workflow_yaml(&o, &n, &wf.path, r#ref) {
            Ok(yaml) => {
                let keys = parse_workflow_dispatch_inputs(&yaml);
                if keys.is_empty() {
                    // keep any manual rows; ensure at least one blank pair for version etc.
                    if self.workflow_inputs.is_empty() {
                        self.workflow_inputs.push(("version".into(), String::new()));
                    }
                    self.app_log_push(
                        "No workflow_dispatch inputs found in YAML; showing manual fields.",
                    );
                } else {
                    self.workflow_inputs = keys
                        .into_iter()
                        .map(|k| {
                            let existing = self
                                .workflow_inputs
                                .iter()
                                .find(|(ek, _)| ek == &k)
                                .map(|(_, v)| v.clone())
                                .unwrap_or_default();
                            (k, existing)
                        })
                        .collect();
                    self.app_log_push(format!(
                        "Loaded {} workflow input field(s).",
                        self.workflow_inputs.len()
                    ));
                }
            }
            Err(e) => {
                self.app_log_push(format!("Could not load workflow YAML: {e}"));
                if self.workflow_inputs.is_empty() {
                    self.workflow_inputs.push(("version".into(), String::new()));
                }
            }
        }
    }

    fn load_releases(&mut self) {
        let (Some(o), Some(n), Some(client)) = (
            self.gh_owner.clone(),
            self.gh_name.clone(),
            self.github_client(),
        ) else {
            self.error_msg = "GitHub remote or login required.".into();
            return;
        };
        match client.list_releases(&o, &n, self.hosted_page) {
            Ok(v) => {
                self.releases = v;
                self.status_msg = format!("Loaded {} release(s).", self.releases.len());
            }
            Err(e) => self.error_msg = e.to_string(),
        }
    }

    fn repo_root(&self) -> Option<PathBuf> {
        self.repo.as_ref().map(|r| r.path.clone())
    }

    fn file_open_editor(&mut self, path: PathBuf) {
        match fs::read_to_string(&path) {
            Ok(s) => {
                self.file_edit_path = Some(path);
                self.file_edit_buf = s;
                self.file_edit_dirty = false;
                self.app_log_push("Opened file in editor");
            }
            Err(e) => {
                // try binary-ish as lossy
                match fs::read(&path) {
                    Ok(bytes) => {
                        self.file_edit_path = Some(path);
                        self.file_edit_buf = String::from_utf8_lossy(&bytes).into_owned();
                        self.file_edit_dirty = false;
                    }
                    Err(e2) => self.set_error(format!("Cannot open file: {e} / {e2}")),
                }
            }
        }
    }

    fn file_save_editor(&mut self) {
        let Some(path) = self.file_edit_path.clone() else {
            self.set_error("No file open in editor.");
            return;
        };
        match fs::write(&path, self.file_edit_buf.as_bytes()) {
            Ok(()) => {
                self.file_edit_dirty = false;
                self.set_status(format!("Saved {}", path.display()));
                self.refresh_after_worktree_change();
                self.fm_load_preview(&path);
            }
            Err(e) => self.set_error(e.to_string()),
        }
    }

    fn file_create_new(&mut self) {
        let Some(dir) = self.fm_abs() else {
            return;
        };
        if let Some(path) = rfd::FileDialog::new()
            .set_title("Create new file")
            .set_directory(&dir)
            .save_file()
        {
            if let Err(e) = fs::write(&path, b"") {
                self.set_error(e.to_string());
                return;
            }
            self.refresh_fm();
            self.file_open_editor(path);
        }
    }

    fn wiki_clone_or_open(&mut self) {
        let (Some(o), Some(n)) = (self.gh_owner.clone(), self.gh_name.clone()) else {
            self.set_error("No GitHub remote for wiki.");
            return;
        };
        let dest = Prefs::config_dir().join("wikis").join(format!("{o}_{n}"));
        let token = self.token_opt().map(|s| s.to_string());
        if dest.join(".git").exists() {
            // pull latest
            match OpenRepo::open(&dest) {
                Ok(repo) => {
                    let _ = RemoteService::pull(&repo, "origin", token.as_deref());
                    self.wiki_dir = Some(dest);
                    self.wiki_scan_pages();
                    self.set_status("Wiki updated (pull).");
                }
                Err(e) => self.set_error(e.to_string()),
            }
            return;
        }
        let url = format!("https://github.com/{o}/{n}.wiki.git");
        match CloneService::clone(&url, &dest, token.as_deref()) {
            Ok(()) => {
                self.wiki_dir = Some(dest);
                self.wiki_scan_pages();
                self.set_status("Wiki cloned.");
            }
            Err(e) => self.set_error(format!(
                "Wiki clone failed (repo may have no wiki yet): {e}"
            )),
        }
    }

    fn wiki_scan_pages(&mut self) {
        self.wiki_pages.clear();
        let Some(dir) = self.wiki_dir.clone() else {
            return;
        };
        if let Ok(rd) = fs::read_dir(&dir) {
            for ent in rd.flatten() {
                let p = ent.path();
                if p.extension().and_then(|e| e.to_str()) == Some("md") {
                    if let Some(name) = p.file_name().and_then(|s| s.to_str()) {
                        self.wiki_pages.push(name.to_string());
                    }
                }
            }
        }
        self.wiki_pages.sort();
    }

    fn wiki_open_page(&mut self, name: &str) {
        let Some(dir) = self.wiki_dir.clone() else {
            return;
        };
        let path = dir.join(name);
        match fs::read_to_string(&path) {
            Ok(s) => {
                self.wiki_current = Some(name.to_string());
                self.wiki_buf = s;
                self.wiki_dirty = false;
            }
            Err(e) => self.set_error(e.to_string()),
        }
    }

    fn wiki_save_page(&mut self, ctx: &egui::Context) {
        let (Some(dir), Some(name)) = (self.wiki_dir.clone(), self.wiki_current.clone()) else {
            self.set_error("No wiki page open.");
            return;
        };
        let path = dir.join(&name);
        if let Err(e) = fs::write(&path, self.wiki_buf.as_bytes()) {
            self.set_error(e.to_string());
            return;
        }
        self.wiki_dirty = false;
        // stage + commit in wiki repo (local, fast); push on a worker thread.
        match OpenRepo::open(&dir) {
            Ok(repo) => {
                let _ = CommitService::stage_paths(&repo, &[name.as_str()]);
                let (pref_name, pref_email) = self.prefs.git_identity();
                let name_o = pref_name
                    .map(|s| s.to_string())
                    .or_else(|| self.prefs.github_username.clone());
                let email_o = pref_email.map(|s| s.to_string()).or_else(|| {
                    self.prefs
                        .github_username
                        .as_ref()
                        .map(|u| format!("{u}@users.noreply.github.com"))
                });
                match CommitService::commit(
                    &repo,
                    &format!("Update wiki page {name}"),
                    name_o.as_deref(),
                    email_o.as_deref(),
                ) {
                    Ok(id) => {
                        let token = self.token_opt().map(|s| s.to_string());
                        self.start_git_net_job(
                            ctx,
                            format!("Pushing wiki ({id})"),
                            false,
                            move || {
                                RemoteService::push(&repo, "origin", token.as_deref())
                                    .map_err(|e| e.to_string())?;
                                Ok(format!("Wiki page saved, committed {id}, pushed."))
                            },
                        );
                    }
                    Err(e) => self.set_status(format!("Wiki file saved; commit failed: {e}")),
                }
            }
            Err(e) => self.set_error(e.to_string()),
        }
        self.wiki_scan_pages();
    }

    fn wiki_create_page(&mut self) {
        let name = self.wiki_new_name.trim().to_string();
        if name.is_empty() {
            self.set_error("Page name required.");
            return;
        }
        let filename = if name.ends_with(".md") {
            name
        } else {
            format!("{name}.md")
        };
        let Some(dir) = self.wiki_dir.clone() else {
            self.set_error("Clone the wiki first.");
            return;
        };
        let path = dir.join(&filename);
        if path.exists() {
            self.wiki_open_page(&filename);
            return;
        }
        let stub = format!(
            "# {}\n\n",
            filename.trim_end_matches(".md").replace('-', " ")
        );
        if let Err(e) = fs::write(&path, stub.as_bytes()) {
            self.set_error(e.to_string());
            return;
        }
        self.wiki_new_name.clear();
        self.wiki_scan_pages();
        self.wiki_open_page(&filename);
        self.wiki_dirty = true;
    }

    fn fm_abs(&self) -> Option<PathBuf> {
        let root = self.repo_root()?;
        Some(root.join(&self.fm_rel))
    }

    fn refresh_fm(&mut self) {
        self.fm_entries.clear();
        let Some(abs) = self.fm_abs() else {
            return;
        };
        let Ok(rd) = fs::read_dir(&abs) else {
            self.error_msg = format!("Cannot read {}", abs.display());
            return;
        };
        let mut entries = Vec::new();
        for ent in rd.flatten() {
            let path = ent.path();
            let name = ent.file_name().to_string_lossy().into_owned();
            // Skip .git at repo root for safety display (still navigable via path if needed)
            if self.fm_rel.as_os_str().is_empty() && name == ".git" {
                continue;
            }
            let meta = ent.metadata().ok();
            let is_dir = meta.as_ref().map(|m| m.is_dir()).unwrap_or(false);
            let size = meta.map(|m| m.len()).unwrap_or(0);
            entries.push(FmEntry {
                name,
                path,
                is_dir,
                size,
            });
        }
        entries.sort_by(|a, b| match (a.is_dir, b.is_dir) {
            (true, false) => std::cmp::Ordering::Less,
            (false, true) => std::cmp::Ordering::Greater,
            _ => a.name.to_lowercase().cmp(&b.name.to_lowercase()),
        });
        self.fm_entries = entries;
    }

    fn fm_enter_dir(&mut self, name: &str) {
        self.fm_rel = self.fm_rel.join(name);
        self.fm_selected.clear();
        self.fm_preview.clear();
        self.refresh_fm();
    }

    fn fm_go_up(&mut self) {
        if self.fm_rel.pop() {
            self.fm_selected.clear();
            self.fm_preview.clear();
            self.refresh_fm();
        }
    }

    fn fm_toggle_select(&mut self, path: PathBuf) {
        if self.fm_selected.contains(&path) {
            self.fm_selected.remove(&path);
        } else {
            self.fm_selected.insert(path.clone());
        }
        // Preview last selected single file
        self.fm_preview.clear();
        if self.fm_selected.len() == 1 {
            if let Some(p) = self.fm_selected.iter().next().cloned() {
                self.fm_load_preview(&p);
            }
        } else if self.fm_selected.len() > 1 {
            self.fm_preview = format!("({} items selected)", self.fm_selected.len());
        }
    }

    fn fm_load_preview(&mut self, path: &Path) {
        self.fm_preview.clear();
        if !path.is_file() {
            return;
        }
        match fs::read(path) {
            Ok(bytes) => {
                if bytes.len() > 256 * 1024 {
                    self.fm_preview = format!("(file too large to preview: {} bytes)", bytes.len());
                } else if bytes
                    .iter()
                    .any(|&b| b == 0 || (b < 9 && b != b'\t' && b != b'\n' && b != b'\r'))
                {
                    self.fm_preview = format!("(binary file, {} bytes)", bytes.len());
                } else {
                    self.fm_preview = String::from_utf8_lossy(&bytes).into_owned();
                }
            }
            Err(e) => self.fm_preview = format!("(read error: {e})"),
        }
    }

    /// Overwrite each selected path. For multiple selections, pick a source
    /// directory and match files by name, or pick one file if a single file is selected.
    fn fm_overwrite_from_local(&mut self) {
        if self.fm_selected.is_empty() {
            self.error_msg = "Select one or more files/folders in the repo first.".into();
            return;
        }
        let targets: Vec<PathBuf> = self.fm_selected.iter().cloned().collect();
        let only_files = targets.iter().all(|p| p.is_file());
        let only_dirs = targets.iter().all(|p| p.is_dir());

        if targets.len() == 1 {
            let target = &targets[0];
            if target.is_dir() {
                if let Some(src) = rfd::FileDialog::new()
                    .set_title("Choose local folder to copy over the selected folder")
                    .pick_folder()
                {
                    match copy_dir_recursive(&src, target) {
                        Ok(()) => {
                            self.status_msg = format!(
                                "Overwrote folder {} with {}",
                                target.display(),
                                src.display()
                            );
                            self.error_msg.clear();
                            self.refresh_fm();
                            self.refresh_after_worktree_change();
                        }
                        Err(e) => self.error_msg = e,
                    }
                }
            } else if let Some(src) = rfd::FileDialog::new()
                .set_title("Choose local file to overwrite the selected file")
                .pick_file()
            {
                match fs::copy(&src, target) {
                    Ok(_) => {
                        self.status_msg =
                            format!("Overwrote {} with {}", target.display(), src.display());
                        self.error_msg.clear();
                        self.fm_load_preview(target);
                        self.refresh_after_worktree_change();
                    }
                    Err(e) => self.error_msg = e.to_string(),
                }
            }
            return;
        }

        // Multi-select: pick a local directory; overwrite each selected item by basename.
        if let Some(src_root) = rfd::FileDialog::new()
            .set_title("Choose local folder — matching names overwrite selected items")
            .pick_folder()
        {
            let mut ok = 0usize;
            let mut errors = Vec::new();
            for target in &targets {
                let name = target
                    .file_name()
                    .map(|s| s.to_os_string())
                    .unwrap_or_default();
                let src = src_root.join(&name);
                if !src.exists() {
                    errors.push(format!("missing source: {}", src.display()));
                    continue;
                }
                if target.is_dir() || src.is_dir() {
                    if let Err(e) = copy_dir_recursive(&src, target) {
                        errors.push(format!("{}: {e}", target.display()));
                    } else {
                        ok += 1;
                    }
                } else {
                    match fs::copy(&src, target) {
                        Ok(_) => ok += 1,
                        Err(e) => errors.push(format!("{}: {e}", target.display())),
                    }
                }
            }
            self.status_msg = format!("Overwrote {ok} of {} selected item(s).", targets.len());
            if errors.is_empty() {
                self.error_msg.clear();
            } else {
                self.error_msg = errors.join("; ");
            }
            self.refresh_fm();
            self.refresh_after_worktree_change();
            let _ = (only_files, only_dirs);
        }
    }

    fn fm_import_file(&mut self) {
        let Some(dest_dir) = self.fm_abs() else {
            return;
        };
        if let Some(src) = rfd::FileDialog::new()
            .set_title("Import local file into this folder")
            .pick_file()
        {
            let name = src
                .file_name()
                .map(|s| s.to_os_string())
                .unwrap_or_else(|| "imported".into());
            let dest = dest_dir.join(name);
            match fs::copy(&src, &dest) {
                Ok(_) => {
                    self.status_msg = format!("Imported {}", dest.display());
                    self.error_msg.clear();
                    self.refresh_fm();
                    self.refresh_after_worktree_change();
                }
                Err(e) => self.error_msg = e.to_string(),
            }
        }
    }

    fn fm_import_folder(&mut self) {
        let Some(dest_dir) = self.fm_abs() else {
            return;
        };
        if let Some(src) = rfd::FileDialog::new()
            .set_title("Import local folder into this folder")
            .pick_folder()
        {
            let name = src
                .file_name()
                .map(|s| s.to_os_string())
                .unwrap_or_else(|| "imported".into());
            let dest = dest_dir.join(name);
            match copy_dir_recursive(&src, &dest) {
                Ok(()) => {
                    self.status_msg = format!("Imported folder {}", dest.display());
                    self.error_msg.clear();
                    self.refresh_fm();
                    self.refresh_after_worktree_change();
                }
                Err(e) => self.error_msg = e,
            }
        }
    }

    fn fm_delete_selected(&mut self) {
        if self.fm_selected.is_empty() {
            self.error_msg = "Nothing selected.".into();
            return;
        }
        let Some(root) = self.repo_root() else {
            return;
        };
        let targets: Vec<PathBuf> = self.fm_selected.iter().cloned().collect();
        let mut ok = 0usize;
        for target in targets {
            if !target.starts_with(&root) {
                self.error_msg = "Refusing to delete outside repository.".into();
                continue;
            }
            let result = if target.is_dir() {
                fs::remove_dir_all(&target)
            } else {
                fs::remove_file(&target)
            };
            match result {
                Ok(()) => ok += 1,
                Err(e) => self.error_msg = e.to_string(),
            }
        }
        self.status_msg = format!("Deleted {ok} item(s).");
        self.fm_selected.clear();
        self.fm_preview.clear();
        self.refresh_fm();
        self.refresh_after_worktree_change();
    }
}

/// Flatten command output for the top bar, which has one row per message.
/// egui shows the elided text on hover, and the App log keeps the line breaks.
fn one_line(msg: &str) -> String {
    let lines: Vec<&str> = msg
        .lines()
        .map(str::trim)
        .filter(|l| !l.is_empty())
        .collect();
    lines.join(" · ")
}

/// Label of the silent availability probe.
const LFS_CHECKING: &str = "Checking for Git LFS…";

/// Use `fallback` when a command succeeded without printing anything.
fn or_default(output: String, fallback: impl FnOnce() -> String) -> String {
    if output.is_empty() {
        fallback()
    } else {
        output
    }
}

fn repo_name_from_url(url: &str) -> Option<String> {
    let u = url.trim().trim_end_matches('/');
    let u = u.strip_suffix(".git").unwrap_or(u);
    let name = u.rsplit(['/', ':']).next()?.trim();
    if name.is_empty() || name.contains('@') {
        None
    } else {
        Some(name.to_string())
    }
}

fn copy_dir_recursive(src: &Path, dest: &Path) -> Result<(), String> {
    if !src.is_dir() {
        return Err(format!("source is not a directory: {}", src.display()));
    }
    fs::create_dir_all(dest).map_err(|e| e.to_string())?;
    for entry in fs::read_dir(src).map_err(|e| e.to_string())? {
        let entry = entry.map_err(|e| e.to_string())?;
        let from = entry.path();
        let to = dest.join(entry.file_name());
        if from.is_dir() {
            copy_dir_recursive(&from, &to)?;
        } else {
            if let Some(parent) = to.parent() {
                fs::create_dir_all(parent).map_err(|e| e.to_string())?;
            }
            fs::copy(&from, &to).map_err(|e| e.to_string())?;
        }
    }
    Ok(())
}

impl QuickGitApp {
    fn apply_modern_theme(ctx: &egui::Context, dark: bool) {
        let mut visuals = if dark {
            egui::Visuals::dark()
        } else {
            egui::Visuals::light()
        };

        // Accent (teal) used for selection / focus
        let accent = if dark {
            egui::Color32::from_rgb(61, 214, 140)
        } else {
            egui::Color32::from_rgb(15, 140, 90)
        };
        let accent_soft = if dark {
            egui::Color32::from_rgba_unmultiplied(61, 214, 140, 40)
        } else {
            egui::Color32::from_rgba_unmultiplied(15, 140, 90, 28)
        };

        if dark {
            let bg = egui::Color32::from_rgb(15, 17, 21);
            let panel = egui::Color32::from_rgb(22, 25, 31);
            let card = egui::Color32::from_rgb(28, 32, 40);
            let border = egui::Color32::from_rgb(45, 52, 64);
            let text = egui::Color32::from_rgb(230, 234, 240);
            let muted = egui::Color32::from_rgb(140, 150, 165);

            visuals.window_fill = bg;
            visuals.panel_fill = panel;
            visuals.faint_bg_color = card;
            visuals.extreme_bg_color = egui::Color32::from_rgb(12, 13, 16);
            visuals.override_text_color = Some(text);
            visuals.hyperlink_color = accent;
            visuals.selection.bg_fill = accent_soft;
            visuals.selection.stroke = egui::Stroke::new(1.0_f32, accent);
            visuals.widgets.noninteractive.bg_fill = panel;
            visuals.widgets.noninteractive.weak_bg_fill = card;
            visuals.widgets.noninteractive.bg_stroke = egui::Stroke::new(1.0_f32, border);
            visuals.widgets.noninteractive.fg_stroke = egui::Stroke::new(1.0_f32, muted);
            visuals.widgets.noninteractive.rounding = egui::Rounding::same(8.0_f32);

            visuals.widgets.inactive.bg_fill = card;
            visuals.widgets.inactive.weak_bg_fill = card;
            visuals.widgets.inactive.bg_stroke = egui::Stroke::new(1.0_f32, border);
            visuals.widgets.inactive.fg_stroke = egui::Stroke::new(1.0_f32, text);
            visuals.widgets.inactive.rounding = egui::Rounding::same(8.0_f32);

            visuals.widgets.hovered.bg_fill = egui::Color32::from_rgb(36, 42, 54);
            visuals.widgets.hovered.weak_bg_fill = egui::Color32::from_rgb(36, 42, 54);
            visuals.widgets.hovered.bg_stroke = egui::Stroke::new(1.0_f32, accent);
            visuals.widgets.hovered.fg_stroke = egui::Stroke::new(1.0_f32, text);
            visuals.widgets.hovered.rounding = egui::Rounding::same(8.0_f32);

            visuals.widgets.active.bg_fill = egui::Color32::from_rgb(45, 55, 70);
            visuals.widgets.active.weak_bg_fill = egui::Color32::from_rgb(45, 55, 70);
            visuals.widgets.active.bg_stroke = egui::Stroke::new(1.5_f32, accent);
            visuals.widgets.active.fg_stroke = egui::Stroke::new(1.0_f32, text);
            visuals.widgets.active.rounding = egui::Rounding::same(8.0_f32);

            visuals.widgets.open.bg_fill = card;
            visuals.widgets.open.bg_stroke = egui::Stroke::new(1.0_f32, accent);
            visuals.widgets.open.rounding = egui::Rounding::same(8.0_f32);

            visuals.window_rounding = egui::Rounding::same(12.0_f32);
            visuals.menu_rounding = egui::Rounding::same(10.0_f32);
            visuals.popup_shadow = egui::epaint::Shadow {
                offset: egui::vec2(0.0_f32, 6.0_f32),
                blur: 18.0_f32,
                spread: 0.0_f32,
                color: egui::Color32::from_black_alpha(90),
            };
            visuals.window_shadow = egui::epaint::Shadow {
                offset: egui::vec2(0.0_f32, 8.0_f32),
                blur: 24.0_f32,
                spread: 0.0_f32,
                color: egui::Color32::from_black_alpha(100),
            };
        } else {
            let bg = egui::Color32::from_rgb(246, 248, 250);
            let panel = egui::Color32::from_rgb(255, 255, 255);
            let card = egui::Color32::from_rgb(240, 243, 247);
            let border = egui::Color32::from_rgb(220, 226, 234);
            let text = egui::Color32::from_rgb(30, 36, 48);
            let muted = egui::Color32::from_rgb(100, 110, 125);

            visuals.window_fill = bg;
            visuals.panel_fill = panel;
            visuals.faint_bg_color = card;
            visuals.extreme_bg_color = egui::Color32::from_rgb(232, 236, 242);
            visuals.override_text_color = Some(text);
            visuals.hyperlink_color = accent;
            visuals.selection.bg_fill = accent_soft;
            visuals.selection.stroke = egui::Stroke::new(1.0_f32, accent);
            visuals.widgets.noninteractive.bg_fill = panel;
            visuals.widgets.noninteractive.weak_bg_fill = card;
            visuals.widgets.noninteractive.bg_stroke = egui::Stroke::new(1.0_f32, border);
            visuals.widgets.noninteractive.fg_stroke = egui::Stroke::new(1.0_f32, muted);
            visuals.widgets.noninteractive.rounding = egui::Rounding::same(8.0_f32);

            visuals.widgets.inactive.bg_fill = card;
            visuals.widgets.inactive.weak_bg_fill = card;
            visuals.widgets.inactive.bg_stroke = egui::Stroke::new(1.0_f32, border);
            visuals.widgets.inactive.fg_stroke = egui::Stroke::new(1.0_f32, text);
            visuals.widgets.inactive.rounding = egui::Rounding::same(8.0_f32);

            visuals.widgets.hovered.bg_fill = egui::Color32::from_rgb(232, 238, 245);
            visuals.widgets.hovered.weak_bg_fill = egui::Color32::from_rgb(232, 238, 245);
            visuals.widgets.hovered.bg_stroke = egui::Stroke::new(1.0_f32, accent);
            visuals.widgets.hovered.fg_stroke = egui::Stroke::new(1.0_f32, text);
            visuals.widgets.hovered.rounding = egui::Rounding::same(8.0_f32);

            visuals.widgets.active.bg_fill = egui::Color32::from_rgb(220, 230, 240);
            visuals.widgets.active.bg_stroke = egui::Stroke::new(1.5_f32, accent);
            visuals.widgets.active.fg_stroke = egui::Stroke::new(1.0_f32, text);
            visuals.widgets.active.rounding = egui::Rounding::same(8.0_f32);

            visuals.widgets.open.bg_fill = card;
            visuals.widgets.open.bg_stroke = egui::Stroke::new(1.0_f32, accent);
            visuals.widgets.open.rounding = egui::Rounding::same(8.0_f32);

            visuals.window_rounding = egui::Rounding::same(12.0_f32);
            visuals.menu_rounding = egui::Rounding::same(10.0_f32);
            visuals.popup_shadow = egui::epaint::Shadow {
                offset: egui::vec2(0.0_f32, 4.0_f32),
                blur: 14.0_f32,
                spread: 0.0_f32,
                color: egui::Color32::from_black_alpha(40),
            };
            visuals.window_shadow = egui::epaint::Shadow {
                offset: egui::vec2(0.0_f32, 6.0_f32),
                blur: 20.0_f32,
                spread: 0.0_f32,
                color: egui::Color32::from_black_alpha(50),
            };
        }

        ctx.set_visuals(visuals);

        // Spacing only — do this once with the theme, not every frame.
        ctx.style_mut(|style| {
            style.spacing.item_spacing = egui::vec2(10.0_f32, 8.0_f32);
            style.spacing.button_padding = egui::vec2(12.0_f32, 6.0_f32);
            style.spacing.interact_size.y = 28.0;
            style.spacing.indent = 18.0;
        });
    }

    fn accent_color(dark: bool) -> egui::Color32 {
        if dark {
            egui::Color32::from_rgb(61, 214, 140)
        } else {
            egui::Color32::from_rgb(15, 140, 90)
        }
    }

    fn muted_color(dark: bool) -> egui::Color32 {
        if dark {
            egui::Color32::from_rgb(130, 142, 158)
        } else {
            egui::Color32::from_rgb(100, 112, 128)
        }
    }

    fn page_title(ui: &mut egui::Ui, title: &str, dark: bool) {
        ui.add_space(4.0);
        ui.label(
            egui::RichText::new(title)
                .size(22.0_f32)
                .strong()
                .color(if dark {
                    egui::Color32::from_rgb(240, 244, 250)
                } else {
                    egui::Color32::from_rgb(24, 30, 40)
                }),
        );
        ui.add_space(6.0);
        ui.separator();
        ui.add_space(8.0);
    }

    fn nav_item(ui: &mut egui::Ui, selected: bool, label: &str, dark: bool) -> egui::Response {
        let accent = Self::accent_color(dark);
        let full = ui.available_width();
        let (rect, response) = ui.allocate_exact_size(egui::vec2(full, 32.0), egui::Sense::click());

        let fill = if selected {
            if dark {
                egui::Color32::from_rgba_unmultiplied(61, 214, 140, 36)
            } else {
                egui::Color32::from_rgba_unmultiplied(15, 140, 90, 28)
            }
        } else if response.hovered() {
            if dark {
                egui::Color32::from_rgb(32, 36, 46)
            } else {
                egui::Color32::from_rgb(232, 238, 244)
            }
        } else {
            egui::Color32::TRANSPARENT
        };

        ui.painter().rect(
            rect,
            egui::Rounding::same(8.0_f32),
            fill,
            if selected {
                egui::Stroke::new(1.0_f32, accent.gamma_multiply(0.5_f32))
            } else {
                egui::Stroke::NONE
            },
        );

        // Accent bar on the left when selected
        if selected {
            let bar = egui::Rect::from_min_size(
                egui::pos2(rect.left() + 2.0, rect.top() + 6.0),
                egui::vec2(3.0, rect.height() - 12.0),
            );
            ui.painter()
                .rect_filled(bar, egui::Rounding::same(2.0_f32), accent);
        }

        let text_color = if selected {
            accent
        } else if dark {
            egui::Color32::from_rgb(200, 208, 220)
        } else {
            egui::Color32::from_rgb(40, 48, 60)
        };
        ui.painter().text(
            egui::pos2(rect.left() + 14.0, rect.center().y),
            egui::Align2::LEFT_CENTER,
            label,
            egui::FontId::proportional(14.0_f32),
            text_color,
        );

        response
    }

    fn section_label(ui: &mut egui::Ui, text: &str, dark: bool) {
        ui.add_space(6.0);
        ui.label(
            egui::RichText::new(text)
                .size(11.0_f32)
                .strong()
                .color(Self::muted_color(dark)),
        );
        ui.add_space(4.0);
    }
}

impl QuickGitApp {
    /// Chromebook-style browser chrome inspired by QuickGitNEXT's DesktopChromebookShell.
    /// The same Panel values and feature methods are shared with Rust Mode.
    fn ui_chromebook_toolbar(&mut self, ui: &mut egui::Ui, dark: bool, accent: egui::Color32) {
        ui.horizontal(|ui| {
            ui.spacing_mut().item_spacing.x = 6.0;
            ui.label(egui::RichText::new("QuickGit").strong().color(accent));

            // Browser-style repository tabs. Keep indices rather than references so tabs
            // can be activated or closed after the scroll area's immutable iteration ends.
            let tab_names: Vec<String> =
                self.open_tabs.iter().map(|tab| tab.name.clone()).collect();
            let active = self.active_tab;
            let mut activate = None;
            let mut close_idx = None;

            egui::ScrollArea::horizontal()
                .id_salt("chromebook_repo_tabs")
                .max_width((ui.available_width() - 210.0).max(100.0))
                .show(ui, |ui| {
                    ui.horizontal(|ui| {
                        for (index, name) in tab_names.iter().enumerate() {
                            let selected = active == Some(index);
                            let fill = if selected {
                                if dark {
                                    egui::Color32::from_rgba_unmultiplied(61, 214, 140, 38)
                                } else {
                                    egui::Color32::from_rgba_unmultiplied(15, 140, 90, 28)
                                }
                            } else if dark {
                                egui::Color32::from_rgb(28, 32, 40)
                            } else {
                                egui::Color32::from_rgb(255, 255, 255)
                            };

                            egui::Frame::none()
                                .fill(fill)
                                .rounding(egui::Rounding::same(7.0))
                                .inner_margin(egui::Margin::symmetric(8.0, 3.0))
                                .stroke(egui::Stroke::new(
                                    1.0_f32,
                                    if selected {
                                        accent.gamma_multiply(0.65)
                                    } else if dark {
                                        egui::Color32::from_rgb(45, 52, 64)
                                    } else {
                                        egui::Color32::from_rgb(220, 226, 234)
                                    },
                                ))
                                .show(ui, |ui| {
                                    ui.horizontal(|ui| {
                                        let title = egui::RichText::new(name).size(12.5);
                                        let title = if selected {
                                            title.strong().color(accent)
                                        } else {
                                            title
                                        };
                                        if ui
                                            .add(
                                                egui::Label::new(title).sense(egui::Sense::click()),
                                            )
                                            .clicked()
                                        {
                                            activate = Some(index);
                                        }
                                        if crate::ui::chrome_icons::chrome_icon_button(
                                            ui,
                                            crate::ui::chrome_icons::ChromeIcon::Close,
                                            18.0_f32,
                                            "Close repository tab",
                                            false,
                                            true,
                                            accent,
                                        )
                                        .clicked()
                                        {
                                            close_idx = Some(index);
                                        }
                                    });
                                });
                        }
                    });
                });

            if let Some(index) = activate {
                self.activate_tab(index);
            }
            if let Some(index) = close_idx {
                self.close_tab_at(index);
            }
            let has_repo = self.repo.is_some();

            ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                ui.spacing_mut().item_spacing.x = 6.0_f32;

                // 1. Rightmost: Chrome hamburger menu button.
                let menu_btn = ui.add(
                    egui::Button::new("")
                        .frame(false)
                        .min_size(egui::vec2(28.0_f32, 28.0_f32)),
                );
                let menu_rect = menu_btn.rect;
                if ui.is_rect_visible(menu_rect) {
                    let color = if menu_btn.hovered() || menu_btn.has_focus() {
                        accent
                    } else {
                        ui.visuals().text_color()
                    };
                    crate::ui::chrome_icons::paint_chrome_icon(
                        ui.painter(),
                        menu_rect.shrink(6.0_f32),
                        crate::ui::chrome_icons::ChromeIcon::Menu,
                        color,
                    );
                }
                let menu_resp = menu_btn.on_hover_text("Menu");
                let menu_id = ui.make_persistent_id("chromebook_menu_popup");
                if menu_resp.clicked() {
                    ui.memory_mut(|mem| mem.toggle_popup(menu_id));
                }
                if egui::Memory::with_lock(ui.ctx(), |mem| mem.is_popup_open(menu_id)) {
                    let menu_width = 188.0_f32;
                    let screen_rect = ui.ctx().screen_rect();
                    let right_x = menu_rect.right().min(screen_rect.right() - 8.0_f32);
                    let left_x = (right_x - menu_width).max(screen_rect.left() + 8.0_f32);
                    let popup_pos = egui::pos2(left_x, menu_rect.bottom() + 4.0_f32);
                    let area_resp = egui::Area::new(menu_id)
                        .order(egui::Order::Foreground)
                        .fixed_pos(popup_pos)
                        .constrain_to(screen_rect.shrink(4.0_f32))
                        .show(ui.ctx(), |ui| {
                            egui::Frame::popup(ui.style())
                                .inner_margin(egui::Margin::symmetric(8.0_f32, 6.0_f32))
                                .show(ui, |ui| {
                                    ui.set_min_width(menu_width - 16.0_f32);
                                    ui.with_layout(
                                        egui::Layout::top_down_justified(egui::Align::LEFT),
                                        |ui| {
                                            let in_repository = has_repo
                                                && matches!(
                                                    self.panel,
                                                    Panel::Status
                                                        | Panel::Branches
                                                        | Panel::History
                                                        | Panel::Remotes
                                                        | Panel::Files
                                                        | Panel::Issues
                                                        | Panel::Pulls
                                                        | Panel::Actions
                                                        | Panel::Releases
                                                        | Panel::Wiki
                                                );

                                            if in_repository {
                                                ui.label(
                                                    egui::RichText::new("REPOSITORY")
                                                        .small()
                                                        .strong(),
                                                );
                                                ui.separator();
                                                for (label, panel) in [
                                                    ("Changes", Panel::Status),
                                                    ("Files", Panel::Files),
                                                    ("Branches", Panel::Branches),
                                                    ("History", Panel::History),
                                                    ("Remotes", Panel::Remotes),
                                                    ("Issues", Panel::Issues),
                                                    ("Pull requests", Panel::Pulls),
                                                    ("Actions", Panel::Actions),
                                                    ("Releases", Panel::Releases),
                                                    ("Wiki", Panel::Wiki),
                                                ] {
                                                    let btn = ui.add(
                                                        egui::Button::selectable(
                                                            self.panel == panel,
                                                            egui::RichText::new(
                                                                label,
                                                            )
                                                            .nowrap(),
                                                        )
                                                        .wrap(false),
                                                    );
                                                    if btn.clicked() {
                                                        self.panel = panel;
                                                        self.ensure_panel_data(panel);
                                                        ui.memory_mut(|mem| mem.close_popup());
                                                    }
                                                }
                                            } else {
                                                ui.label(
                                                    egui::RichText::new("APP").small().strong(),
                                                );
                                                ui.separator();
                                                for (label, panel) in [
                                                    ("Repositories", Panel::Home),
                                                    ("Clone repository", Panel::Clone),
                                                    ("Browse GitHub", Panel::Browse),
                                                    ("Credentials", Panel::Credentials),
                                                    ("Profile", Panel::Profile),
                                                    ("Settings", Panel::Settings),
                                                    ("App log", Panel::AppLog),
                                                ] {
                                                    let btn = ui.add(
                                                        egui::Button::selectable(
                                                            self.panel == panel,
                                                            egui::RichText::new(
                                                                label,
                                                            )
                                                            .nowrap(),
                                                        )
                                                        .wrap(false),
                                                    );
                                                    if btn.clicked() {
                                                        self.panel = panel;
                                                        self.ensure_panel_data(panel);
                                                        ui.memory_mut(|mem| mem.close_popup());
                                                    }
                                                }
                                            }
                                        },
                                    );
                                });
                        });
                    if ui.input(|i| i.key_pressed(egui::Key::Escape)) {
                        ui.memory_mut(|mem| mem.close_popup());
                    }
                    if ui.input(|i| i.pointer.any_click())
                        && !area_resp
                            .response
                            .rect
                            .contains(ui.input(|i| i.pointer.interact_pos().unwrap_or_default()))
                        && !menu_resp.clicked()
                    {
                        ui.memory_mut(|mem| mem.close_popup());
                    }
                }

                // 2. Left of hamburger: Repositories (Home) button.
                if crate::ui::chrome_icons::chrome_icon_button(
                    ui,
                    crate::ui::chrome_icons::ChromeIcon::Home,
                    28.0_f32,
                    "Repositories",
                    self.panel == Panel::Home,
                    true,
                    accent,
                )
                .clicked()
                {
                    self.panel = Panel::Home;
                }

                // 3. Left of Repositories: Refresh button.
                if has_repo
                    && crate::ui::chrome_icons::chrome_icon_button(
                        ui,
                        crate::ui::chrome_icons::ChromeIcon::Refresh,
                        28.0_f32,
                        "Refresh repository",
                        false,
                        true,
                        accent,
                    )
                    .clicked()
                {
                    self.refresh_current_panel();
                }

                // 4. Left of Refresh: Signed-in account label.
                let auth_label = if self.prefs.is_github_logged_in() {
                    self.prefs.github_username.as_deref().unwrap_or("GitHub")
                } else {
                    "Not signed in"
                };
                ui.label(
                    egui::RichText::new(auth_label)
                        .size(11.5)
                        .color(Self::muted_color(dark))
                        .nowrap(),
                );

                // 5. Left of signed-in account: New repository tab (+) button.
                if crate::ui::chrome_icons::chrome_icon_button(
                    ui,
                    crate::ui::chrome_icons::ChromeIcon::Plus,
                    28.0_f32,
                    "Open repository in a new tab",
                    false,
                    true,
                    accent,
                )
                .clicked()
                {
                    self.open_folder_dialog();
                }
            });
        });
    }

    /// Refresh only the data used by the active panel, matching the Rust Mode toolbar.
    fn refresh_current_panel(&mut self) {
        self.invalidate_git_cache();
        match self.panel {
            Panel::Status => {
                self.refresh_status();
                self.refresh_diff();
                self.refresh_stash();
            }
            Panel::Branches => self.refresh_branches(),
            Panel::History => {
                self.refresh_log();
                self.refresh_diff();
            }
            Panel::Remotes => self.refresh_remotes(),
            Panel::Files => {
                self.refresh_fm();
                self.fm_loaded = true;
            }
            Panel::Issues => {
                self.issues_loaded = false;
                self.load_issues();
            }
            Panel::Pulls => {
                self.pulls_loaded = false;
                self.load_pulls();
            }
            Panel::Actions => {
                self.actions_loaded = false;
                self.load_actions();
            }
            Panel::Releases => {
                self.releases_loaded = false;
                self.load_releases();
                self.refresh_tags();
            }
            _ => self.refresh_status(),
        }
        self.set_status("Refreshed.");
    }
}

impl eframe::App for QuickGitApp {
    fn update(&mut self, ctx: &egui::Context, _frame: &mut eframe::Frame) {
        // Polled here so a job finishes even if the user has left the Status panel.
        self.poll_lfs_job();
        self.poll_git_net_job();
        // Keep painting while a network git op runs so the spinner stays live on Windows.
        if self.git_net_job.is_some() || self.lfs_job.is_some() {
            ctx.request_repaint_after(std::time::Duration::from_millis(100));
        }

        let dark = self.prefs.dark;
        if self.theme_applied_dark != Some(dark) {
            Self::apply_modern_theme(ctx, dark);
            self.theme_applied_dark = Some(dark);
        }
        let accent = Self::accent_color(dark);

        let has_repo = self.repo.is_some();
        // If repo was closed externally or panel requires repo, bounce home.
        if !has_repo
            && matches!(
                self.panel,
                Panel::Status
                    | Panel::Branches
                    | Panel::History
                    | Panel::Remotes
                    | Panel::Files
                    | Panel::Issues
                    | Panel::Pulls
                    | Panel::Actions
                    | Panel::Releases
                    | Panel::Wiki
            )
        {
            self.panel = Panel::Home;
        }

        egui::TopBottomPanel::top("top")
            // No fixed height: the bar grows to fit the message line(s) below the toolbar.
            .min_height(52.0_f32)
            .frame(
                egui::Frame::none()
                    .inner_margin(egui::Margin::symmetric(16.0_f32, 10.0_f32))
                    .fill(if dark {
                        egui::Color32::from_rgb(18, 20, 26)
                    } else {
                        egui::Color32::from_rgb(255, 255, 255)
                    })
                    .stroke(egui::Stroke::new(
                        1.0_f32,
                        if dark {
                            egui::Color32::from_rgb(40, 46, 56)
                        } else {
                            egui::Color32::from_rgb(226, 232, 240)
                        },
                    )),
            )
            .show(ctx, |ui| {
                if self.prefs.chromebook_mode {
                    self.ui_chromebook_toolbar(ui, dark, accent);
                } else {
                    ui.horizontal(|ui| {
                        ui.spacing_mut().item_spacing.x = 10.0;
                        // Brand mark
                        let (icon_rect, _) = ui.allocate_exact_size(
                            egui::vec2(28.0_f32, 28.0_f32),
                            egui::Sense::hover(),
                        );
                        ui.painter().rect_filled(
                            icon_rect,
                            egui::Rounding::same(8.0_f32),
                            accent.gamma_multiply(0.85_f32),
                        );
                        ui.painter().text(
                            icon_rect.center(),
                            egui::Align2::CENTER_CENTER,
                            "Q",
                            egui::FontId::proportional(15.0_f32),
                            egui::Color32::from_rgb(12, 16, 20),
                        );
                        ui.label(
                            egui::RichText::new("QuickGit")
                                .size(16.0_f32)
                                .strong()
                                .color(accent),
                        );
                        ui.add_space(6.0);
                        if ui
                            .add(egui::Button::new("Open…").min_size(egui::vec2(0.0_f32, 28.0_f32)))
                            .clicked()
                        {
                            self.open_folder_dialog();
                        }
                        if has_repo
                            && ui
                                .add(
                                    egui::Button::new("↻ Refresh")
                                        .min_size(egui::vec2(0.0_f32, 28.0_f32)),
                                )
                                .clicked()
                        {
                            self.refresh_current_panel();
                        }
                        if has_repo {
                            if let Some(repo) = &self.repo {
                                ui.add_space(8.0);
                                // Repo chip
                                egui::Frame::none()
                                    .fill(if dark {
                                        egui::Color32::from_rgb(32, 36, 46)
                                    } else {
                                        egui::Color32::from_rgb(236, 240, 246)
                                    })
                                    .rounding(egui::Rounding::same(16.0_f32))
                                    .inner_margin(egui::Margin::symmetric(12.0_f32, 4.0_f32))
                                    .show(ui, |ui| {
                                        ui.horizontal(|ui| {
                                            ui.label(
                                                egui::RichText::new(&repo.name)
                                                    .size(13.0_f32)
                                                    .strong(),
                                            );
                                            if let Some(st) = &self.status {
                                                ui.label(
                                                    egui::RichText::new(format!("· {}", st.branch))
                                                        .size(12.0_f32)
                                                        .color(Self::muted_color(dark)),
                                                );
                                            }
                                        });
                                    });
                            }
                            if ui
                                .add(
                                    egui::Button::new("Close")
                                        .min_size(egui::vec2(0.0_f32, 28.0_f32))
                                        .fill(egui::Color32::TRANSPARENT),
                                )
                                .clicked()
                            {
                                self.close_repo();
                            }
                        }
                        ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                            if self.prefs.is_github_logged_in() {
                                let label =
                                    self.prefs.github_username.as_deref().unwrap_or("GitHub");
                                egui::Frame::none()
                                    .fill(if dark {
                                        egui::Color32::from_rgba_unmultiplied(61, 214, 140, 28)
                                    } else {
                                        egui::Color32::from_rgba_unmultiplied(15, 140, 90, 22)
                                    })
                                    .rounding(egui::Rounding::same(16.0_f32))
                                    .inner_margin(egui::Margin::symmetric(10.0_f32, 4.0_f32))
                                    .show(ui, |ui| {
                                        ui.label(
                                            egui::RichText::new(format!("• {label}"))
                                                .size(12.5_f32)
                                                .color(accent),
                                        );
                                    });
                            } else {
                                ui.label(
                                    egui::RichText::new("○ Not signed in")
                                        .size(12.5_f32)
                                        .color(Self::muted_color(dark)),
                                );
                            }
                        });
                    });
                }
                if !self.status_msg.is_empty() {
                    ui.add(
                        egui::Label::new(
                            egui::RichText::new(one_line(&self.status_msg))
                                .size(12.0_f32)
                                .color(accent),
                        )
                        .truncate(),
                    );
                }
                if !self.error_msg.is_empty() {
                    ui.add(
                        egui::Label::new(
                            egui::RichText::new(one_line(&self.error_msg))
                                .size(12.0_f32)
                                .color(egui::Color32::from_rgb(240, 90, 90)),
                        )
                        .truncate(),
                    );
                }
            });

        // ---- Open-repo tabs (multi-repo) ----
        if !self.prefs.chromebook_mode && !self.open_tabs.is_empty() {
            egui::TopBottomPanel::top("repo_tabs")
                // Height follows the tab chips; a fixed 38px cut off their bottom edge.
                .frame(
                    egui::Frame::none()
                        .inner_margin(egui::Margin::symmetric(10.0_f32, 4.0_f32))
                        .fill(if dark {
                            egui::Color32::from_rgb(14, 16, 20)
                        } else {
                            egui::Color32::from_rgb(240, 243, 247)
                        })
                        .stroke(egui::Stroke::new(
                            1.0_f32,
                            if dark {
                                egui::Color32::from_rgb(36, 42, 52)
                            } else {
                                egui::Color32::from_rgb(226, 232, 240)
                            },
                        )),
                )
                .show(ctx, |ui| {
                    ui.horizontal(|ui| {
                        ui.spacing_mut().item_spacing.x = 6.0;
                        ui.label(
                            egui::RichText::new("Repos")
                                .size(11.0_f32)
                                .color(Self::muted_color(dark)),
                        );
                        let tab_names: Vec<String> =
                            self.open_tabs.iter().map(|t| t.name.clone()).collect();
                        let active = self.active_tab;
                        let mut activate = None;
                        let mut close_idx = None;
                        for (i, name) in tab_names.iter().enumerate() {
                            let selected = active == Some(i);
                            let fill = if selected {
                                if dark {
                                    egui::Color32::from_rgba_unmultiplied(61, 214, 140, 40)
                                } else {
                                    egui::Color32::from_rgba_unmultiplied(15, 140, 90, 30)
                                }
                            } else if dark {
                                egui::Color32::from_rgb(28, 32, 40)
                            } else {
                                egui::Color32::from_rgb(255, 255, 255)
                            };
                            egui::Frame::none()
                                .fill(fill)
                                .rounding(egui::Rounding::same(8.0_f32))
                                .inner_margin(egui::Margin::symmetric(10.0_f32, 4.0_f32))
                                .stroke(if selected {
                                    egui::Stroke::new(1.0_f32, accent.gamma_multiply(0.6_f32))
                                } else {
                                    egui::Stroke::new(
                                        1.0_f32,
                                        if dark {
                                            egui::Color32::from_rgb(45, 52, 64)
                                        } else {
                                            egui::Color32::from_rgb(220, 226, 234)
                                        },
                                    )
                                })
                                .show(ui, |ui| {
                                    ui.horizontal(|ui| {
                                        let label = egui::RichText::new(name).size(13.0_f32);
                                        let label = if selected {
                                            label.strong().color(accent)
                                        } else {
                                            label
                                        };
                                        if ui
                                            .add(
                                                egui::Label::new(label).sense(egui::Sense::click()),
                                            )
                                            .clicked()
                                        {
                                            activate = Some(i);
                                        }
                                        if ui
                                            .add(
                                                egui::Button::new(
                                                    egui::RichText::new("×").size(14.0_f32),
                                                )
                                                .frame(false)
                                                .min_size(egui::vec2(18.0_f32, 18.0_f32)),
                                            )
                                            .on_hover_text("Close tab")
                                            .clicked()
                                        {
                                            close_idx = Some(i);
                                        }
                                    });
                                });
                        }
                        if ui
                            .add(
                                egui::Button::new(egui::RichText::new("+ Open").size(12.5_f32))
                                    .min_size(egui::vec2(0.0_f32, 26.0_f32)),
                            )
                            .clicked()
                        {
                            self.open_folder_dialog();
                        }
                        if let Some(i) = activate {
                            self.activate_tab(i);
                        }
                        if let Some(i) = close_idx {
                            self.close_tab_at(i);
                        }
                    });
                });
        }

        if !self.prefs.chromebook_mode {
            egui::SidePanel::left("nav")
            .resizable(true)
            .default_width(200.0_f32)
            .min_width(160.0_f32)
            .frame(
                egui::Frame::none()
                    .inner_margin(egui::Margin::symmetric(12.0_f32, 12.0_f32))
                    .fill(if dark {
                        egui::Color32::from_rgb(16, 18, 23)
                    } else {
                        egui::Color32::from_rgb(248, 250, 252)
                    })
                    .stroke(egui::Stroke::new(
                        1.0_f32,
                        if dark {
                            egui::Color32::from_rgb(36, 42, 52)
                        } else {
                            egui::Color32::from_rgb(226, 232, 240)
                        },
                    )),
            )
            .show(ctx, |ui| {
                egui::ScrollArea::vertical()
                    .id_salt("nav_scroll")
                    .auto_shrink([false, false])
                    .show(ui, |ui| {
                        Self::section_label(ui, "WORKSPACE", dark);
                        for (label, panel) in [
                            ("Home", Panel::Home),
                            ("Clone", Panel::Clone),
                            ("Browse GitHub", Panel::Browse),
                            ("Credentials", Panel::Credentials),
                            ("Profile", Panel::Profile),
                            ("Settings", Panel::Settings),
                            ("App log", Panel::AppLog),
                        ] {
                            let selected = self.panel == panel;
                            if Self::nav_item(ui, selected, label, dark).clicked() {
                                self.panel = panel;
                                self.ensure_panel_data(panel);
                            }
                        }

                        if has_repo {
                            Self::section_label(ui, "REPOSITORY", dark);
                            for (label, panel) in [
                                ("Status", Panel::Status),
                                ("Branches", Panel::Branches),
                                ("History", Panel::History),
                                ("Remotes", Panel::Remotes),
                                ("Files", Panel::Files),
                                ("Issues", Panel::Issues),
                                ("Pull requests", Panel::Pulls),
                                ("Actions", Panel::Actions),
                                ("Releases", Panel::Releases),
                                ("Wiki", Panel::Wiki),
                            ] {
                                let selected = self.panel == panel;
                                if Self::nav_item(ui, selected, label, dark).clicked() {
                                    self.panel = panel;
                                    self.ensure_panel_data(panel);
                                }
                            }
                        } else {
                            ui.add_space(14.0);
                            egui::Frame::none()
                                .fill(if dark {
                                    egui::Color32::from_rgb(28, 32, 40)
                                } else {
                                    egui::Color32::from_rgb(236, 240, 246)
                                })
                                .rounding(egui::Rounding::same(10.0_f32))
                                .inner_margin(12.0_f32)
                                .show(ui, |ui| {
                                    ui.label(
                                        egui::RichText::new("No repo open")
                                            .size(12.5_f32)
                                            .strong(),
                                    );
                                    ui.label(
                                        egui::RichText::new(
                                            "Open a repository from Home to unlock Status, Branches, Files, and GitHub tools.",
                                        )
                                        .size(11.5_f32)
                                        .color(Self::muted_color(dark)),
                                    );
                                });
                        }
                    });
            });
        }

        if self.panel == Panel::Actions && self.watched_run_id.is_some() {
            self.poll_watched_run(ctx);
        }

        egui::CentralPanel::default()
            .frame(
                egui::Frame::none()
                    .fill(if dark {
                        egui::Color32::from_rgb(20, 22, 28)
                    } else {
                        egui::Color32::from_rgb(246, 248, 250)
                    })
                    .inner_margin(egui::Margin::symmetric(20.0_f32, 16.0_f32)),
            )
            .show(ctx, |ui| match self.panel {
                Panel::Home => self.ui_home(ui),
                Panel::Clone => self.ui_clone(ui),
                Panel::Browse => self.ui_browse(ui),
                Panel::Credentials => self.ui_credentials(ui),
                Panel::Profile => self.ui_profile(ui),
                Panel::Settings => self.ui_settings(ui),
                Panel::AppLog => self.ui_app_log(ui),
                Panel::Status => self.ui_status(ui),
                Panel::Branches => self.ui_branches(ui),
                Panel::History => self.ui_history(ui),
                Panel::Remotes => self.ui_remotes(ui),
                Panel::Files => self.ui_files(ui),
                Panel::Issues => self.ui_issues(ui),
                Panel::Pulls => self.ui_pulls(ui),
                Panel::Actions => self.ui_actions(ui),
                Panel::Releases => self.ui_releases(ui),
                Panel::Wiki => self.ui_wiki(ui),
            });
    }
}

impl QuickGitApp {
    fn ui_home(&mut self, ui: &mut egui::Ui) {
        Self::page_title(ui, "Home", self.prefs.dark);
        ui.label(
            "Open several repositories as tabs. The last one you open or select is active in the left sidebar.",
        );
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
                            let p = repo.path.clone();
                            self.prefs.remember_repo(&p.display().to_string());
                            self.try_open_path(p);
                            self.set_status(format!("Initialized {}", path.display()));
                        }
                        Err(e) => self.error_msg = e.to_string(),
                    }
                }
            }
            if ui.button("Clone…").clicked() {
                self.panel = Panel::Clone;
            }
            if ui.button("Browse GitHub…").clicked() {
                self.panel = Panel::Browse;
            }
            if ui.button("Credentials").clicked() {
                self.panel = Panel::Credentials;
            }
            if ui.button("Settings").clicked() {
                self.panel = Panel::Settings;
            }
        });

        if !self.open_tabs.is_empty() {
            ui.add_space(12.0);
            ui.heading("Open tabs");
            let tabs = self.open_tabs.clone();
            let active = self.active_tab;
            for (i, tab) in tabs.iter().enumerate() {
                ui.horizontal(|ui| {
                    let mark = if active == Some(i) { "•" } else { "○" };
                    ui.label(format!("{mark} {}", tab.name));
                    ui.label(
                        egui::RichText::new(tab.path.display().to_string())
                            .size(11.0_f32)
                            .color(Self::muted_color(self.prefs.dark)),
                    );
                    if ui.button("Focus").clicked() {
                        self.activate_tab(i);
                    }
                    if ui.button("Close").clicked() {
                        self.close_tab_at(i);
                    }
                });
            }
        }

        ui.add_space(12.0);
        ui.heading("Recent repositories");
        if self.prefs.recent_repos.is_empty() {
            ui.label("(none yet — open, init, or clone a repository)");
        } else {
            let recent = self.prefs.recent_repos.clone();
            egui::ScrollArea::vertical().show(ui, |ui| {
                for path in recent {
                    let exists = PathBuf::from(&path).exists();
                    let name = PathBuf::from(&path)
                        .file_name()
                        .map(|s| s.to_string_lossy().into_owned())
                        .unwrap_or_else(|| path.clone());
                    ui.group(|ui| {
                        ui.horizontal(|ui| {
                            ui.strong(&name);
                            if !exists {
                                ui.colored_label(egui::Color32::from_rgb(180, 120, 80), "missing");
                            }
                            ui.with_layout(
                                egui::Layout::right_to_left(egui::Align::Center),
                                |ui| {
                                    if ui
                                        .small_button("×")
                                        .on_hover_text("Remove from list")
                                        .clicked()
                                    {
                                        self.prefs.recent_repos.retain(|p| p != &path);
                                        let _ = self.prefs.save();
                                    }
                                    if ui.add_enabled(exists, egui::Button::new("Open")).clicked() {
                                        self.try_open_path(PathBuf::from(&path));
                                    }
                                },
                            );
                        });
                        ui.label(&path);
                    });
                    ui.add_space(4.0);
                }
            });
        }
    }

    fn ui_files(&mut self, ui: &mut egui::Ui) {
        Self::page_title(ui, "Files", self.prefs.dark);
        let Some(repo) = self.repo.clone() else {
            ui.label("Open a repository first.");
            return;
        };

        ui.horizontal(|ui| {
            if ui.button("↑ Up").clicked() {
                self.fm_go_up();
            }
            if ui.button("↻ Refresh").clicked() {
                self.refresh_fm();
                self.fm_loaded = true;
            }
            ui.separator();
            if ui.button("New file…").clicked() {
                self.file_create_new();
            }
            if ui.button("Import file…").clicked() {
                self.fm_import_file();
            }
            if ui.button("Import folder…").clicked() {
                self.fm_import_folder();
            }
            if ui
                .button("Overwrite selected…")
                .on_hover_text(
                    "One item: pick matching local file/folder. Multiple: pick a folder by basename.",
                )
                .clicked()
            {
                self.fm_overwrite_from_local();
            }
            if ui.button("Delete selected").clicked() {
                self.fm_delete_selected();
            }
            if ui.button("Select all").clicked() {
                self.fm_selected = self.fm_entries.iter().map(|e| e.path.clone()).collect();
            }
            if ui.button("Clear selection").clicked() {
                self.fm_selected.clear();
                self.fm_preview.clear();
            }
        });

        let cwd_display = if self.fm_rel.as_os_str().is_empty() {
            repo.path.display().to_string()
        } else {
            format!("{}/{}", repo.path.display(), self.fm_rel.display())
        };
        ui.label(format!(
            "📁 {cwd_display}  ·  {} selected",
            self.fm_selected.len()
        ));
        ui.separator();

        // 3 columns: list | preview | editor — index-based to avoid cloning every frame
        ui.columns(3, |cols| {
            cols[0].set_min_width(220.0);
            cols[0].label("Browser");
            egui::ScrollArea::vertical()
                .id_salt("fm_list")
                .show(&mut cols[0], |ui| {
                    if self.fm_entries.is_empty() {
                        ui.label("(empty folder)");
                    }
                    let mut toggle = None;
                    let mut enter = None;
                    let mut edit = None;
                    let rows: Vec<_> = self
                        .fm_entries
                        .iter()
                        .map(|e| (e.is_dir, e.name.clone(), e.path.clone()))
                        .collect();
                    for (is_dir, name, path) in rows {
                        let is_sel = self.fm_selected.contains(&path);
                        ui.horizontal(|ui| {
                            let mut checked = is_sel;
                            if ui.checkbox(&mut checked, "").changed() {
                                toggle = Some(path.clone());
                            }
                            let label = if is_dir {
                                format!("📁 {name}/")
                            } else {
                                format!("📄 {name}")
                            };
                            let resp = ui.selectable_label(is_sel, label);
                            if resp.clicked() {
                                toggle = Some(path.clone());
                            }
                            if is_dir
                                && (resp.double_clicked() || ui.small_button("Open").clicked())
                            {
                                enter = Some(name.clone());
                            }
                            if !is_dir && ui.small_button("Edit").clicked() {
                                edit = Some(path.clone());
                            }
                        });
                    }
                    if let Some(p) = toggle {
                        self.fm_toggle_select(p);
                    }
                    if let Some(name) = enter {
                        self.fm_enter_dir(&name);
                    }
                    if let Some(p) = edit {
                        self.file_open_editor(p);
                    }
                });

            cols[1].label("Preview");
            egui::ScrollArea::both()
                .id_salt("fm_preview")
                .show(&mut cols[1], |ui| {
                    if self.fm_selected.is_empty() {
                        ui.label("Select or Edit a file.");
                    } else {
                        for p in self.fm_selected.iter().take(12) {
                            ui.monospace(p.display().to_string());
                        }
                        ui.separator();
                        ui.monospace(&self.fm_preview);
                    }
                });

            cols[2].horizontal(|ui| {
                ui.label("Editor");
                if self.file_edit_dirty {
                    ui.colored_label(egui::Color32::from_rgb(220, 160, 80), "• unsaved");
                }
            });
            if let Some(path) = &self.file_edit_path {
                cols[2].label(path.display().to_string());
            } else {
                cols[2].label("No file open — click Edit on a file.");
            }
            cols[2].horizontal(|ui| {
                if ui
                    .add_enabled(self.file_edit_path.is_some(), egui::Button::new("Save"))
                    .clicked()
                {
                    self.file_save_editor();
                }
                if ui.button("Close editor").clicked() {
                    self.file_edit_path = None;
                    self.file_edit_buf.clear();
                    self.file_edit_dirty = false;
                }
            });
            egui::ScrollArea::both()
                .id_salt("fm_editor")
                .show(&mut cols[2], |ui| {
                    let resp = ui.add(
                        egui::TextEdit::multiline(&mut self.file_edit_buf)
                            .code_editor()
                            .desired_width(f32::INFINITY)
                            .desired_rows(28),
                    );
                    if resp.changed() {
                        self.file_edit_dirty = true;
                    }
                });
        });
    }

    fn ui_credentials(&mut self, ui: &mut egui::Ui) {
        Self::page_title(ui, "Credentials", self.prefs.dark);
        ui.label(
            "Sign in with your GitHub username and a Personal Access Token (PAT). \
             Create a token at GitHub → Settings → Developer settings → Personal access tokens.",
        );
        ui.label("Recommended scopes: repo (classic) or fine-grained repository access.");
        ui.add_space(12.0);

        ui.label("Username");
        ui.add(
            egui::TextEdit::singleline(&mut self.cred_username_input)
                .desired_width(320.0_f32)
                .hint_text("your-github-username"),
        );
        ui.add_space(6.0);
        ui.label("Personal Access Token");
        ui.add(
            egui::TextEdit::singleline(&mut self.cred_token_input)
                .password(true)
                .desired_width(400.0_f32)
                .hint_text("ghp_… or github_pat_…"),
        );
        ui.add_space(10.0);

        if self.prefs.is_github_logged_in() {
            ui.horizontal(|ui| {
                ui.colored_label(egui::Color32::from_rgb(100, 180, 100), "• Logged in");
                if let Some(u) = &self.prefs.github_username {
                    ui.strong(u);
                }
            });
            ui.add_space(6.0);
            ui.horizontal(|ui| {
                if ui.button("Update credentials").clicked() {
                    self.save_credentials_from_inputs();
                }
                if ui.button("Re-validate token").clicked() {
                    if let Some(client) = self.github_client() {
                        match client.whoami() {
                            Ok(user) => {
                                self.prefs.github_username = Some(user.login.clone());
                                self.cred_username_input = user.login.clone();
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
                if ui.button("Log out / clear").clicked() {
                    self.prefs.clear_github();
                    self.cred_username_input.clear();
                    self.cred_token_input.clear();
                    self.browse_repos.clear();
                    self.browse_orgs.clear();
                    self.status_msg = "GitHub credentials cleared.".into();
                }
            });
        } else if ui.button("Sign in").clicked() {
            self.save_credentials_from_inputs();
        }

        ui.add_space(16.0);
        ui.separator();
        ui.heading("Git identity");
        ui.label(
            "Name and email used for commits when local git config user.name / user.email are missing.",
        );
        ui.add_space(6.0);
        ui.label("Name");
        ui.add(
            egui::TextEdit::singleline(&mut self.cred_git_name_input)
                .desired_width(320.0_f32)
                .hint_text("Your Name"),
        );
        ui.add_space(4.0);
        ui.label("Email");
        ui.add(
            egui::TextEdit::singleline(&mut self.cred_git_email_input)
                .desired_width(320.0_f32)
                .hint_text("you@example.com"),
        );
        ui.add_space(8.0);
        ui.horizontal(|ui| {
            if ui.button("Save git identity").clicked() {
                self.save_git_identity_from_inputs();
            }
            if self.prefs.git_user_name.is_some() && self.prefs.git_user_email.is_some() {
                ui.colored_label(
                    egui::Color32::from_rgb(100, 180, 100),
                    format!(
                        "Saved: {} <{}>",
                        self.prefs.git_user_name.as_deref().unwrap_or(""),
                        self.prefs.git_user_email.as_deref().unwrap_or("")
                    ),
                );
            } else {
                ui.colored_label(
                    egui::Color32::from_rgb(200, 140, 80),
                    "Not saved yet — set both name and email, then Save.",
                );
            }
        });

        ui.add_space(16.0);
        ui.separator();
        ui.label(format!("Config file: {}", Prefs::path().display()));
        ui.colored_label(
            egui::Color32::from_rgb(180, 140, 80),
            "Username, token, and git identity are stored in prefs.json. Keep that directory private.",
        );
        if ui.link("Open token settings on GitHub").clicked() {
            let _ = open::that("https://github.com/settings/tokens");
        }
    }

    fn save_git_identity_from_inputs(&mut self) {
        let name = self.cred_git_name_input.trim().to_string();
        let email = self.cred_git_email_input.trim().to_string();
        if name.is_empty() || email.is_empty() {
            self.set_error("Git identity requires both name and email.");
            return;
        }
        self.prefs.git_user_name = Some(name.clone());
        self.prefs.git_user_email = Some(email.clone());
        match self.prefs.save() {
            Ok(()) => {
                self.set_status(format!("Git identity saved: {name} <{email}>"));
                self.app_log_push(format!("Saved git identity {name} <{email}>"));
            }
            Err(e) => self.set_error(format!("Could not save identity: {e}")),
        }
    }

    fn save_credentials_from_inputs(&mut self) {
        let username = self.cred_username_input.trim().to_string();
        let token = self.cred_token_input.trim().to_string();
        if token.is_empty() {
            self.error_msg = "Token cannot be empty.".into();
            return;
        }
        if username.is_empty() {
            self.error_msg = "Username cannot be empty.".into();
            return;
        }
        let client = GitHubClient::new(&token);
        match client.whoami() {
            Ok(user) => {
                let login = if user.login.is_empty() {
                    username
                } else {
                    user.login.clone()
                };
                self.prefs.github_token = Some(token);
                self.prefs.github_username = Some(login.clone());
                let _ = self.prefs.save();
                self.cred_username_input = login.clone();
                self.cred_token_input.clear();
                self.status_msg = format!("Signed in as {login}");
                self.error_msg.clear();
            }
            Err(e) => {
                self.error_msg = format!("Sign-in failed: {e}");
            }
        }
    }

    fn ui_browse(&mut self, ui: &mut egui::Ui) {
        Self::page_title(ui, "Browse GitHub", self.prefs.dark);
        if !self.prefs.is_github_logged_in() {
            ui.label("You are not logged in.");
            if ui.button("Go to Credentials").clicked() {
                self.panel = Panel::Credentials;
            }
            return;
        }

        ui.horizontal(|ui| {
            if ui
                .selectable_label(
                    self.browse_source == BrowseSource::Personal,
                    "Personal / all",
                )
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

    /// Resolve clone destination: explicit path, else default base + repo name from URL.
    fn resolve_clone_dest(&self) -> PathBuf {
        let dest = self.clone_dest.trim();
        if !dest.is_empty() && dest != "." {
            return PathBuf::from(dest);
        }
        let base = self.prefs.effective_clone_base();
        let name = repo_name_from_url(&self.clone_url).unwrap_or_else(|| "repo".into());
        base.join(name)
    }

    fn clone_github_repo(&mut self, repo: &GitHubRepo, use_ssh: bool) {
        let base = if self.browse_clone_dest.trim().is_empty() {
            self.prefs.effective_clone_base()
        } else {
            PathBuf::from(self.browse_clone_dest.trim())
        };
        let dest = base.join(&repo.name);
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

    /// Body of the Git LFS section. This runs on every repaint, so it must only
    /// read cached state and hand real work to [`Self::start_lfs_job`].
    fn ui_lfs(&mut self, ui: &mut egui::Ui, repo: &OpenRepo, remote_name: &str) {
        let ctx = ui.ctx().clone();
        if let Some(job) = &self.lfs_job {
            ui.horizontal(|ui| {
                ui.spinner();
                ui.label(job.label);
            });
            return;
        }
        let Some(available) = lfs_cached_availability() else {
            self.start_lfs_job(&ctx, LFS_CHECKING, false, || {
                lfs_available();
                None
            });
            ui.spinner();
            return;
        };

        if !available {
            ui.colored_label(
                egui::Color32::from_rgb(200, 140, 80),
                "Git LFS not found yet. Click Install Git LFS to download the official binary into your user config (no admin needed).",
            );
            ui.horizontal(|ui| {
                if ui
                    .button("Install Git LFS")
                    .on_hover_text("Downloads git-lfs into the QuickGitRust config folder and adds it to PATH for this app")
                    .clicked()
                {
                    self.start_lfs_job(&ctx, "Downloading and installing Git LFS…", false, || {
                        Some(install_lfs_local().map(|ver| format!("Git LFS ready: {ver}")))
                    });
                }
                if ui.button("Check again").clicked() {
                    lfs_reset_detection();
                }
            });
            return;
        }

        ui.colored_label(
            egui::Color32::from_rgb(100, 180, 100),
            "Git LFS is available",
        );
        ui.horizontal(|ui| {
            if ui.button("Install LFS in repo").clicked() {
                let repo = repo.clone();
                self.start_lfs_job(&ctx, "Installing LFS filters…", false, move || {
                    Some(
                        lfs_install(&repo).map(|s| {
                            or_default(s, || "LFS filters installed for this repo.".into())
                        }),
                    )
                });
            }
            if ui.button("LFS pull").clicked() {
                let repo = repo.clone();
                self.start_lfs_job(&ctx, "Pulling LFS files…", true, move || {
                    Some(lfs_pull(&repo).map(|s| or_default(s, || "LFS pull complete.".into())))
                });
            }
            if ui.button("LFS push").clicked() {
                let repo = repo.clone();
                let remote = remote_name.to_string();
                self.start_lfs_job(&ctx, "Pushing LFS files…", false, move || {
                    Some(
                        lfs_push(&repo, &remote)
                            .map(|s| or_default(s, || format!("LFS push to {remote} complete."))),
                    )
                });
            }
            if ui.button("List LFS files").clicked() {
                let repo = repo.clone();
                self.start_lfs_job(&ctx, "Listing LFS files…", false, move || {
                    Some(lfs_ls_files(&repo).map(|s| {
                        if s.is_empty() {
                            "No LFS-tracked files in this checkout.".into()
                        } else {
                            format!("LFS files:\n{s}")
                        }
                    }))
                });
            }
        });
        ui.horizontal(|ui| {
            ui.label("Track pattern");
            ui.add(
                egui::TextEdit::singleline(&mut self.lfs_track_pattern)
                    .desired_width(160.0_f32)
                    .hint_text("*.psd"),
            );
            if ui.button("git lfs track").clicked() {
                let repo = repo.clone();
                let pattern = self.lfs_track_pattern.clone();
                self.start_lfs_job(&ctx, "Updating .gitattributes…", true, move || {
                    Some(
                        lfs_track(&repo, &pattern)
                            .map(|s| or_default(s, || format!("Tracking {pattern}"))),
                    )
                });
            }
        });
    }

    fn ui_status(&mut self, ui: &mut egui::Ui) {
        Self::page_title(ui, "Status", self.prefs.dark);
        let Some(repo) = self.repo.clone() else {
            ui.label("No repository open.");
            return;
        };
        let remote_name = self
            .remotes
            .first()
            .map(|r| r.name.clone())
            .unwrap_or_else(|| "origin".into());
        let token = self.token_opt().map(|s| s.to_string());

        // Sync actions — push/pull/fetch run on a worker thread (Windows must not block UI).
        // Disabled while LFS or another network git job is in flight.
        let net_busy = self.git_net_job.is_some();
        let idle = self
            .lfs_job
            .as_ref()
            .map_or(true, |j| j.label == LFS_CHECKING)
            && !net_busy;
        if let Some(job) = &self.git_net_job {
            ui.horizontal(|ui| {
                ui.spinner();
                ui.label(&job.label);
            });
        }
        ui.add_enabled_ui(idle, |ui| {
            ui.horizontal(|ui| {
                if ui
                    .button("⬇ Pull")
                    .on_hover_text(format!("git pull ({remote_name})"))
                    .clicked()
                {
                    let repo = repo.clone();
                    let remote_name = remote_name.clone();
                    let token = token.clone();
                    let ctx = ui.ctx().clone();
                    self.start_git_net_job(&ctx, format!("Pulling from {remote_name}"), true, move || {
                        let msg = RemoteService::pull(&repo, &remote_name, token.as_deref())
                            .map_err(|e| e.to_string())?;
                        let lfs_note = if lfs_available() {
                            match lfs_pull(&repo) {
                                Ok(s) if !s.is_empty() => format!(" · LFS: {s}"),
                                Ok(_) => " · LFS: up to date".into(),
                                Err(e) => format!(" · LFS: {e}"),
                            }
                        } else {
                            String::new()
                        };
                        Ok(format!("{msg}{lfs_note}"))
                    });
                }
                if ui
                    .button("⬆ Push")
                    .on_hover_text(format!("git push ({remote_name})"))
                    .clicked()
                {
                    let repo = repo.clone();
                    let remote_name = remote_name.clone();
                    let token = token.clone();
                    let ctx = ui.ctx().clone();
                    self.start_git_net_job(&ctx, format!("Pushing to {remote_name}"), true, move || {
                        RemoteService::push(&repo, &remote_name, token.as_deref())
                            .map_err(|e| e.to_string())?;
                        let lfs_note = if lfs_available() {
                            match lfs_push(&repo, &remote_name) {
                                Ok(s) if !s.is_empty() => format!(" · LFS: {s}"),
                                Ok(_) => " · LFS: ok".into(),
                                Err(e) => format!(" · LFS: {e}"),
                            }
                        } else {
                            String::new()
                        };
                        Ok(format!("Pushed to {remote_name}.{lfs_note}"))
                    });
                }
                if ui
                    .button("Fetch")
                    .on_hover_text(format!("git fetch ({remote_name})"))
                    .clicked()
                {
                    let repo = repo.clone();
                    let remote_name = remote_name.clone();
                    let token = token.clone();
                    let ctx = ui.ctx().clone();
                    self.start_git_net_job(&ctx, format!("Fetching {remote_name}"), true, move || {
                        RemoteService::fetch_with_token(&repo, &remote_name, token.as_deref())
                            .map_err(|e| e.to_string())?;
                        Ok(format!("Fetched {remote_name}."))
                    });
                }
                ui.separator();
                if ui
                    .button("Force pull")
                    .on_hover_text(
                        "Fetch then hard-reset this branch to upstream (discards local commits & changes)",
                    )
                    .clicked()
                {
                    let repo = repo.clone();
                    let remote_name = remote_name.clone();
                    let token = token.clone();
                    let ctx = ui.ctx().clone();
                    self.start_git_net_job(
                        &ctx,
                        format!("Force-pulling {remote_name}"),
                        true,
                        move || {
                            let msg = RemoteService::pull_force(&repo, &remote_name, token.as_deref())
                                .map_err(|e| e.to_string())?;
                            let lfs_note = if lfs_available() {
                                match lfs_pull(&repo) {
                                    Ok(_) => " · LFS pulled".into(),
                                    Err(e) => format!(" · LFS: {e}"),
                                }
                            } else {
                                String::new()
                            };
                            Ok(format!("{msg}{lfs_note}"))
                        },
                    );
                }
                if ui
                    .button("Force push")
                    .on_hover_text("Force-push current branch (overwrites remote history)")
                    .clicked()
                {
                    let repo = repo.clone();
                    let remote_name = remote_name.clone();
                    let token = token.clone();
                    let ctx = ui.ctx().clone();
                    self.start_git_net_job(
                        &ctx,
                        format!("Force-pushing to {remote_name}"),
                        true,
                        move || {
                            RemoteService::push_force(&repo, &remote_name, token.as_deref())
                                .map_err(|e| e.to_string())?;
                            let lfs_note = if lfs_available() {
                                match lfs_push(&repo, &remote_name) {
                                    Ok(_) => " · LFS pushed".into(),
                                    Err(e) => format!(" · LFS: {e}"),
                                }
                            } else {
                                String::new()
                            };
                            Ok(format!("Force-pushed to {remote_name}.{lfs_note}"))
                        },
                    );
                }
            });
        });

        // Git LFS
        ui.add_space(6.0);
        ui.collapsing("Git LFS", |ui| self.ui_lfs(ui, &repo, &remote_name));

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
        }

        // Draw commit controls first in a bottom-up layout so they stay on-screen;
        // the file list fills whatever space remains above.
        ui.with_layout(egui::Layout::bottom_up(egui::Align::Min), |ui| {
            // --- bottom: stash summary + commit ---
            if !self.stashes.is_empty() {
                ui.collapsing(format!("Stashes ({})", self.stashes.len()), |ui| {
                    for s in &self.stashes {
                        ui.label(s);
                    }
                });
            }
            ui.horizontal(|ui| {
                if ui.button("Commit").clicked() {
                    let (pref_name, pref_email) = self.prefs.git_identity();
                    let name_owned = pref_name
                        .map(|s| s.to_string())
                        .or_else(|| self.prefs.github_username.clone());
                    let email_owned = pref_email.map(|s| s.to_string()).or_else(|| {
                        self.prefs
                            .github_username
                            .as_ref()
                            .map(|u| format!("{u}@users.noreply.github.com"))
                    });
                    match CommitService::commit(
                        &repo,
                        &self.commit_message,
                        name_owned.as_deref(),
                        email_owned.as_deref(),
                    ) {
                        Ok(id) => {
                            self.status_msg = format!("Committed {id}");
                            self.commit_message.clear();
                            self.error_msg.clear();
                            self.refresh_after_worktree_change();
                            self.refresh_stash();
                        }
                        Err(e) => self.error_msg = e.to_string(),
                    }
                }
                if ui.button("Stash push").clicked() {
                    match StashService::push(&repo, Some("QuickGitRust stash")) {
                        Ok(()) => {
                            self.set_status("Stash saved.");
                            self.refresh_stash();
                            self.refresh_after_worktree_change();
                        }
                        Err(e) => self.set_error(e.to_string()),
                    }
                }
                if ui
                    .small_button("↻ Stashes")
                    .on_hover_text("Reload stash list")
                    .clicked()
                {
                    self.refresh_stash();
                }
            });
            ui.add(
                egui::TextEdit::multiline(&mut self.commit_message)
                    .desired_rows(2)
                    .desired_width(f32::INFINITY),
            );
            ui.label("Commit message");
            ui.horizontal(|ui| {
                if ui.button("Stage all").clicked() {
                    match CommitService::stage_all(&repo) {
                        Ok(()) => {
                            self.status_msg = "Staged all.".into();
                            self.refresh_after_worktree_change();
                        }
                        Err(e) => self.error_msg = e.to_string(),
                    }
                }
                if ui.button("Unstage all").clicked() {
                    match CommitService::unstage_all(&repo) {
                        Ok(()) => {
                            self.status_msg = "Unstaged all.".into();
                            self.refresh_after_worktree_change();
                        }
                        Err(e) => self.error_msg = e.to_string(),
                    }
                }
            });
            ui.separator();

            // --- top of remaining region: file list scrolls ---
            ui.with_layout(egui::Layout::top_down(egui::Align::Min), |ui| {
                if let Some(st) = &self.status {
                    let entries = st.entries.clone();
                    egui::ScrollArea::vertical()
                        .id_salt("status_file_list")
                        .auto_shrink([false, false])
                        .show(ui, |ui| {
                            if entries.is_empty() {
                                ui.label("Working tree clean.");
                            } else {
                                for e in &entries {
                                    ui.horizontal(|ui| {
                                        ui.monospace(format!("{:>4}  {}", e.status, e.path));
                                        if ui.small_button("Stage").clicked() {
                                            match CommitService::stage_paths(&repo, &[&e.path]) {
                                                Ok(()) => {
                                                    self.status_msg = format!("Staged {}", e.path);
                                                    self.refresh_after_worktree_change();
                                                }
                                                Err(err) => self.error_msg = err.to_string(),
                                            }
                                        }
                                        if ui.small_button("Unstage").clicked() {
                                            match CommitService::unstage_paths(&repo, &[&e.path]) {
                                                Ok(()) => {
                                                    self.status_msg =
                                                        format!("Unstaged {}", e.path);
                                                    self.refresh_after_worktree_change();
                                                }
                                                Err(err) => self.error_msg = err.to_string(),
                                            }
                                        }
                                    });
                                }
                            }
                        });
                }
            });
        });
    }

    fn ui_branches(&mut self, ui: &mut egui::Ui) {
        Self::page_title(ui, "Branches", self.prefs.dark);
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
                        self.refresh_branches();
                        self.refresh_status();
                    }
                    Err(e) => self.error_msg = e.to_string(),
                }
            }
        });
        ui.separator();
        egui::ScrollArea::vertical().show(ui, |ui| {
            for b in self.branches.clone() {
                ui.horizontal(|ui| {
                    let mark = if b.is_head { "•" } else { "○" };
                    let kind = if b.is_remote { "remote" } else { "local" };
                    ui.label(format!("{mark} [{kind}] {}", b.name));
                    if !b.is_head && !b.is_remote && ui.small_button("Checkout").clicked() {
                        match BranchService::checkout(&repo, &b.name) {
                            Ok(()) => {
                                self.status_msg = format!("Checked out {}", b.name);
                                self.refresh_branches();
                                self.refresh_status();
                            }
                            Err(e) => self.error_msg = e.to_string(),
                        }
                    }
                });
            }
        });
    }

    fn ui_history(&mut self, ui: &mut egui::Ui) {
        Self::page_title(ui, "History", self.prefs.dark);
        if self.repo.is_none() {
            ui.label("Open a repository to view commit history, inspect past commits, and run revert / cherry-pick.");
            return;
        }
        ui.horizontal(|ui| {
            ui.label("Log limit");
            ui.add(egui::DragValue::new(&mut self.log_limit).range(5..=500));
            if ui.button("↻ Reload log").clicked() {
                self.refresh_log();
            }
            if ui.button("↻ Workdir diff").clicked() {
                self.history_selected_id = None;
                self.history_commit_diff.clear();
                self.refresh_diff();
            }
        });
        ui.separator();

        // Action bar for selected commit
        let selected = self.history_selected_id.clone();
        if let Some(ref sid) = selected {
            let short = if sid.len() > 8 {
                &sid[..8]
            } else {
                sid.as_str()
            };
            ui.horizontal(|ui| {
                ui.label(format!("Selected: {short}"));
                if ui.button("Show commit changes").clicked() {
                    if let Some(repo) = self.repo.as_ref() {
                        match HistoryService::diff_commit(repo, sid) {
                            Ok(d) => {
                                self.history_commit_diff = if d.len() > 400_000 {
                                    let mut t = d[..400_000].to_string();
                                    t.push_str("\n\n… [diff truncated for performance] …");
                                    t
                                } else {
                                    d
                                };
                                self.set_status(format!("Loaded diff for {short}"));
                            }
                            Err(e) => self.set_error(e.to_string()),
                        }
                    }
                }
                if ui
                    .button("Revert commit")
                    .on_hover_text("Create a new commit that undoes this change")
                    .clicked()
                {
                    if let Some(repo) = self.repo.clone() {
                        let (pref_name, pref_email) = self.prefs.git_identity();
                        let name_owned = pref_name
                            .map(|s| s.to_string())
                            .or_else(|| self.prefs.github_username.clone());
                        let email_owned = pref_email.map(|s| s.to_string()).or_else(|| {
                            self.prefs
                                .github_username
                                .as_ref()
                                .map(|u| format!("{u}@users.noreply.github.com"))
                        });
                        match HistoryService::revert(
                            &repo,
                            sid,
                            name_owned.as_deref(),
                            email_owned.as_deref(),
                        ) {
                            Ok(new_id) => {
                                self.set_status(format!("Reverted {short} → new commit {new_id}"));
                                self.refresh_log();
                                self.refresh_after_worktree_change();
                                self.history_selected_id = None;
                                self.history_commit_diff.clear();
                            }
                            Err(e) => self.set_error(e.to_string()),
                        }
                    }
                }
                if ui
                    .button("Cherry-pick")
                    .on_hover_text("Apply this commit onto the current branch")
                    .clicked()
                {
                    if let Some(repo) = self.repo.clone() {
                        let (pref_name, pref_email) = self.prefs.git_identity();
                        let name_owned = pref_name
                            .map(|s| s.to_string())
                            .or_else(|| self.prefs.github_username.clone());
                        let email_owned = pref_email.map(|s| s.to_string()).or_else(|| {
                            self.prefs
                                .github_username
                                .as_ref()
                                .map(|u| format!("{u}@users.noreply.github.com"))
                        });
                        match HistoryService::cherry_pick(
                            &repo,
                            sid,
                            name_owned.as_deref(),
                            email_owned.as_deref(),
                        ) {
                            Ok(new_id) => {
                                self.set_status(format!("Cherry-picked {short} → {new_id}"));
                                self.refresh_log();
                                self.refresh_after_worktree_change();
                                self.history_selected_id = None;
                                self.history_commit_diff.clear();
                            }
                            Err(e) => self.set_error(e.to_string()),
                        }
                    }
                }
                if ui.small_button("Clear selection").clicked() {
                    self.history_selected_id = None;
                    self.history_commit_diff.clear();
                }
            });
            ui.separator();
        }

        // Split: commits | diff (commit or workdir)
        let mut clicked_id: Option<String> = None;
        ui.columns(2, |cols| {
            cols[0].heading("Commits");
            cols[0].label(
                egui::RichText::new(
                    "Click a commit to select it, then view changes / revert / cherry-pick.",
                )
                .small()
                .color(Self::muted_color(self.prefs.dark)),
            );
            egui::ScrollArea::vertical()
                .id_salt("history_log")
                .show(&mut cols[0], |ui| {
                    if self.commits.is_empty() {
                        ui.label("(no commits loaded)");
                    }
                    for c in &self.commits {
                        let short = if c.id.len() > 8 {
                            &c.id[..8]
                        } else {
                            c.id.as_str()
                        };
                        let selected = self.history_selected_id.as_deref() == Some(c.id.as_str());
                        let response = ui.group(|ui| {
                            let label = format!("{short}  {}", c.summary);
                            let rich = if selected {
                                egui::RichText::new(label).strong()
                            } else {
                                egui::RichText::new(label)
                            };
                            ui.monospace(rich);
                            ui.label(format!("{} · {} · {}", c.author, c.email, c.time));
                        });
                        if response.response.clicked() {
                            clicked_id = Some(c.id.clone());
                        }
                    }
                });

            let diff_title =
                if self.history_selected_id.is_some() && !self.history_commit_diff.is_empty() {
                    "Commit changes"
                } else if self.history_selected_id.is_some() {
                    "Commit changes (click “Show commit changes”)"
                } else {
                    "Working tree diff"
                };
            cols[1].heading(diff_title);
            egui::ScrollArea::both()
                .id_salt("history_diff")
                .show(&mut cols[1], |ui| {
                    let text = if !self.history_commit_diff.is_empty() {
                        &self.history_commit_diff
                    } else {
                        &self.diff_text
                    };
                    if text.is_empty() {
                        ui.label("(no diff)");
                    } else {
                        ui.monospace(text);
                    }
                });
        });

        if let Some(id) = clicked_id {
            self.history_selected_id = Some(id.clone());
            self.history_commit_diff.clear();
            // Auto-load commit diff on click
            if let Some(repo) = self.repo.as_ref() {
                match HistoryService::diff_commit(repo, &id) {
                    Ok(d) => {
                        self.history_commit_diff = if d.len() > 400_000 {
                            let mut t = d[..400_000].to_string();
                            t.push_str("\n\n… [diff truncated for performance] …");
                            t
                        } else {
                            d
                        };
                    }
                    Err(e) => self.set_error(e.to_string()),
                }
            }
        }
    }

    fn ui_remotes(&mut self, ui: &mut egui::Ui) {
        Self::page_title(ui, "Remotes", self.prefs.dark);
        let Some(repo) = self.repo.clone() else {
            ui.label("No repository open.");
            return;
        };
        let token = self.token_opt().map(|s| s.to_string());

        // Add another remote / fork
        ui.group(|ui| {
            ui.heading("Add remote (fork)");
            ui.label("Add another remote — e.g. a fork — then Fetch / Pull commits from it.");
            ui.horizontal(|ui| {
                ui.label("Name");
                ui.add(
                    egui::TextEdit::singleline(&mut self.new_remote_name)
                        .desired_width(120.0)
                        .hint_text("fork"),
                );
                ui.label("URL");
                ui.add(
                    egui::TextEdit::singleline(&mut self.new_remote_url)
                        .desired_width(360.0)
                        .hint_text("https://github.com/user/repo.git"),
                );
                if ui.button("Add remote").clicked() {
                    match RemoteService::add(&repo, &self.new_remote_name, &self.new_remote_url) {
                        Ok(()) => {
                            self.set_status(format!(
                                "Added remote '{}' → {}",
                                self.new_remote_name.trim(),
                                self.new_remote_url.trim()
                            ));
                            self.new_remote_name.clear();
                            self.new_remote_url.clear();
                            self.refresh_remotes();
                        }
                        Err(e) => self.set_error(e.to_string()),
                    }
                }
            });
        });
        ui.add_space(8.0);
        ui.separator();

        if let Some(job) = &self.git_net_job {
            ui.horizontal(|ui| {
                ui.spinner();
                ui.label(&job.label);
            });
            ui.add_space(6.0);
        }

        if self.remotes.is_empty() {
            ui.label("(no remotes configured yet)");
            return;
        }
        let net_busy = self.git_net_job.is_some() || self.lfs_job.is_some();
        for r in self.remotes.clone() {
            ui.group(|ui| {
                ui.horizontal(|ui| {
                    ui.strong(&r.name);
                    ui.label(&r.url);
                });
                ui.add_enabled_ui(!net_busy, |ui| {
                    ui.horizontal(|ui| {
                        if ui.button("Fetch").clicked() {
                            let repo = repo.clone();
                            let name = r.name.clone();
                            let token = token.clone();
                            let ctx = ui.ctx().clone();
                            self.start_git_net_job(
                                &ctx,
                                format!("Fetching {}", name),
                                true,
                                move || {
                                    RemoteService::fetch_with_token(&repo, &name, token.as_deref())
                                        .map_err(|e| e.to_string())?;
                                    Ok(format!("Fetched {name}"))
                                },
                            );
                        }
                        if ui
                            .button("Pull")
                            .on_hover_text(
                                "Fetch and merge from this remote into the current branch",
                            )
                            .clicked()
                        {
                            let repo = repo.clone();
                            let name = r.name.clone();
                            let token = token.clone();
                            let ctx = ui.ctx().clone();
                            self.start_git_net_job(
                                &ctx,
                                format!("Pulling from {}", name),
                                true,
                                move || {
                                    RemoteService::pull(&repo, &name, token.as_deref())
                                        .map_err(|e| e.to_string())
                                },
                            );
                        }
                        if ui.button("Push").clicked() {
                            let repo = repo.clone();
                            let name = r.name.clone();
                            let token = token.clone();
                            let ctx = ui.ctx().clone();
                            self.start_git_net_job(
                                &ctx,
                                format!("Pushing to {}", name),
                                true,
                                move || {
                                    RemoteService::push(&repo, &name, token.as_deref())
                                        .map_err(|e| e.to_string())?;
                                    Ok(format!("Pushed to {name}"))
                                },
                            );
                        }
                        if ui
                            .button("Force pull")
                            .on_hover_text("Hard-reset branch to upstream")
                            .clicked()
                        {
                            let repo = repo.clone();
                            let name = r.name.clone();
                            let token = token.clone();
                            let ctx = ui.ctx().clone();
                            self.start_git_net_job(
                                &ctx,
                                format!("Force-pulling {}", name),
                                true,
                                move || {
                                    RemoteService::pull_force(&repo, &name, token.as_deref())
                                        .map_err(|e| e.to_string())
                                },
                            );
                        }
                        if ui
                            .button("Force push")
                            .on_hover_text("Overwrite remote branch")
                            .clicked()
                        {
                            let repo = repo.clone();
                            let name = r.name.clone();
                            let token = token.clone();
                            let ctx = ui.ctx().clone();
                            self.start_git_net_job(
                                &ctx,
                                format!("Force-pushing to {}", name),
                                true,
                                move || {
                                    RemoteService::push_force(&repo, &name, token.as_deref())
                                        .map_err(|e| e.to_string())?;
                                    Ok(format!("Force-pushed to {name}"))
                                },
                            );
                        }
                        if ui
                            .small_button("Remove")
                            .on_hover_text("Delete this remote from the local repo")
                            .clicked()
                        {
                            match RemoteService::remove(&repo, &r.name) {
                                Ok(()) => {
                                    self.set_status(format!("Removed remote {}", r.name));
                                    self.refresh_remotes();
                                }
                                Err(e) => self.set_error(e.to_string()),
                            }
                        }
                    });
                });
            });
            ui.add_space(4.0);
        }
    }

    fn ui_clone(&mut self, ui: &mut egui::Ui) {
        Self::page_title(ui, "Clone", self.prefs.dark);
        ui.label("Clone URL");
        ui.text_edit_singleline(&mut self.clone_url);
        ui.label("Destination folder");
        ui.horizontal(|ui| {
            let placeholder = self.prefs.effective_clone_base().display().to_string();
            let edit = egui::TextEdit::singleline(&mut self.clone_dest)
                .hint_text(format!("{placeholder}\\<repo-name>"));
            ui.add(edit);
            if ui.button("Browse…").clicked() {
                if let Some(p) = rfd::FileDialog::new().pick_folder() {
                    self.clone_dest = p.display().to_string();
                }
            }
        });
        ui.small(format!(
            "Empty destination uses {}\\<name-from-url>",
            self.prefs.effective_clone_base().display()
        ));
        if self.prefs.is_github_logged_in() {
            ui.label("HTTPS clones will use your saved GitHub token.");
        }
        if ui.button("Clone").clicked() {
            let dest = self.resolve_clone_dest();
            match CloneService::clone(&self.clone_url, &dest, self.token_opt()) {
                Ok(()) => {
                    self.status_msg = format!("Cloned into {}", dest.display());
                    let _ = self.try_open_path(dest);
                }
                Err(e) => self.error_msg = e.to_string(),
            }
        }
    }

    fn ui_app_log(&mut self, ui: &mut egui::Ui) {
        Self::page_title(ui, "App log", self.prefs.dark);
        ui.label("Internal activity log for this session (commits, API calls, errors).");
        ui.horizontal(|ui| {
            if ui.button("Clear").clicked() {
                self.app_log.clear();
            }
            if ui.button("Download log…").clicked() {
                let path = Prefs::download_path("quickgit-rust.log");
                let body = self.app_log.join(
                    "
",
                );
                match std::fs::write(&path, body) {
                    Ok(()) => self.set_status(format!("Log saved to {}", path.display())),
                    Err(e) => self.set_error(e.to_string()),
                }
            }
            ui.label(format!("{} lines", self.app_log.len()));
        });
        ui.separator();
        egui::ScrollArea::vertical()
            .stick_to_bottom(true)
            .show(ui, |ui| {
                if self.app_log.is_empty() {
                    ui.label("(empty — activity will appear here)");
                } else {
                    for line in &self.app_log {
                        ui.monospace(line);
                    }
                }
            });
    }

    fn ui_settings(&mut self, ui: &mut egui::Ui) {
        Self::page_title(ui, "Settings", self.prefs.dark);
        ui.label("Layout");
        ui.label("Choose how QuickGit is arranged. Your choice is saved and applies immediately.");
        ui.horizontal(|ui| {
            if ui
                .selectable_label(!self.prefs.chromebook_mode, "Rust Mode")
                .clicked()
            {
                self.prefs.chromebook_mode = false;
                if let Err(error) = self.prefs.save() {
                    self.set_error(format!("Could not save UI mode: {error}"));
                } else {
                    self.set_status("Rust Mode enabled.");
                }
            }
            if ui
                .selectable_label(self.prefs.chromebook_mode, "Chromebook Mode")
                .clicked()
            {
                self.prefs.chromebook_mode = true;
                if let Err(error) = self.prefs.save() {
                    self.set_error(format!("Could not save UI mode: {error}"));
                } else {
                    self.set_status("Chromebook Mode enabled.");
                }
            }
        });
        ui.add_space(12.0);
        ui.separator();
        ui.label("Appearance");
        ui.horizontal(|ui| {
            if ui.selectable_label(self.prefs.dark, "Dark").clicked() {
                self.prefs.dark = true;
                let _ = self.prefs.save();
            }
            if ui.selectable_label(!self.prefs.dark, "Light").clicked() {
                self.prefs.dark = false;
                let _ = self.prefs.save();
            }
        });
        ui.add_space(10.0);
        ui.label(
            egui::RichText::new("Git identity is on the Credentials page (name, email, Save).")
                .color(Self::muted_color(self.prefs.dark)),
        );
        ui.add_space(8.0);
        ui.label("Default clone directory");
        ui.horizontal(|ui| {
            let mut dir = self.prefs.default_clone_dir.clone().unwrap_or_default();
            if ui.text_edit_singleline(&mut dir).changed() {
                self.prefs.default_clone_dir = if dir.is_empty() { None } else { Some(dir) };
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
        ui.add_space(12.0);
        ui.separator();
        ui.label("Logs");
        ui.label("Repository commit history & diff: Repository → History (when a repo is open).");
        ui.label("Application activity: App → App log (downloadable).");
        ui.add_space(12.0);
        ui.label(format!("Config: {}", Prefs::path().display()));
        ui.label(format!("Version: {}", env!("CARGO_PKG_VERSION")));
        ui.label("QuickGitRust — graphical rewrite foundation of QuickGit-NEXT.");
    }

    fn ui_profile(&mut self, ui: &mut egui::Ui) {
        Self::page_title(ui, "Profile", self.prefs.dark);
        if !self.prefs.is_github_logged_in() {
            ui.label("Sign in on the Credentials page first.");
            if ui.button("Go to Credentials").clicked() {
                self.panel = Panel::Credentials;
            }
            return;
        }
        ui.horizontal(|ui| {
            if ui.button("↻ Reload").clicked() {
                self.load_profile();
            }
            ui.label("Page");
            if ui.button("−").clicked() && self.profile_page > 1 {
                self.profile_page -= 1;
                self.load_profile();
            }
            ui.label(format!("{}", self.profile_page));
            if ui.button("+").clicked() {
                self.profile_page += 1;
                self.load_profile();
            }
        });
        if let Some(u) = &self.profile_user {
            ui.group(|ui| {
                ui.horizontal(|ui| {
                    ui.heading(&u.login);
                    if let Some(n) = &u.name {
                        ui.label(n);
                    }
                });
                if let Some(bio) = &u.bio {
                    ui.label(bio);
                }
                ui.horizontal(|ui| {
                    if let Some(c) = &u.company {
                        ui.label(format!("🏢 {c}"));
                    }
                    if let Some(l) = &u.location {
                        ui.label(format!("📍 {l}"));
                    }
                });
                ui.horizontal(|ui| {
                    ui.label(format!("Repos: {}", u.public_repos.unwrap_or(0)));
                    ui.label(format!("Followers: {}", u.followers.unwrap_or(0)));
                    ui.label(format!("Following: {}", u.following.unwrap_or(0)));
                });
                if let Some(url) = &u.html_url {
                    if ui.link("Open on GitHub").clicked() {
                        let _ = open::that(url);
                    }
                }
            });
        } else {
            ui.label("Loading profile…");
            if ui.button("Load").clicked() {
                self.load_profile();
            }
            return;
        }
        ui.add_space(8.0);
        ui.horizontal(|ui| {
            for (i, label) in ["Repositories", "Followers", "Following"]
                .iter()
                .enumerate()
            {
                if ui.selectable_label(self.profile_tab == i, *label).clicked() {
                    self.profile_tab = i;
                }
            }
        });
        ui.separator();
        match self.profile_tab {
            1 => {
                egui::ScrollArea::vertical().show(ui, |ui| {
                    if self.profile_followers.is_empty() {
                        ui.label("(no followers loaded)");
                    }
                    for f in &self.profile_followers {
                        ui.horizontal(|ui| {
                            ui.strong(&f.login);
                            if ui.small_button("Open").clicked() {
                                let _ = open::that(format!("https://github.com/{}", f.login));
                            }
                        });
                    }
                });
            }
            2 => {
                egui::ScrollArea::vertical().show(ui, |ui| {
                    if self.profile_following.is_empty() {
                        ui.label("(not following anyone / none loaded)");
                    }
                    for f in &self.profile_following {
                        ui.horizontal(|ui| {
                            ui.strong(&f.login);
                            if ui.small_button("Open").clicked() {
                                let _ = open::that(format!("https://github.com/{}", f.login));
                            }
                        });
                    }
                });
            }
            _ => {
                egui::ScrollArea::vertical().show(ui, |ui| {
                    if self.profile_repos.is_empty() {
                        ui.label("(no repositories)");
                    }
                    for r in &self.profile_repos {
                        ui.group(|ui| {
                            ui.horizontal(|ui| {
                                ui.strong(&r.full_name);
                                if r.private {
                                    ui.label("private");
                                }
                                if let Some(s) = r.stargazers_count {
                                    ui.label(format!("★ {s}"));
                                }
                            });
                            if let Some(d) = &r.description {
                                ui.label(d);
                            }
                            if ui.small_button("Open on GitHub").clicked() {
                                let _ = open::that(&r.html_url);
                            }
                        });
                    }
                });
            }
        }
    }

    fn ui_hosted_toolbar(&mut self, ui: &mut egui::Ui, kind: &str) {
        ui.horizontal(|ui| {
            if kind != "actions" && kind != "releases" {
                for s in ["open", "closed", "all"] {
                    if ui.selectable_label(self.hosted_state == s, s).clicked() {
                        self.hosted_state = s.into();
                        self.hosted_page = 1;
                        match kind {
                            "issues" => self.load_issues(),
                            "pulls" => self.load_pulls(),
                            _ => {}
                        }
                    }
                }
                ui.separator();
            }
            ui.label("Page");
            if ui.button("−").clicked() && self.hosted_page > 1 {
                self.hosted_page -= 1;
                match kind {
                    "issues" => self.load_issues(),
                    "pulls" => self.load_pulls(),
                    "actions" => self.load_actions(),
                    "releases" => self.load_releases(),
                    _ => {}
                }
            }
            ui.label(format!("{}", self.hosted_page));
            if ui.button("+").clicked() {
                self.hosted_page += 1;
                match kind {
                    "issues" => self.load_issues(),
                    "pulls" => self.load_pulls(),
                    "actions" => self.load_actions(),
                    "releases" => self.load_releases(),
                    _ => {}
                }
            }
            if ui.button("↻ Reload").clicked() {
                match kind {
                    "issues" => self.load_issues(),
                    "pulls" => self.load_pulls(),
                    "actions" => self.load_actions(),
                    "releases" => self.load_releases(),
                    _ => {}
                }
            }
        });
        if let (Some(o), Some(n)) = (&self.gh_owner, &self.gh_name) {
            ui.label(format!("Repository: {o}/{n}"));
        } else {
            ui.colored_label(
                egui::Color32::from_rgb(200, 140, 80),
                "No GitHub remote detected on this repo — add an origin pointing at github.com.",
            );
        }
    }

    fn ui_issues(&mut self, ui: &mut egui::Ui) {
        Self::page_title(ui, "Issues", self.prefs.dark);
        self.ui_hosted_toolbar(ui, "issues");
        ui.separator();
        ui.collapsing("Create issue", |ui| {
            ui.label("Title");
            ui.text_edit_singleline(&mut self.issue_title);
            ui.label("Body");
            ui.add(
                egui::TextEdit::multiline(&mut self.issue_body)
                    .desired_rows(4)
                    .desired_width(f32::INFINITY),
            );
            if ui.button("Create issue").clicked() {
                let (Some(o), Some(n), Some(client)) = (
                    self.gh_owner.clone(),
                    self.gh_name.clone(),
                    self.github_client(),
                ) else {
                    self.error_msg = "GitHub remote or login required.".into();
                    return;
                };
                if self.issue_title.trim().is_empty() {
                    self.error_msg = "Issue title required.".into();
                    return;
                }
                match client.create_issue(&o, &n, &self.issue_title, &self.issue_body) {
                    Ok(issue) => {
                        self.status_msg = format!("Created issue #{}", issue.number);
                        self.issue_title.clear();
                        self.issue_body.clear();
                        self.error_msg.clear();
                        self.load_issues();
                    }
                    Err(e) => self.error_msg = e.to_string(),
                }
            }
        });
        ui.separator();
        egui::ScrollArea::vertical().show(ui, |ui| {
            if self.issues.is_empty() {
                ui.label("(no issues)");
                return;
            }
            for i in self.issues.clone() {
                ui.group(|ui| {
                    ui.horizontal(|ui| {
                        ui.strong(format!("#{}  {}", i.number, i.title));
                        ui.label(&i.state);
                    });
                    if let Some(u) = &i.user {
                        ui.label(format!("by {}", u.login));
                    }
                    ui.horizontal(|ui| {
                        if ui.small_button("Open on GitHub").clicked() {
                            let _ = open::that(&i.html_url);
                        }
                        if ui.small_button("Select").clicked() {
                            self.issue_selected = Some(i.number);
                            if let (Some(o), Some(n), Some(client)) = (
                                self.gh_owner.clone(),
                                self.gh_name.clone(),
                                self.github_client(),
                            ) {
                                match client.list_issue_comments(&o, &n, i.number) {
                                    Ok(c) => self.issue_comments = c,
                                    Err(e) => self.error_msg = e.to_string(),
                                }
                            }
                        }
                        if i.state == "open" && ui.small_button("Close").clicked() {
                            if let (Some(o), Some(n), Some(client)) = (
                                self.gh_owner.clone(),
                                self.gh_name.clone(),
                                self.github_client(),
                            ) {
                                match client.update_issue_state(&o, &n, i.number, "closed") {
                                    Ok(_) => {
                                        self.status_msg = format!("Closed #{}", i.number);
                                        self.load_issues();
                                    }
                                    Err(e) => self.error_msg = e.to_string(),
                                }
                            }
                        }
                        if i.state == "closed" && ui.small_button("Reopen").clicked() {
                            if let (Some(o), Some(n), Some(client)) = (
                                self.gh_owner.clone(),
                                self.gh_name.clone(),
                                self.github_client(),
                            ) {
                                match client.update_issue_state(&o, &n, i.number, "open") {
                                    Ok(_) => {
                                        self.status_msg = format!("Reopened #{}", i.number);
                                        self.load_issues();
                                    }
                                    Err(e) => self.error_msg = e.to_string(),
                                }
                            }
                        }
                    });
                });
            }
        });
        if let Some(num) = self.issue_selected {
            ui.separator();
            ui.heading(format!("Issue #{num} — comments / reply"));
            egui::ScrollArea::vertical()
                .max_height(160.0_f32)
                .show(ui, |ui| {
                    for c in &self.issue_comments {
                        ui.group(|ui| {
                            if let Some(u) = &c.user {
                                ui.strong(&u.login);
                            }
                            ui.label(&c.body);
                        });
                    }
                });
            ui.label("Reply");
            ui.add(
                egui::TextEdit::multiline(&mut self.issue_comment)
                    .desired_rows(3)
                    .desired_width(f32::INFINITY),
            );
            if ui.button("Post comment").clicked() {
                let body = self.issue_comment.clone();
                if body.trim().is_empty() {
                    self.error_msg = "Comment cannot be empty.".into();
                } else if let (Some(o), Some(n), Some(client)) = (
                    self.gh_owner.clone(),
                    self.gh_name.clone(),
                    self.github_client(),
                ) {
                    match client.create_issue_comment(&o, &n, num, &body) {
                        Ok(_) => {
                            self.status_msg = "Comment posted.".into();
                            self.issue_comment.clear();
                            if let Ok(c) = client.list_issue_comments(&o, &n, num) {
                                self.issue_comments = c;
                            }
                        }
                        Err(e) => self.error_msg = e.to_string(),
                    }
                }
            }
        }
    }

    fn ui_pulls(&mut self, ui: &mut egui::Ui) {
        Self::page_title(ui, "Pull requests", self.prefs.dark);
        self.ui_hosted_toolbar(ui, "pulls");
        ui.separator();
        ui.collapsing("Create pull request", |ui| {
            ui.label("Title");
            ui.text_edit_singleline(&mut self.pr_title);
            ui.horizontal(|ui| {
                ui.label("Head (branch)");
                ui.text_edit_singleline(&mut self.pr_head);
                ui.label("Base");
                ui.text_edit_singleline(&mut self.pr_base);
            });
            ui.label("Body");
            ui.add(
                egui::TextEdit::multiline(&mut self.pr_body)
                    .desired_rows(3)
                    .desired_width(f32::INFINITY),
            );
            if ui.button("Create PR").clicked() {
                let (Some(o), Some(n), Some(client)) = (
                    self.gh_owner.clone(),
                    self.gh_name.clone(),
                    self.github_client(),
                ) else {
                    self.error_msg = "GitHub remote or login required.".into();
                    return;
                };
                if self.pr_title.trim().is_empty() || self.pr_head.trim().is_empty() {
                    self.error_msg = "Title and head branch required.".into();
                    return;
                }
                match client.create_pull(
                    &o,
                    &n,
                    &self.pr_title,
                    &self.pr_head,
                    &self.pr_base,
                    &self.pr_body,
                ) {
                    Ok(pr) => {
                        self.status_msg = format!("Created PR #{}", pr.number);
                        self.pr_title.clear();
                        self.pr_body.clear();
                        self.load_pulls();
                    }
                    Err(e) => self.error_msg = e.to_string(),
                }
            }
        });
        ui.separator();
        egui::ScrollArea::vertical().show(ui, |ui| {
            if self.pulls.is_empty() {
                ui.label("(no pull requests)");
                return;
            }
            for p in self.pulls.clone() {
                ui.group(|ui| {
                    ui.horizontal(|ui| {
                        ui.strong(format!("#{}  {}", p.number, p.title));
                        ui.label(&p.state);
                        if p.draft == Some(true) {
                            ui.label("draft");
                        }
                    });
                    ui.horizontal(|ui| {
                        if ui.small_button("Open on GitHub").clicked() {
                            let _ = open::that(&p.html_url);
                        }
                        if ui.small_button("Select").clicked() {
                            self.pr_selected = Some(p.number);
                            self.issue_selected = Some(p.number); // comments share issues API
                            if let (Some(o), Some(n), Some(client)) = (
                                self.gh_owner.clone(),
                                self.gh_name.clone(),
                                self.github_client(),
                            ) {
                                match client.list_issue_comments(&o, &n, p.number) {
                                    Ok(c) => self.issue_comments = c,
                                    Err(e) => self.error_msg = e.to_string(),
                                }
                            }
                        }
                        if p.state == "open" && ui.small_button("Close").clicked() {
                            if let (Some(o), Some(n), Some(client)) = (
                                self.gh_owner.clone(),
                                self.gh_name.clone(),
                                self.github_client(),
                            ) {
                                match client.update_pull_state(&o, &n, p.number, "closed") {
                                    Ok(_) => {
                                        self.status_msg = format!("Closed PR #{}", p.number);
                                        self.load_pulls();
                                    }
                                    Err(e) => self.error_msg = e.to_string(),
                                }
                            }
                        }
                        if p.state == "closed" && ui.small_button("Reopen").clicked() {
                            if let (Some(o), Some(n), Some(client)) = (
                                self.gh_owner.clone(),
                                self.gh_name.clone(),
                                self.github_client(),
                            ) {
                                match client.update_pull_state(&o, &n, p.number, "open") {
                                    Ok(_) => {
                                        self.status_msg = format!("Reopened PR #{}", p.number);
                                        self.load_pulls();
                                    }
                                    Err(e) => self.error_msg = e.to_string(),
                                }
                            }
                        }
                    });
                });
            }
        });
        if let Some(num) = self.pr_selected {
            ui.separator();
            ui.heading(format!("PR #{num} — comments / reply"));
            egui::ScrollArea::vertical()
                .max_height(160.0_f32)
                .show(ui, |ui| {
                    for c in &self.issue_comments {
                        ui.group(|ui| {
                            if let Some(u) = &c.user {
                                ui.strong(&u.login);
                            }
                            ui.label(&c.body);
                        });
                    }
                });
            ui.label("Reply");
            ui.add(
                egui::TextEdit::multiline(&mut self.pr_comment)
                    .desired_rows(3)
                    .desired_width(f32::INFINITY),
            );
            if ui.button("Post comment").clicked() {
                let body = self.pr_comment.clone();
                if body.trim().is_empty() {
                    self.error_msg = "Comment cannot be empty.".into();
                } else if let (Some(o), Some(n), Some(client)) = (
                    self.gh_owner.clone(),
                    self.gh_name.clone(),
                    self.github_client(),
                ) {
                    match client.create_issue_comment(&o, &n, num, &body) {
                        Ok(_) => {
                            self.status_msg = "Comment posted.".into();
                            self.pr_comment.clear();
                            if let Ok(c) = client.list_issue_comments(&o, &n, num) {
                                self.issue_comments = c;
                            }
                        }
                        Err(e) => self.error_msg = e.to_string(),
                    }
                }
            }
        }
    }

    /// Icon + color for a GitHub Actions job/step status+conclusion pair.
    fn actions_status_visual(
        status: Option<&str>,
        conclusion: Option<&str>,
    ) -> (&'static str, egui::Color32, &'static str) {
        // Returns (icon, color, short label) — labels are always 'static.
        match conclusion {
            Some("success") => ("✓", egui::Color32::from_rgb(46, 160, 67), "success"),
            Some("failure") => ("✗", egui::Color32::from_rgb(218, 54, 51), "failure"),
            Some("cancelled") | Some("canceled") => {
                ("⊘", egui::Color32::from_rgb(160, 160, 160), "cancelled")
            }
            Some("skipped") => ("–", egui::Color32::from_rgb(120, 130, 150), "skipped"),
            Some("timed_out") => ("⏱", egui::Color32::from_rgb(210, 140, 40), "timed out"),
            Some(c) if !c.is_empty() => ("•", egui::Color32::from_rgb(180, 180, 100), "done"),
            _ => match status {
                Some("completed") => ("✓", egui::Color32::from_rgb(46, 160, 67), "completed"),
                Some("in_progress") => ("•", egui::Color32::from_rgb(31, 136, 255), "running"),
                Some("queued") | Some("waiting") | Some("requested") | Some("pending") => {
                    ("○", egui::Color32::from_rgb(140, 150, 170), "pending")
                }
                Some(_) => ("·", egui::Color32::from_rgb(150, 150, 150), "unknown"),
                None => ("·", egui::Color32::from_rgb(120, 120, 120), "unknown"),
            },
        }
    }

    fn actions_status_chip(ui: &mut egui::Ui, status: Option<&str>, conclusion: Option<&str>) {
        let (icon, color, label) = Self::actions_status_visual(status, conclusion);
        let fill = egui::Color32::from_rgba_unmultiplied(color.r(), color.g(), color.b(), 40);
        egui::Frame::none()
            .fill(fill)
            .stroke(egui::Stroke::new(1.0_f32, color))
            .rounding(egui::Rounding::same(6.0_f32))
            .inner_margin(egui::Margin::symmetric(8.0_f32, 3.0_f32))
            .show(ui, |ui| {
                ui.label(
                    egui::RichText::new(format!("{icon}  {label}"))
                        .color(color)
                        .strong()
                        .size(12.5_f32),
                );
            });
    }

    fn actions_step_row(
        ui: &mut egui::Ui,
        dark: bool,
        step_name: &str,
        status: Option<&str>,
        conclusion: Option<&str>,
        is_last: bool,
    ) {
        let (icon, color, label) = Self::actions_status_visual(status, conclusion);
        let running = status == Some("in_progress");
        let rail = if dark {
            egui::Color32::from_rgb(50, 58, 72)
        } else {
            egui::Color32::from_rgb(210, 216, 228)
        };
        ui.horizontal(|ui| {
            // Timeline rail + node
            let (rail_rect, _) =
                ui.allocate_exact_size(egui::vec2(18.0_f32, 22.0_f32), egui::Sense::hover());
            let painter = ui.painter();
            let cx = rail_rect.center().x;
            let cy = rail_rect.center().y;
            if !is_last {
                painter.line_segment(
                    [
                        egui::pos2(cx, cy + 6.0_f32),
                        egui::pos2(cx, rail_rect.bottom() + 10.0_f32),
                    ],
                    egui::Stroke::new(2.0_f32, rail),
                );
            }
            if running {
                // Pulse ring
                painter.circle_stroke(
                    egui::pos2(cx, cy),
                    7.0_f32,
                    egui::Stroke::new(2.0_f32, color),
                );
                painter.circle_filled(egui::pos2(cx, cy), 3.5_f32, color);
            } else {
                painter.circle_filled(egui::pos2(cx, cy), 5.0_f32, color);
            }
            ui.add_space(4.0_f32);
            ui.label(
                egui::RichText::new(format!("{icon}  {step_name}"))
                    .color(if running {
                        color
                    } else if dark {
                        egui::Color32::from_rgb(220, 226, 236)
                    } else {
                        egui::Color32::from_rgb(30, 36, 48)
                    })
                    .strong()
                    .size(13.0_f32),
            );
            ui.add_space(6.0_f32);
            ui.label(egui::RichText::new(label).size(11.5_f32).color(color));
        });
        ui.add_space(2.0_f32);
    }

    fn ui_actions(&mut self, ui: &mut egui::Ui) {
        Self::page_title(ui, "Actions", self.prefs.dark);
        self.ui_hosted_toolbar(ui, "actions");
        ui.separator();

        // One scroll area for the whole page so Live progress / jobs never clip off-screen.
        egui::ScrollArea::vertical()
            .id_salt("actions_page_scroll")
            .auto_shrink([false, false])
            .show(ui, |ui| {
                // ---- Run workflow card ----
                egui::Frame::group(ui.style())
                    .fill(ui.visuals().faint_bg_color)
                    .inner_margin(10.0_f32)
                    .show(ui, |ui| {
                        ui.heading("Run workflow");
                        ui.label(
                            "Select a workflow with workflow_dispatch, set the branch/ref, fill inputs (e.g. version), then run.",
                        );
                        ui.horizontal(|ui| {
                            ui.label("Workflow");
                            let selected_label = self
                                .workflows
                                .iter()
                                .find(|w| Some(w.id) == self.workflow_selected)
                                .map(|w| w.name.clone())
                                .unwrap_or_else(|| "(select)".into());
                            egui::ComboBox::from_id_salt("wf_picker")
                                .selected_text(selected_label)
                                .width(280.0_f32)
                                .show_ui(ui, |ui| {
                                    let mut pick = None;
                                    for w in &self.workflows {
                                        let id = w.id;
                                        let label = format!("{} ({})", w.name, w.path);
                                        let sel = self.workflow_selected == Some(id);
                                        if ui.selectable_label(sel, label).clicked() {
                                            pick = Some(id);
                                        }
                                    }
                                    if let Some(id) = pick {
                                        self.workflow_selected = Some(id);
                                        self.load_workflow_inputs_for_selected();
                                    }
                                });
                            if ui.button("Load inputs").clicked() {
                                self.load_workflow_inputs_for_selected();
                            }
                        });
                        ui.horizontal(|ui| {
                            ui.label("Ref (branch / tag)");
                            ui.add(
                                egui::TextEdit::singleline(&mut self.workflow_ref)
                                    .desired_width(200.0_f32)
                                    .hint_text("main"),
                            );
                        });
                        ui.add_space(4.0);
                        ui.label("Workflow inputs (name → value)");
                        if self.workflow_inputs.is_empty() {
                            ui.label(
                                "No inputs yet — pick a workflow or add a field (e.g. version).",
                            );
                        }
                        let mut remove_idx = None;
                        for (i, (k, v)) in self.workflow_inputs.iter_mut().enumerate() {
                            ui.horizontal(|ui| {
                                ui.add(
                                    egui::TextEdit::singleline(k)
                                        .desired_width(140.0_f32)
                                        .hint_text("input name"),
                                );
                                ui.label("=");
                                ui.add(
                                    egui::TextEdit::singleline(v)
                                        .desired_width(220.0_f32)
                                        .hint_text("value (e.g. 1.2.3)"),
                                );
                                if ui.small_button("×").clicked() {
                                    remove_idx = Some(i);
                                }
                            });
                        }
                        if let Some(i) = remove_idx {
                            self.workflow_inputs.remove(i);
                        }
                        ui.horizontal(|ui| {
                            if ui.button("+ Add input").clicked() {
                                self.workflow_inputs.push((String::new(), String::new()));
                            }
                            if ui.button("▶ Run workflow").clicked() {
                                let (Some(o), Some(n), Some(client)) = (
                                    self.gh_owner.clone(),
                                    self.gh_name.clone(),
                                    self.github_client(),
                                ) else {
                                    self.set_error("GitHub remote or login required.");
                                    return;
                                };
                                let Some(wid) = self.workflow_selected else {
                                    self.set_error("Select a workflow.");
                                    return;
                                };
                                let inputs = self.workflow_inputs.clone();
                                self.app_log_push(format!(
                                    "Dispatching workflow {wid} on ref {} with {} input(s)",
                                    self.workflow_ref,
                                    inputs.len()
                                ));
                                match client.dispatch_workflow(
                                    &o,
                                    &n,
                                    wid,
                                    &self.workflow_ref,
                                    &inputs,
                                ) {
                                    Ok(()) => {
                                        self.set_status(
                                            "Workflow dispatched. Watching newest runs…"
                                                .to_string(),
                                        );
                                        self.load_actions();
                                        if let Some(run) = self.actions.iter().find(|r| {
                                            matches!(
                                                r.status.as_deref(),
                                                Some(
                                                    "queued"
                                                        | "in_progress"
                                                        | "waiting"
                                                        | "requested"
                                                )
                                            )
                                        }) {
                                            self.watched_run_id = Some(run.id);
                                            self.watched_run = Some(run.clone());
                                            self.watched_jobs.clear();
                                            self.watch_last_poll = None;
                                        }
                                    }
                                    Err(e) => self.set_error(format!(
                                        "Dispatch failed (need workflow_dispatch + actions:write): {e}"
                                    )),
                                }
                            }
                        });
                    });

                ui.add_space(8.0);

                // ---- Live progress ----
                if self.watched_run.is_some() {
                    egui::Frame::group(ui.style())
                        .fill(egui::Color32::from_rgb(30, 40, 50))
                        .inner_margin(12.0_f32)
                        .show(ui, |ui| {
                            ui.heading("Live progress");
                            // Snapshot fields so Stop watching can clear state without borrow conflicts.
                            let snap = self.watched_run.as_ref().map(|run| {
                                (
                                    run.status.clone().unwrap_or_else(|| "unknown".into()),
                                    run.conclusion.clone().unwrap_or_else(|| "—".into()),
                                    format!("Run #{}", run.run_number.unwrap_or(run.id)),
                                    run.display_title.clone(),
                                    run.html_url.clone(),
                                )
                            });
                            if let Some((status, conclusion, run_label, title, html_url)) = snap {
                                ui.horizontal(|ui| {
                                    ui.strong(&run_label);
                                    ui.add_space(8.0);
                                    Self::actions_status_chip(
                                        ui,
                                        Some(status.as_str()),
                                        if conclusion == "—" {
                                            None
                                        } else {
                                            Some(conclusion.as_str())
                                        },
                                    );
                                });
                                if let Some(t) = title {
                                    ui.label(
                                        egui::RichText::new(t)
                                            .size(13.0)
                                            .color(Self::muted_color(self.prefs.dark)),
                                    );
                                }
                                let total = self.watched_jobs.len().max(1) as f32;
                                let done = self
                                    .watched_jobs
                                    .iter()
                                    .filter(|j| j.status.as_deref() == Some("completed"))
                                    .count() as f32;
                                let frac = if status == "completed" {
                                    1.0
                                } else {
                                    (done / total).clamp(0.0, 0.99)
                                };
                                // Only animate while running — continuous animate forces perpetual repaint/stutter.
                                // animate(false): continuous animation forces permanent repaints/jitter
                                let bar = egui::ProgressBar::new(frac)
                                    .show_percentage()
                                    .animate(false);
                                ui.add(bar);
                                ui.horizontal(|ui| {
                                    if ui.link("Open on GitHub").clicked() {
                                        let _ = open::that(&html_url);
                                    }
                                    if ui.button("Stop watching").clicked() {
                                        self.watched_run_id = None;
                                        self.watched_run = None;
                                        self.watched_jobs.clear();
                                    }
                                    if ui.button("↻ Poll now").clicked() {
                                        self.watch_last_poll = None;
                                    }
                                    if ui
                                        .button("Cancel run")
                                        .on_hover_text("Cancel this in-progress workflow run")
                                        .clicked()
                                    {
                                        if let (Some(o), Some(n), Some(client), Some(run_id)) = (
                                            self.gh_owner.clone(),
                                            self.gh_name.clone(),
                                            self.github_client(),
                                            self.watched_run_id,
                                        ) {
                                            match client.cancel_workflow_run(&o, &n, run_id) {
                                                Ok(()) => {
                                                    self.set_status(format!(
                                                        "Cancelled workflow run {run_id}"
                                                    ));
                                                    self.actions_loaded = false;
                                                    self.load_actions();
                                                    self.actions_loaded = true;
                                                }
                                                Err(e) => self.set_error(e.to_string()),
                                            }
                                        }
                                    }
                                    if ui
                                        .button("Restart run")
                                        .on_hover_text("Re-run this workflow from the start")
                                        .clicked()
                                    {
                                        if let (Some(o), Some(n), Some(client), Some(run_id)) = (
                                            self.gh_owner.clone(),
                                            self.gh_name.clone(),
                                            self.github_client(),
                                            self.watched_run_id,
                                        ) {
                                            match client.rerun_workflow_run(&o, &n, run_id) {
                                                Ok(()) => {
                                                    self.set_status(format!(
                                                        "Restarted workflow run {run_id}"
                                                    ));
                                                    self.actions_loaded = false;
                                                    self.load_actions();
                                                    self.actions_loaded = true;
                                                }
                                                Err(e) => self.set_error(e.to_string()),
                                            }
                                        }
                                    }
                                });
                            }
                            ui.separator();
                            ui.label(
                                egui::RichText::new("Jobs & steps")
                                    .strong()
                                    .size(14.0_f32),
                            );
                            if self.watched_jobs.is_empty() {
                                ui.label(
                                    egui::RichText::new("⏳  Waiting for job details…")
                                        .italics()
                                        .color(Self::muted_color(self.prefs.dark)),
                                );
                            }
                            let dark = self.prefs.dark;
                            let job_rows: Vec<_> = self
                                .watched_jobs
                                .iter()
                                .map(|j| {
                                    (
                                        j.name.clone(),
                                        j.status.clone(),
                                        j.conclusion.clone(),
                                        j.steps.clone(),
                                    )
                                })
                                .collect();
                            for (name, status, conclusion, steps) in job_rows {
                                let job_bg = if dark {
                                    egui::Color32::from_rgb(24, 28, 36)
                                } else {
                                    egui::Color32::from_rgb(245, 247, 250)
                                };
                                egui::Frame::none()
                                    .fill(job_bg)
                                    .rounding(egui::Rounding::same(8.0_f32))
                                    .inner_margin(egui::Margin::symmetric(12.0_f32, 10.0_f32))
                                    .stroke(egui::Stroke::new(
                                        1.0_f32,
                                        if dark {
                                            egui::Color32::from_rgb(42, 50, 64)
                                        } else {
                                            egui::Color32::from_rgb(220, 226, 236)
                                        },
                                    ))
                                    .show(ui, |ui| {
                                        ui.horizontal(|ui| {
                                            ui.label(
                                                egui::RichText::new(&name)
                                                    .strong()
                                                    .size(14.5_f32),
                                            );
                                            ui.add_space(8.0);
                                            Self::actions_status_chip(
                                                ui,
                                                status.as_deref(),
                                                conclusion.as_deref(),
                                            );
                                        });
                                        ui.add_space(6.0);
                                        if let Some(steps) = steps {
                                            if steps.is_empty() {
                                                ui.label(
                                                    egui::RichText::new("No steps reported yet")
                                                        .italics()
                                                        .color(Self::muted_color(dark)),
                                                );
                                            } else {
                                                let n = steps.len();
                                                for (i, s) in steps.iter().enumerate() {
                                                    Self::actions_step_row(
                                                        ui,
                                                        dark,
                                                        &s.name,
                                                        s.status.as_deref(),
                                                        s.conclusion.as_deref(),
                                                        i + 1 == n,
                                                    );
                                                }
                                            }
                                        } else {
                                            ui.label(
                                                egui::RichText::new("Steps loading…")
                                                    .italics()
                                                    .color(Self::muted_color(dark)),
                                            );
                                        }
                                    });
                                ui.add_space(8.0);
                            }
                        });
                    ui.add_space(8.0);
                }

                ui.separator();
                ui.label("Recent runs");
                if self.actions.is_empty() {
                    ui.label("(no workflow runs)");
                } else {
                    let mut watch_id = None;
                    let mut open_url = None;
                    let mut cancel_id: Option<u64> = None;
                    let mut rerun_id: Option<u64> = None;
                    let mut rerun_failed_id: Option<u64> = None;
                    let action_rows: Vec<_> = self
                        .actions
                        .iter()
                        .enumerate()
                        .map(|(i, r)| {
                            (
                                i,
                                r.id,
                                r.display_title
                                    .clone()
                                    .or_else(|| r.name.clone())
                                    .unwrap_or_else(|| format!("run {}", r.id)),
                                r.run_number,
                                r.status.clone(),
                                r.conclusion.clone(),
                                r.html_url.clone(),
                            )
                        })
                        .collect();
                    for (i, id, title, run_number, status, conclusion, html_url) in action_rows {
                        let status_l = status.as_deref().unwrap_or("").to_lowercase();
                        let in_progress = matches!(
                            status_l.as_str(),
                            "in_progress" | "queued" | "waiting" | "pending" | "requested"
                        );
                        let finished = matches!(
                            status_l.as_str(),
                            "completed" | "cancelled" | "failure" | "success" | "timed_out" | "neutral"
                        ) || conclusion.is_some();
                        ui.group(|ui| {
                            ui.horizontal(|ui| {
                                ui.strong(title);
                                if let Some(n) = run_number {
                                    ui.label(format!("#{n}"));
                                }
                                if let Some(s) = &status {
                                    ui.label(s);
                                }
                                if let Some(c) = &conclusion {
                                    ui.label(c);
                                }
                            });
                            ui.horizontal(|ui| {
                                if ui.small_button("Open").clicked() {
                                    open_url = Some(html_url.clone());
                                }
                                if ui.small_button("Watch progress").clicked() {
                                    watch_id = Some(i);
                                }
                                if in_progress
                                    && ui
                                        .small_button("Cancel")
                                        .on_hover_text("Cancel this workflow run")
                                        .clicked()
                                {
                                    cancel_id = Some(id);
                                }
                                if finished
                                    && ui
                                        .small_button("Restart")
                                        .on_hover_text("Re-run the entire workflow")
                                        .clicked()
                                {
                                    rerun_id = Some(id);
                                }
                                if finished
                                    && ui
                                        .small_button("Restart failed")
                                        .on_hover_text("Re-run only failed jobs")
                                        .clicked()
                                {
                                    rerun_failed_id = Some(id);
                                }
                            });
                        });
                    }
                    if let Some(url) = open_url {
                        let _ = open::that(url);
                    }
                    if let Some(i) = watch_id {
                        let run = self.actions[i].clone();
                        self.watched_run_id = Some(run.id);
                        self.watched_run = Some(run);
                        self.watched_jobs.clear();
                        self.watch_last_poll = None;
                        self.app_log_push(format!(
                            "Watching workflow run {}",
                            self.watched_run_id.unwrap_or(0)
                        ));
                    }
                    // Cancel / restart workflow runs
                    let (owner, name, client) = (
                        self.gh_owner.clone(),
                        self.gh_name.clone(),
                        self.github_client(),
                    );
                    if let (Some(o), Some(n), Some(client), Some(run_id)) =
                        (owner.clone(), name.clone(), client.clone(), cancel_id)
                    {
                        match client.cancel_workflow_run(&o, &n, run_id) {
                            Ok(()) => {
                                self.set_status(format!("Cancelled workflow run {run_id}"));
                                self.actions_loaded = false;
                                self.load_actions();
                                self.actions_loaded = true;
                            }
                            Err(e) => self.set_error(e.to_string()),
                        }
                    }
                    if let (Some(o), Some(n), Some(client), Some(run_id)) =
                        (owner.clone(), name.clone(), client.clone(), rerun_id)
                    {
                        match client.rerun_workflow_run(&o, &n, run_id) {
                            Ok(()) => {
                                self.set_status(format!("Restarted workflow run {run_id}"));
                                self.actions_loaded = false;
                                self.load_actions();
                                self.actions_loaded = true;
                            }
                            Err(e) => self.set_error(e.to_string()),
                        }
                    }
                    if let (Some(o), Some(n), Some(client), Some(run_id)) =
                        (owner, name, client, rerun_failed_id)
                    {
                        match client.rerun_failed_jobs(&o, &n, run_id) {
                            Ok(()) => {
                                self.set_status(format!(
                                    "Restarted failed jobs for run {run_id}"
                                ));
                                self.actions_loaded = false;
                                self.load_actions();
                                self.actions_loaded = true;
                            }
                            Err(e) => self.set_error(e.to_string()),
                        }
                    }
                }
            });
    }

    fn ui_releases(&mut self, ui: &mut egui::Ui) {
        Self::page_title(ui, "Releases", self.prefs.dark);
        self.ui_hosted_toolbar(ui, "releases");
        ui.separator();
        ui.collapsing("Local tags", |ui| {
            if ui.button("↻ Reload tags").clicked() {
                self.refresh_tags();
            }
            if self.tags.is_empty() {
                ui.label("(no local tags)");
            } else {
                for t in &self.tags {
                    ui.monospace(format!("{}	{}", t.name, t.target));
                }
            }
        });
        ui.separator();
        ui.collapsing("Create release", |ui| {
            ui.label("Tag name");
            ui.text_edit_singleline(&mut self.release_tag);
            ui.label("Release title");
            ui.text_edit_singleline(&mut self.release_name);
            ui.label("Notes");
            ui.add(
                egui::TextEdit::multiline(&mut self.release_body)
                    .desired_rows(4)
                    .desired_width(f32::INFINITY),
            );
            ui.horizontal(|ui| {
                ui.checkbox(&mut self.release_draft, "Draft");
                ui.checkbox(&mut self.release_prerelease, "Pre-release");
            });
            if ui.button("Create release").clicked() {
                let (Some(o), Some(n), Some(client)) = (
                    self.gh_owner.clone(),
                    self.gh_name.clone(),
                    self.github_client(),
                ) else {
                    self.set_error("GitHub remote or login required.");
                    return;
                };
                if self.release_tag.trim().is_empty() {
                    self.set_error("Tag name required.");
                    return;
                }
                let name = if self.release_name.trim().is_empty() {
                    self.release_tag.clone()
                } else {
                    self.release_name.clone()
                };
                match client.create_release(
                    &o,
                    &n,
                    &self.release_tag,
                    &name,
                    &self.release_body,
                    self.release_draft,
                    self.release_prerelease,
                    None,
                ) {
                    Ok(rel) => {
                        self.set_status(format!("Created release {}", rel.tag_name));
                        self.release_tag.clear();
                        self.release_name.clear();
                        self.release_body.clear();
                        self.releases_loaded = false;
                        self.load_releases();
                        self.releases_loaded = true;
                    }
                    Err(e) => self.set_error(e.to_string()),
                }
            }
        });
        ui.separator();
        egui::ScrollArea::vertical().show(ui, |ui| {
            if self.releases.is_empty() {
                ui.label("(no releases)");
                return;
            }
            for r in self.releases.clone() {
                ui.group(|ui| {
                    let name = r.name.clone().unwrap_or_else(|| r.tag_name.clone());
                    ui.horizontal(|ui| {
                        ui.strong(&name);
                        ui.label(&r.tag_name);
                        if r.draft {
                            ui.label("draft");
                        }
                        if r.prerelease {
                            ui.label("pre-release");
                        }
                    });
                    if let Some(body) = &r.body {
                        let preview: String = body.chars().take(280).collect();
                        ui.label(preview);
                    }
                    ui.horizontal(|ui| {
                        if ui.small_button("Open on GitHub").clicked() {
                            let _ = open::that(&r.html_url);
                        }
                        if ui.small_button("Download source (zip)").clicked() {
                            if let Some(url) = &r.zipball_url {
                                let dest = Prefs::download_path(&format!("{}.zip", r.tag_name));
                                if let Some(client) = self.github_client() {
                                    match client.download_url_to_file(url, &dest) {
                                        Ok(()) => self
                                            .set_status(format!("Downloaded {}", dest.display())),
                                        Err(e) => self.set_error(e.to_string()),
                                    }
                                }
                            } else {
                                self.set_error("No zipball URL on this release.");
                            }
                        }
                        if ui.small_button("Download source (tar)").clicked() {
                            if let Some(url) = &r.tarball_url {
                                let dest = Prefs::download_path(&format!("{}.tar.gz", r.tag_name));
                                if let Some(client) = self.github_client() {
                                    match client.download_url_to_file(url, &dest) {
                                        Ok(()) => self
                                            .set_status(format!("Downloaded {}", dest.display())),
                                        Err(e) => self.set_error(e.to_string()),
                                    }
                                }
                            }
                        }
                    });
                    if let Some(assets) = &r.assets {
                        if !assets.is_empty() {
                            ui.label("Assets");
                            for a in assets {
                                ui.horizontal(|ui| {
                                    let size = a.size.unwrap_or(0);
                                    ui.monospace(format!("{} ({size} bytes)", a.name));
                                    if ui.small_button("Download").clicked() {
                                        let dest = Prefs::download_path(&a.name);
                                        let (Some(o), Some(n), Some(client)) = (
                                            self.gh_owner.clone(),
                                            self.gh_name.clone(),
                                            self.github_client(),
                                        ) else {
                                            self.set_error("Login required.");
                                            return;
                                        };
                                        match client.download_release_asset(&o, &n, a.id, &dest) {
                                            Ok(()) => self.set_status(format!(
                                                "Downloaded {}",
                                                dest.display()
                                            )),
                                            Err(e) => self.set_error(e.to_string()),
                                        }
                                    }
                                    if let Some(url) = &a.browser_download_url {
                                        if ui.small_button("Browser").clicked() {
                                            let _ = open::that(url);
                                        }
                                    }
                                });
                            }
                        }
                    }
                });
            }
        });
    }

    fn ui_wiki(&mut self, ui: &mut egui::Ui) {
        Self::page_title(ui, "Wiki", self.prefs.dark);
        let (Some(o), Some(n)) = (self.gh_owner.clone(), self.gh_name.clone()) else {
            ui.label("No GitHub remote detected. Add a github.com remote to use the wiki.");
            return;
        };
        ui.label(format!("Repository: {o}/{n}"));
        ui.horizontal(|ui| {
            if ui.button("Clone / update wiki").clicked() {
                self.wiki_clone_or_open();
            }
            if ui.button("Open on GitHub").clicked() {
                let _ = open::that(format!("https://github.com/{o}/{n}/wiki"));
            }
            if ui.button("↻ Rescan pages").clicked() {
                self.wiki_scan_pages();
            }
        });
        if self.wiki_dir.is_none() {
            ui.label("Clone the wiki to edit pages in-app (uses {repo}.wiki.git).");
            return;
        }
        ui.label(format!(
            "Local wiki: {}",
            self.wiki_dir
                .as_ref()
                .map(|p| p.display().to_string())
                .unwrap_or_default()
        ));
        ui.separator();
        ui.horizontal(|ui| {
            ui.label("New page");
            ui.text_edit_singleline(&mut self.wiki_new_name);
            if ui.button("Create").clicked() {
                self.wiki_create_page();
            }
        });
        ui.columns(2, |cols| {
            cols[0].heading("Pages");
            egui::ScrollArea::vertical()
                .id_salt("wiki_pages")
                .show(&mut cols[0], |ui| {
                    if self.wiki_pages.is_empty() {
                        ui.label("(no .md pages)");
                    }
                    let mut open_page = None;
                    for page in self.wiki_pages.clone() {
                        let sel = self.wiki_current.as_deref() == Some(page.as_str());
                        if ui.selectable_label(sel, &page).clicked() {
                            open_page = Some(page);
                        }
                    }
                    if let Some(page) = open_page {
                        self.wiki_open_page(&page);
                    }
                });
            cols[1].horizontal(|ui| {
                ui.heading("Editor");
                if self.wiki_dirty {
                    ui.colored_label(egui::Color32::from_rgb(220, 160, 80), "• unsaved");
                }
            });
            if let Some(cur) = &self.wiki_current {
                cols[1].label(cur);
            } else {
                cols[1].label("Select a page to edit.");
            }
            cols[1].horizontal(|ui| {
                if ui
                    .add_enabled(
                        self.wiki_current.is_some(),
                        egui::Button::new("Save & push"),
                    )
                    .clicked()
                {
                    self.wiki_save_page(ui.ctx());
                }
            });
            egui::ScrollArea::both()
                .id_salt("wiki_ed")
                .show(&mut cols[1], |ui| {
                    let resp = ui.add(
                        egui::TextEdit::multiline(&mut self.wiki_buf)
                            .code_editor()
                            .desired_width(f32::INFINITY)
                            .desired_rows(24),
                    );
                    if resp.changed() {
                        self.wiki_dirty = true;
                    }
                });
        });
    }
}

#[allow(dead_code)]
fn format_size(n: u64) -> String {
    const KB: u64 = 1024;
    const MB: u64 = KB * 1024;
    if n >= MB {
        format!("{:.1} MB", n as f64 / MB as f64)
    } else if n >= KB {
        format!("{:.1} KB", n as f64 / KB as f64)
    } else {
        format!("{n} B")
    }
}

pub fn run_gui() -> eframe::Result<()> {
    // app_id / WM_CLASS must match StartupWMClass in the .desktop file so the
    // panel (Cinnamon, GNOME, etc.) groups the window with the pinned launcher
    // instead of showing a second icon.
    let options = eframe::NativeOptions {
        viewport: egui::ViewportBuilder::default()
            .with_inner_size([1100.0_f32, 720.0_f32])
            .with_title("QuickGitRust")
            .with_app_id("quickgit-rust"),
        ..Default::default()
    };
    eframe::run_native(
        "quickgit-rust",
        options,
        Box::new(|_cc| Ok(Box::new(QuickGitApp::default()))),
    )
}
