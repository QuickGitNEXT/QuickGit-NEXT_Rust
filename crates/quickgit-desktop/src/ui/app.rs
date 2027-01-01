//! QuickGitNext graphical application — main windows and feature panels.

use super::app_version;
use crate::features::upload::copy_merge;
use crate::features::{
    BranchService, CloneService, CommitService, DiffService, HistoryService, RemoteService,
    StashService, StatusService, TagService,
};
use crate::gerrit::{GerritClient, GerritProject};
use crate::git::{
    install_lfs_local, lfs_available, lfs_cached_availability, lfs_install, lfs_ls_files, lfs_pull,
    lfs_push, lfs_push_branch, lfs_reset_detection, lfs_track, repo_uses_lfs, BranchInfo,
    CommitInfo, OpenRepo, RemoteInfo, RepoError, StatusSnapshot, TagInfo,
};
use crate::github::{
    parse_github_owner_repo, parse_workflow_dispatch_inputs, GitHubClient, GitHubIssue, GitHubJob,
    GitHubOrg, GitHubOwner, GitHubPull, GitHubRelease, GitHubRepo, GitHubUser, GitHubWorkflow,
    GitHubWorkflowRun,
};
use crate::gitlab::{GitLabClient, GitLabGroup, GitLabProject, GitLabUser};
use crate::prefs::Prefs;
use eframe::egui;
use std::collections::{HashMap, HashSet};
use std::fs;
use std::path::{Path, PathBuf};
use std::sync::mpsc::{self, Receiver, TryRecvError};
use std::time::{Duration, Instant};

/// Native file dialogs — unavailable on Android (rfd has no backend there).
#[cfg(not(target_os = "android"))]
mod native_dialogs {
    use std::path::{Path, PathBuf};
    pub fn pick_folder(title: &str) -> Option<PathBuf> {
        rfd::FileDialog::new().set_title(title).pick_folder()
    }
    pub fn pick_folder_simple() -> Option<PathBuf> {
        rfd::FileDialog::new().pick_folder()
    }
    pub fn pick_file(title: &str) -> Option<PathBuf> {
        rfd::FileDialog::new().set_title(title).pick_file()
    }
    pub fn save_file(title: &str, dir: &Path) -> Option<PathBuf> {
        rfd::FileDialog::new()
            .set_title(title)
            .set_directory(dir)
            .save_file()
    }
}
#[cfg(target_os = "android")]
mod native_dialogs {
    use std::path::{Path, PathBuf};
    pub fn pick_folder(_title: &str) -> Option<PathBuf> {
        None
    }
    pub fn pick_folder_simple() -> Option<PathBuf> {
        None
    }
    pub fn pick_file(_title: &str) -> Option<PathBuf> {
        None
    }
    pub fn save_file(_title: &str, _dir: &Path) -> Option<PathBuf> {
        None
    }
}

/// Built-in filesystem browser used on Android (and as a fallback) when the
/// platform has no native file dialog. Supports multi-select for upload/overwrite.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum DevicePickerKind {
    OpenRepo,
    ImportFile,
    ImportFolder,
}

struct DevicePicker {
    kind: DevicePickerKind,
    title: String,
    /// Shown under the title (e.g. expected basenames for multi-overwrite).
    hint: String,
    cwd: PathBuf,
    entries: Vec<DeviceFmEntry>,
    /// Absolute paths currently checked.
    selected: HashSet<PathBuf>,
    /// Optional path the user last tapped (for single-pick confirm).
    cursor: Option<PathBuf>,
    error: String,
}

#[derive(Clone)]
struct DeviceFmEntry {
    path: PathBuf,
    name: String,
    is_dir: bool,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Panel {
    /// Landing: list of local repos + links to app-level tools.
    Home,
    Clone,
    Browse,
    /// Chromebook Search GitHub (users / repos / orgs).
    Search,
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
    /// GitHub personal / collaborator repos
    Personal,
    /// GitHub organization
    Org,
    /// GitLab membership projects
    GitLab,
    /// GitLab group projects
    GitLabGroup,
    /// Gerrit projects
    Gerrit,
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

/// Returns the clipboard's text, or `None` if it holds none.
pub type ClipboardReader = Box<dyn Fn() -> Option<String>>;
/// Writes text to the system clipboard (Android NativeActivity has no egui backend).
pub type ClipboardWriter = Box<dyn Fn(&str)>;

pub struct QuickGitApp {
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
    /// Co-author trailers (Name <email>), comma or newline separated.
    co_authors_input: String,
    new_branch_name: String,
    /// Chromebook "New repository" dialog fields.
    show_new_repo: bool,
    /// Chromebook: centered Add remote dialog from Branches.
    show_add_remote: bool,
    /// Chromebook: centered Run workflow dialog on Actions.
    show_run_workflow: bool,
    new_repo_name: String,
    new_repo_branch: String,
    new_repo_on_github: bool,
    /// Chromebook Search GitHub query + mode (0 users, 1 repos, 2 orgs).
    search_query: String,
    search_mode: usize,
    /// Chromebook Git Actions sheet: closed | root | pull | push | lfs.
    git_actions_step: Option<String>,
    /// Ignore outside-clicks for one interaction after a modal opens (avoids
    /// the opening tap also dismissing the sheet on the same frame).
    modal_suppress_outside: bool,
    /// Selected release id for detail view (Chromebook).
    release_detail_id: Option<u64>,
    clone_url: String,
    clone_dest: String,
    log_limit: usize,
    /// Selected commit id (full SHA) in History panel.
    history_selected_id: Option<String>,
    /// Branch / remote ref for the history log (`None` = current HEAD).
    history_log_ref: Option<String>,
    /// Multi-select for batch cherry-pick.
    history_cherry_selection: HashSet<String>,
    /// Paths changed in the selected commit (status, path).
    history_changes: Vec<(String, String)>,
    /// Browse tree at selected commit.
    history_tree_dir: String,
    history_tree_entries: Vec<(String, bool)>,
    /// File opened from a past commit: (path, content).
    history_file_view: Option<(String, String)>,
    /// Form fields for adding a remote (e.g. a fork).
    new_remote_name: String,
    new_remote_url: String,
    // Credentials
    cred_username_input: String,
    cred_token_input: String,
    cred_git_name_input: String,
    cred_git_email_input: String,
    /// GitLab host / token / username inputs on Credentials.
    cred_gitlab_host_input: String,
    cred_gitlab_token_input: String,
    cred_gitlab_username_input: String,
    /// Gerrit host / user / HTTP password inputs.
    cred_gerrit_host_input: String,
    cred_gerrit_username_input: String,
    cred_gerrit_password_input: String,
    // Browse GitHub
    browse_source: BrowseSource,
    browse_orgs: Vec<GitHubOrg>,
    browse_selected_org: Option<String>,
    browse_repos: Vec<GitHubRepo>,
    browse_page: u32,
    browse_loading: bool,
    browse_filter: String,
    browse_clone_dest: String,
    /// GitLab projects when browsing GitLab / GitLabGroup.
    browse_gl_projects: Vec<GitLabProject>,
    browse_gl_groups: Vec<GitLabGroup>,
    browse_selected_gl_group: Option<String>,
    /// Gerrit projects list.
    browse_gerrit_projects: Vec<GerritProject>,
    /// Search provider: 0 GitHub, 1 GitLab.
    search_provider: usize,
    search_gl_users: Vec<GitLabUser>,
    search_gl_projects: Vec<GitLabProject>,
    /// GitLab profile (Profiles page).
    profile_gl_user: Option<GitLabUser>,
    profile_gl_projects: Vec<GitLabProject>,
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
    profile_tab: usize, // 0 repos 1 followers 2 following (within GitHub)
    profile_page: u32,
    /// 0 = GitHub, 1 = GitLab (Profiles provider tabs).
    profile_provider: usize,
    profile_gl_page: u32,
    /// True when last page fetch returned a full batch (more may exist).
    profile_has_more: bool,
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
    /// Currently open Actions job log (Kotlin JobLogContent parity).
    job_log_id: Option<u64>,
    job_log_name: String,
    job_log_status: String,
    job_log_text: Option<String>,
    job_log_loading: bool,
    job_log_watching: bool,
    job_log_last_fetch: Option<Instant>,
    /// Background network results (workflow watch, etc.).
    bg_rx: Option<Receiver<BgEvent>>,
    /// Background Actions list load (workflows + runs).
    #[allow(clippy::type_complexity)]
    pending_actions_rx: Option<
        Receiver<(
            Result<Vec<GitHubWorkflow>, String>,
            Result<Vec<GitHubWorkflowRun>, String>,
        )>,
    >,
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
    theme_applied: Option<(String, bool, bool, bool)>,
    /// Chromebook tabs. `None` is a "Repos" tab, `Some` holds a repository path.
    chrome_tabs: Vec<Option<std::path::PathBuf>>,
    chrome_active: usize,
    theme_search: String,
    /// Theme browser dialog open (Kotlin SharedThemePicker style).
    theme_picker_open: bool,
    /// Touch-first narrow layout: no window controls, stacked columns.
    phone: bool,
    /// Material phone: More FAB popup open.
    material_more_open: bool,
    /// Material floating nav visible (hides on scroll-down, shows on scroll-up).
    material_nav_visible: bool,
    /// Reads the system clipboard where egui cannot (Android). `None` elsewhere,
    /// which also hides the Paste buttons.
    clipboard: Option<ClipboardReader>,
    /// Writes to the system clipboard on Android so Copy/selection reach Gboard.
    clipboard_writer: Option<ClipboardWriter>,
    /// Returns true when MANAGE_EXTERNAL_STORAGE (all-files) is granted.
    storage_access_checker: Option<Box<dyn Fn() -> bool + Send>>,
    /// Opens system Settings for all-files access.
    storage_access_requester: Option<Box<dyn Fn() + Send>>,
    /// Optional Android MediaStore supplement: lists (path, name, is_dir) under a folder
    /// when plain readdir hides files.
    #[allow(clippy::type_complexity)]
    device_dir_supplement: Option<Box<dyn Fn(&Path) -> Vec<(PathBuf, String, bool)> + Send>>,
    /// Platform opens a URL in an in-app browser (Chrome Custom Tabs on Android).
    #[allow(clippy::type_complexity)]
    url_opener: Option<Box<dyn Fn(&str) + Send>>,
    /// Platform saves bytes to the public Downloads folder (MediaStore on Android).
    #[allow(clippy::type_complexity)]
    download_saver: Option<Box<dyn Fn(&str, &[u8]) -> Result<PathBuf, String> + Send>>,
    /// In-app device filesystem browser (Android / no-native-dialog platforms).
    device_picker: Option<DevicePicker>,
    /// In-app browser overlay (URL currently shown).
    in_app_browser: Option<InAppBrowser>,
    /// Panels visited before `nav_current`, oldest first. Drives Android Back.
    nav_history: Vec<Panel>,
    /// Panel shown at the end of the previous frame.
    nav_current: Panel,
}

/// Lightweight in-app browser chrome (Custom Tabs / system browser under the hood).
#[derive(Clone)]
pub struct InAppBrowser {
    pub title: String,
    pub url: String,
}

impl Default for QuickGitApp {
    fn default() -> Self {
        let prefs = Prefs::load();
        let mut app = Self {
            prefs,
            phone: false,
            material_more_open: false,
            material_nav_visible: true,
            clipboard: None,
            clipboard_writer: None,
            storage_access_checker: None,
            storage_access_requester: None,
            device_dir_supplement: None,
            url_opener: None,
            download_saver: None,
            device_picker: None,
            in_app_browser: None,
            nav_history: Vec::new(),
            nav_current: Panel::Home,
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
            co_authors_input: String::new(),
            new_branch_name: String::new(),
            show_new_repo: false,
            show_add_remote: false,
            show_run_workflow: false,
            new_repo_name: String::new(),
            new_repo_branch: "main".into(),
            new_repo_on_github: false,
            search_query: String::new(),
            search_mode: 0,
            git_actions_step: None,
            modal_suppress_outside: false,
            release_detail_id: None,
            clone_url: String::new(),
            clone_dest: String::new(),
            log_limit: 100,
            history_selected_id: None,
            history_log_ref: None,
            history_cherry_selection: HashSet::new(),
            history_changes: Vec::new(),
            history_tree_dir: String::new(),
            history_tree_entries: Vec::new(),
            history_file_view: None,
            new_remote_name: String::new(),
            new_remote_url: String::new(),
            cred_username_input: String::new(),
            cred_token_input: String::new(),
            cred_git_name_input: String::new(),
            cred_git_email_input: String::new(),
            cred_gitlab_host_input: String::new(),
            cred_gitlab_token_input: String::new(),
            cred_gitlab_username_input: String::new(),
            cred_gerrit_host_input: String::new(),
            cred_gerrit_username_input: String::new(),
            cred_gerrit_password_input: String::new(),
            browse_source: BrowseSource::Personal,
            browse_orgs: Vec::new(),
            browse_selected_org: None,
            browse_repos: Vec::new(),
            browse_page: 1,
            browse_loading: false,
            browse_filter: String::new(),
            browse_clone_dest: String::new(),
            browse_gl_projects: Vec::new(),
            browse_gl_groups: Vec::new(),
            browse_selected_gl_group: None,
            browse_gerrit_projects: Vec::new(),
            search_provider: 0,
            search_gl_users: Vec::new(),
            search_gl_projects: Vec::new(),
            profile_gl_user: None,
            profile_gl_projects: Vec::new(),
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
            profile_provider: 0,
            profile_gl_page: 1,
            profile_has_more: false,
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
            job_log_id: None,
            job_log_name: String::new(),
            job_log_status: String::new(),
            job_log_text: None,
            job_log_loading: false,
            job_log_watching: false,
            job_log_last_fetch: None,
            bg_rx: None,
            pending_actions_rx: None,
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
            theme_applied: None,
            chrome_tabs: vec![None],
            chrome_active: 0,
            theme_search: String::new(),
            theme_picker_open: false,
        };
        // Always seed a writable clone base (never process CWD / Program Files).
        let base = app.prefs.effective_clone_base().display().to_string();
        app.browse_clone_dest = base.clone();
        // Desktop: prefill full destination path. Chromebook/phone: leave empty so
        // the field is an optional folder name under the base (see resolve_clone_dest).
        if app.clone_dest.trim().is_empty() && !app.prefs.chromebook_mode {
            app.clone_dest = base;
        }
        if let Some(u) = app.prefs.github_username.clone() {
            app.cred_username_input = u;
        }
        app.cred_gitlab_host_input = app.prefs.gitlab_host_effective();
        if let Some(u) = app.prefs.gitlab_username.clone() {
            app.cred_gitlab_username_input = u;
        }
        if let Some(h) = app.prefs.gerrit_host.clone() {
            app.cred_gerrit_host_input = h;
        }
        if let Some(u) = app.prefs.gerrit_username.clone() {
            app.cred_gerrit_username_input = u;
        }
        if let Some(n) = app.prefs.git_user_name.clone() {
            app.cred_git_name_input = n;
        }
        if let Some(e) = app.prefs.git_user_email.clone() {
            app.cred_git_email_input = e;
        }
        // Stay on Home; user opens a repo explicitly so repo tools stay hidden until then.
        app.app_log_push("QuickGitNext started");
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
        self.history_log_ref = None;
        self.history_cherry_selection.clear();
        self.history_changes.clear();
        self.history_tree_dir.clear();
        self.history_tree_entries.clear();
        self.history_file_view = None;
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
                | Panel::Search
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
        let r = self.history_log_ref.as_deref();
        match HistoryService::log_ref(repo, r, self.log_limit) {
            Ok(c) => {
                self.commits = c;
                self.commits_loaded = true;
            }
            Err(e) => self.set_error(e.to_string()),
        }
    }

    fn history_identity(&self) -> (Option<String>, Option<String>) {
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
        (name_owned, email_owned)
    }

    /// Show `dir` (empty = root) of the selected commit's tree.
    fn history_open_tree_dir(&mut self, dir: String) {
        self.history_tree_dir = dir;
        if let (Some(repo), Some(sid)) = (self.repo.clone(), self.history_selected_id.clone()) {
            match HistoryService::list_tree(&repo, &sid, &self.history_tree_dir) {
                Ok(t) => self.history_tree_entries = t,
                Err(e) => self.set_error(e.to_string()),
            }
        }
    }

    fn history_open_commit(&mut self, id: String) {
        // Desktop: toggle selection. Phone/Android: always open (drill-in view).
        if !self.phone && self.history_selected_id.as_deref() == Some(id.as_str()) {
            self.history_selected_id = None;
            self.history_changes.clear();
            self.history_tree_dir.clear();
            self.history_tree_entries.clear();
            self.history_file_view = None;
            return;
        }
        self.history_selected_id = Some(id.clone());
        self.history_tree_dir.clear();
        self.history_file_view = None;
        let Some(repo) = self.repo.clone() else {
            return;
        };
        let changes = HistoryService::list_changes(&repo, &id);
        let tree = HistoryService::list_tree(&repo, &id, "");
        match changes {
            Ok(c) => self.history_changes = c,
            Err(e) => {
                self.history_changes.clear();
                self.set_error(e.to_string());
            }
        }
        match tree {
            Ok(t) => self.history_tree_entries = t,
            Err(e) => {
                self.history_tree_entries.clear();
                self.set_error(e.to_string());
            }
        }
        // Open the first non-deleted changed file so past code is visible immediately.
        let first_path = self
            .history_changes
            .iter()
            .find(|(st, p)| st != "D" && !p.ends_with('/'))
            .map(|(_, p)| p.clone())
            .or_else(|| {
                self.history_tree_entries
                    .iter()
                    .find(|(_, is_dir)| !*is_dir)
                    .map(|(n, _)| n.clone())
            });
        if let Some(path) = first_path {
            if let Ok(content) = HistoryService::read_file(&repo, &id, &path) {
                self.history_file_view = Some((path, content));
            }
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
            Panel::Browse
                if !self.browse_loaded
                    && (self.prefs.is_github_logged_in()
                        || self.prefs.is_gitlab_logged_in()
                        || self.prefs.is_gerrit_logged_in()) =>
            {
                if self.prefs.is_github_logged_in() && self.browse_orgs.is_empty() {
                    self.load_orgs();
                }
                self.load_browse_repos();
                self.browse_loaded = true;
            }
            Panel::Profile
                if !self.profile_loaded
                    && (self.prefs.is_github_logged_in() || self.prefs.is_gitlab_logged_in()) =>
            {
                // Default tab: GitHub if signed in, else GitLab.
                if self.prefs.is_github_logged_in() {
                    self.profile_provider = 0;
                } else {
                    self.profile_provider = 1;
                }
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
        if let Some(path) = native_dialogs::pick_folder("Open Git repository") {
            self.try_open_path(path);
        } else {
            // Android / platforms without rfd: built-in file manager.
            self.open_device_picker(DevicePickerKind::OpenRepo, "Open Git repository");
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

    fn gitlab_client(&self) -> Option<GitLabClient> {
        let token = self.prefs.gitlab_token.as_ref()?.trim();
        if token.is_empty() {
            return None;
        }
        Some(GitLabClient::new(self.prefs.gitlab_host_effective(), token))
    }

    fn gerrit_client(&self) -> Option<GerritClient> {
        if !self.prefs.is_gerrit_logged_in() {
            return None;
        }
        Some(GerritClient::new(
            self.prefs.gerrit_host.as_deref().unwrap_or(""),
            self.prefs.gerrit_username.as_deref().unwrap_or(""),
            self.prefs.gerrit_password.as_deref().unwrap_or(""),
        ))
    }

    fn load_browse_repos(&mut self) {
        self.browse_loading = true;
        self.error_msg.clear();
        match self.browse_source {
            BrowseSource::Personal | BrowseSource::Org => {
                let Some(client) = self.github_client() else {
                    self.browse_loading = false;
                    self.error_msg =
                        "Not logged in to GitHub. Open Credentials and enter a token.".into();
                    return;
                };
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
                    _ => unreachable!(),
                };
                match result {
                    Ok(repos) => {
                        self.browse_repos = repos;
                        self.status_msg = format!(
                            "Loaded {} GitHub repo(s) (page {}).",
                            self.browse_repos.len(),
                            self.browse_page
                        );
                    }
                    Err(e) => {
                        self.error_msg = format!("GitHub: {e}");
                        self.browse_repos.clear();
                    }
                }
            }
            BrowseSource::GitLab | BrowseSource::GitLabGroup => {
                let Some(client) = self.gitlab_client() else {
                    self.browse_loading = false;
                    self.error_msg =
                        "Not logged in to GitLab. Open Credentials and add a token.".into();
                    return;
                };
                if self.browse_gl_groups.is_empty() {
                    match client.list_groups() {
                        Ok(g) => self.browse_gl_groups = g,
                        Err(e) => tracing::warn!("GitLab groups: {e}"),
                    }
                }
                let result = match self.browse_source {
                    BrowseSource::GitLab => client.list_projects(self.browse_page),
                    BrowseSource::GitLabGroup => {
                        if let Some(g) = &self.browse_selected_gl_group {
                            client.list_group_projects(g, self.browse_page)
                        } else {
                            self.browse_loading = false;
                            self.error_msg = "Select a GitLab group first.".into();
                            return;
                        }
                    }
                    _ => unreachable!(),
                };
                match result {
                    Ok(projects) => {
                        self.browse_gl_projects = projects;
                        self.status_msg = format!(
                            "Loaded {} GitLab project(s) (page {}).",
                            self.browse_gl_projects.len(),
                            self.browse_page
                        );
                    }
                    Err(e) => {
                        self.error_msg = format!("GitLab: {e}");
                        self.browse_gl_projects.clear();
                    }
                }
            }
            BrowseSource::Gerrit => {
                let Some(client) = self.gerrit_client() else {
                    self.browse_loading = false;
                    self.error_msg =
                        "Not signed in to Gerrit. Open Credentials and set host, user, HTTP password.".into();
                    return;
                };
                match client.list_projects() {
                    Ok(projects) => {
                        self.browse_gerrit_projects = projects;
                        self.status_msg = format!(
                            "Loaded {} Gerrit project(s).",
                            self.browse_gerrit_projects.len()
                        );
                    }
                    Err(e) => {
                        self.error_msg = format!("Gerrit: {e}");
                        self.browse_gerrit_projects.clear();
                    }
                }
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
        // Load only the active provider tab (GitHub or GitLab), not both at once.
        if self.profile_provider == 1 {
            self.load_profile_gitlab(false);
        } else {
            self.load_profile_github(false);
        }
    }

    fn load_profile_github(&mut self, append: bool) {
        let Some(client) = self.github_client() else {
            if !self.prefs.is_gitlab_logged_in() {
                self.error_msg = "Sign in to GitHub or GitLab under Credentials.".into();
            }
            return;
        };
        if !append {
            self.profile_page = 1;
            self.profile_repos.clear();
            self.profile_followers.clear();
            self.profile_following.clear();
        }
        let page = self.profile_page.max(1);
        match client.whoami() {
            Ok(u) => {
                let login = u.login.clone();
                self.profile_user = Some(u);
                self.prefs.github_username = Some(login.clone());
                let _ = self.prefs.save();
                match client.list_user_repos(page) {
                    Ok(r) => {
                        self.profile_has_more = r.len() >= 50;
                        if append {
                            self.profile_repos.extend(r);
                        } else {
                            self.profile_repos = r;
                        }
                    }
                    Err(e) => self.error_msg = format!("repos: {e}"),
                }
                if self.profile_tab == 1 {
                    match client.list_followers(&login, page) {
                        Ok(f) => {
                            self.profile_has_more = f.len() >= 50;
                            if append {
                                self.profile_followers.extend(f);
                            } else {
                                self.profile_followers = f;
                            }
                        }
                        Err(e) => self.error_msg = format!("followers: {e}"),
                    }
                } else if self.profile_tab == 2 {
                    match client.list_following(&login, page) {
                        Ok(f) => {
                            self.profile_has_more = f.len() >= 50;
                            if append {
                                self.profile_following.extend(f);
                            } else {
                                self.profile_following = f;
                            }
                        }
                        Err(e) => self.error_msg = format!("following: {e}"),
                    }
                }
                self.status_msg = format!("Loaded GitHub profile for {login}");
            }
            Err(e) => self.error_msg = format!("GitHub profile: {e}"),
        }
    }

    fn load_profile_gitlab(&mut self, append: bool) {
        let Some(client) = self.gitlab_client() else {
            if !self.prefs.is_github_logged_in() {
                self.error_msg = "Sign in to GitHub or GitLab under Credentials.".into();
            }
            return;
        };
        if !append {
            self.profile_gl_page = 1;
            self.profile_gl_projects.clear();
        }
        let page = self.profile_gl_page.max(1);
        match client.whoami() {
            Ok(u) => {
                self.profile_gl_user = Some(u.clone());
                self.prefs.gitlab_username = Some(u.username.clone());
                let _ = self.prefs.save();
                match client.list_projects(page) {
                    Ok(p) => {
                        self.profile_has_more = p.len() >= 50;
                        if append {
                            self.profile_gl_projects.extend(p);
                        } else {
                            self.profile_gl_projects = p;
                        }
                    }
                    Err(e) => self.error_msg = format!("GitLab projects: {e}"),
                }
                self.status_msg = format!("Loaded GitLab profile for @{}", u.username);
            }
            Err(e) => self.error_msg = format!("GitLab profile: {e}"),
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
        if self.pending_actions_rx.is_some() {
            return;
        }
        let page = self.hosted_page;
        let (tx, rx) = mpsc::channel();
        std::thread::Builder::new()
            .name("quickgit-actions".into())
            .spawn(move || {
                let workflows = client.list_workflows(&o, &n).map_err(|e| e.to_string());
                let runs = client
                    .list_workflow_runs(&o, &n, page)
                    .map_err(|e| e.to_string());
                let _ = tx.send((workflows, runs));
            })
            .ok();
        self.status_msg = "Loading actions…".into();
        self.pending_actions_rx = Some(rx);
    }

    fn poll_pending_actions(&mut self, ctx: &egui::Context) {
        let Some(rx) = self.pending_actions_rx.as_ref() else {
            return;
        };
        match rx.try_recv() {
            Err(TryRecvError::Empty) => {
                ctx.request_repaint_after(std::time::Duration::from_millis(50));
            }
            Err(TryRecvError::Disconnected) => {
                self.pending_actions_rx = None;
            }
            Ok((workflows, runs)) => {
                self.pending_actions_rx = None;
                match workflows {
                    Ok(w) => self.workflows = w,
                    Err(e) => self.error_msg = format!("workflows: {e}"),
                }
                match runs {
                    Ok(v) => {
                        self.actions = v;
                        self.actions_loaded = true;
                        self.set_status(format!("Loaded {} workflow run(s).", self.actions.len()));
                    }
                    Err(e) => self.error_msg = e,
                }
            }
        }
    }

    fn close_job_log(&mut self) {
        self.job_log_id = None;
        self.job_log_name.clear();
        self.job_log_status.clear();
        self.job_log_text = None;
        self.job_log_loading = false;
        self.job_log_watching = false;
        self.job_log_last_fetch = None;
    }

    /// Open the in-app job log viewer and fetch logs (Kotlin getJobLog parity).
    fn open_job_log(&mut self, job_id: u64, job_name: &str, job_status: Option<&str>) {
        self.job_log_id = Some(job_id);
        self.job_log_name = job_name.to_string();
        self.job_log_status = job_status.unwrap_or("").to_string();
        self.job_log_text = None;
        let live = matches!(
            job_status.map(|s| s.to_lowercase()).as_deref(),
            Some("in_progress" | "queued" | "waiting" | "requested" | "pending")
        );
        self.job_log_watching = live;
        self.refresh_job_log();
    }

    fn refresh_job_log(&mut self) {
        let Some(job_id) = self.job_log_id else {
            return;
        };
        let (Some(o), Some(n), Some(client)) = (
            self.gh_owner.clone(),
            self.gh_name.clone(),
            self.github_client(),
        ) else {
            self.error_msg = "GitHub remote or login required.".into();
            self.job_log_loading = false;
            return;
        };
        self.job_log_loading = true;
        self.job_log_last_fetch = Some(Instant::now());
        match client.get_job_logs(&o, &n, job_id) {
            Ok(Some(text)) => {
                self.job_log_text = Some(text);
                self.job_log_loading = false;
                // Stop live watching once we have text and the job is finished.
                if !self.job_log_watching {
                    // keep
                }
            }
            Ok(None) => {
                // Not ready yet — keep empty; live watch will retry.
                self.job_log_text = None;
                self.job_log_loading = false;
                self.status_msg =
                    "Waiting for log output… GitHub only publishes logs after the runner starts writing them."
                        .into();
            }
            Err(e) => {
                self.job_log_loading = false;
                self.error_msg = format!("Job log: {e}");
            }
        }
    }

    /// Remove a repo from the recent list and delete its folder on disk.
    /// Also closes any open tab pointing at that path.
    fn delete_repo_from_list_and_disk(&mut self, path: &str) {
        let p = PathBuf::from(path);
        // Close matching tabs / active repo first so handles are released.
        if let Some(active) = self.repo.as_ref() {
            if active.path == p {
                self.repo = None;
                self.status = None;
                self.panel = Panel::Home;
            }
        }
        self.open_tabs.retain(|t| t.path != p);
        if let Some(i) = self.active_tab {
            if i >= self.open_tabs.len() {
                self.active_tab = self.open_tabs.len().checked_sub(1);
            }
        }
        self.prefs.recent_repos.retain(|r| r != path);
        let _ = self.prefs.save();
        if p.exists() {
            match std::fs::remove_dir_all(&p) {
                Ok(()) => self.set_status(format!("Deleted {}", p.display())),
                Err(e) => {
                    self.error_msg = format!(
                        "Removed from list, but could not delete folder {}: {e}",
                        p.display()
                    );
                }
            }
        } else {
            self.set_status(format!("Removed {path} from list (already gone on disk)"));
        }
    }

    /// Save the current job log under Downloads (or a save dialog on desktop).
    fn save_job_log(&mut self) {
        let Some(text) = self.job_log_text.clone() else {
            self.error_msg = "No log text to save yet.".into();
            return;
        };
        let safe_name: String = self
            .job_log_name
            .chars()
            .map(|c| {
                if c.is_ascii_alphanumeric() || c == '-' || c == '_' {
                    c
                } else {
                    '_'
                }
            })
            .collect();
        let file_name = format!(
            "job-log-{}-{}.log",
            self.job_log_id.unwrap_or(0),
            if safe_name.is_empty() {
                "job"
            } else {
                &safe_name
            }
        );

        // Prefer the platform MediaStore / Downloads saver when available (Android).
        if let Some(ref saver) = self.download_saver {
            match saver(&file_name, text.as_bytes()) {
                Ok(path) => {
                    self.set_status(format!("Saved log to {}", path.display()));
                    return;
                }
                Err(e) => {
                    tracing::warn!("download_saver failed: {e}");
                    // Fall through to filesystem attempts.
                }
            }
        }

        #[cfg(not(target_os = "android"))]
        {
            let dir = dirs::download_dir().unwrap_or_else(|| PathBuf::from("."));
            if let Some(path) = native_dialogs::save_file("Save job log", &dir) {
                match std::fs::write(&path, text.as_bytes()) {
                    Ok(()) => self.set_status(format!("Saved log to {}", path.display())),
                    Err(e) => self.error_msg = format!("Could not save log: {e}"),
                }
            }
        }
        #[cfg(target_os = "android")]
        {
            // Prefer the public Download root so the system Files app lists the log.
            let candidates = [
                PathBuf::from("/storage/emulated/0/Download"),
                PathBuf::from("/sdcard/Download"),
                PathBuf::from("/storage/emulated/0/Download/QuickGitNEXT"),
                PathBuf::from("/sdcard/Download/QuickGitNEXT"),
            ];
            let mut last_err = String::new();
            for base in &candidates {
                if let Err(e) = std::fs::create_dir_all(base) {
                    last_err = format!("create {}: {e}", base.display());
                    continue;
                }
                let path = base.join(&file_name);
                match std::fs::write(&path, text.as_bytes()) {
                    Ok(()) => {
                        self.set_status(format!("Saved log to {}", path.display()));
                        return;
                    }
                    Err(e) => last_err = format!("write {}: {e}", path.display()),
                }
            }
            // Last resort: app-private files dir (always writable).
            if let Ok(home) = std::env::var("HOME") {
                let base = PathBuf::from(home).join("logs");
                let _ = std::fs::create_dir_all(&base);
                let path = base.join(&file_name);
                match std::fs::write(&path, text.as_bytes()) {
                    Ok(()) => {
                        self.set_status(format!(
                            "Saved log to app storage {} (grant All files access to use public Downloads)",
                            path.display()
                        ));
                        return;
                    }
                    Err(e) => last_err = format!("write {}: {e}", path.display()),
                }
            }
            self.error_msg = format!(
                "Could not save log ({last_err}). Grant All files access, then try Download again."
            );
            self.request_all_files_access();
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

    /// Run a git or network op on a worker thread so the UI stays responsive.
    /// Button handlers return immediately; results land via `poll_git_net_job`.
    fn start_git_net_job(
        &mut self,
        ctx: &egui::Context,
        label: impl Into<String>,
        refresh: bool,
        work: impl FnOnce() -> Result<String, String> + Send + 'static,
    ) {
        if self.git_net_job.is_some() {
            // Queue feels laggy — report busy instead of blocking the click.
            self.set_status("Working… (previous task still running)");
            return;
        }
        // Also avoid overlapping with an LFS job that mutates the worktree.
        if self.lfs_job.is_some() {
            self.set_status("Wait for the Git LFS task to finish first.");
            return;
        }
        let (tx, rx) = mpsc::channel();
        let ctx = ctx.clone();
        let label = label.into();
        // Show feedback before the worker even starts.
        self.status_msg = format!("{label}…");
        self.error_msg.clear();
        std::thread::Builder::new()
            .name("quickgit-git".into())
            .spawn(move || {
                let _ = tx.send(work());
                ctx.request_repaint();
            })
            .ok();
        self.git_net_job = Some(GitNetJob { label, refresh, rx });
    }

    /// Local stage/commit/status work — same worker path as network ops.
    fn start_local_git(
        &mut self,
        ctx: &egui::Context,
        label: impl Into<String>,
        work: impl FnOnce() -> Result<String, String> + Send + 'static,
    ) {
        self.start_git_net_job(ctx, label, true, work);
    }

    fn poll_git_net_job(&mut self) {
        let Some(job) = self.git_net_job.as_ref() else {
            return;
        };
        let refresh = job.refresh;
        let result = match job.rx.try_recv() {
            Err(TryRecvError::Empty) => return,
            Ok(result) => result,
            Err(TryRecvError::Disconnected) => Err("Git task stopped unexpectedly".into()),
        };
        self.git_net_job = None;
        match result {
            Ok(msg) => {
                self.set_status(msg);
                if refresh {
                    // Status only — remotes/history refresh on demand when opened.
                    self.status_loaded = false;
                    self.diff_loaded = false;
                    self.commits_loaded = false;
                    self.refresh_status();
                    if self.panel == Panel::History || self.panel == Panel::Status {
                        self.refresh_diff();
                    }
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

        let run_completed =
            self.watched_run.as_ref().and_then(|r| r.status.as_deref()) == Some("completed");
        // Completed runs still need one jobs fetch — otherwise the detail view
        // stays on "Loading jobs…" forever when Open is pressed on a finished run.
        if run_completed && !self.watched_jobs.is_empty() {
            return;
        }

        if self.bg_watch_busy {
            // Still waiting on the worker — schedule a light wake-up.
            ctx.request_repaint_after(Duration::from_millis(250));
            return;
        }

        let should = match self.watch_last_poll {
            None => true,
            // Jobs still missing: retry every 1.5s (covers opening an already-completed run).
            Some(t) if self.watched_jobs.is_empty() => t.elapsed() >= Duration::from_millis(1500),
            Some(t) => t.elapsed() >= Duration::from_secs(3),
        };
        if !should {
            let wake = if self.watched_jobs.is_empty() {
                Duration::from_millis(500)
            } else {
                Duration::from_secs(1)
            };
            ctx.request_repaint_after(wake);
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
        if let Some(path) = native_dialogs::save_file("Create new file", &dir) {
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

    fn fm_import_file(&mut self) {
        let Some(dest_dir) = self.fm_abs() else {
            return;
        };
        if let Some(src) = native_dialogs::pick_file("Import local file into this folder") {
            self.upload_into(&dest_dir, &[src]);
        } else {
            let _ = dest_dir;
            self.open_device_picker(
                DevicePickerKind::ImportFile,
                "Upload into repository (same names overwrite)",
            );
        }
    }

    fn fm_import_folder(&mut self) {
        let Some(dest_dir) = self.fm_abs() else {
            return;
        };
        if let Some(src) = native_dialogs::pick_folder("Import local folder into this folder") {
            self.upload_into(&dest_dir, &[src]);
        } else {
            let _ = dest_dir;
            self.open_device_picker(
                DevicePickerKind::ImportFolder,
                "Upload folder(s) (same names overwrite)",
            );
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

impl QuickGitApp {
    fn accent_color(_dark: bool) -> egui::Color32 {
        crate::ui::theme::current().accent
    }

    fn muted_color(_dark: bool) -> egui::Color32 {
        crate::ui::theme::current().muted
    }

    fn page_title(ui: &mut egui::Ui, title: &str, _dark: bool) {
        ui.add_space(4.0);
        ui.label(
            egui::RichText::new(title)
                .size(22.0_f32)
                .strong()
                .color(crate::ui::theme::current().text),
        );
        ui.add_space(6.0);
        ui.separator();
        ui.add_space(8.0);
    }

    /// Filled primary button matching Kotlin Chromebook chrome (light accent pill).
    fn primary_button(ui: &mut egui::Ui, label: &str) -> egui::Response {
        let pal = crate::ui::theme::current();
        // Fill the width only when the button has a line to itself. In a row,
        // stretching it pushes every sibling off a phone screen, and the
        // overflow then widens all the widgets drawn below it.
        let fill_line = !ui.layout().is_horizontal() && ui.available_width() < 420.0;
        let min_w = if fill_line {
            ui.available_width().max(0.0)
        } else {
            0.0
        };
        ui.add(
            egui::Button::new(
                egui::RichText::new(label)
                    .color(pal.on_accent)
                    .size(13.5_f32),
            )
            .fill(pal.accent)
            .rounding(egui::Rounding::same(18.0_f32))
            .min_size(egui::vec2(min_w, 32.0_f32)),
        )
    }

    /// Secondary button — tonal fill, no outline.
    fn outline_button(ui: &mut egui::Ui, label: &str) -> egui::Response {
        let pal = crate::ui::theme::current();
        ui.add(
            egui::Button::new(egui::RichText::new(label).color(pal.text).size(13.5_f32))
                .fill(pal.card)
                .stroke(egui::Stroke::NONE)
                .rounding(egui::Rounding::same(18.0_f32))
                .min_size(egui::vec2(0.0_f32, 32.0_f32)),
        )
    }

    /// On phone: icon-only control with tooltip. On wider chrome: labeled outline button.
    fn phone_outline_action(
        ui: &mut egui::Ui,
        phone: bool,
        icon: crate::ui::chrome_icons::ChromeIcon,
        label: &str,
    ) -> egui::Response {
        let pal = crate::ui::theme::current();
        if phone {
            crate::ui::chrome_icons::chrome_icon_button(
                ui, icon, 36.0, label, false, true, pal.accent,
            )
        } else {
            Self::outline_button(ui, label)
        }
    }

    /// On phone: icon-only primary-tint control. On wider chrome: labeled primary button.
    fn phone_primary_action(
        ui: &mut egui::Ui,
        phone: bool,
        icon: crate::ui::chrome_icons::ChromeIcon,
        label: &str,
    ) -> egui::Response {
        let pal = crate::ui::theme::current();
        if phone {
            crate::ui::chrome_icons::chrome_icon_button(
                ui, icon, 40.0, label, true, true, pal.accent,
            )
        } else {
            Self::primary_button(ui, label)
        }
    }

    /// Selected chip (filled accent) used in filter rows.
    fn chip_selected(ui: &mut egui::Ui, label: &str) -> egui::Response {
        let pal = crate::ui::theme::current();
        ui.add(
            egui::Button::new(
                egui::RichText::new(label)
                    .color(pal.on_accent)
                    .size(12.5_f32),
            )
            .fill(pal.accent)
            .rounding(egui::Rounding::same(14.0_f32))
            .min_size(egui::vec2(0.0_f32, 28.0_f32)),
        )
    }

    /// Unselected chip — tonal fill, no outline.
    fn chip_outline(ui: &mut egui::Ui, label: &str) -> egui::Response {
        let pal = crate::ui::theme::current();
        ui.add(
            egui::Button::new(egui::RichText::new(label).color(pal.text).size(12.5_f32))
                .fill(pal.card)
                .stroke(egui::Stroke::NONE)
                .rounding(egui::Rounding::same(14.0_f32))
                .min_size(egui::vec2(0.0_f32, 28.0_f32)),
        )
    }

    /// Card frame matching Kotlin Chromebook panel cards.
    fn chrome_card(ui: &mut egui::Ui, content: impl FnOnce(&mut egui::Ui)) -> egui::Response {
        let pal = crate::ui::theme::current();
        egui::Frame::none()
            .fill(pal.panel)
            .rounding(egui::Rounding::same(12.0_f32))
            .stroke(egui::Stroke::NONE)
            .inner_margin(egui::Margin::same(16.0_f32))
            .show(ui, |ui| {
                // Otherwise each card shrinks to its longest line.
                ui.set_width(ui.available_width());
                content(ui);
            })
            .response
    }

    /// Centered dialog card for workspace panels in Chromebook mode.
    /// Content scrolls when it exceeds the available viewport height.
    /// Columns side by side, or stacked top to bottom on a phone.
    fn split(
        ui: &mut egui::Ui,
        stacked: bool,
        count: usize,
        mut column: impl FnMut(usize, &mut egui::Ui),
    ) {
        if stacked {
            for i in 0..count {
                let drawn = ui.push_id(i, |ui| column(i, ui)).response.rect;
                // Skip the divider under a section that drew nothing.
                if drawn.height() > 0.0 {
                    ui.add_space(8.0);
                    ui.separator();
                }
            }
        } else {
            ui.columns(count, |cols| {
                for (i, col) in cols.iter_mut().enumerate() {
                    column(i, col);
                }
            });
        }
    }

    fn chrome_dialog(
        ui: &mut egui::Ui,
        title: &str,
        max_w: f32,
        content: impl FnOnce(&mut egui::Ui),
    ) {
        let pal = crate::ui::theme::current();
        let avail = ui.available_size();
        let w = max_w.min(avail.x - 44.0_f32).max(280.0_f32);
        // Lowest y the card may reach. It is an absolute position, so everything
        // drawn above the scrolling body (spacer, padding, title) can be measured
        // from the cursor below instead of being guessed with a constant.
        let limit = ui.cursor().top() + avail.y;
        ui.vertical_centered(|ui| {
            ui.add_space((avail.y * 0.04_f32).min(24.0_f32));
            egui::Frame::none()
                .fill(pal.panel)
                .rounding(egui::Rounding::same(16.0_f32))
                .stroke(egui::Stroke::NONE)
                .inner_margin(egui::Margin::symmetric(20.0_f32, 16.0_f32))
                .show(ui, |ui| {
                    ui.set_width(w);
                    ui.label(
                        egui::RichText::new(title)
                            .size(18.0_f32)
                            .strong()
                            .color(pal.text),
                    );
                    ui.add_space(12.0_f32);
                    // What is left after the title, less the card's bottom margin
                    // (16) and a gap so the rounded edge stays on screen.
                    let body_h = (limit - ui.cursor().top() - 28.0_f32).max(80.0_f32);
                    // Scroll the body so Credentials / Settings / Clone fit short windows.
                    egui::ScrollArea::vertical()
                        .id_salt("chrome_dialog_scroll")
                        .auto_shrink([false, true])
                        .max_height(body_h)
                        .show(ui, |ui| {
                            ui.set_width(w - 8.0_f32);
                            // Left-align form content (outer vertical_centered centers short labels).
                            ui.with_layout(
                                egui::Layout::top_down(egui::Align::Min).with_cross_justify(true),
                                |ui| {
                                    ui.set_min_width(w - 8.0_f32);
                                    content(ui);
                                },
                            );
                            Self::keep_focus_visible(ui);
                            // Keeps the last button clear of the scroll clip edge.
                            ui.add_space(6.0_f32);
                        });
                });
        });
    }

    /// Scroll the focused widget back into view when focus moves or the viewport
    /// changes height, as it does when the on-screen keyboard opens. Call at the
    /// end of a scroll area's content.
    fn keep_focus_visible(ui: &mut egui::Ui) {
        let focused = ui.memory(|m| m.focused());
        let now = (focused, ui.clip_rect().height().round() as i32);
        let key = ui.id().with("keep_focus_visible");
        // Only on a change: doing this every frame would stop the user scrolling
        // away from a focused field.
        if ui.data_mut(|d| d.get_temp::<(Option<egui::Id>, i32)>(key)) == Some(now) {
            return;
        }
        ui.data_mut(|d| d.insert_temp(key, now));
        if let Some(response) = focused.and_then(|id| ui.ctx().read_response(id)) {
            // Only widgets inside this area; `None` scrolls no further than needed.
            if ui.min_rect().intersects(response.rect) {
                ui.scroll_to_rect(response.rect.expand(8.0), None);
            }
        }
    }

    /// Keep the soft keyboard up for as long as a text field has focus.
    ///
    /// egui only asks for the keyboard while the focused field is on screen. The
    /// keyboard shrinks the window, which can push the field out of view for a
    /// frame or two, so the keyboard closed itself as soon as it opened.
    fn hold_keyboard(ctx: &egui::Context) {
        if !ctx.wants_keyboard_input() {
            return;
        }
        let rect = ctx.screen_rect();
        ctx.output_mut(|o| {
            o.ime.get_or_insert(egui::output::IMEOutput {
                rect,
                cursor_rect: rect,
            });
        });
    }

    /// Full-screen dim behind a modal card. Blocks interaction with widgets
    /// underneath (Middle layer) without competing with the Foreground card.
    /// Returns true when the user clicked outside the given card rect or pressed Escape.
    fn modal_dim_wants_close(
        &mut self,
        ctx: &egui::Context,
        id: &str,
        card_rect: egui::Rect,
    ) -> bool {
        let screen = ctx.screen_rect();
        egui::Area::new(egui::Id::new(id))
            .order(egui::Order::Middle)
            .fixed_pos(screen.min)
            .interactable(true)
            .show(ctx, |ui| {
                ui.painter()
                    .rect_filled(screen, 0.0, egui::Color32::from_black_alpha(140));
                // Absorb pointer hits so widgets under the modal stay inert.
                let _ = ui.allocate_rect(screen, egui::Sense::click());
            });

        let escape = ctx.input(|i| i.key_pressed(egui::Key::Escape));
        // The tap that opened the modal is still in the pointer stream this frame.
        // Suppress outside-close until the pointer is fully up again.
        if self.modal_suppress_outside {
            let still_down = ctx.input(|i| i.pointer.any_down() || i.pointer.any_click());
            if !still_down {
                self.modal_suppress_outside = false;
            }
            if escape {
                ctx.memory_mut(|m| {
                    if let Some(id) = m.focused() {
                        m.surrender_focus(id);
                    }
                });
                self.modal_suppress_outside = false;
                return true;
            }
            return false;
        }
        let outside = ctx.input(|i| {
            i.pointer.any_click()
                && i.pointer
                    .interact_pos()
                    .map(|p| !card_rect.contains(p))
                    .unwrap_or(false)
        });
        if escape || outside {
            // Drop text-field focus so the next screen is not stuck "active".
            ctx.memory_mut(|m| {
                if let Some(id) = m.focused() {
                    m.surrender_focus(id);
                }
            });
            true
        } else {
            false
        }
    }

    fn clear_modal_overlays(&mut self) {
        self.git_actions_step = None;
        self.show_run_workflow = false;
        self.show_add_remote = false;
        self.show_new_repo = false;
        self.theme_picker_open = false;
        self.modal_suppress_outside = false;
    }

    fn nav_item(ui: &mut egui::Ui, selected: bool, label: &str, dark: bool) -> egui::Response {
        let accent = Self::accent_color(dark);
        let full = ui.available_width();
        let (rect, response) = ui.allocate_exact_size(egui::vec2(full, 32.0), egui::Sense::click());

        let fill = if selected {
            crate::ui::theme::tint(36)
        } else if response.hovered() {
            crate::ui::theme::current().card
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
        } else {
            crate::ui::theme::current().text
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
    fn is_repo_panel(panel: Panel) -> bool {
        !matches!(
            panel,
            Panel::Home
                | Panel::Clone
                | Panel::Browse
                | Panel::Search
                | Panel::Credentials
                | Panel::Profile
                | Panel::Settings
                | Panel::AppLog
        )
    }

    /// Reconcile the browser tabs with the open repositories.
    fn sync_chrome_tabs(&mut self) {
        let open = &self.open_tabs;
        self.chrome_tabs.retain(|t| {
            t.as_ref()
                .map_or(true, |p| open.iter().any(|r| &r.path == p))
        });
        if self.chrome_tabs.is_empty() {
            self.chrome_tabs.push(None);
        }
        self.chrome_active = self.chrome_active.min(self.chrome_tabs.len() - 1);
        let Some(path) = self
            .active_tab
            .and_then(|i| self.open_tabs.get(i))
            .map(|r| r.path.clone())
        else {
            return;
        };
        if !Self::is_repo_panel(self.panel) {
            return;
        }
        if self.chrome_tabs[self.chrome_active].as_ref() == Some(&path) {
            return;
        }
        if let Some(i) = self
            .chrome_tabs
            .iter()
            .position(|t| t.as_ref() == Some(&path))
        {
            self.chrome_active = i;
        } else if self.chrome_tabs[self.chrome_active].is_none() {
            // Opening from a "Repos" tab turns that tab into the repository.
            self.chrome_tabs[self.chrome_active] = Some(path);
        } else {
            self.chrome_tabs.push(Some(path));
            self.chrome_active = self.chrome_tabs.len() - 1;
        }
    }

    fn show_panel(&mut self, panel: Panel) {
        // Material: Clone lives inside Browse & Clone.
        let panel = if self.prefs.is_material_layout() && panel == Panel::Clone {
            Panel::Browse
        } else {
            panel
        };
        self.panel = panel;
        self.material_more_open = false;
        self.ensure_panel_data(panel);
    }

    fn select_chrome_tab(&mut self, i: usize) {
        self.chrome_active = i;
        let found = self.chrome_tabs[i]
            .as_ref()
            .and_then(|p| self.open_tabs.iter().position(|r| &r.path == p));
        match found {
            Some(idx) => {
                self.activate_tab(idx);
                self.show_panel(Panel::Status);
            }
            None => self.panel = Panel::Home,
        }
    }

    fn close_chrome_tab(&mut self, i: usize) {
        let was_active = i == self.chrome_active;
        let previous = self.panel;
        let closed = if self.chrome_tabs.len() == 1 {
            self.chrome_tabs[0].take()
        } else {
            self.chrome_tabs.remove(i)
        };
        if i < self.chrome_active {
            self.chrome_active -= 1;
        }
        self.chrome_active = self.chrome_active.min(self.chrome_tabs.len() - 1);
        if let Some(idx) = closed.and_then(|p| self.open_tabs.iter().position(|r| r.path == p)) {
            self.close_tab_at(idx);
        }
        if was_active {
            self.select_chrome_tab(self.chrome_active);
        } else {
            self.panel = previous;
        }
    }

    /// Same structure and menu entries as the Kotlin Chromebook shell.
    fn ui_chromebook_toolbar(&mut self, ui: &mut egui::Ui) {
        use crate::ui::chrome_icons::ChromeIcon as I;
        use crate::ui::chromebook_shell::{title_bar, MenuItem, ShellAction};

        self.sync_chrome_tabs();
        let titles: Vec<String> = self
            .chrome_tabs
            .iter()
            .map(|t| {
                t.as_ref()
                    .and_then(|p| self.open_tabs.iter().find(|r| &r.path == p))
                    .map_or_else(|| "Repos".to_string(), |r| r.name.clone())
            })
            .collect();

        let in_repo = self.repo.is_some() && Self::is_repo_panel(self.panel);
        let entries: &[(&str, I, Panel)] = if in_repo {
            // Match Kotlin repository menu (Remotes lives inside Branches).
            &[
                ("Changes", I::Status, Panel::Status),
                ("Files", I::Files, Panel::Files),
                ("Branches", I::Branches, Panel::Branches),
                ("Issues", I::Issues, Panel::Issues),
                ("PRs", I::Pulls, Panel::Pulls),
                ("Actions", I::Actions, Panel::Actions),
                ("Releases", I::Releases, Panel::Releases),
                ("Wiki", I::Wiki, Panel::Wiki),
                ("History", I::History, Panel::History),
            ]
        } else if self.prefs.is_material_layout() {
            // Material: Clone is merged into Browse — no separate menu entry.
            &[
                ("Repos", I::Files, Panel::Home),
                ("Browse", I::Remotes, Panel::Browse),
                ("Search", I::History, Panel::Search),
                ("Profiles", I::Home, Panel::Profile),
                ("Settings", I::Settings, Panel::Settings),
                ("Credentials", I::Status, Panel::Credentials),
            ]
        } else {
            // Match Kotlin App menu order from Chromebook shell screenshots.
            &[
                ("Repos", I::Files, Panel::Home),
                ("Clone", I::Plus, Panel::Clone),
                ("Browse", I::Remotes, Panel::Browse),
                ("Search", I::History, Panel::Search),
                ("Profiles", I::Home, Panel::Profile),
                ("Settings", I::Settings, Panel::Settings),
                ("Credentials", I::Status, Panel::Credentials),
            ]
        };
        let items: Vec<MenuItem> = entries
            .iter()
            .map(|&(label, icon, panel)| MenuItem {
                icon,
                label,
                selected: self.panel == panel,
            })
            .collect();
        let header = if in_repo { "Repository" } else { "App" };

        let hide_side = self.prefs.is_material_layout() && self.phone;
        let home_after_tabs = self.prefs.is_material_layout();
        match title_bar(
            ui,
            &titles,
            self.chrome_active,
            header,
            &items,
            self.phone,
            hide_side,
            home_after_tabs,
        ) {
            Some(ShellAction::Select(i)) => self.select_chrome_tab(i),
            Some(ShellAction::Close(i)) => self.close_chrome_tab(i),
            Some(ShellAction::NewTab) => {
                self.chrome_tabs.push(None);
                self.chrome_active = self.chrome_tabs.len() - 1;
                self.panel = Panel::Home;
            }
            Some(ShellAction::Home) => {
                self.show_panel(Panel::Home);
            }
            Some(ShellAction::Menu(i)) => self.show_panel(entries[i].2),
            Some(ShellAction::Back) => self.panel = Panel::Home,
            None => {}
        }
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

/// Upper bound on remembered panels; older entries are dropped.
const NAV_HISTORY_LIMIT: usize = 32;

impl QuickGitApp {
    /// Let the platform shell supply the system clipboard.
    pub fn set_clipboard_reader(&mut self, reader: ClipboardReader) {
        self.clipboard = Some(reader);
    }

    /// Let the platform shell receive text the UI wants to copy.
    pub fn set_clipboard_writer(&mut self, writer: ClipboardWriter) {
        self.clipboard_writer = Some(writer);
    }

    /// Platform reports whether All files access is granted (Android).
    pub fn set_storage_access_checker(&mut self, checker: Box<dyn Fn() -> bool + Send>) {
        self.storage_access_checker = Some(checker);
    }

    /// Platform opens Settings for All files access (Android).
    pub fn set_storage_access_requester(&mut self, requester: Box<dyn Fn() + Send>) {
        self.storage_access_requester = Some(requester);
    }

    /// Platform MediaStore / SAF-style directory listing to find files readdir misses.
    #[allow(clippy::type_complexity)]
    pub fn set_device_dir_supplement(
        &mut self,
        lister: Box<dyn Fn(&Path) -> Vec<(PathBuf, String, bool)> + Send>,
    ) {
        self.device_dir_supplement = Some(lister);
    }

    /// Open URLs with an in-app browser (Chrome Custom Tabs on Android).
    pub fn set_url_opener(&mut self, opener: Box<dyn Fn(&str) + Send>) {
        self.url_opener = Some(opener);
    }

    /// Save a file into the public Downloads folder (MediaStore on Android).
    #[allow(clippy::type_complexity)]
    pub fn set_download_saver(
        &mut self,
        saver: Box<dyn Fn(&str, &[u8]) -> Result<PathBuf, String> + Send>,
    ) {
        self.download_saver = Some(saver);
    }

    /// Open a URL in the in-app browser overlay (+ platform Custom Tabs when available).
    fn open_in_app_browser(&mut self, title: &str, url: &str) {
        if url.is_empty() {
            self.error_msg = "No URL to open.".into();
            return;
        }
        self.in_app_browser = Some(InAppBrowser {
            title: title.to_string(),
            url: url.to_string(),
        });
        if let Some(ref opener) = self.url_opener {
            opener(url);
        } else {
            let _ = open::that(url);
        }
    }

    fn has_all_files_access(&self) -> bool {
        self.storage_access_checker
            .as_ref()
            .map(|f| f())
            .unwrap_or(true) // desktop: treat as granted
    }

    fn request_all_files_access(&self) {
        if let Some(ref req) = self.storage_access_requester {
            req();
        }
    }

    /// Preferred shared-storage root for the device file manager.
    fn device_storage_root() -> PathBuf {
        Self::device_storage_roots()
            .into_iter()
            .next()
            .unwrap_or_else(|| PathBuf::from("/"))
    }

    /// All readable storage roots (primary + secondary volumes), Kotlin parity.
    fn device_storage_roots() -> Vec<PathBuf> {
        let mut roots = Vec::new();
        let candidates = ["/storage/emulated/0", "/sdcard", "/storage/self/primary"];
        for c in candidates {
            let p = PathBuf::from(c);
            if p.is_dir() && !roots.iter().any(|r| r == &p) {
                roots.push(p);
            }
        }
        // Secondary volumes under /storage/<uuid>
        if let Ok(rd) = fs::read_dir("/storage") {
            for ent in rd.flatten() {
                let name = ent.file_name().to_string_lossy().into_owned();
                if name == "emulated" || name == "self" || name.starts_with('.') {
                    continue;
                }
                let p = ent.path();
                if p.is_dir() && !roots.iter().any(|r| r == &p) {
                    roots.push(p);
                }
            }
        }
        if roots.is_empty() {
            if let Ok(home) = std::env::var("HOME") {
                let p = PathBuf::from(home);
                if p.is_dir() {
                    roots.push(p);
                }
            }
        }
        if roots.is_empty() {
            roots.push(PathBuf::from("/"));
        }
        roots
    }

    fn open_device_picker(&mut self, kind: DevicePickerKind, title: &str) {
        self.open_device_picker_with_hint(kind, title, "");
    }

    fn open_device_picker_with_hint(&mut self, kind: DevicePickerKind, title: &str, hint: &str) {
        // Prefer the public Download folder for uploads so files are easier to find.
        let cwd = match kind {
            DevicePickerKind::ImportFile | DevicePickerKind::ImportFolder => {
                Self::device_download_dir().unwrap_or_else(Self::device_storage_root)
            }
            DevicePickerKind::OpenRepo => Self::device_storage_root(),
        };
        // Without All files access, Android often only exposes folders via readdir.
        if matches!(
            kind,
            DevicePickerKind::ImportFile | DevicePickerKind::ImportFolder
        ) && !self.has_all_files_access()
        {
            self.request_all_files_access();
        }
        let mut picker = DevicePicker {
            kind,
            title: title.to_string(),
            hint: hint.to_string(),
            cwd: cwd.clone(),
            entries: Vec::new(),
            selected: HashSet::new(),
            cursor: None,
            error: String::new(),
        };
        let extras = self.device_dir_extras(&picker.cwd);
        Self::device_picker_load_entries(&mut picker, &extras);
        self.device_picker = Some(picker);
    }

    /// Public Download folder when it exists on the device.
    fn device_download_dir() -> Option<PathBuf> {
        for c in [
            "/storage/emulated/0/Download",
            "/sdcard/Download",
            "/storage/emulated/0/Downloads",
            "/sdcard/Downloads",
        ] {
            let p = PathBuf::from(c);
            if p.is_dir() {
                return Some(p);
            }
        }
        None
    }

    fn device_dir_extras(&self, dir: &Path) -> Vec<(PathBuf, String, bool)> {
        self.device_dir_supplement
            .as_ref()
            .map(|f| f(dir))
            .unwrap_or_default()
    }

    fn device_picker_reload(&self, picker: &mut DevicePicker) {
        let extras = self.device_dir_extras(&picker.cwd);
        Self::device_picker_load_entries(picker, &extras);
    }

    fn device_picker_load_entries(picker: &mut DevicePicker, extras: &[(PathBuf, String, bool)]) {
        picker.entries.clear();
        picker.error.clear();
        let rd = match fs::read_dir(&picker.cwd) {
            Ok(rd) => rd,
            Err(e) => {
                picker.error = format!(
                    "Cannot list {}: {e}. Grant All files access if prompted.",
                    picker.cwd.display()
                );
                return;
            }
        };
        let mut entries = Vec::new();
        let mut seen = HashSet::new();
        for ent in rd.flatten() {
            let path = ent.path();
            let name = ent.file_name().to_string_lossy().into_owned();
            // Hidden files can be uploaded. Git metadata never can.
            if name == ".git" || name == "." || name == ".." {
                continue;
            }
            // Prefer DirEntry file_type — more reliable than path.is_dir() on Android
            // when some metadata paths are restricted.
            let is_dir = ent
                .file_type()
                .map(|ft| ft.is_dir())
                .unwrap_or_else(|_| path.is_dir());
            seen.insert(path.clone());
            entries.push(DeviceFmEntry { path, name, is_dir });
        }

        // MediaStore / platform supplement can surface files that readdir hid.
        for (path, name, is_dir) in extras {
            if name == ".git" || name == "." || name == ".." {
                continue;
            }
            if seen.insert(path.clone()) {
                entries.push(DeviceFmEntry {
                    path: path.clone(),
                    name: name.clone(),
                    is_dir: *is_dir,
                });
            }
        }

        // ImportFile: show files first so they are not buried under many folders.
        // Other modes: folders first (navigation).
        let files_first = matches!(picker.kind, DevicePickerKind::ImportFile);
        entries.sort_by(|a, b| match (a.is_dir, b.is_dir, files_first) {
            (false, true, true) => std::cmp::Ordering::Less,
            (true, false, true) => std::cmp::Ordering::Greater,
            (true, false, false) => std::cmp::Ordering::Less,
            (false, true, false) => std::cmp::Ordering::Greater,
            _ => a.name.to_lowercase().cmp(&b.name.to_lowercase()),
        });
        picker.entries = entries;

        let file_count = picker.entries.iter().filter(|e| !e.is_dir).count();
        if file_count == 0
            && matches!(picker.kind, DevicePickerKind::ImportFile)
            && picker.error.is_empty()
        {
            picker.error = format!(
                "No files visible in {}. Grant All files access (button above), then tap Refresh. Android hides shared-storage files from apps without that permission.",
                picker.cwd.display()
            );
        }
    }

    fn device_picker_go_up(&self, picker: &mut DevicePicker) {
        if let Some(parent) = picker.cwd.parent() {
            if parent.as_os_str().is_empty() {
                return;
            }
            picker.cwd = parent.to_path_buf();
            picker.selected.clear();
            picker.cursor = None;
            self.device_picker_reload(picker);
        }
    }

    fn device_picker_enter(&self, picker: &mut DevicePicker, path: PathBuf) {
        if path.is_dir() {
            picker.cwd = path;
            picker.selected.clear();
            picker.cursor = None;
            self.device_picker_reload(picker);
        }
    }

    /// Confirm the device picker selection and run the pending action.
    fn device_picker_confirm(&mut self) {
        let Some(picker) = self.device_picker.take() else {
            return;
        };
        match picker.kind {
            DevicePickerKind::OpenRepo => {
                let path = picker
                    .cursor
                    .clone()
                    .or_else(|| picker.selected.iter().next().cloned())
                    .unwrap_or_else(|| picker.cwd.clone());
                if path.is_dir() {
                    self.try_open_path(path);
                } else {
                    self.error_msg = "Select a folder that is a Git repository.".into();
                }
            }
            DevicePickerKind::ImportFile => {
                // Multi-select on device only: copy into the current repo folder.
                // Same basename replaces existing files/folders automatically.
                let mut items: Vec<PathBuf> = picker.selected.iter().cloned().collect();
                if items.is_empty() {
                    if let Some(c) = picker.cursor.clone() {
                        items.push(c);
                    }
                }
                if items.is_empty() {
                    self.error_msg = "Select one or more files or folders to upload.".into();
                    return;
                }
                let Some(dest_dir) = self.fm_abs() else {
                    return;
                };
                self.upload_into(&dest_dir, &items);
            }
            DevicePickerKind::ImportFolder => {
                let folders: Vec<PathBuf> = if !picker.selected.is_empty() {
                    picker
                        .selected
                        .iter()
                        .filter(|p| p.is_dir())
                        .cloned()
                        .collect()
                } else if let Some(c) = picker.cursor.filter(|p| p.is_dir()) {
                    vec![c]
                } else {
                    // Current directory as the folder to import (if not storage root)
                    vec![picker.cwd.clone()]
                };
                let Some(dest_dir) = self.fm_abs() else {
                    return;
                };
                self.upload_into(&dest_dir, &folders);
            }
        }
    }

    /// Merge `sources` into `dest_dir`, then stage every file that was written.
    fn upload_into(&mut self, dest_dir: &Path, sources: &[PathBuf]) {
        let mut written = Vec::new();
        let mut errors = Vec::new();
        for src in sources {
            let dest = dest_dir.join(src.file_name().unwrap_or("imported".as_ref()));
            match copy_merge(src, &dest) {
                Ok(upload) => {
                    written.extend(upload.written);
                    errors.extend(upload.failed);
                }
                Err(e) => errors.push(format!("{}: {e}", src.display())),
            }
        }
        let mut msg = format!("Uploaded {} file(s).", written.len());
        if let Some(repo) = self.repo.as_ref() {
            match CommitService::stage_uploaded(repo, &written) {
                Ok(0) => msg.push_str(" Staged."),
                Ok(n) => msg.push_str(&format!(" Staged all but {n} ignored by .gitignore.")),
                Err(e) => errors.push(format!("staging: {e}")),
            }
        }
        self.status_msg = msg;
        self.error_msg = errors.join("; ");
        self.refresh_fm();
        self.refresh_after_worktree_change();
    }

    /// In-app browser overlay: shows the live URL chrome and re-opens Custom Tabs.
    fn ui_in_app_browser(&mut self, ctx: &egui::Context) {
        let Some(browser) = self.in_app_browser.clone() else {
            return;
        };
        let mut close = false;
        let mut reopen = false;
        let safe = ctx.available_rect();
        egui::Area::new(egui::Id::new("in_app_browser"))
            .order(egui::Order::Foreground)
            .fixed_pos(safe.min)
            .constrain_to(safe)
            .show(ctx, |ui| {
                ui.set_min_size(safe.size());
                ui.set_max_size(safe.size());
                let pal = crate::ui::theme::current();
                egui::Frame::none()
                    .fill(pal.bg)
                    .inner_margin(egui::Margin::symmetric(12.0, 10.0))
                    .show(ui, |ui| {
                        ui.horizontal(|ui| {
                            if crate::ui::chrome_icons::chrome_icon_button(
                                ui,
                                crate::ui::chrome_icons::ChromeIcon::Back,
                                32.0,
                                "Back",
                                false,
                                true,
                                pal.accent,
                            )
                            .clicked()
                            {
                                close = true;
                            }
                            ui.vertical(|ui| {
                                ui.label(
                                    egui::RichText::new(&browser.title)
                                        .size(16.0)
                                        .strong()
                                        .color(pal.text),
                                );
                                ui.label(
                                    egui::RichText::new(&browser.url)
                                        .size(11.5)
                                        .color(pal.muted),
                                );
                            });
                        });
                        ui.add_space(12.0);
                        ui.label(
                            egui::RichText::new(
                                "Live GitHub Actions page opens in an in-app browser tab. Use Back here when you are done watching.",
                            )
                            .size(13.0)
                            .color(pal.muted),
                        );
                        ui.add_space(16.0);
                        if Self::primary_button(ui, "Open live page").clicked() {
                            reopen = true;
                        }
                        ui.add_space(8.0);
                        if Self::outline_button(ui, "Close").clicked() {
                            close = true;
                        }
                    });
            });
        if reopen {
            if let Some(ref opener) = self.url_opener {
                opener(&browser.url);
            } else {
                let _ = open::that(&browser.url);
            }
        }
        if close {
            self.in_app_browser = None;
        }
    }

    /// Draw the full-screen device file manager overlay when open.
    fn ui_device_picker(&mut self, ctx: &egui::Context) {
        if self.device_picker.is_none() {
            return;
        }
        let mut close = false;
        let mut confirm = false;
        let mut use_cwd = false;
        let mut go_up = false;
        let mut enter: Option<PathBuf> = None;
        let mut toggle: Option<PathBuf> = None;
        let mut select_all = false;
        let mut request_perm = false;
        let mut refresh = false;
        let mut jump_root: Option<PathBuf> = None;

        // Stay inside AndroidShell system-bar padding — not under status / nav bars.
        let safe = ctx.available_rect();
        egui::Area::new(egui::Id::new("device_file_manager"))
            .order(egui::Order::Foreground)
            .fixed_pos(safe.min)
            .constrain_to(safe)
            .show(ctx, |ui| {
                ui.set_min_size(safe.size());
                ui.set_max_size(safe.size());
                let pal = crate::ui::theme::current();
                let narrow = safe.width() < 600.0;
                egui::Frame::none()
                    .fill(pal.bg)
                    .inner_margin(egui::Margin::symmetric(12.0, 10.0))
                    .show(ui, |ui| {
                        let Some(picker) = self.device_picker.as_ref() else {
                            return;
                        };
                        ui.set_min_width((safe.width() - 24.0).max(0.0));
                        ui.with_layout(
                            egui::Layout::top_down(egui::Align::Min).with_cross_justify(true),
                            |ui| {
                                ui.horizontal(|ui| {
                                    // Right to left: reserve Cancel first. A title laid out
                                    // first never wraps and runs underneath the button.
                                    ui.with_layout(
                                        egui::Layout::right_to_left(egui::Align::Min),
                                        |ui| {
                                            if Self::outline_button(ui, "Cancel").clicked() {
                                                close = true;
                                            }
                                            ui.add(
                                                egui::Label::new(
                                                    egui::RichText::new(&picker.title)
                                                        .size(17.0)
                                                        .strong()
                                                        .color(pal.text),
                                                )
                                                .wrap(),
                                            );
                                        },
                                    );
                                });
                                if !picker.hint.is_empty() {
                                    ui.label(
                                        egui::RichText::new(&picker.hint)
                                            .size(12.0)
                                            .color(pal.accent),
                                    );
                                }

                                // Always show permission controls on Android-style
                                // pickers so the user can open Settings even if the
                                // grant check is wrong or the banner was easy to miss.
                                let storage_checker_present =
                                    self.storage_access_checker.is_some();
                                if storage_checker_present
                                    || matches!(
                                        picker.kind,
                                        DevicePickerKind::ImportFile
                                            | DevicePickerKind::ImportFolder
                                    )
                                {
                                    let granted = self.has_all_files_access();
                                    ui.add_space(6.0);
                                    if granted {
                                        ui.label(
                                            egui::RichText::new("All files access: granted")
                                                .size(12.0)
                                                .color(pal.muted),
                                        );
                                    } else {
                                        ui.label(
                                            egui::RichText::new(
                                                "Android hides shared-storage files without All files access. Tap the button, enable access for QuickGitNext, then Refresh.",
                                            )
                                            .size(12.0)
                                            .color(pal.muted),
                                        );
                                        ui.add_space(4.0);
                                        if Self::primary_button(ui, "All files access").clicked()
                                        {
                                            request_perm = true;
                                        }
                                    }
                                    // Still offer the button when granted so the user
                                    // can reopen Settings if access was revoked.
                                    if granted
                                        && Self::outline_button(ui, "All files access…").clicked()
                                    {
                                        request_perm = true;
                                    }
                                    ui.add_space(4.0);
                                    ui.separator();
                                }

                                ui.label(
                                    egui::RichText::new(
                                        "Files are listed first when uploading. Check items to multi-select, then Upload. Tap Open on a folder to browse into it. Scroll if the list is long.",
                                    )
                                    .size(12.0)
                                    .color(pal.muted),
                                );
                                ui.add_space(4.0);

                                let roots = Self::device_storage_roots();
                                if roots.len() > 1 {
                                    ui.horizontal_wrapped(|ui| {
                                        for root in roots.iter().take(4) {
                                            let raw = root
                                                .file_name()
                                                .map(|s| s.to_string_lossy().into_owned())
                                                .unwrap_or_default();
                                            let label = if raw.is_empty() || raw == "0" {
                                                if root.as_os_str().to_string_lossy().contains("emulated")
                                                {
                                                    "Internal".to_string()
                                                } else {
                                                    "storage".to_string()
                                                }
                                            } else {
                                                raw
                                            };
                                            let selected = picker.cwd.starts_with(root);
                                            if ui.selectable_label(selected, &label).clicked() {
                                                jump_root = Some(root.clone());
                                            }
                                        }
                                    });
                                    ui.add_space(4.0);
                                }

                                ui.horizontal(|ui| {
                                    // Buttons first, so only the path is shortened.
                                    ui.with_layout(
                                        egui::Layout::right_to_left(egui::Align::Center),
                                        |ui| {
                                            if !picker.entries.is_empty()
                                                && ui.button("Select all").clicked()
                                            {
                                                select_all = true;
                                            }
                                            if ui.button("Refresh").clicked() {
                                                refresh = true;
                                            }
                                            ui.with_layout(
                                                egui::Layout::left_to_right(egui::Align::Center),
                                                |ui| {
                                                    if ui
                                                        .add_enabled(
                                                            picker.cwd.parent().is_some(),
                                                            egui::Button::new("Up"),
                                                        )
                                                        .clicked()
                                                    {
                                                        go_up = true;
                                                    }
                                                    ui.add(
                                                        egui::Label::new(
                                                            egui::RichText::new(
                                                                picker.cwd.display().to_string(),
                                                            )
                                                            .size(12.0)
                                                            .color(pal.muted),
                                                        )
                                                        .truncate(),
                                                    );
                                                },
                                            );
                                        },
                                    );
                                });

                                let folder_count =
                                    picker.entries.iter().filter(|e| e.is_dir).count();
                                let file_count =
                                    picker.entries.len().saturating_sub(folder_count);
                                ui.label(
                                    egui::RichText::new(format!(
                                        "{folder_count} folder{} · {file_count} file{}",
                                        if folder_count == 1 { "" } else { "s" },
                                        if file_count == 1 { "" } else { "s" },
                                    ))
                                    .size(11.0)
                                    .color(pal.muted),
                                );

                                if !picker.error.is_empty() {
                                    ui.colored_label(
                                        egui::Color32::from_rgb(220, 80, 80),
                                        &picker.error,
                                    );
                                }

                                ui.separator();

                                let allow_multi = matches!(
                                    picker.kind,
                                    DevicePickerKind::ImportFile
                                        | DevicePickerKind::ImportFolder
                                );
                                // Give the list whatever the footer does not need. The footer's
                                // height depends on picker kind, font scale and button size, so
                                // use last frame's measurement rather than a constant.
                                let footer_id = ui.id().with("picker_footer_h");
                                let footer_h = ui
                                    .data(|d| d.get_temp::<f32>(footer_id))
                                    .unwrap_or(180.0);
                                // 10.0 is the frame's bottom margin.
                                let list_h = (safe.bottom() - 10.0 - ui.cursor().top() - footer_h)
                                    .max(80.0);

                                egui::ScrollArea::vertical()
                                    .max_height(list_h)
                                    .auto_shrink([false, false])
                                    .show(ui, |ui| {
                                        for ent in &picker.entries {
                                            let is_sel = picker.selected.contains(&ent.path);
                                            ui.horizontal(|ui| {
                                                if allow_multi {
                                                    let mut checked = is_sel;
                                                    if ui.checkbox(&mut checked, "").changed() {
                                                        toggle = Some(ent.path.clone());
                                                    }
                                                }
                                                ui.style_mut().wrap_mode =
                                                    Some(egui::TextWrapMode::Truncate);
                                                let kind =
                                                    if ent.is_dir { "[dir]" } else { "[file]" };
                                                let resp = ui.selectable_label(
                                                    is_sel,
                                                    format!("{kind}  {}", ent.name),
                                                );
                                                // Tap a folder row to open it; tap a file to select.
                                                if resp.clicked() {
                                                    if ent.is_dir {
                                                        enter = Some(ent.path.clone());
                                                    } else {
                                                        toggle = Some(ent.path.clone());
                                                    }
                                                }
                                            });
                                        }
                                        if picker.entries.is_empty() && picker.error.is_empty() {
                                            ui.label(
                                                egui::RichText::new("Empty folder")
                                                    .color(pal.muted)
                                                    .italics(),
                                            );
                                        }
                                    });

                                let footer_top = ui.cursor().top();
                                ui.separator();
                                let n = picker.selected.len();
                                let n_files =
                                    picker.selected.iter().filter(|p| p.is_file()).count();
                                let n_dirs = n.saturating_sub(n_files);
                                let action_label = if n == 0 {
                                    "Add selected".to_string()
                                } else if n_files > 0 && n_dirs > 0 {
                                    format!("Add {n}")
                                } else if n_files > 0 {
                                    if n_files == 1 {
                                        "Add 1 file".into()
                                    } else {
                                        format!("Add {n_files} files")
                                    }
                                } else if n_dirs == 1 {
                                    "Add 1 folder".into()
                                } else {
                                    format!("Add {n_dirs} folders")
                                };

                                let show_folder_btn = matches!(
                                    picker.kind,
                                    DevicePickerKind::OpenRepo
                                        | DevicePickerKind::ImportFolder
                                );

                                if narrow {
                                    if Self::primary_button(ui, &action_label).clicked() && n > 0
                                    {
                                        confirm = true;
                                    }
                                    ui.add_space(6.0);
                                    if show_folder_btn
                                        && Self::outline_button(ui, "Add this folder").clicked()
                                    {
                                        use_cwd = true;
                                        confirm = true;
                                    }
                                } else {
                                    ui.horizontal(|ui| {
                                        if show_folder_btn
                                            && Self::outline_button(ui, "Add this folder")
                                                .clicked()
                                        {
                                            use_cwd = true;
                                            confirm = true;
                                        }
                                        if ui
                                            .add_enabled(
                                                n > 0
                                                    || matches!(
                                                        picker.kind,
                                                        DevicePickerKind::OpenRepo
                                                    ),
                                                egui::Button::new(&action_label)
                                                    .min_size(egui::vec2(140.0, 36.0)),
                                            )
                                            .clicked()
                                        {
                                            confirm = true;
                                        }
                                    });
                                }

                                let used = ui.min_rect().bottom() - footer_top;
                                if (used - footer_h).abs() > 0.5 {
                                    ui.data_mut(|d| d.insert_temp(footer_id, used));
                                    ui.ctx().request_repaint();
                                }
                            },
                        );
                    });
            });

        if request_perm {
            self.request_all_files_access();
        }
        if close {
            self.device_picker = None;
            return;
        }
        // Take the picker so reload/go_up/enter can use &self without conflicting
        // with a mutable borrow of self.device_picker.
        if let Some(mut picker) = self.device_picker.take() {
            if let Some(root) = jump_root {
                picker.cwd = root;
                picker.selected.clear();
                picker.cursor = None;
                self.device_picker_reload(&mut picker);
            }
            if go_up {
                self.device_picker_go_up(&mut picker);
            }
            if refresh {
                self.device_picker_reload(&mut picker);
            }
            if let Some(path) = enter {
                self.device_picker_enter(&mut picker, path);
            }
            if select_all {
                for ent in &picker.entries {
                    picker.selected.insert(ent.path.clone());
                }
            }
            if let Some(path) = toggle {
                if picker.selected.contains(&path) {
                    picker.selected.remove(&path);
                    if picker.cursor.as_ref() == Some(&path) {
                        picker.cursor = None;
                    }
                } else {
                    picker.selected.insert(path.clone());
                    picker.cursor = Some(path);
                }
            }
            self.device_picker = Some(picker);
        }
        if confirm {
            if use_cwd {
                if let Some(picker) = self.device_picker.as_mut() {
                    picker.cursor = Some(picker.cwd.clone());
                    if picker.selected.is_empty() {
                        picker.selected.insert(picker.cwd.clone());
                    }
                }
            }
            self.device_picker_confirm();
        }
    }

    pub fn flush_clipboard_copy(&self, ctx: &egui::Context) {
        let Some(ref write) = self.clipboard_writer else {
            return;
        };
        let text = ctx.output(|o| o.copied_text.clone());
        if !text.is_empty() {
            write(&text);
        }
    }

    /// A button that replaces `target` with the clipboard text. Takes single
    /// fields rather than `&self` so it can sit beside borrows of other fields.
    fn paste_button(
        ui: &mut egui::Ui,
        clipboard: &Option<ClipboardReader>,
        target: &mut String,
        status: &mut String,
    ) {
        let Some(read) = clipboard else {
            return;
        };
        // Phone: clipboard icon; wider layouts keep the Paste label.
        let paste_clicked = if ui.available_width() < 420.0 {
            crate::ui::chrome_icons::chrome_icon_button(
                ui,
                crate::ui::chrome_icons::ChromeIcon::Paste,
                36.0,
                "Paste",
                false,
                true,
                crate::ui::theme::current().accent,
            )
            .clicked()
        } else {
            Self::outline_button(ui, "Paste").clicked()
        };
        if paste_clicked {
            // Tokens and URLs copied from a web page often carry whitespace.
            match read().map(|text| text.trim().to_string()) {
                Some(text) if !text.is_empty() => *target = text,
                _ => *status = "Clipboard has no text.".into(),
            }
        }
    }

    /// A text field with its Paste button on the same row.
    fn paste_field(
        ui: &mut egui::Ui,
        clipboard: &Option<ClipboardReader>,
        target: &mut String,
        status: &mut String,
        configure: impl FnOnce(egui::TextEdit<'_>) -> egui::TextEdit<'_>,
    ) {
        ui.horizontal(|ui| {
            // Right to left: an infinite-width field added first would take the
            // whole row and leave the button off-screen.
            ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                Self::paste_button(ui, clipboard, target, status);
                let edit = egui::TextEdit::singleline(target).desired_width(f32::INFINITY);
                ui.add(configure(edit));
            });
        });
    }

    fn track_navigation(&mut self) {
        if self.panel == self.nav_current {
            return;
        }
        // Leaving a screen must dismiss any dimmed modal; otherwise the dim
        // layer can stick until the process is restarted.
        self.clear_modal_overlays();
        self.nav_history.push(self.nav_current);
        if self.nav_history.len() > NAV_HISTORY_LIMIT {
            self.nav_history.remove(0);
        }
        self.nav_current = self.panel;
    }

    /// One step back: popup, then dialog, then drill-down view, then panel.
    ///
    /// Returns `false` only when there is nothing left to go back to (the Repos
    /// screen), so the platform shell can leave the app.
    pub fn handle_back(&mut self, ctx: &egui::Context) -> bool {
        ctx.request_repaint();

        // Close the built-in device file manager first.
        if self.device_picker.is_some() {
            self.device_picker = None;
            return true;
        }

        // Title bar menu and other egui popups.
        if ctx.memory(|m| m.any_popup_open()) {
            ctx.memory_mut(|m| m.close_popup());
            return true;
        }

        // Modal sheets and dialogs. The Git sheet steps up to its root first.
        if let Some(step) = self.git_actions_step.take() {
            if step != "root" {
                self.git_actions_step = Some("root".into());
            }
            return true;
        }
        // Each flag is only honoured on the panel that draws it, so a stale one
        // cannot swallow a Back press with nothing visibly happening.
        if self.panel == Panel::Home && self.show_new_repo {
            self.show_new_repo = false;
            return true;
        }
        if self.panel == Panel::Branches && self.show_add_remote {
            self.show_add_remote = false;
            return true;
        }
        if self.panel == Panel::Actions && self.show_run_workflow {
            self.show_run_workflow = false;
            return true;
        }
        if self.in_app_browser.is_some() {
            self.in_app_browser = None;
            return true;
        }
        if self.panel == Panel::Actions && self.job_log_id.is_some() {
            self.close_job_log();
            return true;
        }

        if self.close_sub_view() {
            return true;
        }

        // Previous panel. Repo panels are skipped once no repository is open.
        while let Some(previous) = self.nav_history.pop() {
            if previous == self.panel || (self.repo.is_none() && Self::is_repo_panel(previous)) {
                continue;
            }
            self.nav_current = previous;
            self.show_panel(previous);
            return true;
        }
        if self.panel != Panel::Home {
            self.nav_current = Panel::Home;
            self.show_panel(Panel::Home);
            return true;
        }
        false
    }

    /// Close the innermost drill-down view of the current panel, if one is open.
    fn close_sub_view(&mut self) -> bool {
        match self.panel {
            Panel::Actions if self.job_log_id.is_some() => {
                self.close_job_log();
            }
            Panel::Actions if self.watched_run.is_some() || self.watched_run_id.is_some() => {
                self.watched_run_id = None;
                self.watched_run = None;
                self.watched_jobs.clear();
                self.close_job_log();
            }
            Panel::Releases if self.release_detail_id.is_some() => {
                self.release_detail_id = None;
            }
            Panel::Issues if self.issue_selected.is_some() => self.issue_selected = None,
            Panel::Pulls if self.pr_selected.is_some() => {
                self.pr_selected = None;
                // PR comments share the issues API, so both ids were set.
                self.issue_selected = None;
            }
            Panel::History if self.history_file_view.is_some() => self.history_file_view = None,
            Panel::History if !self.history_tree_dir.is_empty() => {
                let parent = self
                    .history_tree_dir
                    .rsplit_once('/')
                    .map_or_else(String::new, |(parent, _)| parent.to_string());
                self.history_open_tree_dir(parent);
            }
            Panel::History if self.history_selected_id.is_some() => {
                self.history_selected_id = None;
                self.history_changes.clear();
                self.history_tree_dir.clear();
                self.history_tree_entries.clear();
                self.history_file_view = None;
            }
            Panel::Files if self.file_edit_path.is_some() => {
                // Never discard typed work on a swipe.
                if self.file_edit_dirty {
                    self.set_status("Unsaved changes: Save or Close editor first.");
                } else {
                    self.file_edit_path = None;
                    self.file_edit_buf.clear();
                }
            }
            Panel::Files if !self.fm_rel.as_os_str().is_empty() => self.fm_go_up(),
            _ => return false,
        }
        true
    }
}

impl eframe::App for QuickGitApp {
    fn update(&mut self, ctx: &egui::Context, _frame: &mut eframe::Frame) {
        // Rust (classic) layout is for screens ≥ 8″. Material is phone-only (≤ 7″).
        if (!allows_classic_layout(ctx) && self.prefs.layout_mode_id() == "classic")
            || (!allows_material_layout(ctx)
                && matches!(self.prefs.layout_mode_id(), "material" | "material_classic"))
        {
            self.prefs.set_layout_mode("chromebook");
            self.theme_applied = None;
            let _ = self.prefs.save();
        }

        // Polled here so a job finishes even if the user has left the Status panel.
        self.poll_lfs_job();
        self.poll_git_net_job();
        self.poll_pending_actions(ctx);
        // Built-in device file manager (Android all-files browser) draws above the app.
        self.ui_device_picker(ctx);
        // In-app browser chrome (Custom Tabs is launched underneath).
        self.ui_in_app_browser(ctx);
        // Keep painting while a network git op runs so the spinner stays live on Windows.
        if self.git_net_job.is_some() || self.lfs_job.is_some() {
            ctx.request_repaint_after(std::time::Duration::from_millis(100));
        }

        // Android NativeActivity has no InputConnection: Gboard paste often
        // arrives as an empty Paste event, Ctrl/Cmd+V with no payload, or not
        // at all as a key. Fill from the system clipboard so the focused
        // TextEdit receives real text without an in-app Paste button.
        if let Some(ref read) = self.clipboard {
            let needs_fill = ctx.input(|i| {
                let paste_event = i.events.iter().any(|e| matches!(e, egui::Event::Paste(_)));
                paste_event
                    || (i.modifiers.command && i.key_pressed(egui::Key::V))
                    || (i.modifiers.ctrl && i.key_pressed(egui::Key::V))
                    || (i.modifiers.shift && i.key_pressed(egui::Key::Insert))
            });
            if needs_fill {
                if let Some(text) = read().map(|t| t.to_string()).filter(|t| !t.is_empty()) {
                    ctx.input_mut(|i| {
                        // Drop empty Paste events; keep non-empty ones.
                        i.events
                            .retain(|e| !matches!(e, egui::Event::Paste(s) if s.is_empty()));
                        let has_payload = i
                            .events
                            .iter()
                            .any(|e| matches!(e, egui::Event::Paste(s) if !s.is_empty()));
                        if !has_payload {
                            i.events.push(egui::Event::Paste(text));
                        }
                    });
                }
            }
        }

        // Mirror egui's copy buffer to the system clipboard (Android has none).
        // Must run after widgets so Output.copied_text is filled this frame —
        // handled at end of update via drain_copied_text().

        let dark = self.prefs.dark;
        let chromebook = self.prefs.uses_chrome_shell();
        let material = self.prefs.is_material_layout();
        let wanted = (self.prefs.color_style.clone(), dark, chromebook, material);
        if self.theme_applied.as_ref() != Some(&wanted) {
            let palette = crate::ui::theme::resolve(&wanted.0, dark, chromebook);
            crate::ui::theme::apply(ctx, palette, dark);
            if material {
                // Material 3 Expressive (M3E): larger, friendlier radii and spacing.
                ctx.style_mut(|style| {
                    let r = egui::Rounding::same(20.0_f32);
                    style.visuals.widgets.noninteractive.rounding = r;
                    style.visuals.widgets.inactive.rounding = r;
                    style.visuals.widgets.hovered.rounding = egui::Rounding::same(24.0_f32);
                    style.visuals.widgets.active.rounding = egui::Rounding::same(24.0_f32);
                    style.visuals.widgets.open.rounding = r;
                    style.visuals.window_rounding = egui::Rounding::same(28.0_f32);
                    style.visuals.menu_rounding = egui::Rounding::same(16.0_f32);
                    style.spacing.button_padding = egui::vec2(16.0_f32, 12.0_f32);
                    style.spacing.item_spacing = egui::vec2(12.0_f32, 12.0_f32);
                    style.spacing.indent = 18.0_f32;
                });
            }
            // Chromebook/Material draws a custom title bar. Only strip OS
            // decorations on Android — desktop (Windows/Linux/macOS) keeps the
            // system min/max/close buttons (or we draw them in the chrome bar).
            #[cfg(target_os = "android")]
            ctx.send_viewport_cmd(egui::ViewportCommand::Decorations(!chromebook));
            #[cfg(not(target_os = "android"))]
            ctx.send_viewport_cmd(egui::ViewportCommand::Decorations(true));
            if self.phone {
                // Finger-sized controls. Tap places the caret; drag selects
                // text so Copy can send the selection to the system clipboard.
                ctx.style_mut(|style| {
                    style.spacing.interact_size.y = 40.0;
                    style.spacing.button_padding = egui::vec2(12.0, 10.0);
                    style.spacing.item_spacing = egui::vec2(8.0, 8.0);
                    style.spacing.icon_width = 22.0;
                    style.interaction.interact_radius = 10.0;
                    style.interaction.tooltip_delay = 0.5;
                });
            }
            self.theme_applied = Some(wanted);
        }
        if chromebook {
            // Neither belongs on a phone: no resizable window, and the mark covers content.
            if !self.phone {
                crate::ui::chromebook_shell::resize_edges(ctx);
                crate::ui::chromebook_shell::watermark(ctx);
            }
            // Kotlin's bar has no refresh button, so keep it on F5.
            if self.repo.is_some() && ctx.input(|i| i.key_pressed(egui::Key::F5)) {
                self.refresh_current_panel();
            }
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
            .min_height(if chromebook { 42.0_f32 } else { 52.0_f32 })
            .show_separator_line(!chromebook)
            .frame(
                egui::Frame::none()
                    .inner_margin(if chromebook {
                        egui::Margin::ZERO
                    } else {
                        egui::Margin::symmetric(16.0_f32, 10.0_f32)
                    })
                    .fill(if chromebook {
                        // surfaceContainer, as in Kotlin, so the active tab stands out.
                        crate::ui::theme::current().card
                    } else {
                        crate::ui::theme::current().panel
                    })
                    .stroke(egui::Stroke::NONE),
            )
            .show(ctx, |ui| {
                if self.prefs.chromebook_mode {
                    self.ui_chromebook_toolbar(ui);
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
                            crate::ui::theme::current().on_accent,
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
                                    .fill(crate::ui::theme::current().card)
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
                                    .fill(crate::ui::theme::tint(28))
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
                    // A frame rather than a row: a row is at least one touch
                    // target (40pt) tall, which left a large blank band.
                    egui::Frame::none()
                        .inner_margin(if chromebook {
                            egui::Margin::symmetric(10.0, 6.0)
                        } else {
                            egui::Margin::ZERO
                        })
                        .show(ui, |ui| {
                            ui.add(
                                egui::Label::new(
                                    egui::RichText::new(one_line(&self.status_msg))
                                        .size(12.0_f32)
                                        .color(accent),
                                )
                                .truncate(),
                            );
                        });
                }
                if !self.error_msg.is_empty() {
                    // On phone, wrap the full message so the red clone/path error is readable.
                    if chromebook && self.phone {
                        ui.add_space(6.0);
                        ui.add(
                            egui::Label::new(
                                egui::RichText::new(&self.error_msg)
                                    .size(12.0_f32)
                                    .color(crate::ui::theme::current().danger),
                            )
                            .wrap(),
                        );
                    } else {
                        ui.horizontal(|ui| {
                            if chromebook {
                                ui.add_space(10.0);
                            }
                            ui.add(
                                egui::Label::new(
                                    egui::RichText::new(one_line(&self.error_msg))
                                        .size(12.0_f32)
                                        .color(crate::ui::theme::current().danger),
                                )
                                .truncate(),
                            );
                        });
                    }
                }
            });

        // ---- Open-repo tabs (multi-repo) ----
        if !self.prefs.chromebook_mode && !self.open_tabs.is_empty() {
            egui::TopBottomPanel::top("repo_tabs")
                // Height follows the tab chips; a fixed 38px cut off their bottom edge.
                .frame(
                    egui::Frame::none()
                        .inner_margin(egui::Margin::symmetric(10.0_f32, 4.0_f32))
                        .fill(crate::ui::theme::current().bg)
                        .stroke(egui::Stroke::NONE),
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
                                crate::ui::theme::tint(40)
                            } else {
                                crate::ui::theme::current().card
                            };
                            egui::Frame::none()
                                .fill(fill)
                                .rounding(egui::Rounding::same(8.0_f32))
                                .inner_margin(egui::Margin::symmetric(10.0_f32, 4.0_f32))
                                .stroke(if selected {
                                    egui::Stroke::new(1.0_f32, accent.gamma_multiply(0.6_f32))
                                } else {
                                    egui::Stroke::new(1.0_f32, crate::ui::theme::current().border)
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
                    .fill(crate::ui::theme::current().panel)
                    .stroke(egui::Stroke::NONE),
            )
            .show(ctx, |ui| {
                egui::ScrollArea::vertical()
                    .id_salt("nav_scroll")
                    .auto_shrink([false, false])
                    .show(ui, |ui| {
                        Self::section_label(ui, "APP", dark);
                        // Same entries and order as the Chromebook App menu.
                        // The app log is opened from Settings, so it has no entry.
                        for (label, panel) in [
                            ("Repos", Panel::Home),
                            ("Clone", Panel::Clone),
                            ("Browse", Panel::Browse),
                            ("Search", Panel::Search),
                            ("Profiles", Panel::Profile),
                            ("Settings", Panel::Settings),
                            ("Credentials", Panel::Credentials),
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
                                ("Changes", Panel::Status),
                                ("Files", Panel::Files),
                                // Remotes are listed under Branches, as on Chromebook.
                                ("Branches", Panel::Branches),
                                ("Issues", Panel::Issues),
                                ("PRs", Panel::Pulls),
                                ("Actions", Panel::Actions),
                                ("Releases", Panel::Releases),
                                ("Wiki", Panel::Wiki),
                                ("History", Panel::History),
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
                                .fill(crate::ui::theme::current().card)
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

        let mat = self.prefs.is_material_layout();
        let nav_pad = if mat && self.material_nav_visible {
            // Clear the floating pill + Settings FAB so controls are never under the bar.
            100.0_f32
        } else if mat {
            16.0_f32
        } else {
            0.0_f32
        };
        let h_margin = if self.phone {
            if mat {
                10.0_f32
            } else {
                12.0_f32
            }
        } else {
            20.0_f32
        };
        let v_margin = if self.phone { 8.0_f32 } else { 16.0_f32 };
        egui::CentralPanel::default()
            .frame(
                egui::Frame::none()
                    .fill(crate::ui::theme::current().bg)
                    .inner_margin(egui::Margin {
                        left: h_margin,
                        right: h_margin,
                        top: v_margin,
                        bottom: v_margin,
                    }),
            )
            .show(ctx, |ui| {
                // Material phone: keep content inside the safe width (no horizontal bleed).
                if mat && self.phone {
                    ui.set_max_width(ui.available_width());
                    let clip = ui.max_rect();
                    ui.set_clip_rect(clip);
                }
                // Top bar only while watching a live workflow / job log (back + title).
                // History lives on the Changes/status action row, not every screen.
                if self.prefs.chromebook_mode
                    && self.repo.is_some()
                    && Self::is_repo_panel(self.panel)
                {
                    let watching = self.panel == Panel::Actions && self.watched_run_id.is_some();
                    let viewing_job_log = self.panel == Panel::Actions && self.job_log_id.is_some();
                    if viewing_job_log || watching {
                        let pal = crate::ui::theme::current();
                        let title = if viewing_job_log {
                            if self.job_log_name.is_empty() {
                                "Job log".into()
                            } else {
                                self.job_log_name.clone()
                            }
                        } else {
                            self.watched_run
                                .as_ref()
                                .and_then(|r| {
                                    r.name
                                        .as_deref()
                                        .or(r.display_title.as_deref())
                                        .map(|s| s.to_string())
                                })
                                .unwrap_or_else(|| "Workflow run".into())
                        };
                        ui.horizontal(|ui| {
                            if crate::ui::chrome_icons::chrome_icon_button(
                                ui,
                                crate::ui::chrome_icons::ChromeIcon::Back,
                                32.0,
                                "Back",
                                false,
                                true,
                                pal.accent,
                            )
                            .clicked()
                            {
                                if viewing_job_log {
                                    // Only leave the log page — stay on the run detail.
                                    self.close_job_log();
                                } else {
                                    self.watched_run_id = None;
                                    self.watched_run = None;
                                    self.watched_jobs.clear();
                                }
                            }
                            ui.add(
                                egui::Label::new(
                                    egui::RichText::new(title)
                                        .size(if self.phone { 14.0 } else { 15.0 })
                                        .strong()
                                        .color(pal.text),
                                )
                                .truncate(),
                            );
                        });
                        ui.add_space(8.0);
                    }
                }

                // Page-level scroll so panels that exceed the window remain usable.
                egui::ScrollArea::vertical()
                    .id_salt("central_panel_scroll")
                    .auto_shrink([false, false])
                    .show(ui, |ui| {
                        match self.panel {
                            Panel::Home => self.ui_home(ui),
                            Panel::Clone => self.ui_clone(ui),
                            Panel::Browse => self.ui_browse(ui),
                            Panel::Search => self.ui_search(ui),
                            Panel::Credentials => self.ui_credentials(ui),
                            Panel::Profile => self.ui_profile(ui),
                            Panel::Settings => self.ui_settings(ui),
                            Panel::AppLog => self.ui_app_log(ui),
                            Panel::Status => self.ui_status(ui),
                            Panel::Branches => {
                                self.ui_branches(ui);
                                // Rust layout: remotes follow the branch list.
                                if !self.prefs.chromebook_mode {
                                    self.ensure_panel_data(Panel::Remotes);
                                    ui.separator();
                                    self.ui_remotes(ui);
                                }
                            }
                            Panel::History => self.ui_history(ui),
                            Panel::Remotes => self.ui_remotes(ui),
                            Panel::Files => self.ui_files(ui),
                            Panel::Issues => self.ui_issues(ui),
                            Panel::Pulls => self.ui_pulls(ui),
                            Panel::Actions => self.ui_actions(ui),
                            Panel::Releases => self.ui_releases(ui),
                            Panel::Wiki => self.ui_wiki(ui),
                        }
                        // Scroll room, not a margin: content must pass behind the
                        // floating bar for the blur to have something to show.
                        ui.add_space(nav_pad);
                        Self::keep_focus_visible(ui);
                    });

                // Git Actions modal (Pull / Push / Status / LFS) — Kotlin parity.
                if self.git_actions_step.is_some() {
                    self.ui_git_actions_sheet(ui);
                }
            });

        // Material (Kotlin NEXT) floating bottom navigation — optional secondary layout.
        if self.prefs.is_material_layout() {
            self.ui_material_bottom_nav(ctx);
        }

        // Theme browser dialog (Kotlin SharedThemePicker).
        self.ui_theme_picker_modal(ctx);

        // Recorded once per frame rather than at each `self.panel = …` site, so
        // every way of changing panel (menu, buttons, tabs) is covered.
        self.track_navigation();
        if self.phone {
            Self::hold_keyboard(ctx);
        }
    }
}

impl QuickGitApp {
    /// One recent-repo row: trash is reserved on the right (no text overlap);
    /// delete is handled on the icon only; the rest of the row opens the repo.
    /// One recent-repo row: name + path on the left, trash on the right.
    /// Compact height — trash sits beside the text, not on its own full-width line.
    fn ui_recent_repo_row(&mut self, ui: &mut egui::Ui, path: &str, phone: bool) {
        let exists = PathBuf::from(path).exists();
        let name = PathBuf::from(path)
            .file_name()
            .map(|s| s.to_string_lossy().into_owned())
            .unwrap_or_else(|| path.to_string());
        let pal = crate::ui::theme::current();
        let trash_size = if phone { 28.0_f32 } else { 24.0_f32 };
        let mut delete_it = false;
        let mut open_it = false;

        let frame = egui::Frame::none()
            .fill(if self.prefs.chromebook_mode {
                pal.panel
            } else {
                egui::Color32::TRANSPARENT
            })
            .rounding(egui::Rounding::same(12.0_f32))
            .inner_margin(egui::Margin::symmetric(12.0_f32, 10.0_f32));

        frame.show(ui, |ui| {
            ui.set_width(ui.available_width());
            ui.horizontal(|ui| {
                // Text takes remaining width after the trash control.
                let text_w = (ui.available_width() - trash_size - 12.0_f32).max(40.0_f32);
                let text_resp = ui
                    .allocate_ui_with_layout(
                        egui::vec2(text_w, trash_size + 18.0_f32),
                        egui::Layout::top_down(egui::Align::LEFT),
                        |ui| {
                            ui.set_max_width(text_w);
                            ui.add(
                                egui::Label::new(
                                    egui::RichText::new(&name).strong().size(if phone {
                                        15.0
                                    } else {
                                        14.0
                                    }),
                                )
                                .truncate(),
                            );
                            ui.add(
                                egui::Label::new(
                                    egui::RichText::new(path).size(11.5).color(pal.muted),
                                )
                                .truncate(),
                            );
                            if !exists {
                                ui.colored_label(
                                    egui::Color32::from_rgb(180, 120, 80),
                                    "missing on disk",
                                );
                            }
                        },
                    )
                    .response;

                ui.add_space(8.0_f32);
                let del = crate::ui::chrome_icons::chrome_icon_button(
                    ui,
                    crate::ui::chrome_icons::ChromeIcon::Trash,
                    trash_size,
                    "Delete repo from list and disk",
                    false,
                    true,
                    egui::Color32::from_rgb(0xDA, 0x36, 0x33),
                );
                if del.clicked() {
                    delete_it = true;
                }

                if text_resp.interact(egui::Sense::click()).clicked() && exists && !delete_it {
                    open_it = true;
                }
            });
        });

        if delete_it {
            self.delete_repo_from_list_and_disk(path);
        } else if open_it {
            self.try_open_path(PathBuf::from(path));
        }
    }

    fn ui_home(&mut self, ui: &mut egui::Ui) {
        if self.prefs.chromebook_mode {
            self.ui_home_chromebook(ui);
            return;
        }
        // The Chromebook home draws only the dialog while it is open.
        if self.show_new_repo {
            self.ui_home_chromebook(ui);
            return;
        }
        Self::page_title(ui, "Repos", self.prefs.dark);
        ui.label(
            "Open several repositories as tabs. The last one you open or select is active in the left sidebar.",
        );
        ui.add_space(8.0);

        ui.horizontal(|ui| {
            if ui.button("Open repository…").clicked() {
                self.open_folder_dialog();
            }
            if ui.button("+ New repository").clicked() {
                self.show_new_repo = true;
                self.modal_suppress_outside = true;
                if self.new_repo_branch.is_empty() {
                    self.new_repo_branch = "main".into();
                }
            }
            if ui.button("Init in folder…").clicked() {
                if let Some(path) = native_dialogs::pick_folder("Create new Git repository") {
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
                    self.ui_recent_repo_row(ui, &path, self.phone);
                    ui.add_space(6.0);
                }
            });
        }
    }

    /// Advanced git sheet (phone/Chromebook): force-push, push-rebase, LFS.
    /// Opened only from the hamburger next to Push on the status bar.
    /// Rendered as a centered foreground Area so it sits in the middle of the
    /// window (not in the residual space below the central panel content).
    fn ui_git_actions_sheet(&mut self, ui: &mut egui::Ui) {
        let pal = crate::ui::theme::current();
        let _step = self
            .git_actions_step
            .clone()
            .unwrap_or_else(|| "root".into());
        if self.repo.is_none() {
            self.git_actions_step = None;
            return;
        }

        #[derive(Clone, Copy)]
        enum Pending {
            None,
            Close,
            LfsPull,
            ForcePush,
            ForcePushLease,
            ForcePushNoLease,
            PushRebase,
            LfsPush,
            LfsInstall,
        }
        let mut pending = Pending::None;
        let title = "Advanced git";
        let card_w = 420.0_f32.min(ui.ctx().screen_rect().width() - 64.0);

        // Centered card on a Middle-layer dim so outside clicks cannot leave
        // a stuck Foreground shield over the whole app.
        let modal_resp = egui::Area::new(egui::Id::new("git_actions_modal"))
            .order(egui::Order::Foreground)
            .anchor(egui::Align2::CENTER_CENTER, egui::vec2(0.0, 0.0))
            .interactable(true)
            .show(ui.ctx(), |ui| {
                egui::Frame::none()
                    .fill(pal.panel)
                    .rounding(egui::Rounding::same(16.0_f32))
                    .stroke(egui::Stroke::NONE)
                    .inner_margin(egui::Margin::symmetric(20.0_f32, 16.0_f32))
                    .show(ui, |ui| {
                        ui.set_width(card_w);
                        ui.label(
                            egui::RichText::new(title)
                                .size(18.0_f32)
                                .strong()
                                .color(pal.text),
                        );
                        ui.add_space(12.0_f32);

                        let row = |ui: &mut egui::Ui, label: &str| -> bool {
                            ui.add(
                                egui::Button::new(egui::RichText::new(label).size(14.0))
                                    .fill(pal.high)
                                    .rounding(egui::Rounding::same(10.0))
                                    .min_size(egui::vec2(ui.available_width(), 40.0)),
                            )
                            .clicked()
                        };

                        // Advanced options only (Push lives on the status bar).
                        if row(ui, "Push with rebase") {
                            pending = Pending::PushRebase;
                        }
                        ui.add_space(8.0);
                        if row(ui, "Force push") {
                            pending = Pending::ForcePush;
                        }
                        ui.add_space(8.0);
                        if row(ui, "Force push with lease") {
                            pending = Pending::ForcePushLease;
                        }
                        ui.add_space(8.0);
                        if row(ui, "Force push (no lease)") {
                            pending = Pending::ForcePushNoLease;
                        }
                        ui.add_space(8.0);
                        if row(ui, "LFS pull") {
                            pending = Pending::LfsPull;
                        }
                        ui.add_space(8.0);
                        if row(ui, "LFS push") {
                            pending = Pending::LfsPush;
                        }
                        ui.add_space(8.0);
                        if row(ui, "Install LFS in repo") {
                            pending = Pending::LfsInstall;
                        }
                        ui.add_space(12.0);
                        ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                            if ui
                                .add(
                                    egui::Button::new(
                                        egui::RichText::new("Close").color(pal.accent),
                                    )
                                    .fill(egui::Color32::TRANSPARENT),
                                )
                                .clicked()
                            {
                                pending = Pending::Close;
                            }
                        });
                    });
            });

        let ctx = ui.ctx().clone();
        let Some(repo) = self.repo.clone() else {
            return;
        };
        let token = self.token_opt().map(|s| s.to_string());
        if self.modal_dim_wants_close(ui.ctx(), "git_actions_dim", modal_resp.response.rect) {
            pending = Pending::Close;
        }

        match pending {
            Pending::None => {}
            Pending::Close => self.git_actions_step = None,
            Pending::LfsPull => {
                self.start_lfs_job(&ctx, "LFS pull…", true, move || {
                    Some(lfs_pull(&repo).map(|s| {
                        if s.is_empty() {
                            "LFS pull OK".into()
                        } else {
                            s
                        }
                    }))
                });
                self.git_actions_step = None;
            }
            Pending::ForcePush | Pending::ForcePushNoLease => {
                self.start_git_net_job(&ctx, "Force pushing…", true, move || {
                    RemoteService::push_force(&repo, "origin", token.as_deref())
                        .map_err(|e| e.to_string())
                        .map(|_| "Force push OK".into())
                });
                self.git_actions_step = None;
            }
            Pending::ForcePushLease => {
                self.start_git_net_job(&ctx, "Force push with lease…", true, move || {
                    RemoteService::push_force_with_lease(&repo, "origin", token.as_deref())
                        .map_err(|e| e.to_string())
                        .map(|_| "Force push with lease OK".into())
                });
                self.git_actions_step = None;
            }
            Pending::PushRebase => {
                self.start_git_net_job(&ctx, "Push with rebase…", true, move || {
                    RemoteService::push_rebase(&repo, "origin", token.as_deref())
                        .map_err(|e| e.to_string())
                });
                self.git_actions_step = None;
            }
            Pending::LfsPush => {
                self.start_lfs_job(&ctx, "LFS push…", false, move || {
                    Some(lfs_push(&repo, "origin").map(|s| {
                        if s.is_empty() {
                            "LFS push OK".into()
                        } else {
                            s
                        }
                    }))
                });
                self.git_actions_step = None;
            }
            Pending::LfsInstall => {
                self.start_lfs_job(&ctx, "Installing LFS…", false, move || {
                    Some(lfs_install(&repo).map(|s| {
                        if s.is_empty() {
                            "LFS filters installed.".into()
                        } else {
                            s
                        }
                    }))
                });
                self.git_actions_step = None;
            }
        }
    }

    /// Chromebook Repos home + New repository dialog (Kotlin parity).
    fn ui_home_chromebook(&mut self, ui: &mut egui::Ui) {
        let pal = crate::ui::theme::current();

        if self.show_new_repo {
            Self::chrome_dialog(ui, "New repository", 480.0, |ui| {
                ui.label(egui::RichText::new("Name").size(12.0).color(pal.muted));
                ui.add(
                    egui::TextEdit::singleline(&mut self.new_repo_name)
                        .desired_width(f32::INFINITY)
                        .hint_text("Name")
                        .margin(egui::vec2(12.0, 10.0)),
                );
                ui.label(
                    egui::RichText::new(format!(
                        "Folder under {}/",
                        self.prefs.effective_clone_base().display()
                    ))
                    .size(11.5)
                    .color(pal.muted),
                );
                ui.add_space(10.0);
                ui.label(
                    egui::RichText::new("Initial branch")
                        .size(12.0)
                        .color(pal.muted),
                );
                ui.add(
                    egui::TextEdit::singleline(&mut self.new_repo_branch)
                        .desired_width(f32::INFINITY)
                        .hint_text("main")
                        .margin(egui::vec2(12.0, 10.0)),
                );
                ui.add_space(10.0);
                ui.checkbox(&mut self.new_repo_on_github, "Also create on GitHub");
                ui.label(
                    egui::RichText::new("Requires a GitHub token in Credentials")
                        .size(11.5)
                        .color(pal.muted),
                );
                ui.add_space(8.0);
                ui.label(
                    egui::RichText::new(
                        "Creates an empty local git repo (no remote). Add a remote later from Branches.",
                    )
                    .size(11.5)
                    .color(pal.muted),
                );
                ui.add_space(16.0);
                ui.horizontal(|ui| {
                    ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                        let can = !self.new_repo_name.trim().is_empty();
                        if ui
                            .add_enabled(
                                can,
                                egui::Button::new(egui::RichText::new("Create").color(
                                    if can { pal.on_accent } else { pal.muted },
                                ))
                                .fill(if can { pal.accent } else { pal.high })
                                .rounding(egui::Rounding::same(18.0))
                                .min_size(egui::vec2(72.0, 32.0)),
                            )
                            .clicked()
                        {
                            let base = self.prefs.effective_clone_base();
                            let path = base.join(self.new_repo_name.trim());
                            match OpenRepo::init(&path) {
                                Ok(repo) => {
                                    let p = repo.path.clone();
                                    self.prefs.remember_repo(&p.display().to_string());
                                    self.try_open_path(p);
                                    self.set_status(format!(
                                        "Initialized {} (branch {})",
                                        path.display(),
                                        self.new_repo_branch
                                    ));
                                    self.show_new_repo = false;
                                    self.new_repo_name.clear();
                                    if self.new_repo_on_github {
                                        self.set_status(
                                            "Local repo created. Create the GitHub remote from the web or CLI for now.",
                                        );
                                    }
                                }
                                Err(e) => self.error_msg = e.to_string(),
                            }
                        }
                        if Self::outline_button(ui, "Cancel").clicked() {
                            self.show_new_repo = false;
                        }
                    });
                });
            });
            return;
        }

        ui.horizontal_wrapped(|ui| {
            if Self::primary_button(ui, "+ New repository").clicked() {
                self.show_new_repo = true;
                self.modal_suppress_outside = true;
                if self.new_repo_branch.is_empty() {
                    self.new_repo_branch = "main".into();
                }
            }
            // Desktop: native dialog. Android: built-in device file manager.
            if Self::outline_button(ui, "Open…").clicked() {
                self.open_folder_dialog();
            }
            if Self::outline_button(ui, "Clone…").clicked() {
                self.panel = Panel::Clone;
            }
        });
        ui.add_space(14.0);
        ui.label(
            egui::RichText::new("Recent repositories")
                .size(14.0)
                .strong()
                .color(pal.muted),
        );
        ui.add_space(8.0);

        if self.prefs.recent_repos.is_empty() {
            ui.label(
                egui::RichText::new("No repositories yet — open, create, or clone one.")
                    .color(pal.muted),
            );
            return;
        }

        let recent = self.prefs.recent_repos.clone();
        for path in recent {
            self.ui_recent_repo_row(ui, &path, self.phone);
            ui.add_space(8.0);
        }
    }

    /// Chromebook Search GitHub (Users / Repositories / Organizations).
    fn ui_search(&mut self, ui: &mut egui::Ui) {
        let pal = crate::ui::theme::current();
        ui.label(
            egui::RichText::new("Search")
                .size(18.0)
                .strong()
                .color(pal.text),
        );
        ui.add_space(8.0);
        ui.horizontal(|ui| {
            for (i, label) in ["GitHub", "GitLab"].iter().enumerate() {
                let sel = self.search_provider == i;
                let resp = if sel {
                    Self::chip_selected(ui, label)
                } else {
                    Self::chip_outline(ui, label)
                };
                if resp.clicked() {
                    self.search_provider = i;
                    self.search_gl_users.clear();
                    self.search_gl_projects.clear();
                }
            }
        });
        ui.add_space(8.0);
        ui.horizontal(|ui| {
            let modes: &[&str] = if self.search_provider == 0 {
                &["Users", "Repositories", "Organizations"]
            } else {
                &["Users", "Projects"]
            };
            for (i, label) in modes.iter().enumerate() {
                let sel = self.search_mode == i;
                let resp = if sel {
                    Self::chip_selected(ui, label)
                } else {
                    Self::chip_outline(ui, label)
                };
                if resp.clicked() {
                    self.search_mode = i;
                }
            }
        });
        ui.add_space(10.0);
        let hint = match (self.search_provider, self.search_mode) {
            (0, 1) => "Repository name or keywords",
            (0, 2) => "Organization name",
            (1, 1) => "Project name or keywords",
            _ => "Username or name",
        };
        ui.horizontal_wrapped(|ui| {
            ui.add(
                egui::TextEdit::singleline(&mut self.search_query)
                    .desired_width(if ui.available_width() < 420.0 {
                        // Phone: the field gets a full line, the buttons wrap under it.
                        f32::INFINITY
                    } else {
                        ui.available_width() - 160.0
                    })
                    .hint_text(hint)
                    .margin(egui::vec2(12.0, 10.0)),
            );
            let q = self.search_query.trim().to_string();
            if Self::primary_button(ui, "Search").clicked() && !q.is_empty() {
                if self.search_provider == 0 {
                    match self.search_mode {
                        0 | 2 => {
                            if let Some(client) = self.github_client() {
                                match client.get_user(&q) {
                                    Ok(user) => {
                                        self.profile_user = Some(user);
                                        self.profile_gl_user = None;
                                        self.panel = Panel::Profile;
                                        self.set_status(format!("Opened GitHub @{q}"));
                                    }
                                    Err(e) => self.set_error(e.to_string()),
                                }
                            } else {
                                self.set_error("Sign in to GitHub under Credentials first.");
                            }
                        }
                        _ => {
                            self.browse_filter = q.clone();
                            self.browse_source = BrowseSource::Personal;
                            self.panel = Panel::Browse;
                            self.set_status("Filtered GitHub Browse by search query.");
                        }
                    }
                } else {
                    // GitLab
                    let Some(client) = self.gitlab_client() else {
                        self.set_error("Sign in to GitLab under Credentials first.");
                        return;
                    };
                    match self.search_mode {
                        0 => match client.search_users(&q) {
                            Ok(users) => {
                                self.search_gl_users = users;
                                self.search_gl_projects.clear();
                                self.set_status(format!(
                                    "Found {} GitLab user(s).",
                                    self.search_gl_users.len()
                                ));
                            }
                            Err(e) => self.set_error(e.to_string()),
                        },
                        _ => match client.search_projects(&q) {
                            Ok(projects) => {
                                self.search_gl_projects = projects;
                                self.search_gl_users.clear();
                                self.set_status(format!(
                                    "Found {} GitLab project(s).",
                                    self.search_gl_projects.len()
                                ));
                            }
                            Err(e) => self.set_error(e.to_string()),
                        },
                    }
                }
            }
            if Self::outline_button(ui, "Open").clicked() && !q.is_empty() {
                if self.search_provider == 0 {
                    if let Some(client) = self.github_client() {
                        match client.get_user(&q) {
                            Ok(user) => {
                                self.profile_user = Some(user);
                                self.profile_gl_user = None;
                                self.panel = Panel::Profile;
                            }
                            Err(e) => self.set_error(e.to_string()),
                        }
                    }
                } else if let Some(client) = self.gitlab_client() {
                    match client.get_user(&q) {
                        Ok(user) => {
                            self.profile_gl_user = Some(user);
                            self.profile_user = None;
                            self.panel = Panel::Profile;
                            self.profile_loaded = false;
                        }
                        Err(e) => self.set_error(e.to_string()),
                    }
                }
            }
        });
        ui.add_space(8.0);
        ui.label(
            egui::RichText::new(
                "GitHub: exact user/org open on Profiles, or filter Browse. GitLab: search users and projects.",
            )
            .size(12.0)
            .color(pal.muted),
        );
        if self.search_provider == 1 {
            ui.add_space(10.0);
            if !self.search_gl_users.is_empty() {
                egui::ScrollArea::vertical()
                    .max_height(320.0)
                    .show(ui, |ui| {
                        for u in self.search_gl_users.clone() {
                            ui.horizontal(|ui| {
                                ui.strong(format!("@{}", u.username));
                                if let Some(n) = &u.name {
                                    ui.label(n);
                                }
                                if ui.small_button("Profile").clicked() {
                                    self.profile_gl_user = Some(u.clone());
                                    self.profile_user = None;
                                    self.panel = Panel::Profile;
                                    self.profile_loaded = false;
                                }
                            });
                        }
                    });
            }
        }
    }

    fn ui_files(&mut self, ui: &mut egui::Ui) {
        let Some(repo) = self.repo.clone() else {
            ui.label("Open a repository first.");
            return;
        };

        if self.prefs.chromebook_mode {
            // Kotlin: path row + Upload / Folder / File actions, list with row icons.
            let cwd_display = if self.fm_rel.as_os_str().is_empty() {
                "/".to_string()
            } else {
                format!("/{}", self.fm_rel.display())
            };
            ui.horizontal(|ui| {
                ui.label(egui::RichText::new(cwd_display).strong());
                ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                    if ui.small_button("↻").on_hover_text("Refresh").clicked() {
                        self.refresh_fm();
                        self.fm_loaded = true;
                    }
                });
            });
            ui.add_space(8.0);
            ui.horizontal(|ui| {
                // Upload: multi-select on device; same names overwrite in this folder.
                if Self::outline_button(ui, "Upload").clicked() {
                    self.fm_import_file();
                }
                if Self::outline_button(ui, "Folder").clicked() {
                    self.fm_import_folder();
                }
                if Self::outline_button(ui, "File").clicked() {
                    self.file_create_new();
                }
                if Self::outline_button(ui, "Up").clicked() {
                    self.fm_go_up();
                }
            });
            if self.phone {
                ui.horizontal(|ui| {
                    if Self::outline_button(ui, "Select all").clicked() {
                        self.fm_selected = self.fm_entries.iter().map(|e| e.path.clone()).collect();
                    }
                    if Self::outline_button(ui, "Clear").clicked() {
                        self.fm_selected.clear();
                        self.fm_preview.clear();
                    }
                    if Self::outline_button(ui, "Delete").clicked() {
                        self.fm_delete_selected();
                    }
                });
            }
            ui.add_space(8.0);
            ui.label(
                egui::RichText::new(
                    "Upload multi-selects device files/folders into this directory; matching names are overwritten. Tap a folder to open it, or a file to edit.",
                )
                .size(12.0)
                .color(crate::ui::theme::current().muted),
            );
            ui.add_space(8.0);
        } else {
            Self::page_title(ui, "Files", self.prefs.dark);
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
                // Prefer Import file/folder — they overwrite by basename automatically.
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
        }

        // 3 columns: list | preview | editor — index-based to avoid cloning every frame
        let stacked = self.phone;
        Self::split(ui, stacked, 3, |column, col| match column {
            0 => {
                if !stacked {
                    col.set_min_width(220.0);
                    col.label("Browser");
                }
                // On phone the page ScrollArea already scrolls — avoid a nested
                // scroller (double scroll + clipped edges). Desktop keeps its own.
                let mut list_body = |ui: &mut egui::Ui| {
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
                                format!("[dir]  {name}/")
                            } else {
                                format!("[file] {name}")
                            };
                            let resp = ui.selectable_label(is_sel, label);
                            // Tap folder to enter; tap file toggles selection (Edit still available).
                            if resp.clicked() {
                                if is_dir {
                                    enter = Some(name.clone());
                                } else {
                                    toggle = Some(path.clone());
                                }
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
                };
                if stacked {
                    list_body(col);
                } else {
                    egui::ScrollArea::vertical()
                        .id_salt("fm_list")
                        .auto_shrink([false, false])
                        .show(col, |ui| list_body(ui));
                }
            }
            1 => {
                if stacked && self.fm_selected.is_empty() {
                    return;
                }
                col.label("Preview");
                let preview_body = |ui: &mut egui::Ui| {
                    if self.fm_selected.is_empty() {
                        ui.label("Select or Edit a file.");
                    } else {
                        for p in self.fm_selected.iter().take(12) {
                            ui.monospace(p.display().to_string());
                        }
                        ui.separator();
                        ui.monospace(&self.fm_preview);
                    }
                };
                if stacked {
                    preview_body(col);
                } else {
                    egui::ScrollArea::both()
                        .id_salt("fm_preview")
                        .show(col, |ui| preview_body(ui));
                }
            }
            _ => {
                if stacked && self.file_edit_path.is_none() {
                    return;
                }
                col.horizontal(|ui| {
                    ui.label("Editor");
                    if self.file_edit_dirty {
                        ui.colored_label(egui::Color32::from_rgb(220, 160, 80), "• unsaved");
                    }
                });
                if let Some(path) = &self.file_edit_path {
                    col.label(path.display().to_string());
                } else {
                    col.label("No file open — click Edit on a file.");
                }
                col.horizontal(|ui| {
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
                if stacked {
                    // Single page scroll — no nested ScrollArea on phone.
                    let resp = col.add(
                        egui::TextEdit::multiline(&mut self.file_edit_buf)
                            .code_editor()
                            .desired_width(f32::INFINITY)
                            .desired_rows(16),
                    );
                    if resp.changed() {
                        self.file_edit_dirty = true;
                    }
                } else {
                    egui::ScrollArea::both()
                        .id_salt("fm_editor")
                        .show(col, |ui| {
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
                }
            }
        });
    }

    fn ui_credentials(&mut self, ui: &mut egui::Ui) {
        let pal = crate::ui::theme::current();

        if self.prefs.chromebook_mode {
            Self::chrome_dialog(ui, "Credentials", 560.0, |ui| {
                // Connected accounts
                ui.label(
                    egui::RichText::new("Connected accounts")
                        .size(15.0)
                        .strong()
                        .color(pal.text),
                );
                ui.label(
                    egui::RichText::new(
                        "Keep multiple GitHub, GitLab, and Gerrit accounts. Switch the active one per provider — that account is used for API calls and HTTPS git.",
                    )
                    .size(12.0)
                    .color(pal.muted),
                );
                ui.add_space(10.0);

                if self.prefs.is_github_logged_in() {
                    if let Some(u) = self.prefs.github_username.clone() {
                        egui::Frame::none()
                            .fill(pal.accent.gamma_multiply(0.85))
                            .rounding(egui::Rounding::same(10.0))
                            .inner_margin(egui::Margin::symmetric(14.0, 12.0))
                            .show(ui, |ui| {
                                ui.horizontal(|ui| {
                                    let _ = ui.radio(true, "");
                                    ui.vertical(|ui| {
                                        ui.label(
                                            egui::RichText::new(format!("@{u}"))
                                                .strong()
                                                .color(pal.on_accent),
                                        );
                                        ui.label(
                                            egui::RichText::new("GitHub · active")
                                                .size(12.0)
                                                .color(pal.on_accent.gamma_multiply(0.85)),
                                        );
                                    });
                                    ui.with_layout(
                                        egui::Layout::right_to_left(egui::Align::Center),
                                        |ui| {
                                            if ui
                                                .add(
                                                    egui::Button::new(
                                                        egui::RichText::new("🗑").color(
                                                            egui::Color32::from_rgb(
                                                                0xF2, 0x8B, 0x82,
                                                            ),
                                                        ),
                                                    )
                                                    .fill(egui::Color32::TRANSPARENT),
                                                )
                                                .on_hover_text("Remove account")
                                                .clicked()
                                            {
                                                self.prefs.clear_github();
                                                self.cred_username_input.clear();
                                                self.cred_token_input.clear();
                                                self.browse_repos.clear();
                                                self.browse_orgs.clear();
                                                self.status_msg =
                                                    "GitHub credentials cleared.".into();
                                            }
                                        },
                                    );
                                });
                            });
                    }
                }

                ui.add_space(14.0);
                ui.label(
                    egui::RichText::new("Add GitHub account")
                        .size(14.0)
                        .strong()
                        .color(pal.text),
                );
                ui.label(
                    egui::RichText::new(
                        "Each successful add is kept in the list above. You do not need to remove an existing account first.",
                    )
                    .size(12.0)
                    .color(pal.muted),
                );
                ui.add_space(8.0);
                Self::paste_field(
                    ui,
                    &self.clipboard,
                    &mut self.cred_username_input,
                    &mut self.status_msg,
                    |edit| edit.hint_text("Username").margin(egui::vec2(12.0, 10.0)),
                );
                ui.add_space(8.0);
                // The button shares the field's row: anything placed below it is
                // hidden behind the keyboard while the field has focus.
                ui.horizontal(|ui| {
                    ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                        Self::paste_button(
                            ui,
                            &self.clipboard,
                            &mut self.cred_token_input,
                            &mut self.status_msg,
                        );
                        ui.add(
                            egui::TextEdit::singleline(&mut self.cred_token_input)
                                .password(true)
                                .desired_width(f32::INFINITY)
                                .hint_text("Personal access token")
                                .margin(egui::vec2(12.0, 10.0)),
                        );
                    });
                });
                ui.add_space(10.0);
                let can_add = !self.cred_username_input.trim().is_empty()
                    && !self.cred_token_input.trim().is_empty();
                if ui
                    .add_enabled(
                        can_add,
                        egui::Button::new(
                            egui::RichText::new("Add GitHub account").color(if can_add {
                                pal.on_accent
                            } else {
                                pal.muted
                            }),
                        )
                        .fill(if can_add { pal.accent } else { pal.high })
                        .rounding(egui::Rounding::same(18.0))
                        .min_size(egui::vec2(0.0, 32.0)),
                    )
                    .clicked()
                {
                    self.save_credentials_from_inputs();
                }
                self.ui_provider_account_forms(ui);

                // Commit identity
                ui.label(
                    egui::RichText::new("Commit identity")
                        .size(15.0)
                        .strong()
                        .color(pal.text),
                );
                ui.label(
                    egui::RichText::new("Used as the author name and email on local commits.")
                        .size(12.0)
                        .color(pal.muted),
                );
                ui.add_space(10.0);
                ui.label(egui::RichText::new("Name").size(12.0).color(pal.muted));
                ui.add(
                    egui::TextEdit::singleline(&mut self.cred_git_name_input)
                        .desired_width(f32::INFINITY)
                        .hint_text("Name")
                        .margin(egui::vec2(12.0, 10.0)),
                );
                ui.add_space(8.0);
                ui.label(egui::RichText::new("Email").size(12.0).color(pal.muted));
                ui.add(
                    egui::TextEdit::singleline(&mut self.cred_git_email_input)
                        .desired_width(f32::INFINITY)
                        .hint_text("Email")
                        .margin(egui::vec2(12.0, 10.0)),
                );
                ui.add_space(10.0);
                if Self::primary_button(ui, "Save author").clicked() {
                    self.save_git_identity_from_inputs();
                }

                ui.add_space(18.0);
                ui.separator();
                ui.add_space(12.0);

                // Signing (layout parity with Kotlin; storage wired when prefs support GPG)
                ui.label(
                    egui::RichText::new("Signing")
                        .size(15.0)
                        .strong()
                        .color(pal.text),
                );
                ui.label(
                    egui::RichText::new(
                        "GPG commit signing uses the secret key and passphrase stored here. The author email should match a UID on the key.",
                    )
                    .size(12.0)
                    .color(pal.muted),
                );
                ui.add_space(8.0);
                ui.horizontal(|ui| {
                    // Display parity; GPG key storage is not persisted in Rust prefs yet.
                    let mut sign = false;
                    let _ = ui.checkbox(&mut sign, "Sign commits with GPG");
                });
                ui.add_space(6.0);
                ui.label(
                    egui::RichText::new("GPG secret key (ASCII-armored)")
                        .size(12.0)
                        .color(pal.muted),
                );
                // Placeholder field area matching Kotlin height
                let (rect, _) = ui.allocate_exact_size(
                    egui::vec2(ui.available_width(), 100.0),
                    egui::Sense::hover(),
                );
                ui.painter().rect_stroke(
                    rect,
                    egui::Rounding::same(8.0),
                    egui::Stroke::new(1.0_f32, pal.border),
                );
                ui.add_space(8.0);
                if Self::primary_button(ui, "Save GPG signing").clicked() {
                    self.set_status(
                        "GPG signing UI is shown for parity; full key storage lands with prefs support.",
                    );
                }

                ui.add_space(18.0);
                ui.separator();
                ui.add_space(12.0);
            });
            return;
        }

        Self::page_title(ui, "Credentials", self.prefs.dark);
        ui.label(
            "Sign in with your GitHub username and a Personal Access Token (PAT). \
             Create a token at GitHub → Settings → Developer settings → Personal access tokens.",
        );
        ui.label("Recommended scopes: repo (classic) or fine-grained repository access.");
        ui.add_space(12.0);

        ui.label("Username");
        Self::paste_field(
            ui,
            &self.clipboard,
            &mut self.cred_username_input,
            &mut self.status_msg,
            |edit| edit.hint_text("your-github-username"),
        );
        ui.add_space(6.0);
        ui.label("Personal Access Token");
        Self::paste_field(
            ui,
            &self.clipboard,
            &mut self.cred_token_input,
            &mut self.status_msg,
            |edit| edit.password(true).hint_text("ghp_… or github_pat_…"),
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

        self.ui_provider_account_forms(ui);

        ui.add_space(16.0);
        ui.separator();
        ui.label(format!("Config file: {}", Prefs::path().display()));
        ui.colored_label(
            egui::Color32::from_rgb(180, 140, 80),
            "Tokens and git identity are stored in prefs.json. Keep that directory private.",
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

    fn try_gitlab_login(&mut self) {
        let host = self.cred_gitlab_host_input.trim().to_string();
        let token = self.cred_gitlab_token_input.trim().to_string();
        let username_in = self.cred_gitlab_username_input.trim().to_string();
        if token.is_empty() {
            self.error_msg = "Enter a GitLab personal access token.".into();
            return;
        }
        let client = GitLabClient::new(&host, &token);
        match client.whoami() {
            Ok(user) => {
                self.prefs.gitlab_host = Some(if host.is_empty() {
                    "https://gitlab.com".into()
                } else {
                    host
                });
                self.prefs.gitlab_token = Some(token);
                let login = if !user.username.is_empty() {
                    user.username.clone()
                } else if !username_in.is_empty() {
                    username_in
                } else {
                    user.username.clone()
                };
                self.prefs.gitlab_username = Some(login.clone());
                let _ = self.prefs.save();
                self.cred_gitlab_username_input = login.clone();
                self.cred_gitlab_token_input.clear();
                self.profile_gl_user = Some(user);
                self.status_msg = format!("GitLab signed in as @{login}");
                self.error_msg.clear();
                self.browse_loaded = false;
            }
            Err(e) => self.error_msg = format!("GitLab sign-in failed: {e}"),
        }
    }

    fn try_gerrit_login(&mut self) {
        let host = self.cred_gerrit_host_input.trim().to_string();
        let user = self.cred_gerrit_username_input.trim().to_string();
        let pass = self.cred_gerrit_password_input.trim().to_string();
        if host.is_empty() || user.is_empty() || pass.is_empty() {
            self.error_msg = "Enter Gerrit host, username, and HTTP password.".into();
            return;
        }
        let client = GerritClient::new(&host, &user, &pass);
        match client.whoami() {
            Ok(acct) => {
                self.prefs.gerrit_host = Some(host);
                self.prefs.gerrit_username = Some(user.clone());
                self.prefs.gerrit_password = Some(pass);
                let _ = self.prefs.save();
                self.cred_gerrit_password_input.clear();
                let label = acct.username.or(acct.name).unwrap_or(user);
                self.status_msg = format!("Gerrit signed in as {label}");
                self.error_msg.clear();
                self.browse_loaded = false;
            }
            Err(e) => self.error_msg = format!("Gerrit sign-in failed: {e}"),
        }
    }

    fn ui_provider_account_forms(&mut self, ui: &mut egui::Ui) {
        let pal = crate::ui::theme::current();

        // —— GitLab ——
        ui.add_space(18.0);
        ui.separator();
        ui.add_space(12.0);
        ui.label(
            egui::RichText::new("GitLab")
                .size(15.0)
                .strong()
                .color(pal.text),
        );
        ui.label(
            egui::RichText::new(
                "Username, personal access token (api scope), and host. Host defaults to https://gitlab.com for gitlab.com; set your self-hosted origin otherwise.",
            )
            .size(12.0)
            .color(pal.muted),
        );
        ui.add_space(8.0);
        if self.prefs.is_gitlab_logged_in() {
            let u = self
                .prefs
                .gitlab_username
                .clone()
                .unwrap_or_else(|| "(token)".into());
            ui.vertical(|ui| {
                ui.label(
                    egui::RichText::new(format!(
                        "GitLab · active  @{u}  ·  {}",
                        self.prefs.gitlab_host_effective()
                    ))
                    .size(13.0)
                    .color(pal.text),
                );
                ui.horizontal(|ui| {
                    if ui.button("Remove").clicked() {
                        self.prefs.clear_gitlab();
                        self.profile_gl_user = None;
                        self.profile_gl_projects.clear();
                        self.browse_gl_projects.clear();
                        self.status_msg = "GitLab credentials cleared.".into();
                    }
                    if ui.button("View profile").clicked() {
                        self.panel = Panel::Profile;
                        self.profile_loaded = false;
                        self.profile_user = None;
                    }
                });
            });
            ui.add_space(6.0);
        }
        ui.label(egui::RichText::new("Host").size(12.0).color(pal.muted));
        Self::paste_field(
            ui,
            &self.clipboard,
            &mut self.cred_gitlab_host_input,
            &mut self.status_msg,
            |edit| {
                edit.hint_text("https://gitlab.com")
                    .margin(egui::vec2(12.0, 10.0))
            },
        );
        ui.add_space(6.0);
        ui.label(egui::RichText::new("Username").size(12.0).color(pal.muted));
        Self::paste_field(
            ui,
            &self.clipboard,
            &mut self.cred_gitlab_username_input,
            &mut self.status_msg,
            |edit| {
                edit.hint_text("GitLab username")
                    .margin(egui::vec2(12.0, 10.0))
            },
        );
        ui.add_space(6.0);
        ui.label(
            egui::RichText::new("Personal access token")
                .size(12.0)
                .color(pal.muted),
        );
        Self::paste_field(
            ui,
            &self.clipboard,
            &mut self.cred_gitlab_token_input,
            &mut self.status_msg,
            |edit| {
                edit.password(true)
                    .hint_text("glpat-…")
                    .margin(egui::vec2(12.0, 10.0))
            },
        );
        ui.add_space(10.0);
        if Self::primary_button(ui, "Add GitLab account").clicked() {
            self.try_gitlab_login();
        }

        // —— Gerrit ——
        ui.add_space(18.0);
        ui.separator();
        ui.add_space(12.0);
        ui.label(
            egui::RichText::new("Gerrit")
                .size(15.0)
                .strong()
                .color(pal.text),
        );
        ui.label(
            egui::RichText::new(
                "HTTP password from Gerrit → Settings → HTTP Credentials (not your account password).",
            )
            .size(12.0)
            .color(pal.muted),
        );
        ui.add_space(8.0);
        if self.prefs.is_gerrit_logged_in() {
            let u = self
                .prefs
                .gerrit_username
                .clone()
                .unwrap_or_else(|| "(user)".into());
            let h = self.prefs.gerrit_host.clone().unwrap_or_default();
            ui.vertical(|ui| {
                ui.label(
                    egui::RichText::new(format!("Gerrit · active  {u}  ·  {h}"))
                        .size(13.0)
                        .color(pal.text),
                );
                ui.horizontal(|ui| {
                    if ui.button("Remove").clicked() {
                        self.prefs.clear_gerrit();
                        self.browse_gerrit_projects.clear();
                        self.status_msg = "Gerrit credentials cleared.".into();
                    }
                });
            });
            ui.add_space(6.0);
        }
        ui.label(egui::RichText::new("Host").size(12.0).color(pal.muted));
        Self::paste_field(
            ui,
            &self.clipboard,
            &mut self.cred_gerrit_host_input,
            &mut self.status_msg,
            |edit| {
                edit.hint_text("https://gerrit.example.com")
                    .margin(egui::vec2(12.0, 10.0))
            },
        );
        ui.add_space(6.0);
        ui.label(egui::RichText::new("Username").size(12.0).color(pal.muted));
        Self::paste_field(
            ui,
            &self.clipboard,
            &mut self.cred_gerrit_username_input,
            &mut self.status_msg,
            |edit| edit.hint_text("Username").margin(egui::vec2(12.0, 10.0)),
        );
        ui.add_space(6.0);
        ui.label(
            egui::RichText::new("HTTP password")
                .size(12.0)
                .color(pal.muted),
        );
        Self::paste_field(
            ui,
            &self.clipboard,
            &mut self.cred_gerrit_password_input,
            &mut self.status_msg,
            |edit| {
                edit.password(true)
                    .hint_text("HTTP password")
                    .margin(egui::vec2(12.0, 10.0))
            },
        );
        ui.add_space(10.0);
        if Self::primary_button(ui, "Add Gerrit account").clicked() {
            self.try_gerrit_login();
        }
        ui.add_space(8.0);
    }

    fn ui_browse(&mut self, ui: &mut egui::Ui) {
        if self.prefs.is_material_layout() {
            Self::page_title(ui, "Browse & Clone", self.prefs.dark);
            self.ui_clone_inline(ui);
            ui.add_space(12.0);
            ui.separator();
            ui.add_space(8.0);
            ui.label(egui::RichText::new("Repositories").strong());
            ui.add_space(6.0);
        } else if self.prefs.chromebook_mode {
            self.ui_browse_chromebook(ui);
            return;
        } else {
            Self::page_title(ui, "Browse", self.prefs.dark);
        }
        if !(self.prefs.is_github_logged_in()
            || self.prefs.is_gitlab_logged_in()
            || self.prefs.is_gerrit_logged_in())
        {
            ui.label("Sign in under Credentials (GitHub, GitLab, or Gerrit).");
            if ui.button("Go to Credentials").clicked() {
                self.panel = Panel::Credentials;
            }
            return;
        }

        ui.horizontal_wrapped(|ui| {
            if self.prefs.is_github_logged_in() {
                if ui
                    .selectable_label(
                        self.browse_source == BrowseSource::Personal,
                        "GitHub · personal",
                    )
                    .clicked()
                {
                    self.browse_source = BrowseSource::Personal;
                    self.browse_page = 1;
                    self.load_browse_repos();
                }
                if ui
                    .selectable_label(self.browse_source == BrowseSource::Org, "GitHub · org")
                    .clicked()
                {
                    self.browse_source = BrowseSource::Org;
                    self.browse_page = 1;
                    if self.browse_orgs.is_empty() {
                        self.load_orgs();
                    }
                }
            }
            if self.prefs.is_gitlab_logged_in() {
                if ui
                    .selectable_label(self.browse_source == BrowseSource::GitLab, "GitLab")
                    .clicked()
                {
                    self.browse_source = BrowseSource::GitLab;
                    self.browse_page = 1;
                    self.load_browse_repos();
                }
                if ui
                    .selectable_label(
                        self.browse_source == BrowseSource::GitLabGroup,
                        "GitLab · group",
                    )
                    .clicked()
                {
                    self.browse_source = BrowseSource::GitLabGroup;
                    self.browse_page = 1;
                    self.load_browse_repos();
                }
            }
            if self.prefs.is_gerrit_logged_in()
                && ui
                    .selectable_label(self.browse_source == BrowseSource::Gerrit, "Gerrit")
                    .clicked()
            {
                self.browse_source = BrowseSource::Gerrit;
                self.load_browse_repos();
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
                if let Some(p) = native_dialogs::pick_folder_simple() {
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

        // GitLab group picker
        if self.browse_source == BrowseSource::GitLabGroup {
            ui.horizontal(|ui| {
                ui.label("Group");
                egui::ComboBox::from_id_salt("browse_gl_group")
                    .selected_text(
                        self.browse_selected_gl_group
                            .clone()
                            .unwrap_or_else(|| "(select)".into()),
                    )
                    .show_ui(ui, |ui| {
                        for g in self.browse_gl_groups.clone() {
                            let path = g.full_path.clone().unwrap_or(g.path.clone());
                            if ui
                                .selectable_label(
                                    self.browse_selected_gl_group.as_deref() == Some(path.as_str()),
                                    &path,
                                )
                                .clicked()
                            {
                                self.browse_selected_gl_group = Some(path);
                                self.browse_page = 1;
                                self.load_browse_repos();
                            }
                        }
                    });
            });
        }

        match self.browse_source {
            BrowseSource::Personal | BrowseSource::Org => {
                let repos: Vec<_> = self
                    .browse_repos
                    .iter()
                    .filter(|r| {
                        filter.is_empty()
                            || r.full_name.to_lowercase().contains(&filter)
                            || r.description
                                .as_ref()
                                .map(|d| d.to_lowercase().contains(&filter))
                                .unwrap_or(false)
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
                            ui.horizontal_wrapped(|ui| {
                                ui.strong(&r.full_name);
                                if r.private {
                                    ui.colored_label(
                                        egui::Color32::from_rgb(200, 160, 80),
                                        "private",
                                    );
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
            BrowseSource::GitLab | BrowseSource::GitLabGroup => {
                let projects: Vec<_> = self
                    .browse_gl_projects
                    .iter()
                    .filter(|r| {
                        filter.is_empty()
                            || r.path_with_namespace.to_lowercase().contains(&filter)
                            || r.description
                                .as_ref()
                                .map(|d| d.to_lowercase().contains(&filter))
                                .unwrap_or(false)
                    })
                    .cloned()
                    .collect();
                if projects.is_empty() {
                    ui.label("(no GitLab projects — check token scopes or group selection)");
                    return;
                }
                egui::ScrollArea::vertical().show(ui, |ui| {
                    for r in projects {
                        ui.group(|ui| {
                            ui.horizontal(|ui| {
                                ui.strong(&r.path_with_namespace);
                                if let Some(v) = &r.visibility {
                                    ui.label(v);
                                }
                                if let Some(stars) = r.star_count {
                                    ui.label(format!("★ {stars}"));
                                }
                            });
                            if let Some(desc) = &r.description {
                                ui.label(desc);
                            }
                            ui.horizontal(|ui| {
                                if ui.button("Clone (HTTPS)").clicked() {
                                    if let Some(url) = r.http_url_to_repo.clone() {
                                        self.clone_url = url;
                                        self.panel = Panel::Clone;
                                    }
                                }
                                if ui.button("Clone (SSH)").clicked() {
                                    if let Some(url) = r.ssh_url_to_repo.clone() {
                                        self.clone_url = url;
                                        self.panel = Panel::Clone;
                                    }
                                }
                                if ui.small_button("Open on GitLab").clicked() {
                                    let _ = open::that(&r.web_url);
                                }
                            });
                        });
                        ui.add_space(4.0);
                    }
                });
            }
            BrowseSource::Gerrit => {
                let projects: Vec<_> = self
                    .browse_gerrit_projects
                    .iter()
                    .filter(|r| {
                        let name = r.name.as_deref().unwrap_or("");
                        filter.is_empty()
                            || name.to_lowercase().contains(&filter)
                            || r.description
                                .as_ref()
                                .map(|d| d.to_lowercase().contains(&filter))
                                .unwrap_or(false)
                    })
                    .cloned()
                    .collect();
                if projects.is_empty() {
                    ui.label("(no Gerrit projects — check host credentials)");
                    return;
                }
                let host = self.prefs.gerrit_host.clone().unwrap_or_default();
                egui::ScrollArea::vertical().show(ui, |ui| {
                    for r in projects {
                        let name = r.name.clone().unwrap_or_else(|| "(project)".into());
                        ui.group(|ui| {
                            ui.horizontal(|ui| {
                                ui.strong(&name);
                                if let Some(s) = &r.state {
                                    ui.label(s);
                                }
                            });
                            if let Some(desc) = &r.description {
                                ui.label(desc);
                            }
                            ui.horizontal(|ui| {
                                if ui.button("Clone (HTTPS)").clicked() {
                                    let url = if host.is_empty() {
                                        name.clone()
                                    } else {
                                        format!("{}/{name}", host.trim_end_matches('/'))
                                    };
                                    self.clone_url = url;
                                    self.panel = Panel::Clone;
                                }
                                if ui.small_button("Copy name").clicked() {
                                    ui.ctx().copy_text(name.clone());
                                }
                            });
                        });
                        ui.add_space(4.0);
                    }
                });
            }
        }
    }

    /// Resolve clone destination: absolute path as-is; relative folder name under
    /// the clone base; empty → base + repo name from URL.
    fn resolve_clone_dest(&self) -> PathBuf {
        let dest = self.clone_dest.trim();
        let base = self.prefs.effective_clone_base();
        if dest.is_empty() || dest == "." {
            let name = repo_name_from_url(&self.clone_url).unwrap_or_else(|| "repo".into());
            return base.join(name);
        }
        let path = PathBuf::from(dest);
        // Chromebook/Android UI labels this field "Folder name (optional)" — a
        // relative name must land under the writable clone base, not `/name`.
        if path.is_absolute() {
            path
        } else {
            base.join(path)
        }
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

    /// Chromebook Browse layout matching Kotlin: provider tabs, org chips, filter.
    fn ui_browse_chromebook(&mut self, ui: &mut egui::Ui) {
        let pal = crate::ui::theme::current();
        let gh_ok = self.prefs.is_github_logged_in();

        ui.label(
            egui::RichText::new("Browse repositories")
                .size(18.0)
                .strong()
                .color(pal.text),
        );
        ui.add_space(10.0);

        // Provider tabs
        ui.horizontal(|ui| {
            let gh = matches!(
                self.browse_source,
                BrowseSource::Personal | BrowseSource::Org
            );
            let gl = matches!(
                self.browse_source,
                BrowseSource::GitLab | BrowseSource::GitLabGroup
            );
            let gr = self.browse_source == BrowseSource::Gerrit;
            let resp = if gh {
                Self::chip_selected(ui, "GitHub")
            } else {
                Self::chip_outline(ui, "GitHub")
            };
            if resp.clicked() && self.prefs.is_github_logged_in() {
                self.browse_source = BrowseSource::Personal;
                self.load_browse_repos();
            }
            let resp = if gl {
                Self::chip_selected(ui, "GitLab")
            } else {
                Self::chip_outline(ui, "GitLab")
            };
            if resp.clicked() && self.prefs.is_gitlab_logged_in() {
                self.browse_source = BrowseSource::GitLab;
                self.load_browse_repos();
            }
            let resp = if gr {
                Self::chip_selected(ui, "Gerrit")
            } else {
                Self::chip_outline(ui, "Gerrit")
            };
            if resp.clicked() && self.prefs.is_gerrit_logged_in() {
                self.browse_source = BrowseSource::Gerrit;
                self.load_browse_repos();
            }
        });
        ui.add_space(10.0);

        let any_ok = gh_ok || self.prefs.is_gitlab_logged_in() || self.prefs.is_gerrit_logged_in();
        if !any_ok {
            ui.label(
                egui::RichText::new(
                    "Add GitHub, GitLab, or Gerrit under Credentials to browse repositories.",
                )
                .color(pal.muted),
            );
            if Self::primary_button(ui, "Open Credentials").clicked() {
                self.panel = Panel::Credentials;
            }
            return;
        }

        // Org picker (dropdown — chips overflow on phone when you have many orgs)
        if self.browse_orgs.is_empty() && !self.browse_loading {
            self.load_orgs();
        }
        ui.horizontal(|ui| {
            ui.label(egui::RichText::new("Source").size(13.0).color(pal.muted));
            let selected_label = if self.browse_source == BrowseSource::Personal
                || self.browse_selected_org.is_none()
            {
                "Personal".to_string()
            } else {
                self.browse_selected_org
                    .clone()
                    .unwrap_or_else(|| "Personal".into())
            };
            egui::ComboBox::from_id_salt("org_picker_cb")
                .selected_text(selected_label)
                .width((ui.available_width() - 64.0).clamp(160.0, 280.0))
                .show_ui(ui, |ui| {
                    let personal_sel = self.browse_source == BrowseSource::Personal
                        && self.browse_selected_org.is_none();
                    if ui.selectable_label(personal_sel, "Personal").clicked() {
                        self.browse_source = BrowseSource::Personal;
                        self.browse_selected_org = None;
                        self.browse_page = 1;
                        self.load_browse_repos();
                    }
                    for org in self.browse_orgs.clone() {
                        let sel = self.browse_selected_org.as_deref() == Some(&org.login);
                        if ui.selectable_label(sel, &org.login).clicked() {
                            self.browse_source = BrowseSource::Org;
                            self.browse_selected_org = Some(org.login);
                            self.browse_page = 1;
                            self.load_browse_repos();
                        }
                    }
                });
            if ui
                .small_button("↻")
                .on_hover_text("Reload organizations and repos")
                .clicked()
            {
                self.load_orgs();
                self.load_browse_repos();
            }
        });
        ui.add_space(10.0);

        ui.add(
            egui::TextEdit::singleline(&mut self.browse_filter)
                .desired_width(f32::INFINITY)
                .hint_text("Filter repositories")
                .margin(egui::vec2(12.0, 10.0)),
        );
        ui.add_space(8.0);

        if self.browse_loading {
            ui.horizontal(|ui| {
                ui.spinner();
                ui.label(egui::RichText::new("Loading…").color(pal.muted).size(13.0));
            });
            return;
        }

        if self.browse_repos.is_empty() {
            self.load_browse_repos();
        }

        // Non-GitHub providers: compact list (shared with desktop semantics).
        if matches!(
            self.browse_source,
            BrowseSource::GitLab | BrowseSource::GitLabGroup | BrowseSource::Gerrit
        ) {
            let filter = self.browse_filter.to_lowercase();
            match self.browse_source {
                BrowseSource::GitLab | BrowseSource::GitLabGroup => {
                    for r in self.browse_gl_projects.clone() {
                        if !filter.is_empty()
                            && !r.path_with_namespace.to_lowercase().contains(&filter)
                        {
                            continue;
                        }
                        Self::chrome_card(ui, |ui| {
                            ui.label(
                                egui::RichText::new(&r.path_with_namespace)
                                    .strong()
                                    .size(15.0),
                            );
                            if let Some(d) = &r.description {
                                ui.label(egui::RichText::new(d).size(12.5).color(pal.muted));
                            }
                            ui.horizontal(|ui| {
                                if ui.button("Clone").clicked() {
                                    if let Some(url) = r.http_url_to_repo.clone() {
                                        self.clone_url = url;
                                        self.panel = Panel::Clone;
                                    }
                                }
                                if ui.small_button("Open").clicked() {
                                    let _ = open::that(&r.web_url);
                                }
                            });
                        });
                        ui.add_space(8.0);
                    }
                }
                BrowseSource::Gerrit => {
                    let host = self.prefs.gerrit_host.clone().unwrap_or_default();
                    for r in self.browse_gerrit_projects.clone() {
                        let name = r.name.clone().unwrap_or_default();
                        if !filter.is_empty() && !name.to_lowercase().contains(&filter) {
                            continue;
                        }
                        Self::chrome_card(ui, |ui| {
                            ui.label(egui::RichText::new(&name).strong().size(15.0));
                            if let Some(d) = &r.description {
                                ui.label(egui::RichText::new(d).size(12.5).color(pal.muted));
                            }
                            if ui.button("Clone").clicked() {
                                self.clone_url = format!("{}/{name}", host.trim_end_matches('/'));
                                self.panel = Panel::Clone;
                            }
                        });
                        ui.add_space(8.0);
                    }
                }
                _ => {}
            }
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

        egui::ScrollArea::vertical()
            .id_salt("browse_cb_scroll")
            .show(ui, |ui| {
                for r in repos {
                    Self::chrome_card(ui, |ui| {
                        ui.horizontal(|ui| {
                            ui.strong(&r.full_name);
                            if r.private {
                                ui.colored_label(pal.danger, "private");
                            }
                        });
                        if let Some(desc) = &r.description {
                            ui.label(egui::RichText::new(desc).size(12.5).color(pal.muted));
                        }
                        ui.add_space(6.0);
                        ui.horizontal(|ui| {
                            if Self::phone_primary_action(
                                ui,
                                self.phone,
                                crate::ui::chrome_icons::ChromeIcon::Download,
                                "Clone",
                            )
                            .clicked()
                            {
                                self.clone_github_repo(&r, false);
                            }
                            if Self::phone_outline_action(
                                ui,
                                self.phone,
                                crate::ui::chrome_icons::ChromeIcon::Files,
                                "Code",
                            )
                            .clicked()
                            {
                                let _ = open::that(&r.html_url);
                            }
                        });
                    });
                    ui.add_space(8.0);
                }
            });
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
                    .on_hover_text("Downloads git-lfs into the QuickGitNext config folder and adds it to PATH for this app")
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
        let Some(repo) = self.repo.clone() else {
            ui.label("No repository open.");
            return;
        };

        if self.prefs.chromebook_mode {
            self.ui_status_chromebook(ui, &repo);
            return;
        }

        Self::page_title(ui, "Changes", self.prefs.dark);
        // Force push, push with rebase and LFS live in the shared sheet.
        if ui.button("Git actions…").clicked() {
            self.git_actions_step = Some("root".into());
            self.modal_suppress_outside = true;
        }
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
                        let lfs_note = if repo_uses_lfs(&repo) && lfs_available() {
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
                        let lfs_note = if repo_uses_lfs(&repo) && lfs_available() {
                            match lfs_push_branch(&repo, &remote_name) {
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
                            let lfs_note = if repo_uses_lfs(&repo) && lfs_available() {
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
                            let lfs_note = if repo_uses_lfs(&repo) && lfs_available() {
                                match lfs_push_branch(&repo, &remote_name) {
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
                    let mut msg = self.commit_message.clone();
                    let cos = self.co_authors_input.trim();
                    if !cos.is_empty() {
                        if !msg.is_empty() && !msg.ends_with('\n') {
                            msg.push('\n');
                        }
                        msg.push('\n');
                        for part in cos.split(&[',', '\n'][..]) {
                            let p = part.trim();
                            if p.is_empty() {
                                continue;
                            }
                            msg.push_str("Co-authored-by: ");
                            msg.push_str(p);
                            msg.push('\n');
                        }
                    }
                    match CommitService::commit(
                        &repo,
                        &msg,
                        name_owned.as_deref(),
                        email_owned.as_deref(),
                    ) {
                        Ok(id) => {
                            self.status_msg = format!("Committed {id}");
                            self.commit_message.clear();
                            self.co_authors_input.clear();
                            self.error_msg.clear();
                            self.refresh_after_worktree_change();
                            self.refresh_stash();
                        }
                        Err(e) => self.error_msg = e.to_string(),
                    }
                }
                if ui.button("Stash push").clicked() {
                    match StashService::push(&repo, Some("QuickGitNext stash")) {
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
            Self::paste_field(
                ui,
                &self.clipboard,
                &mut self.co_authors_input,
                &mut self.status_msg,
                |edit| edit.hint_text("Co-authors: Name <email>"),
            );
            ui.label("Co-authors");
            ui.horizontal(|ui| {
                ui.with_layout(egui::Layout::right_to_left(egui::Align::Min), |ui| {
                    Self::paste_button(
                        ui,
                        &self.clipboard,
                        &mut self.commit_message,
                        &mut self.status_msg,
                    );
                    ui.add(
                        egui::TextEdit::multiline(&mut self.commit_message)
                            .desired_width(f32::INFINITY)
                            .desired_rows(2),
                    );
                });
            });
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

    /// Chromebook Status layout matching Kotlin: Changed files card + Commit card.
    fn ui_status_chromebook(&mut self, ui: &mut egui::Ui, repo: &OpenRepo) {
        let pal = crate::ui::theme::current();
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
            ui.add_space(8.0);
        }

        // Changed files card
        Self::chrome_card(ui, |ui| {
            if self.phone {
                ui.set_min_width(ui.available_width());
            }
            ui.label(
                egui::RichText::new("Changed files")
                    .size(13.0)
                    .strong()
                    .color(pal.muted),
            );
            ui.add_space(8.0);
            ui.add_enabled_ui(idle, |ui| {
                // Title row: actions on the left, refresh icon on the right (phone).
                ui.horizontal(|ui| {
                    ui.horizontal_wrapped(|ui| {
                        if Self::phone_outline_action(
                            ui,
                            self.phone,
                            crate::ui::chrome_icons::ChromeIcon::Check,
                            "Stage all",
                        )
                        .clicked()
                        {
                            let repo = repo.clone();
                            let ctx = ui.ctx().clone();
                            self.start_local_git(&ctx, "Staging all", move || {
                                CommitService::stage_all(&repo).map_err(|e| e.to_string())?;
                                Ok("Staged all.".into())
                            });
                        }
                        if Self::phone_outline_action(
                            ui,
                            self.phone,
                            crate::ui::chrome_icons::ChromeIcon::Plus,
                            "Stage",
                        )
                        .clicked()
                        {
                            if let Some(st) = &self.status {
                                let paths: Vec<String> =
                                    st.entries.iter().map(|e| e.path.clone()).collect();
                                if !paths.is_empty() {
                                    let repo = repo.clone();
                                    let ctx = ui.ctx().clone();
                                    self.start_local_git(&ctx, "Staging", move || {
                                        let refs: Vec<&str> =
                                            paths.iter().map(|s| s.as_str()).collect();
                                        CommitService::stage_paths(&repo, &refs)
                                            .map_err(|e| e.to_string())?;
                                        Ok("Staged selected.".into())
                                    });
                                }
                            }
                        }
                        if Self::phone_outline_action(
                            ui,
                            self.phone,
                            crate::ui::chrome_icons::ChromeIcon::Close,
                            "Unstage",
                        )
                        .clicked()
                        {
                            let repo = repo.clone();
                            let ctx = ui.ctx().clone();
                            self.start_local_git(&ctx, "Unstaging", move || {
                                CommitService::unstage_all(&repo).map_err(|e| e.to_string())?;
                                Ok("Unstaged all.".into())
                            });
                        }
                        if Self::phone_outline_action(
                            ui,
                            self.phone,
                            crate::ui::chrome_icons::ChromeIcon::Trash,
                            "Discard",
                        )
                        .clicked()
                        {
                            let repo = repo.clone();
                            let ctx = ui.ctx().clone();
                            self.start_local_git(&ctx, "Unstaging", move || {
                                CommitService::unstage_all(&repo).map_err(|e| e.to_string())?;
                                Ok("Unstaged (discard selection via file row).".into())
                            });
                        }
                        if !self.phone && Self::outline_button(ui, "Refresh").clicked() {
                            let ctx = ui.ctx().clone();
                            let repo = repo.clone();
                            self.start_local_git(&ctx, "Refreshing status", move || {
                                StatusService::snapshot(&repo).map_err(|e| e.to_string())?;
                                Ok("Refreshed.".into())
                            });
                        }
                    });
                    if self.phone {
                        ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                            if crate::ui::chrome_icons::chrome_icon_button(
                                ui,
                                crate::ui::chrome_icons::ChromeIcon::Refresh,
                                28.0,
                                "Refresh",
                                false,
                                true,
                                pal.accent,
                            )
                            .clicked()
                            {
                                let ctx = ui.ctx().clone();
                                let repo = repo.clone();
                                self.start_local_git(&ctx, "Refreshing status", move || {
                                    StatusService::snapshot(&repo).map_err(|e| e.to_string())?;
                                    Ok("Refreshed.".into())
                                });
                            }
                        });
                    }
                });
            });
            ui.add_space(12.0);

            let entries = self
                .status
                .as_ref()
                .map(|s| s.entries.clone())
                .unwrap_or_default();
            if entries.is_empty() {
                ui.vertical_centered(|ui| {
                    ui.add_space(24.0);
                    ui.label(
                        egui::RichText::new("Working tree clean")
                            .size(14.0)
                            .color(pal.muted),
                    );
                    ui.add_space(24.0);
                });
            } else {
                // Phone: page scrolls. Tablet/desktop (8"+): cap list height so each
                // staged/unstaged row stays compact instead of stretching top-to-bottom.
                let list_max_h = if self.phone {
                    f32::INFINITY
                } else {
                    (ui.available_height() * 0.45_f32).clamp(160.0_f32, 320.0_f32)
                };
                egui::ScrollArea::vertical()
                    .id_salt("status_changed_files")
                    .auto_shrink([false, true])
                    .max_height(list_max_h)
                    .show(ui, |ui| {
                        for e in &entries {
                            let phone = self.phone;
                            if phone {
                                ui.vertical(|ui| {
                                    ui.set_min_height(0.0_f32);
                                    ui.monospace(format!("{:>4}  {}", e.status, e.path));
                                    ui.horizontal(|ui| {
                                        if ui.small_button("Unstage").clicked() {
                                            match CommitService::unstage_paths(repo, &[&e.path]) {
                                                Ok(()) => {
                                                    self.status_msg =
                                                        format!("Unstaged {}", e.path);
                                                    self.refresh_after_worktree_change();
                                                }
                                                Err(err) => self.error_msg = err.to_string(),
                                            }
                                        }
                                        if ui.small_button("Stage").clicked() {
                                            match CommitService::stage_paths(repo, &[&e.path]) {
                                                Ok(()) => {
                                                    self.status_msg = format!("Staged {}", e.path);
                                                    self.refresh_after_worktree_change();
                                                }
                                                Err(err) => self.error_msg = err.to_string(),
                                            }
                                        }
                                    });
                                });
                                ui.add_space(4.0_f32);
                            } else {
                                // Single compact horizontal row — fixed visual height.
                                ui.horizontal(|ui| {
                                    ui.set_height(28.0_f32);
                                    ui.monospace(format!("{:>4}  {}", e.status, e.path));
                                    ui.with_layout(
                                        egui::Layout::right_to_left(egui::Align::Center),
                                        |ui| {
                                            if ui.small_button("Stage").clicked() {
                                                match CommitService::stage_paths(repo, &[&e.path]) {
                                                    Ok(()) => {
                                                        self.status_msg =
                                                            format!("Staged {}", e.path);
                                                        self.refresh_after_worktree_change();
                                                    }
                                                    Err(err) => self.error_msg = err.to_string(),
                                                }
                                            }
                                            if ui.small_button("Unstage").clicked() {
                                                match CommitService::unstage_paths(repo, &[&e.path])
                                                {
                                                    Ok(()) => {
                                                        self.status_msg =
                                                            format!("Unstaged {}", e.path);
                                                        self.refresh_after_worktree_change();
                                                    }
                                                    Err(err) => self.error_msg = err.to_string(),
                                                }
                                            }
                                        },
                                    );
                                });
                            }
                        }
                    });
            }
        });

        ui.add_space(12.0);

        // Commit card
        Self::chrome_card(ui, |ui| {
            ui.label(
                egui::RichText::new("Commit")
                    .size(13.0)
                    .strong()
                    .color(pal.muted),
            );
            ui.add_space(8.0);
            ui.label(egui::RichText::new("Message").size(12.0).color(pal.muted));
            ui.horizontal(|ui| {
                ui.with_layout(egui::Layout::right_to_left(egui::Align::Min), |ui| {
                    Self::paste_button(
                        ui,
                        &self.clipboard,
                        &mut self.commit_message,
                        &mut self.status_msg,
                    );
                    ui.add(
                        egui::TextEdit::multiline(&mut self.commit_message)
                            .desired_width(f32::INFINITY)
                            .desired_rows(3)
                            .hint_text("Message"),
                    );
                });
            });
            ui.add_space(8.0);
            ui.label(
                egui::RichText::new("Co-authors")
                    .size(12.0)
                    .color(pal.muted),
            );
            Self::paste_field(
                ui,
                &self.clipboard,
                &mut self.co_authors_input,
                &mut self.status_msg,
                |edit| edit.hint_text("Name <email>, …"),
            );

            ui.add_space(10.0);
            ui.horizontal(|ui| {
                if Self::phone_primary_action(
                    ui,
                    self.phone,
                    crate::ui::chrome_icons::ChromeIcon::Commit,
                    "Commit",
                )
                .clicked()
                {
                    let name = self.prefs.git_user_name.clone();
                    let email = self.prefs.git_user_email.clone();
                    let mut msg = self.commit_message.clone();
                    let cos = self.co_authors_input.trim();
                    if !cos.is_empty() {
                        if !msg.is_empty() && !msg.ends_with('\n') {
                            msg.push('\n');
                        }
                        msg.push('\n');
                        for part in cos.split(&[',', '\n'][..]) {
                            let p = part.trim();
                            if p.is_empty() {
                                continue;
                            }
                            msg.push_str("Co-authored-by: ");
                            msg.push_str(p);
                            msg.push('\n');
                        }
                    }
                    let repo = repo.clone();
                    let ctx = ui.ctx().clone();
                    self.commit_message.clear();
                    self.co_authors_input.clear();
                    self.start_local_git(&ctx, "Committing", move || {
                        let id =
                            CommitService::commit(&repo, &msg, name.as_deref(), email.as_deref())
                                .map_err(|e| e.to_string())?;
                        Ok(format!("Committed {id}"))
                    });
                }
                if Self::phone_outline_action(
                    ui,
                    self.phone,
                    crate::ui::chrome_icons::ChromeIcon::Pull,
                    "Pull",
                )
                .clicked()
                {
                    let repo = repo.clone();
                    let token = self.prefs.github_token.clone();
                    let ctx = ui.ctx().clone();
                    self.start_git_net_job(&ctx, "Pulling…", true, move || {
                        RemoteService::pull(&repo, "origin", token.as_deref())
                            .map_err(|e| e.to_string())
                    });
                }
                if Self::phone_outline_action(
                    ui,
                    self.phone,
                    crate::ui::chrome_icons::ChromeIcon::Push,
                    "Push",
                )
                .clicked()
                {
                    let repo = repo.clone();
                    let token = self.prefs.github_token.clone();
                    let ctx = ui.ctx().clone();
                    self.start_git_net_job(&ctx, "Pushing…", true, move || {
                        RemoteService::push(&repo, "origin", token.as_deref())
                            .map_err(|e| e.to_string())?;
                        Ok("Push OK".into())
                    });
                }
                // Advanced git menu (force push / LFS).
                if Self::phone_outline_action(
                    ui,
                    self.phone,
                    crate::ui::chrome_icons::ChromeIcon::Menu,
                    "Git actions",
                )
                .clicked()
                {
                    self.git_actions_step = Some("root".into());
                    self.modal_suppress_outside = true;
                }
                // History on the right of the Changes action row (Android only here).
                ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                    if Self::phone_outline_action(
                        ui,
                        self.phone,
                        crate::ui::chrome_icons::ChromeIcon::History,
                        "History",
                    )
                    .clicked()
                    {
                        self.panel = Panel::History;
                    }
                });
            });
        });
    }

    /// Centered Add remote dialog (name + URL + Add remote / Cancel).
    fn ui_add_remote_dialog(&mut self, ui: &mut egui::Ui) {
        let pal = crate::ui::theme::current();
        let mut close = false;
        let mut do_add = false;

        let modal_resp = egui::Area::new(egui::Id::new("add_remote_modal"))
            .order(egui::Order::Foreground)
            .anchor(egui::Align2::CENTER_CENTER, egui::vec2(0.0, 0.0))
            .interactable(true)
            .show(ui.ctx(), |ui| {
                egui::Frame::none()
                    .fill(pal.panel)
                    .rounding(egui::Rounding::same(16.0_f32))
                    .stroke(egui::Stroke::NONE)
                    .inner_margin(egui::Margin::symmetric(20.0_f32, 16.0_f32))
                    .show(ui, |ui| {
                        ui.set_width(420.0_f32.min(ui.ctx().screen_rect().width() - 64.0));
                        ui.label(
                            egui::RichText::new("Add remote")
                                .size(18.0)
                                .strong()
                                .color(pal.text),
                        );
                        ui.add_space(12.0);
                        ui.label(egui::RichText::new("Name").size(12.0).color(pal.muted));
                        ui.add(
                            egui::TextEdit::singleline(&mut self.new_remote_name)
                                .desired_width(ui.available_width())
                                .hint_text("origin")
                                .margin(egui::vec2(12.0, 8.0)),
                        );
                        ui.add_space(8.0);
                        ui.label(egui::RichText::new("URL").size(12.0).color(pal.muted));
                        ui.add(
                            egui::TextEdit::singleline(&mut self.new_remote_url)
                                .desired_width(ui.available_width())
                                .hint_text("https://github.com/owner/repo.git")
                                .margin(egui::vec2(12.0, 8.0)),
                        );
                        ui.add_space(16.0);
                        ui.horizontal(|ui| {
                            if Self::outline_button(ui, "Cancel").clicked() {
                                close = true;
                            }
                            ui.with_layout(
                                egui::Layout::right_to_left(egui::Align::Center),
                                |ui| {
                                    if Self::primary_button(ui, "Add remote").clicked() {
                                        do_add = true;
                                    }
                                },
                            );
                        });
                    });
            });

        if do_add {
            let name = self.new_remote_name.trim().to_string();
            let url = self.new_remote_url.trim().to_string();
            if name.is_empty() || url.is_empty() {
                self.error_msg = "Remote name and URL are required.".into();
            } else if let Some(repo) = self.repo.clone() {
                match RemoteService::add(&repo, &name, &url) {
                    Ok(()) => {
                        self.status_msg = format!("Added remote {name} → {url}");
                        self.new_remote_name.clear();
                        self.new_remote_url.clear();
                        self.show_add_remote = false;
                        self.refresh_remotes();
                    }
                    Err(e) => self.error_msg = e.to_string(),
                }
            }
        }
        if close || self.modal_dim_wants_close(ui.ctx(), "add_remote_dim", modal_resp.response.rect)
        {
            ui.ctx().memory_mut(|m| {
                if let Some(id) = m.focused() {
                    m.surrender_focus(id);
                }
            });
            self.show_add_remote = false;
        }
    }

    fn ui_branches(&mut self, ui: &mut egui::Ui) {
        let Some(repo) = self.repo.clone() else {
            ui.label("No repository open.");
            return;
        };

        if self.prefs.chromebook_mode {
            let pal = crate::ui::theme::current();
            let phone = self.phone;

            // Centered Add remote dialog (name + URL).
            if self.show_add_remote {
                self.ui_add_remote_dialog(ui);
                return;
            }

            if !self.remotes_loaded {
                self.refresh_remotes();
            }

            // Single content block (page ScrollArea is already outer) — no nested
            // ScrollArea so remotes + branch list scroll together on phone.
            ui.label(
                egui::RichText::new("Remotes")
                    .size(13.0)
                    .strong()
                    .color(pal.muted),
            );
            ui.add_space(6.0);
            if self.remotes.is_empty() {
                ui.label(
                    egui::RichText::new("No remotes configured.")
                        .size(12.0)
                        .color(pal.muted),
                );
            } else {
                for r in self.remotes.clone() {
                    Self::chrome_card(ui, |ui| {
                        ui.set_min_width(ui.available_width());
                        ui.vertical(|ui| {
                            ui.set_width(ui.available_width());
                            ui.label(egui::RichText::new(&r.name).strong().size(13.5));
                            ui.add(
                                egui::Label::new(
                                    egui::RichText::new(&r.url).size(11.5).color(pal.muted),
                                )
                                .wrap(),
                            );
                            ui.add_space(6.0);
                            if Self::phone_outline_action(
                                ui,
                                phone,
                                crate::ui::chrome_icons::ChromeIcon::Fetch,
                                "Fetch",
                            )
                            .clicked()
                            {
                                let token = self.token_opt().map(|s| s.to_string());
                                let ctx = ui.ctx().clone();
                                let repo = repo.clone();
                                let name = r.name.clone();
                                self.start_git_net_job(
                                    &ctx,
                                    format!("Fetching {name}…"),
                                    true,
                                    move || {
                                        RemoteService::fetch_with_token(
                                            &repo,
                                            &name,
                                            token.as_deref(),
                                        )
                                        .map_err(|e| e.to_string())
                                        .map(|_| format!("Fetched {name}"))
                                    },
                                );
                            }
                        });
                    });
                    ui.add_space(6.0);
                }
            }
            ui.horizontal_wrapped(|ui| {
                if Self::phone_outline_action(
                    ui,
                    phone,
                    crate::ui::chrome_icons::ChromeIcon::Plus,
                    "Add remote",
                )
                .clicked()
                {
                    self.show_add_remote = true;
                    self.modal_suppress_outside = true;
                    if self.new_remote_name.is_empty() {
                        self.new_remote_name = "origin".into();
                    }
                }
                if Self::phone_outline_action(
                    ui,
                    phone,
                    crate::ui::chrome_icons::ChromeIcon::Fetch,
                    "Fetch origin",
                )
                .clicked()
                {
                    let token = self.token_opt().map(|s| s.to_string());
                    let ctx = ui.ctx().clone();
                    let repo = repo.clone();
                    self.start_git_net_job(&ctx, "Fetching origin…", true, move || {
                        RemoteService::fetch_with_token(&repo, "origin", token.as_deref())
                            .map_err(|e| e.to_string())
                            .map(|_| "Fetched origin".into())
                    });
                }
            });
            ui.add_space(14.0);
            if phone {
                ui.vertical(|ui| {
                    ui.set_width(ui.available_width());
                    ui.add(
                        egui::TextEdit::singleline(&mut self.new_branch_name)
                            .desired_width(f32::INFINITY)
                            .hint_text("New branch name")
                            .margin(egui::vec2(12.0, 8.0)),
                    );
                    ui.add_space(6.0);
                    if Self::phone_primary_action(
                        ui,
                        true,
                        crate::ui::chrome_icons::ChromeIcon::Plus,
                        "Create",
                    )
                    .clicked()
                        && !self.new_branch_name.is_empty()
                    {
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
            } else {
                ui.horizontal(|ui| {
                    ui.add(
                        egui::TextEdit::singleline(&mut self.new_branch_name)
                            .desired_width(ui.available_width() - 90.0)
                            .hint_text("New branch name")
                            .margin(egui::vec2(12.0, 8.0)),
                    );
                    if Self::primary_button(ui, "Create").clicked()
                        && !self.new_branch_name.is_empty()
                    {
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
            }
            ui.add_space(6.0);
            ui.add(
                egui::Label::new(
                    egui::RichText::new(
                        "Tap a local branch to switch, or a remote branch to create a tracking branch.",
                    )
                    .size(11.5)
                    .color(pal.muted),
                )
                .wrap(),
            );
            ui.add_space(8.0);
            for b in self.branches.clone() {
                let mark = match (b.is_head, phone) {
                    (false, _) => "",
                    (true, false) => "✎ ",
                    (true, true) => "• ",
                };
                let sub = if b.is_head {
                    "current".to_string()
                } else if b.is_remote {
                    "remote — checkout & track".to_string()
                } else {
                    "local".to_string()
                };
                ui.vertical(|ui| {
                    ui.set_width(ui.available_width());
                    ui.label(egui::RichText::new(format!("{mark}{}", b.name)).strong());
                    ui.label(egui::RichText::new(sub).size(11.5).color(pal.muted));
                    if !b.is_head {
                        ui.add_space(4.0);
                        let label = if b.is_remote {
                            "Checkout & track"
                        } else {
                            "Checkout"
                        };
                        if Self::phone_outline_action(
                            ui,
                            phone,
                            crate::ui::chrome_icons::ChromeIcon::Checkout,
                            label,
                        )
                        .clicked()
                        {
                            match BranchService::checkout(&repo, &b.name) {
                                Ok(()) => {
                                    self.status_msg = format!("Checked out {}", b.name);
                                    self.refresh_branches();
                                    self.refresh_status();
                                }
                                Err(e) => self.error_msg = e.to_string(),
                            }
                        }
                    }
                });
                ui.add_space(10.0);
            }
            return;
        }

        Self::page_title(ui, "Branches", self.prefs.dark);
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

    /// Shared History "Past code" pane (desktop side column / Android drill-in).
    fn ui_history_past_code(
        &self,
        col: &mut egui::Ui,
        open_file: &mut Option<String>,
        tree_nav: &mut Option<String>,
        do_reset: &mut Option<(String, &'static str)>,
    ) {
        let pal = crate::ui::theme::current();
        if let Some(sid) = self.history_selected_id.clone() {
            let short = if sid.len() > 8 {
                &sid[..8]
            } else {
                sid.as_str()
            };
            col.label(
                egui::RichText::new(format!("Commit {short}"))
                    .size(12.0)
                    .color(pal.muted),
            );
            if !self.phone {
                col.horizontal_wrapped(|ui| {
                    if Self::outline_button(ui, "Soft reset").clicked() {
                        *do_reset = Some((sid.clone(), "soft"));
                    }
                    if Self::outline_button(ui, "Mixed reset").clicked() {
                        *do_reset = Some((sid.clone(), "mixed"));
                    }
                    if Self::outline_button(ui, "Hard reset").clicked() {
                        *do_reset = Some((sid.clone(), "hard"));
                    }
                });
            }
            col.add_space(4.0);
            col.label(egui::RichText::new("Changed files").strong().size(12.5));
            egui::ScrollArea::vertical()
                .id_salt("history_changes")
                .max_height(if self.phone { 140.0 } else { 160.0 })
                .show(col, |ui| {
                    if self.history_changes.is_empty() {
                        ui.label(egui::RichText::new("No path changes.").color(pal.muted));
                    }
                    for (st, path) in self.history_changes.clone() {
                        if ui
                            .add(
                                egui::Label::new(format!("{st}  {path}"))
                                    .sense(egui::Sense::click()),
                            )
                            .clicked()
                        {
                            *open_file = Some(path);
                        }
                    }
                });
            col.add_space(6.0);
            col.horizontal_wrapped(|ui| {
                ui.label(egui::RichText::new("Browse tree").strong().size(12.5));
                if !self.history_tree_dir.is_empty() && ui.small_button("↑ up").clicked() {
                    let mut parts: Vec<&str> = self
                        .history_tree_dir
                        .split('/')
                        .filter(|s| !s.is_empty())
                        .collect();
                    parts.pop();
                    *tree_nav = Some(parts.join("/"));
                }
            });
            col.label(
                egui::RichText::new(if self.history_tree_dir.is_empty() {
                    "/".into()
                } else {
                    format!("/{}", self.history_tree_dir)
                })
                .size(11.5)
                .color(pal.muted),
            );
            egui::ScrollArea::vertical()
                .id_salt("history_tree")
                .auto_shrink([false, false])
                .max_height(if self.phone { 180.0 } else { 240.0 })
                .show(col, |ui| {
                    for (name, is_dir) in self.history_tree_entries.clone() {
                        let label = if is_dir {
                            format!("📁 {name}/")
                        } else {
                            format!("📄 {name}")
                        };
                        if ui
                            .add(egui::Label::new(label).sense(egui::Sense::click()))
                            .clicked()
                        {
                            if is_dir {
                                let next = if self.history_tree_dir.is_empty() {
                                    name
                                } else {
                                    format!("{}/{}", self.history_tree_dir, name)
                                };
                                *tree_nav = Some(next);
                            } else {
                                let path = if self.history_tree_dir.is_empty() {
                                    name
                                } else {
                                    format!("{}/{}", self.history_tree_dir, name)
                                };
                                *open_file = Some(path);
                            }
                        }
                    }
                });
            if let Some((path, content)) = &self.history_file_view {
                col.add_space(6.0);
                col.label(
                    egui::RichText::new(format!("File · {path}"))
                        .strong()
                        .size(12.5),
                );
                egui::ScrollArea::vertical()
                    .id_salt("history_file")
                    .max_height(if self.phone { 420.0 } else { 480.0 })
                    .show(col, |ui| {
                        ui.add(
                            egui::Label::new(
                                egui::RichText::new(content.as_str()).monospace().size(12.0),
                            )
                            .wrap(),
                        );
                    });
            } else {
                col.add_space(4.0);
                col.label(
                    egui::RichText::new(
                        "Tap a changed file or tree entry to view its contents at this commit.",
                    )
                    .color(pal.muted)
                    .size(12.0),
                );
            }
        } else {
            col.label(
                egui::RichText::new(
                    "Select a commit to list changed files and browse the tree as it was then.",
                )
                .color(pal.muted),
            );
        }
    }

    fn ui_history(&mut self, ui: &mut egui::Ui) {
        let pal = crate::ui::theme::current();
        if self.prefs.chromebook_mode {
            ui.label(
                egui::RichText::new(
                    "Branch log · cherry-pick, revert, or reset onto the current branch",
                )
                .size(12.0)
                .color(pal.muted),
            );
        } else {
            Self::page_title(ui, "History", self.prefs.dark);
        }
        if self.repo.is_none() {
            ui.label("Open a repository to view history, browse past files, and cherry-pick / revert / reset.");
            return;
        }
        if !self.branches_loaded {
            self.refresh_branches();
        }
        if !self.commits_loaded {
            self.refresh_log();
        }

        ui.horizontal(|ui| {
            ui.label("Log limit");
            ui.add(egui::DragValue::new(&mut self.log_limit).range(5..=500));
            if ui.button("↻ Reload").clicked() {
                self.refresh_log();
            }
        });
        ui.add_space(4.0);

        // Ref selector: dropdown on phone/Android (saves space); chips on desktop.
        if self.phone {
            let mut selected_label = self
                .history_log_ref
                .clone()
                .unwrap_or_else(|| "Current branch".to_string());
            // Ensure the label stays valid if the branch list changed.
            if self.history_log_ref.is_some()
                && !self
                    .branches
                    .iter()
                    .any(|b| Some(b.name.as_str()) == self.history_log_ref.as_deref())
            {
                selected_label = self
                    .history_log_ref
                    .clone()
                    .unwrap_or_else(|| "Current branch".to_string());
            }
            ui.horizontal(|ui| {
                ui.label("Branch");
                egui::ComboBox::from_id_salt("history_branch_dropdown")
                    .width(ui.available_width().max(160.0) - 60.0)
                    .selected_text(&selected_label)
                    .show_ui(ui, |ui| {
                        let current = self.history_log_ref.is_none();
                        if ui.selectable_label(current, "Current branch").clicked()
                            && self.history_log_ref.is_some()
                        {
                            self.history_log_ref = None;
                            self.refresh_log();
                        }
                        for b in self.branches.clone() {
                            let sel = self.history_log_ref.as_deref() == Some(b.name.as_str());
                            if ui.selectable_label(sel, &b.name).clicked()
                                && self.history_log_ref.as_deref() != Some(b.name.as_str())
                            {
                                self.history_log_ref = Some(b.name.clone());
                                self.refresh_log();
                            }
                        }
                    });
            });
        } else {
            // Ref chips: current branch + local/remote branches
            ui.horizontal_wrapped(|ui| {
                let current = self.history_log_ref.is_none();
                let resp = if current {
                    Self::chip_selected(ui, "Current branch")
                } else {
                    Self::chip_outline(ui, "Current branch")
                };
                if resp.clicked() {
                    self.history_log_ref = None;
                    self.refresh_log();
                }
                for b in self.branches.clone() {
                    let sel = self.history_log_ref.as_deref() == Some(b.name.as_str());
                    let resp = if sel {
                        Self::chip_selected(ui, &b.name)
                    } else {
                        Self::chip_outline(ui, &b.name)
                    };
                    if resp.clicked() {
                        self.history_log_ref = Some(b.name.clone());
                        self.refresh_log();
                    }
                }
            });
        }

        // Multi cherry-pick bar
        if !self.history_cherry_selection.is_empty() {
            ui.add_space(6.0);
            let n = self.history_cherry_selection.len();
            ui.horizontal(|ui| {
                ui.label(egui::RichText::new(format!("{n} selected")).strong());
                if ui.button("Clear").clicked() {
                    self.history_cherry_selection.clear();
                }
                if Self::primary_button(ui, &format!("Cherry-pick {n}")).clicked() {
                    if let Some(repo) = self.repo.clone() {
                        let (name, email) = self.history_identity();
                        let ids: Vec<String> =
                            self.history_cherry_selection.iter().cloned().collect();
                        let mut ok = 0usize;
                        let mut err: Option<String> = None;
                        for id in &ids {
                            match HistoryService::cherry_pick(
                                &repo,
                                id,
                                name.as_deref(),
                                email.as_deref(),
                            ) {
                                Ok(_) => ok += 1,
                                Err(e) => {
                                    err = Some(e.to_string());
                                    break;
                                }
                            }
                        }
                        if let Some(e) = err {
                            self.set_error(format!("Cherry-pick stopped after {ok}: {e}"));
                        } else {
                            self.set_status(format!(
                                "Cherry-picked {ok} commit(s) onto current branch"
                            ));
                        }
                        self.history_cherry_selection.clear();
                        self.history_log_ref = None;
                        self.refresh_log();
                        self.refresh_after_worktree_change();
                    }
                }
            });
        }

        ui.add_space(6.0);
        ui.separator();

        // Layout: commit list | past files / changes.
        // Phone: pressing a commit drills into a full past-code view (Back returns).
        // Desktop: selecting a commit shows past code in the adjacent column.
        let mut open_id: Option<String> = None;
        let mut do_cherry: Option<String> = None;
        let mut do_revert: Option<String> = None;
        let mut do_reset: Option<(String, &'static str)> = None;
        let mut tree_nav: Option<String> = None;
        let mut open_file: Option<String> = None;

        let stacked = self.phone;
        let phone_detail = self.phone && self.history_selected_id.is_some();

        if phone_detail {
            ui.horizontal(|ui| {
                if crate::ui::chrome_icons::chrome_icon_button(
                    ui,
                    crate::ui::chrome_icons::ChromeIcon::Back,
                    32.0,
                    "Back to commits",
                    false,
                    true,
                    pal.accent,
                )
                .clicked()
                {
                    self.history_selected_id = None;
                    self.history_changes.clear();
                    self.history_tree_dir.clear();
                    self.history_tree_entries.clear();
                    self.history_file_view = None;
                }
                ui.heading("Past code");
            });
            ui.add_space(6.0);
            // Commit cards carry no buttons on phone, so the actions live here.
            if let Some(sid) = self.history_selected_id.clone() {
                ui.horizontal_wrapped(|ui| {
                    if Self::outline_button(ui, "Cherry-pick").clicked() {
                        do_cherry = Some(sid.clone());
                    }
                    if Self::outline_button(ui, "Revert").clicked() {
                        do_revert = Some(sid.clone());
                    }
                });
                ui.add_space(6.0);
            }
            self.ui_history_past_code(ui, &mut open_file, &mut tree_nav, &mut do_reset);
        } else {
            Self::split(ui, stacked, 2, |column, col| {
                if column == 0 {
                    col.heading("Commits");
                    egui::ScrollArea::vertical()
                        .id_salt("history_commits")
                        .auto_shrink([false, stacked])
                        .max_height(if stacked { 480.0 } else { f32::INFINITY })
                        .show(col, |ui| {
                            for c in self.commits.clone() {
                                let selected =
                                    self.history_selected_id.as_deref() == Some(c.id.as_str());
                                let multi = self.history_cherry_selection.contains(&c.id);
                                let short = if c.id.len() > 8 {
                                    &c.id[..8]
                                } else {
                                    c.id.as_str()
                                };
                                let frame = egui::Frame::none()
                                    .fill(if selected {
                                        pal.high
                                    } else if multi {
                                        pal.card
                                    } else {
                                        egui::Color32::TRANSPARENT
                                    })
                                    .rounding(egui::Rounding::same(8.0))
                                    .inner_margin(egui::Margin::same(8.0))
                                    .stroke(egui::Stroke::NONE);
                                let resp = frame.show(ui, |ui| {
                                    if stacked {
                                        ui.set_width(ui.available_width());
                                    }
                                    ui.horizontal_top(|ui| {
                                        if !self.phone {
                                            let mut checked = multi;
                                            if ui.checkbox(&mut checked, "").changed() {
                                                if checked {
                                                    self.history_cherry_selection
                                                        .insert(c.id.clone());
                                                } else {
                                                    self.history_cherry_selection.remove(&c.id);
                                                }
                                            }
                                        }
                                        ui.vertical(|ui| {
                                            ui.label(
                                                egui::RichText::new(&c.summary).strong().size(13.0),
                                            );
                                            ui.label(
                                                egui::RichText::new(format!(
                                                    "{short} · {} · {}",
                                                    c.author, c.time
                                                ))
                                                .size(11.5)
                                                .color(pal.muted),
                                            );
                                        });
                                    });
                                    if !self.phone {
                                        ui.add_space(4.0);
                                        ui.horizontal(|ui| {
                                            if Self::outline_button(ui, "Cherry-pick").clicked() {
                                                do_cherry = Some(c.id.clone());
                                            }
                                            if Self::outline_button(ui, "Revert").clicked() {
                                                do_revert = Some(c.id.clone());
                                            }
                                            if Self::outline_button(ui, "Reset…").clicked() {
                                                do_reset = Some((c.id.clone(), "mixed"));
                                            }
                                        });
                                    } else {
                                        ui.label(
                                            egui::RichText::new("Tap to open past code")
                                                .size(11.0)
                                                .color(pal.muted),
                                        );
                                    }
                                });
                                // Whole card opens the commit's past code.
                                if resp.response.interact(egui::Sense::click()).clicked() {
                                    open_id = Some(c.id.clone());
                                }
                                ui.add_space(4.0);
                            }
                        });
                } else {
                    col.heading("Past code");
                    self.ui_history_past_code(col, &mut open_file, &mut tree_nav, &mut do_reset);
                }
            });
        }

        if let Some(id) = open_id {
            self.history_open_commit(id);
        }
        if let Some(dir) = tree_nav {
            self.history_open_tree_dir(dir);
        }
        if let Some(path) = open_file {
            if let (Some(repo), Some(sid)) = (self.repo.clone(), self.history_selected_id.clone()) {
                match HistoryService::read_file(&repo, &sid, &path) {
                    Ok(content) => self.history_file_view = Some((path, content)),
                    Err(e) => self.set_error(e.to_string()),
                }
            }
        }
        if let Some(id) = do_cherry {
            if let Some(repo) = self.repo.clone() {
                let (name, email) = self.history_identity();
                let short = if id.len() > 8 { &id[..8] } else { id.as_str() };
                match HistoryService::cherry_pick(&repo, &id, name.as_deref(), email.as_deref()) {
                    Ok(new_id) => {
                        self.set_status(format!("Cherry-picked {short} → {new_id}"));
                        self.history_log_ref = None;
                        self.refresh_log();
                        self.refresh_after_worktree_change();
                    }
                    Err(e) => self.set_error(e.to_string()),
                }
            }
        }
        if let Some(id) = do_revert {
            if let Some(repo) = self.repo.clone() {
                let (name, email) = self.history_identity();
                let short = if id.len() > 8 { &id[..8] } else { id.as_str() };
                match HistoryService::revert(&repo, &id, name.as_deref(), email.as_deref()) {
                    Ok(new_id) => {
                        self.set_status(format!("Reverted {short} → {new_id}"));
                        self.refresh_log();
                        self.refresh_after_worktree_change();
                    }
                    Err(e) => self.set_error(e.to_string()),
                }
            }
        }
        if let Some((id, kind)) = do_reset {
            if let Some(repo) = self.repo.clone() {
                let short = if id.len() > 8 { &id[..8] } else { id.as_str() };
                let res = match kind {
                    "hard" => HistoryService::hard_reset(&repo, &id),
                    "soft" => HistoryService::soft_reset(&repo, &id),
                    _ => HistoryService::mixed_reset(&repo, &id),
                };
                match res {
                    Ok(()) => {
                        self.set_status(format!("{kind} reset to {short}"));
                        self.history_log_ref = None;
                        self.history_selected_id = None;
                        self.history_changes.clear();
                        self.history_tree_entries.clear();
                        self.history_file_view = None;
                        self.refresh_log();
                        self.refresh_after_worktree_change();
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

    /// Compact clone form for Material Browse & Clone.
    fn ui_clone_inline(&mut self, ui: &mut egui::Ui) {
        let pal = crate::ui::theme::current();
        ui.label(egui::RichText::new("Clone repository").strong());
        ui.add_space(6.0);
        ui.label(
            egui::RichText::new("Repository URL")
                .size(12.0)
                .color(pal.muted),
        );
        ui.horizontal(|ui| {
            ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                Self::paste_button(
                    ui,
                    &self.clipboard,
                    &mut self.clone_url,
                    &mut self.status_msg,
                );
                ui.add(
                    egui::TextEdit::singleline(&mut self.clone_url)
                        .desired_width(f32::INFINITY)
                        .hint_text("Repository URL")
                        .margin(egui::vec2(12.0, 10.0)),
                );
            });
        });
        ui.add_space(8.0);
        ui.label(
            egui::RichText::new("Folder name (optional)")
                .size(12.0)
                .color(pal.muted),
        );
        ui.horizontal(|ui| {
            ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                Self::paste_button(
                    ui,
                    &self.clipboard,
                    &mut self.clone_dest,
                    &mut self.status_msg,
                );
                ui.add(
                    egui::TextEdit::singleline(&mut self.clone_dest)
                        .desired_width(f32::INFINITY)
                        .hint_text("Folder name under base (or leave empty)")
                        .margin(egui::vec2(12.0, 10.0)),
                );
            });
        });
        ui.add_space(6.0);
        let preview = {
            let dest = self.resolve_clone_dest();
            format!("Clones into: {}", dest.display())
        };
        ui.label(egui::RichText::new(preview).size(12.0).color(pal.muted));
        ui.add_space(8.0);
        let can = !self.clone_url.trim().is_empty();
        if ui.add_enabled(can, egui::Button::new("Clone")).clicked() {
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

    fn ui_clone(&mut self, ui: &mut egui::Ui) {
        let pal = crate::ui::theme::current();
        let base = self.prefs.effective_clone_base().display().to_string();

        if self.prefs.chromebook_mode {
            Self::chrome_dialog(ui, "Clone repository", 520.0, |ui| {
                // Title is already shown by chrome_dialog — do not repeat it here.
                ui.label(
                    egui::RichText::new("Repository URL")
                        .size(12.0)
                        .color(pal.muted),
                );
                // The button shares the field's row: anything placed below it is
                // hidden behind the keyboard while the field has focus.
                ui.horizontal(|ui| {
                    ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                        Self::paste_button(
                            ui,
                            &self.clipboard,
                            &mut self.clone_url,
                            &mut self.status_msg,
                        );
                        ui.add(
                            egui::TextEdit::singleline(&mut self.clone_url)
                                .desired_width(f32::INFINITY)
                                .hint_text("Repository URL")
                                .margin(egui::vec2(12.0, 10.0)),
                        );
                    });
                });
                ui.add_space(10.0);
                ui.label(
                    egui::RichText::new("Folder name (optional)")
                        .size(12.0)
                        .color(pal.muted),
                );
                ui.horizontal(|ui| {
                    ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                        Self::paste_button(
                            ui,
                            &self.clipboard,
                            &mut self.clone_dest,
                            &mut self.status_msg,
                        );
                        ui.add(
                            egui::TextEdit::singleline(&mut self.clone_dest)
                                .desired_width(f32::INFINITY)
                                .hint_text("Folder name under base (or leave empty)")
                                .margin(egui::vec2(12.0, 10.0)),
                        );
                    });
                });
                ui.add_space(6.0);
                let preview = {
                    let dest = self.resolve_clone_dest();
                    format!("Clones into: {}", dest.display())
                };
                ui.label(egui::RichText::new(preview).size(12.0).color(pal.muted));
                ui.add_space(10.0);
                if Self::outline_button(ui, "Browse Gerrit projects").clicked() {
                    self.set_status("Connect Gerrit under Credentials, then browse projects.");
                }
                ui.add_space(6.0);
                ui.label(
                    egui::RichText::new(
                        "Gerrit HTTPS clones use https://host/a/project/path. Credentials saved under Creds are applied automatically.",
                    )
                    .size(11.5)
                    .color(pal.muted),
                );
                ui.add_space(16.0);
                ui.horizontal(|ui| {
                    ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                        let can = !self.clone_url.trim().is_empty();
                        if ui
                            .add_enabled(
                                can,
                                egui::Button::new(egui::RichText::new("Clone").color(if can {
                                    pal.on_accent
                                } else {
                                    pal.muted
                                }))
                                .fill(if can { pal.accent } else { pal.high })
                                .rounding(egui::Rounding::same(18.0))
                                .min_size(egui::vec2(72.0, 32.0)),
                            )
                            .clicked()
                        {
                            let dest = self.resolve_clone_dest();
                            match CloneService::clone(&self.clone_url, &dest, self.token_opt()) {
                                Ok(()) => {
                                    self.status_msg = format!("Cloned into {}", dest.display());
                                    let _ = self.try_open_path(dest);
                                }
                                Err(e) => self.error_msg = e.to_string(),
                            }
                        }
                    });
                });
                ui.add_space(8.0);
                ui.label(
                    egui::RichText::new(
                        "Tip: use Browse for GitHub, or Gerrit projects after connecting under Credentials.",
                    )
                    .size(11.5)
                    .color(pal.muted),
                );
            });
            return;
        }

        Self::page_title(ui, "Clone", self.prefs.dark);
        ui.label("Clone URL");
        ui.text_edit_singleline(&mut self.clone_url);
        ui.label("Destination folder");
        ui.horizontal(|ui| {
            let placeholder = self.prefs.effective_clone_base().display().to_string();
            let edit = egui::TextEdit::singleline(&mut self.clone_dest)
                .hint_text(format!("{placeholder}/<repo-name>"));
            ui.add(edit);
            if ui.button("Browse…").clicked() {
                if let Some(p) = native_dialogs::pick_folder_simple() {
                    self.clone_dest = p.display().to_string();
                }
            }
        });
        ui.small(format!("Empty destination uses {base}/<name-from-url>"));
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
                let path = Prefs::download_path("quickgitnext.log");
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

    fn ui_theme_picker(&mut self, ui: &mut egui::Ui) {
        use crate::ui::theme::{current, CHOICES};
        let pal = current();
        let current_name = CHOICES
            .iter()
            .find(|t| t.id == self.prefs.color_style)
            .map_or("System accent", |t| t.name);

        ui.label(
            egui::RichText::new("Theme")
                .size(13.0)
                .strong()
                .color(pal.text),
        );
        ui.add_space(4.0);
        ui.horizontal(|ui| {
            ui.label(egui::RichText::new(current_name).size(13.0).color(pal.text));
            ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                if Self::outline_button(ui, "Themes & layout…").clicked() {
                    self.theme_search.clear();
                    self.theme_picker_open = true;
                    self.modal_suppress_outside = true;
                }
            });
        });
        ui.label(
            egui::RichText::new("Opens colour styles and navigation chrome in one place.")
                .size(11.5)
                .color(pal.muted),
        );
    }

    /// Full-screen-ish dialog matching Kotlin SharedThemePicker.
    fn ui_theme_picker_modal(&mut self, ctx: &egui::Context) {
        if !self.theme_picker_open {
            return;
        }
        use crate::ui::theme::{current, theme_description, CHOICES};
        let pal = current();
        let categories: &[&str] = &[
            "All",
            "Essentials",
            "Cool",
            "Warm",
            "Nature",
            "Vibrant",
            "Minimal",
            "Classic",
        ];
        thread_local! {
            static THEME_CATEGORY: std::cell::Cell<&'static str> =
                const { std::cell::Cell::new("All") };
        }
        let selected_cat = THEME_CATEGORY.with(|c| c.get());
        let current_name = CHOICES
            .iter()
            .find(|t| t.id == self.prefs.color_style)
            .map_or("System accent", |t| t.name);
        let mode_count = CHOICES
            .iter()
            .filter(|t| {
                if self.prefs.dark {
                    !t.light_only
                } else {
                    !t.dark_only
                }
            })
            .count();

        let screen = ctx.screen_rect();
        // Android status bar is typically ~24–28 dp; keep the sheet below it.
        // Extra top padding on phone avoids drawing under the system clock/notch.
        let status_inset = if self.phone { 36.0_f32 } else { 0.0_f32 };
        let side_pad = if self.phone { 12.0_f32 } else { 32.0_f32 };
        let bottom_pad = if self.phone { 12.0_f32 } else { 24.0_f32 };
        // Outer frame width — must fit between side pads with no expansion.
        let outer_w = (screen.width() - side_pad * 2.0_f32).max(260.0_f32);
        let frame_margin = if self.phone { 12.0_f32 } else { 16.0_f32 };
        // Content width inside the frame (margins are inside outer_w).
        let content_w = (outer_w - frame_margin * 2.0_f32).max(220.0_f32);
        let max_h = (screen.height() - status_inset - bottom_pad).max(280.0_f32);

        let mut close = false;
        let mut picked: Option<&'static str> = None;
        let mut layout_picked: Option<&'static str> = None;

        // Constrain the floating area so egui cannot grow past the safe rect.
        let safe = egui::Rect::from_min_max(
            egui::pos2(screen.left() + side_pad, screen.top() + status_inset),
            egui::pos2(screen.right() - side_pad, screen.bottom() - bottom_pad),
        );

        let modal_resp = egui::Area::new(egui::Id::new("theme_picker_modal"))
            .order(egui::Order::Foreground)
            .interactable(true)
            .constrain_to(safe)
            .fixed_pos(safe.min)
            .show(ctx, |ui| {
                // Clip everything to the safe region (stops right-edge bleed).
                ui.set_clip_rect(safe);
                ui.set_max_width(outer_w);
                ui.set_width(outer_w);

                egui::Frame::none()
                    .fill(pal.panel)
                    .rounding(egui::Rounding::same(18.0_f32))
                    .stroke(egui::Stroke::new(
                        1.0_f32,
                        pal.border.gamma_multiply(0.45_f32),
                    ))
                    .inner_margin(egui::Margin::same(frame_margin))
                    .show(ui, |ui| {
                        ui.set_max_width(content_w);
                        ui.set_width(content_w);
                        ui.set_max_height(max_h - 4.0_f32);

                        // Header
                        ui.horizontal(|ui| {
                            ui.set_max_width(content_w);
                            let title_w = content_w - 56.0_f32;
                            ui.allocate_ui_with_layout(
                                egui::vec2(title_w.max(120.0_f32), 40.0_f32),
                                egui::Layout::top_down(egui::Align::LEFT),
                                |ui| {
                                    ui.label(
                                        egui::RichText::new("Themes & layout")
                                            .size(17.0_f32)
                                            .strong()
                                            .color(pal.text),
                                    );
                                    ui.label(
                                        egui::RichText::new(
                                            "Colour styles and navigation chrome",
                                        )
                                        .size(11.5_f32)
                                        .color(pal.muted),
                                    );
                                },
                            );
                            ui.with_layout(
                                egui::Layout::right_to_left(egui::Align::TOP),
                                |ui| {
                                    let done = ui.add(
                                        egui::Button::new(
                                            egui::RichText::new("Done")
                                                .size(14.0_f32)
                                                .color(pal.accent)
                                                .strong(),
                                        )
                                        .frame(false),
                                    );
                                    if done.clicked() {
                                        close = true;
                                    }
                                },
                            );
                        });
                        ui.add_space(8.0_f32);
                        ui.separator();
                        ui.add_space(8.0_f32);

                        let body_h = (max_h - 72.0_f32).max(200.0_f32);
                        egui::ScrollArea::vertical()
                            .id_salt("themes_layout_scroll")
                            .max_height(body_h)
                            .auto_shrink([false, false])
                            .show(ui, |ui| {
                                ui.set_max_width(content_w);
                                ui.set_width(content_w);

                                // Layout radios
                                if allows_material_layout(ui.ctx()) || self.phone {
                                    ui.label(
                                        egui::RichText::new("Layout")
                                            .size(13.5_f32)
                                            .strong()
                                            .color(pal.text),
                                    );
                                    ui.label(
                                        egui::RichText::new(
                                            "Material: floating M3 bar. Classic (A11): fixed bottom nav. Chrome: top toolbar + tabs.",
                                        )
                                        .size(11.0_f32)
                                        .color(pal.muted),
                                    );
                                    ui.add_space(6.0_f32);
                                    let mode = self.prefs.layout_mode_id();
                                    let layout_opts: &[(&str, &str)] = &[
                                        ("material", "Material (floating nav)"),
                                        ("material_classic", "Material Classic (A11)"),
                                        ("chromebook", "Chrome mode (top chrome)"),
                                    ];
                                    for &(id, label) in layout_opts {
                                        let selected = mode == id;
                                        ui.horizontal(|ui| {
                                            let (r, resp) = ui.allocate_exact_size(
                                                egui::vec2(20.0_f32, 20.0_f32),
                                                egui::Sense::click(),
                                            );
                                            let c = r.center();
                                            ui.painter().circle_stroke(
                                                c,
                                                8.0_f32,
                                                egui::Stroke::new(
                                                    1.5_f32,
                                                    if selected {
                                                        pal.accent
                                                    } else {
                                                        pal.muted
                                                    },
                                                ),
                                            );
                                            if selected {
                                                ui.painter().circle_filled(
                                                    c,
                                                    4.5_f32,
                                                    pal.accent,
                                                );
                                            }
                                            let lab = ui.add(
                                                egui::Label::new(
                                                    egui::RichText::new(label)
                                                        .size(13.0_f32)
                                                        .color(pal.text),
                                                )
                                                .sense(egui::Sense::click()),
                                            );
                                            if resp.clicked() || lab.clicked() {
                                                layout_picked = Some(id);
                                            }
                                        });
                                        ui.add_space(4.0_f32);
                                    }
                                    ui.add_space(8.0_f32);
                                    ui.separator();
                                    ui.add_space(8.0_f32);
                                }

                                // Theme header
                                ui.horizontal(|ui| {
                                    ui.set_max_width(content_w);
                                    ui.vertical(|ui| {
                                        ui.label(
                                            egui::RichText::new(if self.prefs.dark {
                                                "Choose a dark theme"
                                            } else {
                                                "Choose a light theme"
                                            })
                                            .size(13.5_f32)
                                            .strong()
                                            .color(pal.text),
                                        );
                                        ui.label(
                                            egui::RichText::new(format!(
                                                "{current_name} · {mode_count} themes"
                                            ))
                                            .size(11.0_f32)
                                            .color(pal.muted),
                                        );
                                    });
                                    ui.with_layout(
                                        egui::Layout::right_to_left(egui::Align::Center),
                                        |ui| {
                                            egui::Frame::none()
                                                .fill(pal.accent)
                                                .rounding(egui::Rounding::same(12.0_f32))
                                                .inner_margin(egui::Margin::symmetric(
                                                    9.0_f32, 3.0_f32,
                                                ))
                                                .show(ui, |ui| {
                                                    ui.label(
                                                        egui::RichText::new(format!(
                                                            "{mode_count}"
                                                        ))
                                                        .size(11.5_f32)
                                                        .strong()
                                                        .color(pal.on_accent),
                                                    );
                                                });
                                        },
                                    );
                                });
                                ui.add_space(6.0_f32);

                                ui.add(
                                    egui::TextEdit::singleline(&mut self.theme_search)
                                        .desired_width(content_w)
                                        .hint_text("Search themes…")
                                        .margin(egui::vec2(10.0_f32, 8.0_f32)),
                                );
                                ui.add_space(6.0_f32);

                                egui::ScrollArea::horizontal()
                                    .id_salt("theme_cat_scroll")
                                    .max_height(36.0_f32)
                                    .show(ui, |ui| {
                                        ui.horizontal(|ui| {
                                            for &cat in categories {
                                                let selected = selected_cat == cat;
                                                let resp = if selected {
                                                    Self::chip_selected(ui, cat)
                                                } else {
                                                    Self::chip_outline(ui, cat)
                                                };
                                                if resp.clicked() {
                                                    THEME_CATEGORY.with(|c| c.set(cat));
                                                }
                                            }
                                        });
                                    });
                                ui.add_space(10.0_f32);

                                let needle = self.theme_search.to_lowercase();
                                let filtered: Vec<_> = CHOICES
                                    .iter()
                                    .filter(|t| {
                                        let hidden = if self.prefs.dark {
                                            t.light_only
                                        } else {
                                            t.dark_only
                                        };
                                        if hidden {
                                            return false;
                                        }
                                        let cat_ok = selected_cat == "All"
                                            || t.category == selected_cat;
                                        let q_ok = needle.is_empty()
                                            || t.name.to_lowercase().contains(&needle)
                                            || t.id.to_lowercase().contains(&needle)
                                            || t.category.to_lowercase().contains(&needle)
                                            || theme_description(t.id)
                                                .to_lowercase()
                                                .contains(&needle);
                                        cat_ok && q_ok
                                    })
                                    .collect();

                                if filtered.is_empty() {
                                    ui.label(
                                        egui::RichText::new("No matching themes")
                                            .strong()
                                            .color(pal.text),
                                    );
                                    return;
                                }

                                // Compact 2-column cards (Kotlin style). 1 col only if tiny.
                                let cols: usize = if content_w < 300.0_f32 { 1 } else { 2 };
                                let gap = 8.0_f32;
                                let card_w = if cols == 1 {
                                    content_w
                                } else {
                                    (content_w - gap) / 2.0_f32
                                };

                                let mut idx = 0usize;
                                while idx < filtered.len() {
                                    ui.horizontal(|ui| {
                                        ui.set_max_width(content_w);
                                        ui.spacing_mut().item_spacing.x = gap;
                                        for col in 0..cols {
                                            let i = idx + col;
                                            if i >= filtered.len() {
                                                // spacer to keep column alignment
                                                ui.allocate_exact_size(
                                                    egui::vec2(card_w, 1.0_f32),
                                                    egui::Sense::hover(),
                                                );
                                                continue;
                                            }
                                            let t = filtered[i];
                                            let selected =
                                                t.id == self.prefs.color_style;
                                            let fill = if selected {
                                                crate::ui::theme::tint(50)
                                            } else {
                                                pal.card
                                            };
                                            let stroke = if selected {
                                                egui::Stroke::new(2.0_f32, pal.accent)
                                            } else {
                                                egui::Stroke::new(
                                                    1.0_f32,
                                                    pal.border.gamma_multiply(0.4_f32),
                                                )
                                            };
                                            let desc = theme_description(t.id);
                                            let inner = (card_w - 14.0_f32).max(72.0_f32);

                                            let resp = egui::Frame::none()
                                                .fill(fill)
                                                .stroke(stroke)
                                                .rounding(egui::Rounding::same(12.0_f32))
                                                .inner_margin(egui::Margin::same(8.0_f32))
                                                .show(ui, |ui| {
                                                    ui.set_width(inner);
                                                    ui.set_max_width(inner);
                                                    // Colour palette row on top
                                                    ui.horizontal(|ui| {
                                                        let swatches: [egui::Color32;
                                                            4] = if let Some((
                                                            dark,
                                                            light,
                                                        )) =
                                                            t.colors
                                                        {
                                                            let p = if self.prefs.dark
                                                            {
                                                                dark
                                                            } else {
                                                                light
                                                            };
                                                            [
                                                                p.bg,
                                                                p.panel,
                                                                p.accent,
                                                                p.high,
                                                            ]
                                                        } else {
                                                            let p = pal;
                                                            [
                                                                p.bg,
                                                                p.panel,
                                                                p.accent,
                                                                p.high,
                                                            ]
                                                        };
                                                        let sw = ((inner - 8.0_f32)
                                                            / 4.0_f32)
                                                            .clamp(10.0_f32, 28.0_f32);
                                                        for c in swatches {
                                                            let (rect, _) = ui
                                                                .allocate_exact_size(
                                                                    egui::vec2(
                                                                        sw, 9.0_f32,
                                                                    ),
                                                                    egui::Sense::hover(),
                                                                );
                                                            ui.painter()
                                                                .rect_filled(
                                                                    rect.shrink2(
                                                                        egui::vec2(
                                                                            1.0_f32,
                                                                            0.0_f32,
                                                                        ),
                                                                    ),
                                                                    egui::Rounding::same(
                                                                        4.0_f32,
                                                                    ),
                                                                    c,
                                                                );
                                                        }
                                                    });
                                                    ui.add_space(6.0_f32);
                                                    // Name + check
                                                    ui.horizontal(|ui| {
                                                        ui.set_max_width(inner);
                                                        let name_w = if selected {
                                                            inner - 18.0_f32
                                                        } else {
                                                            inner
                                                        };
                                                        ui.add(
                                                            egui::Label::new(
                                                                egui::RichText::new(
                                                                    t.name,
                                                                )
                                                                .size(12.5_f32)
                                                                .strong()
                                                                .color(pal.text),
                                                            )
                                                            .truncate(),
                                                        );
                                                        if selected {
                                                            ui.with_layout(
                                                                egui::Layout::right_to_left(
                                                                    egui::Align::Center,
                                                                ),
                                                                |ui| {
                                                                    let _ = name_w;
                                                                    ui.label(
                                                                        egui::RichText::new(
                                                                            "✓",
                                                                        )
                                                                        .size(13.0_f32)
                                                                        .color(
                                                                            pal.accent,
                                                                        )
                                                                        .strong(),
                                                                    );
                                                                },
                                                            );
                                                        }
                                                    });
                                                    ui.add_space(2.0_f32);
                                                    // Description underneath
                                                    ui.add(
                                                        egui::Label::new(
                                                            egui::RichText::new(desc)
                                                                .size(11.0_f32)
                                                                .color(pal.muted),
                                                        )
                                                        .wrap(),
                                                    );
                                                })
                                                .response
                                                .interact(egui::Sense::click());
                                            if resp.clicked() {
                                                picked = Some(t.id);
                                            }
                                        }
                                    });
                                    ui.add_space(gap);
                                    idx += cols;
                                }
                            });
                    });
            });

        if let Some(id) = layout_picked {
            self.prefs.set_layout_mode(id);
            self.theme_applied = None;
            if let Err(error) = self.prefs.save() {
                self.set_error(format!("Could not save layout: {error}"));
            } else {
                self.set_status(format!("Layout: {id}"));
            }
        }

        if let Some(id) = picked {
            self.prefs.color_style = id.to_string();
            self.theme_applied = None;
            if let Err(error) = self.prefs.save() {
                self.set_error(format!("Could not save theme: {error}"));
            } else {
                self.set_status(format!("Theme: {id}"));
            }
        }

        if close || self.modal_dim_wants_close(ctx, "theme_picker_dim", modal_resp.response.rect) {
            ctx.memory_mut(|m| {
                if let Some(id) = m.focused() {
                    m.surrender_focus(id);
                }
            });
            self.theme_picker_open = false;
            self.theme_search.clear();
        }
    }

    fn ui_settings(&mut self, ui: &mut egui::Ui) {
        let pal = crate::ui::theme::current();

        if self.prefs.chromebook_mode {
            // Full-width page (not a narrow centered card) so content fills the screen.
            ui.label(
                egui::RichText::new("Settings")
                    .size(18.0)
                    .strong()
                    .color(pal.text),
            );
            ui.add_space(12.0);
            ui.set_min_width(ui.available_width());
            {
                // Repositories root
                ui.label(
                    egui::RichText::new("Repositories root")
                        .size(15.0)
                        .strong()
                        .color(pal.text),
                );
                ui.add_space(8.0);
                ui.label(egui::RichText::new("Path").size(12.0).color(pal.muted));
                let mut dir = self.prefs.default_clone_dir.clone().unwrap_or_default();
                ui.add(
                    egui::TextEdit::singleline(&mut dir)
                        .desired_width(f32::INFINITY)
                        .hint_text("Repositories root path")
                        .margin(egui::vec2(12.0, 10.0)),
                );
                if dir != self.prefs.default_clone_dir.clone().unwrap_or_default() {
                    self.prefs.default_clone_dir = if dir.is_empty() { None } else { Some(dir) };
                    let _ = self.prefs.save();
                }
                ui.add_space(8.0);
                if Self::primary_button(ui, "Save root").clicked() {
                    if let Some(p) = native_dialogs::pick_folder_simple() {
                        self.prefs.default_clone_dir = Some(p.display().to_string());
                        self.browse_clone_dest = p.display().to_string();
                        self.clone_dest = p.display().to_string();
                        let _ = self.prefs.save();
                        self.set_status("Repositories root saved.");
                    } else {
                        let _ = self.prefs.save();
                        self.set_status("Repositories root saved.");
                    }
                }

                ui.add_space(16.0);
                ui.separator();
                ui.add_space(12.0);

                // Updates
                ui.label(
                    egui::RichText::new("Updates")
                        .size(15.0)
                        .strong()
                        .color(pal.text),
                );
                ui.label(
                    egui::RichText::new(format!("Current version: {}", app_version()))
                        .size(13.0)
                        .color(pal.text),
                );
                ui.label(
                    egui::RichText::new("Install type: local / package build")
                        .size(12.0)
                        .color(pal.muted),
                );
                ui.add_space(8.0);
                ui.horizontal_wrapped(|ui| {
                    if Self::primary_button(ui, "Check for updates").clicked() {
                        let _ = open::that(
                            "https://github.com/QuickGitNEXT/QuickGit-NEXT_Rust/releases",
                        );
                    }
                    if ui
                        .add(
                            egui::Button::new(
                                egui::RichText::new("Open releases")
                                    .color(pal.accent)
                                    .size(13.5),
                            )
                            .fill(egui::Color32::TRANSPARENT),
                        )
                        .clicked()
                    {
                        let _ = open::that(
                            "https://github.com/QuickGitNEXT/QuickGit-NEXT_Rust/releases",
                        );
                    }
                });

                ui.add_space(16.0);
                ui.separator();
                ui.add_space(12.0);

                // Logs
                ui.label(
                    egui::RichText::new("Logs")
                        .size(15.0)
                        .strong()
                        .color(pal.text),
                );
                ui.label(
                    egui::RichText::new(
                        "App operation logs for troubleshooting clone, push, and auth issues.",
                    )
                    .size(12.0)
                    .color(pal.muted),
                );
                ui.add_space(8.0);
                if Self::outline_button(ui, "Open logs").clicked() {
                    self.panel = Panel::AppLog;
                }

                ui.add_space(16.0);
                ui.separator();
                ui.add_space(12.0);

                // Appearance & layout
                ui.label(
                    egui::RichText::new("Appearance & layout")
                        .size(15.0)
                        .strong()
                        .color(pal.text),
                );
                ui.add_space(6.0);
                self.ui_theme_picker(ui);
                ui.add_space(8.0);
                ui.label(
                    egui::RichText::new("Layout")
                        .size(13.0)
                        .strong()
                        .color(pal.text),
                );
                ui.label(
                    egui::RichText::new(
                        "Material: M3 floating bottom nav. Material Classic (A11): Android 11 fixed bottom nav. Chromebook: browser tabs, Home + ☰. Rust: menu bar / sidebar.",
                    )
                    .size(11.5)
                    .color(pal.muted),
                );
                ui.add_space(6.0);
                ui.horizontal_wrapped(|ui| {
                    let mode = self.prefs.layout_mode_id().to_string();
                    let show_classic = allows_classic_layout(ui.ctx());
                    // Material + Material Classic are phone-only (≤ 7″).
                    let show_material = allows_material_layout(ui.ctx());
                    let choices: &[(&str, &str)] = match (show_classic, show_material) {
                        (true, true) => &[
                            ("classic", "Rust"),
                            ("chromebook", "Chromebook"),
                            ("material", "Material"),
                            ("material_classic", "Material Classic (A11)"),
                        ],
                        (true, false) => &[("classic", "Rust"), ("chromebook", "Chromebook")],
                        (false, true) => &[
                            ("chromebook", "Chromebook"),
                            ("material", "Material"),
                            ("material_classic", "Material Classic (A11)"),
                        ],
                        (false, false) => &[("chromebook", "Chromebook")],
                    };
                    for &(id, label) in choices {
                        let selected = mode == id;
                        let resp = if selected {
                            Self::chip_selected(ui, label)
                        } else {
                            Self::chip_outline(ui, label)
                        };
                        if resp.clicked() {
                            self.prefs.set_layout_mode(id);
                            self.theme_applied = None;
                            if let Err(error) = self.prefs.save() {
                                self.set_error(format!("Could not save layout: {error}"));
                            } else {
                                self.set_status(format!("{label} layout enabled."));
                            }
                        }
                    }
                });
                ui.add_space(8.0);
                ui.horizontal(|ui| {
                    if self.prefs.dark {
                        let _ = Self::chip_selected(ui, "Dark");
                        if Self::chip_outline(ui, "Light").clicked() {
                            self.prefs.dark = false;
                            let _ = self.prefs.save();
                        }
                    } else {
                        if Self::chip_outline(ui, "Dark").clicked() {
                            self.prefs.dark = true;
                            let _ = self.prefs.save();
                        }
                        let _ = Self::chip_selected(ui, "Light");
                    }
                });
            }
            return;
        }

        Self::page_title(ui, "Settings", self.prefs.dark);
        self.ui_theme_picker(ui);
        if ui.button("View app log").clicked() {
            self.panel = Panel::AppLog;
        }
        ui.label("Layout");
        ui.label("Choose how QuickGit is arranged. Your choice is saved and applies immediately.");
        ui.horizontal(|ui| {
            if allows_classic_layout(ui.ctx())
                && ui
                    .selectable_label(self.prefs.layout_mode_id() == "classic", "Rust")
                    .clicked()
            {
                self.prefs.set_layout_mode("classic");
                self.theme_applied = None;
                if let Err(error) = self.prefs.save() {
                    self.set_error(format!("Could not save UI mode: {error}"));
                } else {
                    self.set_status("Rust layout enabled.");
                }
            }
            if ui
                .selectable_label(self.prefs.layout_mode_id() == "chromebook", "Chromebook")
                .clicked()
            {
                self.prefs.set_layout_mode("chromebook");
                self.theme_applied = None;
                if let Err(error) = self.prefs.save() {
                    self.set_error(format!("Could not save UI mode: {error}"));
                } else {
                    self.set_status("Chromebook layout enabled.");
                }
            }
            if allows_material_layout(ui.ctx())
                && ui
                    .selectable_label(self.prefs.layout_mode_id() == "material", "Material")
                    .clicked()
            {
                self.prefs.set_layout_mode("material");
                self.theme_applied = None;
                if let Err(error) = self.prefs.save() {
                    self.set_error(format!("Could not save UI mode: {error}"));
                } else {
                    self.set_status("Material layout enabled.");
                }
            }
            if allows_material_layout(ui.ctx())
                && ui
                    .selectable_label(
                        self.prefs.layout_mode_id() == "material_classic",
                        "Material Classic (A11)",
                    )
                    .clicked()
            {
                self.prefs.set_layout_mode("material_classic");
                self.theme_applied = None;
                if let Err(error) = self.prefs.save() {
                    self.set_error(format!("Could not save UI mode: {error}"));
                } else {
                    self.set_status("Material Classic (A11) layout enabled.");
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
                if let Some(p) = native_dialogs::pick_folder_simple() {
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
        ui.label(format!("Version: {}", app_version()));
        ui.label("QuickGitNext — graphical rewrite foundation of QuickGit-NEXT.");
    }

    fn ui_profile(&mut self, ui: &mut egui::Ui) {
        let gh_ok = self.prefs.is_github_logged_in();
        let gl_ok = self.prefs.is_gitlab_logged_in();
        let pal = crate::ui::theme::current();

        // Header + Credentials.
        ui.horizontal(|ui| {
            ui.label(egui::RichText::new("Profiles").size(18.0).strong());
            ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                if ui.button("Credentials").clicked() {
                    self.show_panel(Panel::Credentials);
                }
                if ui.button("↻").clicked() {
                    self.load_profile();
                }
            });
        });
        ui.add_space(8.0);

        if !gh_ok && !gl_ok {
            ui.label("Sign in on the Credentials page first (GitHub or GitLab).");
            if Self::primary_button(ui, "Go to Credentials").clicked() {
                self.panel = Panel::Credentials;
            }
            return;
        }

        // Provider tabs — only one profile at a time (no stacked list).
        ui.horizontal(|ui| {
            if gh_ok {
                let sel = self.profile_provider == 0;
                if ui.selectable_label(sel, "GitHub").clicked() && !sel {
                    self.profile_provider = 0;
                    self.profile_page = 1;
                    self.profile_has_more = false;
                    self.load_profile_github(false);
                }
            }
            if gl_ok {
                let sel = self.profile_provider == 1;
                if ui.selectable_label(sel, "GitLab").clicked() && !sel {
                    self.profile_provider = 1;
                    self.profile_gl_page = 1;
                    self.profile_has_more = false;
                    self.load_profile_gitlab(false);
                }
            }
        });
        // If only one provider is signed in, force that tab.
        if gh_ok && !gl_ok {
            self.profile_provider = 0;
        } else if gl_ok && !gh_ok {
            self.profile_provider = 1;
        }
        ui.add_space(10.0);

        // One vertical scroll for the whole profile (phone-safe).
        egui::ScrollArea::vertical()
            .id_salt("profile_scroll")
            .auto_shrink([false, false])
            .show(ui, |ui| {
                if self.profile_provider == 1 {
                    self.ui_profile_gitlab_body(ui, &pal);
                } else {
                    self.ui_profile_github_body(ui, &pal);
                }
            });
    }

    fn ui_profile_github_body(&mut self, ui: &mut egui::Ui, pal: &crate::ui::theme::Palette) {
        if self.profile_user.is_none() && self.prefs.is_github_logged_in() {
            ui.label("Loading GitHub profile…");
            if ui.button("Load").clicked() {
                self.load_profile_github(false);
            }
            return;
        }
        let Some(u) = self.profile_user.clone() else {
            ui.label("Sign in to GitHub under Credentials.");
            return;
        };

        ui.label(
            egui::RichText::new(u.name.as_deref().unwrap_or(&u.login))
                .size(18.0)
                .strong(),
        );
        ui.label(
            egui::RichText::new(format!("@{}", u.login))
                .size(13.0)
                .color(pal.muted),
        );
        if let Some(bio) = &u.bio {
            ui.label(egui::RichText::new(bio).size(12.5).color(pal.muted));
        }
        ui.add_space(6.0);
        ui.horizontal_wrapped(|ui| {
            ui.label(format!("{} public repos", u.public_repos.unwrap_or(0)));
            ui.label(format!("{} followers", u.followers.unwrap_or(0)));
            ui.label(format!("{} following", u.following.unwrap_or(0)));
        });
        ui.add_space(10.0);

        // Sub-tabs: Repos / Followers / Following
        ui.horizontal(|ui| {
            for (i, label) in [(0, "Repos"), (1, "Followers"), (2, "Following")] {
                if ui.selectable_label(self.profile_tab == i, label).clicked() {
                    self.profile_tab = i;
                    self.profile_page = 1;
                    self.profile_has_more = false;
                    self.load_profile_github(false);
                }
            }
        });
        ui.add_space(8.0);

        match self.profile_tab {
            1 => {
                if self.profile_followers.is_empty() {
                    ui.label("(no followers loaded)");
                }
                for f in self.profile_followers.clone() {
                    ui.horizontal(|ui| {
                        ui.strong(&f.login);
                        if ui.small_button("Open").clicked() {
                            let _ = open::that(format!("https://github.com/{}", f.login));
                        }
                    });
                }
            }
            2 => {
                if self.profile_following.is_empty() {
                    ui.label("(not following anyone / none loaded)");
                }
                for f in self.profile_following.clone() {
                    ui.horizontal(|ui| {
                        ui.strong(&f.login);
                        if ui.small_button("Open").clicked() {
                            let _ = open::that(format!("https://github.com/{}", f.login));
                        }
                    });
                }
            }
            _ => {
                if self.profile_repos.is_empty() {
                    ui.label("(no repositories)");
                }
                for r in self.profile_repos.clone() {
                    ui.group(|ui| {
                        ui.horizontal_wrapped(|ui| {
                            ui.label(egui::RichText::new(&r.name).strong());
                            if r.private {
                                ui.colored_label(pal.danger, "private");
                            } else if r.fork {
                                ui.label(egui::RichText::new("fork").size(11.5).color(pal.muted));
                            }
                        });
                        if let Some(d) = &r.description {
                            ui.label(egui::RichText::new(d).size(12.0).color(pal.muted));
                        }
                        let lang = r.language.as_deref().unwrap_or("");
                        ui.label(
                            egui::RichText::new(format!("{} · {}", lang, r.full_name))
                                .size(11.5)
                                .color(pal.muted),
                        );
                        ui.add_space(4.0);
                        ui.horizontal(|ui| {
                            if ui.small_button("Clone").clicked() {
                                self.clone_github_repo(&r, false);
                            }
                            if ui.small_button("Open").clicked() {
                                let _ = open::that(&r.html_url);
                            }
                        });
                    });
                    ui.add_space(6.0);
                }
            }
        }

        ui.add_space(10.0);
        if self.profile_has_more {
            if Self::primary_button(ui, "Load more").clicked() {
                self.profile_page = self.profile_page.saturating_add(1);
                self.load_profile_github(true);
            }
        } else if !self.profile_repos.is_empty()
            || !self.profile_followers.is_empty()
            || !self.profile_following.is_empty()
        {
            ui.label(
                egui::RichText::new("End of list")
                    .size(12.0)
                    .color(pal.muted),
            );
        }
    }

    fn ui_profile_gitlab_body(&mut self, ui: &mut egui::Ui, pal: &crate::ui::theme::Palette) {
        if self.profile_gl_user.is_none() && self.prefs.is_gitlab_logged_in() {
            ui.label("Loading GitLab profile…");
            if ui.button("Load").clicked() {
                self.load_profile_gitlab(false);
            }
            return;
        }
        let Some(u) = self.profile_gl_user.clone() else {
            ui.label("Sign in to GitLab under Credentials.");
            return;
        };

        ui.label(
            egui::RichText::new(u.name.as_deref().unwrap_or(&u.username))
                .size(18.0)
                .strong(),
        );
        ui.label(
            egui::RichText::new(format!("@{}", u.username))
                .size(13.0)
                .color(pal.muted),
        );
        if let Some(bio) = &u.bio {
            ui.label(egui::RichText::new(bio).size(12.5).color(pal.muted));
        }
        ui.add_space(6.0);
        ui.horizontal_wrapped(|ui| {
            ui.label(self.prefs.gitlab_host_effective());
            if let Some(url) = &u.web_url {
                if ui.small_button("Open on GitLab").clicked() {
                    let _ = open::that(url);
                }
            }
        });
        ui.add_space(10.0);
        ui.label(
            egui::RichText::new(format!("Projects ({})", self.profile_gl_projects.len()))
                .size(13.0)
                .strong()
                .color(pal.muted),
        );
        ui.add_space(8.0);

        if self.profile_gl_projects.is_empty() {
            ui.label("(no projects)");
        }
        for r in self.profile_gl_projects.clone() {
            ui.group(|ui| {
                ui.label(egui::RichText::new(&r.path_with_namespace).strong());
                if let Some(d) = &r.description {
                    if !d.is_empty() {
                        ui.label(egui::RichText::new(d).size(12.0).color(pal.muted));
                    }
                }
                ui.horizontal(|ui| {
                    if ui.small_button("Clone").clicked() {
                        if let Some(url) = r.http_url_to_repo.clone() {
                            self.clone_url = url;
                            self.show_panel(Panel::Clone);
                        }
                    }
                    if ui.small_button("Open").clicked() {
                        let _ = open::that(&r.web_url);
                    }
                });
            });
            ui.add_space(6.0);
        }

        ui.add_space(10.0);
        if self.profile_has_more {
            if Self::primary_button(ui, "Load more").clicked() {
                self.profile_gl_page = self.profile_gl_page.saturating_add(1);
                self.load_profile_gitlab(true);
            }
        } else if !self.profile_gl_projects.is_empty() {
            ui.label(
                egui::RichText::new("End of list")
                    .size(12.0)
                    .color(pal.muted),
            );
        }
    }

    fn ui_hosted_toolbar(&mut self, ui: &mut egui::Ui, kind: &str) {
        if self.prefs.chromebook_mode && (kind == "issues" || kind == "pulls") {
            // Match Kotlin: Open / Closed / All chips left, primary "+ New …" right.
            ui.horizontal(|ui| {
                for (id, label) in [("open", "Open"), ("closed", "Closed"), ("all", "All")] {
                    let selected = self.hosted_state == id;
                    let resp = if selected {
                        Self::chip_selected(ui, label)
                    } else {
                        Self::chip_outline(ui, label)
                    };
                    if resp.clicked() {
                        self.hosted_state = id.into();
                        self.hosted_page = 1;
                        match kind {
                            "issues" => self.load_issues(),
                            "pulls" => self.load_pulls(),
                            _ => {}
                        }
                    }
                }
                ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                    let new_label = if kind == "issues" {
                        "+ New issue"
                    } else {
                        "+ New PR"
                    };
                    if Self::primary_button(ui, new_label).clicked() {
                        // Focus create form below.
                        self.status_msg = if kind == "issues" {
                            "Fill in the title and create an issue below.".into()
                        } else {
                            "Fill in the PR form below.".into()
                        };
                    }
                });
            });
            return;
        }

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
        if !self.prefs.chromebook_mode {
            Self::page_title(ui, "Issues", self.prefs.dark);
        }
        self.ui_hosted_toolbar(ui, "issues");
        ui.add_space(8.0);
        if self.prefs.chromebook_mode {
            ui.collapsing("New issue", |ui| {
                ui.label("Title");
                ui.text_edit_singleline(&mut self.issue_title);
                ui.label("Body");
                ui.add(
                    egui::TextEdit::multiline(&mut self.issue_body)
                        .desired_rows(3)
                        .desired_width(f32::INFINITY),
                );
                if Self::primary_button(ui, "Create issue").clicked() {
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
            ui.add_space(8.0);
            if self.issues.is_empty() {
                let empty = match self.hosted_state.as_str() {
                    "closed" => "No closed issues",
                    "all" => "No issues",
                    _ => "No open issues",
                };
                ui.label(
                    egui::RichText::new(empty)
                        .size(13.0)
                        .color(crate::ui::theme::current().muted),
                );
                return;
            }
        } else {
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
        }
        egui::ScrollArea::vertical().show(ui, |ui| {
            if self.issues.is_empty() {
                if !self.prefs.chromebook_mode {
                    ui.label("(no issues)");
                }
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
        if !self.prefs.chromebook_mode {
            Self::page_title(ui, "Pull requests", self.prefs.dark);
        }
        self.ui_hosted_toolbar(ui, "pulls");
        ui.add_space(8.0);
        if self.prefs.chromebook_mode && self.pulls.is_empty() {
            let empty = match self.hosted_state.as_str() {
                "closed" => "No closed pull requests",
                "all" => "No pull requests",
                _ => "No open pull requests",
            };
            ui.label(
                egui::RichText::new(empty)
                    .size(13.0)
                    .color(crate::ui::theme::current().muted),
            );
        }
        if !self.prefs.chromebook_mode {
            ui.separator();
        }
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
            .stroke(egui::Stroke::NONE)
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
        _dark: bool,
        step_name: &str,
        status: Option<&str>,
        conclusion: Option<&str>,
        is_last: bool,
    ) {
        let (icon, color, label) = Self::actions_status_visual(status, conclusion);
        let running = status == Some("in_progress");
        let rail = crate::ui::theme::current().border;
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
                    } else {
                        crate::ui::theme::current().text
                    })
                    .strong()
                    .size(13.0_f32),
            );
            ui.add_space(6.0_f32);
            ui.label(egui::RichText::new(label).size(11.5_f32).color(color));
        });
        ui.add_space(2.0_f32);
    }

    /// Actions screen matching Kotlin Chromebook mode layout:
    /// workflow filter chips, status filter chips, "Run workflow…" button,
    /// refresh button, and card list with 4px left status color bars.
    #[allow(dead_code)]
    fn ui_actions_chromebook(&mut self, ui: &mut egui::Ui) {
        let pal = crate::ui::theme::current();

        // Detail view when a run is open (Kotlin: jobs + steps).
        if self.watched_run.is_some() {
            self.ui_actions_run_detail_chromebook(ui);
            return;
        }

        // Run workflow centered dialog — return so list UI under the dim
        // cannot steal focus or leave the shield stuck.
        if self.show_run_workflow {
            self.ui_run_workflow_dialog(ui);
            return;
        }

        // Status filters + workflow dropdown + Run/Refresh on one compact toolbar.
        let selected_wf_label = if let Some(id) = self.workflow_selected {
            self.workflows
                .iter()
                .find(|w| w.id == id)
                .map(|w| w.name.clone())
                .unwrap_or_else(|| "All workflows".into())
        } else {
            "All workflows".into()
        };
        ui.horizontal_wrapped(|ui| {
            for (id, label) in [
                ("all", "All"),
                ("completed", "Completed"),
                ("in_progress", "In progress"),
                ("queued", "Queued"),
            ] {
                let resp = if self.hosted_state == id
                    || (id == "all"
                        && !matches!(
                            self.hosted_state.as_str(),
                            "completed" | "in_progress" | "queued"
                        )) {
                    Self::chip_selected(ui, label)
                } else {
                    Self::chip_outline(ui, label)
                };
                if resp.clicked() {
                    self.hosted_state = id.into();
                }
            }
        });
        ui.add_space(4.0);
        // Dropdown sits next to the action buttons (no "Workflow" label).
        ui.horizontal(|ui| {
            let combo_w = if self.phone {
                (ui.available_width() - 100.0).clamp(120.0, 280.0)
            } else {
                ui.available_width().clamp(160.0, 320.0).min(240.0)
            };
            egui::ComboBox::from_id_salt("actions_wf_picker")
                .selected_text(selected_wf_label)
                .width(combo_w)
                .height(280.0_f32)
                .show_ui(ui, |ui| {
                    if ui
                        .selectable_label(self.workflow_selected.is_none(), "All workflows")
                        .clicked()
                    {
                        self.workflow_selected = None;
                    }
                    let wfs: Vec<(u64, String)> = self
                        .workflows
                        .iter()
                        .map(|w| (w.id, w.name.clone()))
                        .collect();
                    for (id, name) in wfs {
                        if ui
                            .selectable_label(self.workflow_selected == Some(id), &name)
                            .clicked()
                        {
                            self.workflow_selected = Some(id);
                        }
                    }
                });
            ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                if crate::ui::chrome_icons::chrome_icon_button(
                    ui,
                    crate::ui::chrome_icons::ChromeIcon::Refresh,
                    32.0,
                    "Refresh",
                    false,
                    true,
                    pal.accent,
                )
                .clicked()
                {
                    self.load_actions();
                }
                if Self::phone_primary_action(
                    ui,
                    self.phone,
                    crate::ui::chrome_icons::ChromeIcon::Play,
                    "Run",
                )
                .clicked()
                {
                    if self.workflow_selected.is_none() {
                        if let Some(first) = self.workflows.first() {
                            self.workflow_selected = Some(first.id);
                        }
                    }
                    self.load_workflow_inputs_for_selected();
                    self.show_run_workflow = true;
                    self.modal_suppress_outside = true;
                }
            });
        });

        ui.add_space(8.0);

        if self.actions.is_empty() {
            ui.label(
                egui::RichText::new("No workflow runs")
                    .color(pal.muted)
                    .size(13.0),
            );
            return;
        }

        let status_filter = self.hosted_state.clone();
        let wf_filter = self.workflow_selected;
        let runs_snapshot: Vec<_> = self
            .actions
            .iter()
            .filter(|run| {
                let st = run.status.as_deref().unwrap_or("");
                let status_ok = match status_filter.as_str() {
                    "completed" => st == "completed",
                    "in_progress" => st == "in_progress",
                    "queued" => st == "queued",
                    _ => true,
                };
                // Optional workflow filter by name match when a workflow chip is selected.
                let wf_ok = if let Some(wid) = wf_filter {
                    self.workflows
                        .iter()
                        .find(|w| w.id == wid)
                        .map(|w| run.name.as_deref().map(|n| n == w.name).unwrap_or(false))
                        .unwrap_or(true)
                } else {
                    true
                };
                status_ok && wf_ok
            })
            .cloned()
            .collect();

        let mut open_idx: Option<usize> = None;
        egui::ScrollArea::vertical()
            .id_salt("actions_cb_runs_scroll")
            .auto_shrink([false, false])
            .show(ui, |ui| {
                for (i, run) in runs_snapshot.iter().enumerate() {
                    let status_str = run.status.as_deref().unwrap_or("");
                    let conclusion = run.conclusion.as_deref();
                    let status_color = match (status_str, conclusion) {
                        (_, Some("success")) => egui::Color32::from_rgb(0x2E, 0xA0, 0x43),
                        (_, Some("failure")) | (_, Some("timed_out")) => {
                            egui::Color32::from_rgb(0xDA, 0x36, 0x33)
                        }
                        (_, Some("cancelled")) => pal.muted,
                        ("in_progress", _) | ("queued", _) => {
                            egui::Color32::from_rgb(0xD2, 0x99, 0x22)
                        }
                        _ => pal.muted,
                    };
                    let success_c = egui::Color32::from_rgb(0x2E, 0xA0, 0x43);
                    let fail_c = egui::Color32::from_rgb(0xDA, 0x36, 0x33);
                    let progress_c = egui::Color32::from_rgb(0xD2, 0x99, 0x22);

                    // Whole card is the open control (no separate Open button).
                    let card_resp = egui::Frame::none()
                        .fill(pal.card)
                        .inner_margin(egui::Margin::same(10.0))
                        .rounding(egui::Rounding::same(10.0))
                        .stroke(egui::Stroke::NONE)
                        .show(ui, |ui| {
                            ui.set_min_width(ui.available_width());
                            ui.horizontal(|ui| {
                                let (bar_rect, _) = ui.allocate_exact_size(
                                    egui::vec2(4.0, 48.0),
                                    egui::Sense::hover(),
                                );
                                ui.painter().rect_filled(
                                    bar_rect,
                                    egui::Rounding::same(2.0),
                                    status_color,
                                );
                                ui.add_space(10.0);
                                ui.vertical(|ui| {
                                    ui.set_width(ui.available_width());
                                    let title = run
                                        .display_title
                                        .as_deref()
                                        .filter(|s| !s.is_empty())
                                        .or(run.name.as_deref())
                                        .unwrap_or("Workflow run");
                                    ui.add(
                                        egui::Label::new(
                                            egui::RichText::new(title)
                                                .strong()
                                                .size(13.5)
                                                .color(pal.text),
                                        )
                                        .wrap()
                                        .sense(egui::Sense::click()),
                                    );
                                    ui.horizontal_wrapped(|ui| {
                                        let (st_label, st_color) = match status_str {
                                            "in_progress" => ("in_progress", progress_c),
                                            "queued" => ("queued", progress_c),
                                            "completed" => ("completed", success_c),
                                            other if !other.is_empty() => (other, pal.muted),
                                            _ => ("—", pal.muted),
                                        };
                                        ui.label(
                                            egui::RichText::new(st_label)
                                                .size(11.5)
                                                .color(st_color),
                                        );
                                        if let Some(c) = conclusion {
                                            let c_color = match c {
                                                "success" => success_c,
                                                "failure" | "timed_out" => fail_c,
                                                "cancelled" => pal.muted,
                                                _ => progress_c,
                                            };
                                            ui.label(
                                                egui::RichText::new(format!(" · {c}"))
                                                    .size(11.5)
                                                    .color(c_color),
                                            );
                                        }
                                        let branch = run.head_branch.as_deref().unwrap_or("—");
                                        ui.label(
                                            egui::RichText::new(format!(" · {branch}"))
                                                .size(11.5)
                                                .color(pal.muted),
                                        );
                                        if let Some(ev) = run.event.as_deref() {
                                            ui.label(
                                                egui::RichText::new(format!(" · {ev}"))
                                                    .size(11.5)
                                                    .color(pal.muted),
                                            );
                                        }
                                    });
                                });
                            });
                        })
                        .response
                        .on_hover_cursor(egui::CursorIcon::PointingHand);
                    // Interact on the full card rect so empty padding is clickable too.
                    let card_id = ui.id().with(("actions_run_card", i));
                    let sense = ui.interact(card_resp.rect, card_id, egui::Sense::click());
                    if sense.clicked() || card_resp.clicked() {
                        open_idx = Some(i);
                    }
                    ui.add_space(6.0);
                }
            });

        if let Some(i) = open_idx {
            if let Some(run) = runs_snapshot.get(i).cloned() {
                self.watched_run_id = Some(run.id);
                self.watched_run = Some(run);
                self.watched_jobs.clear();
                self.watch_last_poll = None;
                self.app_log_push(format!(
                    "Watching workflow run {}",
                    self.watched_run_id.unwrap_or(0)
                ));
            }
        }
    }

    /// Full job log viewer with copy / download / refresh (Kotlin JobLogContent).
    fn ui_job_log_viewer(&mut self, ui: &mut egui::Ui) {
        let pal = crate::ui::theme::current();
        let title = if self.job_log_name.is_empty() {
            "Job log".to_string()
        } else {
            self.job_log_name.clone()
        };
        let subtitle = if self.job_log_watching {
            "Live log · updating…".to_string()
        } else if !self.job_log_status.is_empty() {
            format!("Full workflow log · {}", self.job_log_status)
        } else {
            "Full workflow log".to_string()
        };

        // Chromebook/phone top bar already has Back + title while a job log is open.
        // Skip the in-page Back so mobile does not show two back buttons.
        let title_in_top_bar =
            self.prefs.chromebook_mode && self.repo.is_some() && Self::is_repo_panel(self.panel);
        if title_in_top_bar {
            ui.label(egui::RichText::new(subtitle).size(12.0).color(pal.muted));
        } else {
            ui.horizontal(|ui| {
                if crate::ui::chrome_icons::chrome_icon_button(
                    ui,
                    crate::ui::chrome_icons::ChromeIcon::Back,
                    32.0,
                    "Back",
                    false,
                    true,
                    pal.accent,
                )
                .clicked()
                {
                    self.close_job_log();
                    return;
                }
                ui.vertical(|ui| {
                    ui.label(
                        egui::RichText::new(title)
                            .size(16.0)
                            .strong()
                            .color(pal.text),
                    );
                    ui.label(egui::RichText::new(subtitle).size(12.0).color(pal.muted));
                });
            });
        }
        ui.add_space(8.0);
        ui.horizontal_wrapped(|ui| {
            if ui.button("↻ Refresh").clicked() {
                self.refresh_job_log();
            }
            if ui
                .add_enabled(
                    self.job_log_text
                        .as_ref()
                        .map(|s| !s.is_empty())
                        .unwrap_or(false),
                    egui::Button::new("Copy log"),
                )
                .clicked()
            {
                if let Some(text) = &self.job_log_text {
                    ui.ctx().copy_text(text.clone());
                    self.set_status("Log copied to clipboard.");
                }
            }
            if ui
                .add_enabled(
                    self.job_log_text
                        .as_ref()
                        .map(|s| !s.is_empty())
                        .unwrap_or(false),
                    egui::Button::new("Download"),
                )
                .on_hover_text("Save log to the public Downloads folder")
                .clicked()
            {
                self.save_job_log();
            }
        });
        ui.add_space(8.0);
        if self.job_log_loading {
            ui.horizontal(|ui| {
                ui.spinner();
                ui.label("Loading log…");
            });
        }
        match &self.job_log_text {
            Some(text) if !text.is_empty() => {
                let mono = egui::TextStyle::Monospace;
                egui::ScrollArea::both()
                    .id_salt("job_log_scroll")
                    .auto_shrink([false, false])
                    .stick_to_bottom(self.job_log_watching)
                    .show(ui, |ui| {
                        ui.add(
                            egui::Label::new(
                                egui::RichText::new(text.as_str())
                                    .text_style(mono)
                                    .size(12.0)
                                    .color(pal.text),
                            )
                            .selectable(true),
                        );
                    });
            }
            _ if !self.job_log_loading => {
                let msg = if self.job_log_watching {
                    "Waiting for log output… GitHub only publishes logs after the runner starts writing them. Pull to refresh or wait — this will update when you refresh."
                } else {
                    "No log text available for this job. Logs may still be uploading, may have expired, or the job never produced output."
                };
                ui.label(egui::RichText::new(msg).size(13.0).color(pal.muted));
            }
            _ => {}
        }

        // While the run is live, gently refresh the log so new output appears.
        if self.job_log_watching {
            let still_live = self.watched_jobs.iter().any(|j| {
                Some(j.id) == self.job_log_id
                    && matches!(
                        j.status.as_deref().map(|s| s.to_lowercase()).as_deref(),
                        Some("in_progress" | "queued" | "waiting" | "pending" | "requested")
                    )
            });
            if !still_live {
                // Job finished — one last fetch, then stop auto-refresh.
                if self.job_log_watching {
                    self.job_log_watching = false;
                    if !self.job_log_loading {
                        self.refresh_job_log();
                    }
                }
            } else {
                ui.ctx()
                    .request_repaint_after(std::time::Duration::from_secs(4));
                let due = self
                    .job_log_last_fetch
                    .map(|t| t.elapsed() >= std::time::Duration::from_secs(4))
                    .unwrap_or(true);
                if due && !self.job_log_loading {
                    self.refresh_job_log();
                }
            }
        }
    }

    fn ui_actions_run_detail_chromebook(&mut self, ui: &mut egui::Ui) {
        if self.job_log_id.is_some() {
            self.ui_job_log_viewer(ui);
            return;
        }

        let pal = crate::ui::theme::current();
        let success_c = egui::Color32::from_rgb(0x2E, 0xA0, 0x43);
        let fail_c = egui::Color32::from_rgb(0xDA, 0x36, 0x33);
        let progress_c = egui::Color32::from_rgb(0xD2, 0x99, 0x22);

        let Some(run) = self.watched_run.clone() else {
            return;
        };
        let title = run
            .name
            .as_deref()
            .or(run.display_title.as_deref())
            .unwrap_or("Workflow run");
        let html_url = run.html_url.clone();
        let run_id = run.id;
        let status = run.status.clone().unwrap_or_else(|| "unknown".into());
        let conclusion = run.conclusion.clone();
        let branch = run.head_branch.clone().unwrap_or_else(|| "—".into());
        let event = run.event.clone().unwrap_or_else(|| "—".into());
        let finished = status == "completed";

        // Top bar already shows back + name while watching in chromebook mode
        // (phone and desktop). Only draw that header when the top bar is not used.
        let title_in_top_bar =
            self.prefs.chromebook_mode && self.repo.is_some() && Self::is_repo_panel(self.panel);
        if !title_in_top_bar {
            ui.horizontal(|ui| {
                if crate::ui::chrome_icons::chrome_icon_button(
                    ui,
                    crate::ui::chrome_icons::ChromeIcon::Back,
                    32.0,
                    "Back",
                    false,
                    true,
                    pal.accent,
                )
                .clicked()
                {
                    self.watched_run_id = None;
                    self.watched_run = None;
                    self.watched_jobs.clear();
                    self.close_job_log();
                    return;
                }
                ui.add(
                    egui::Label::new(
                        egui::RichText::new(title)
                            .size(16.0)
                            .strong()
                            .color(pal.text),
                    )
                    .wrap(),
                );
            });
            ui.add_space(6.0);
        }
        // Status + trigger/branch on the left; browser + refresh on the right.
        ui.horizontal(|ui| {
            let st_color = match status.as_str() {
                "in_progress" | "queued" => progress_c,
                "completed" => success_c,
                _ => pal.muted,
            };
            ui.label(egui::RichText::new(&status).size(12.0).color(st_color));
            if let Some(c) = &conclusion {
                let c_color = match c.as_str() {
                    "success" => success_c,
                    "failure" | "timed_out" => fail_c,
                    _ => pal.muted,
                };
                ui.label(
                    egui::RichText::new(format!(" · {c}"))
                        .size(12.0)
                        .color(c_color),
                );
            }
            ui.label(
                egui::RichText::new(format!(" · {event} · {branch}"))
                    .size(12.0)
                    .color(pal.muted),
            );
            ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                if Self::phone_outline_action(
                    ui,
                    self.phone,
                    crate::ui::chrome_icons::ChromeIcon::Refresh,
                    "Refresh",
                )
                .clicked()
                {
                    // Force an immediate re-poll of the watched run.
                    self.watch_last_poll = None;
                    if let (Some(o), Some(n), Some(client)) = (
                        self.gh_owner.clone(),
                        self.gh_name.clone(),
                        self.github_client(),
                    ) {
                        match client.get_workflow_run(&o, &n, run_id) {
                            Ok(r) => {
                                self.watched_run = Some(r);
                                self.status_msg = "Run refreshed.".into();
                            }
                            Err(e) => self.error_msg = e.to_string(),
                        }
                        match client.list_workflow_jobs(&o, &n, run_id) {
                            Ok(j) => self.watched_jobs = j,
                            Err(e) => self.error_msg = e.to_string(),
                        }
                    }
                }
                if Self::phone_outline_action(
                    ui,
                    self.phone,
                    crate::ui::chrome_icons::ChromeIcon::Cloud,
                    "Browser",
                )
                .clicked()
                {
                    self.open_in_app_browser("Workflow run", &html_url);
                }
            });
        });
        ui.add_space(10.0);

        if self.watched_jobs.is_empty() {
            ui.label(
                egui::RichText::new(if finished {
                    "Loading jobs…"
                } else {
                    "Waiting for jobs…"
                })
                .color(pal.muted),
            );
            return;
        }

        egui::ScrollArea::vertical()
            .id_salt("actions_cb_detail_scroll")
            .auto_shrink([false, false])
            .show(ui, |ui| {
                for job in self.watched_jobs.clone() {
                    let j_status = job.status.as_deref().unwrap_or("");
                    let j_conc = job.conclusion.as_deref();
                    let j_color = match (j_status, j_conc) {
                        (_, Some("success")) => success_c,
                        (_, Some("failure")) | (_, Some("timed_out")) => fail_c,
                        ("in_progress", _) | ("queued", _) => progress_c,
                        _ => pal.muted,
                    };
                    egui::Frame::none()
                        .fill(pal.card)
                        .inner_margin(egui::Margin::same(12.0))
                        .rounding(egui::Rounding::same(10.0))
                        .show(ui, |ui| {
                            ui.set_min_width(ui.available_width());
                            // Job title row: dot + wrapping name
                            ui.horizontal(|ui| {
                                let (dot, _) = ui.allocate_exact_size(
                                    egui::vec2(10.0, 10.0),
                                    egui::Sense::hover(),
                                );
                                ui.painter().circle_filled(dot.center(), 5.0, j_color);
                                ui.add(
                                    egui::Label::new(
                                        egui::RichText::new(&job.name)
                                            .strong()
                                            .size(13.5)
                                            .color(pal.text),
                                    )
                                    .wrap(),
                                );
                            });
                            ui.label(
                                egui::RichText::new(format!(
                                    "{} · {}",
                                    j_status,
                                    j_conc.unwrap_or("—")
                                ))
                                .size(11.5)
                                .color(j_color),
                            );
                            // Job actions on their own row (no overlap with title)
                            ui.add_space(4.0);
                            ui.horizontal_wrapped(|ui| {
                                if Self::phone_outline_action(
                                    ui,
                                    self.phone,
                                    crate::ui::chrome_icons::ChromeIcon::Files,
                                    if matches!(
                                        job.status.as_deref().map(|s| s.to_lowercase()).as_deref(),
                                        Some("in_progress" | "queued" | "waiting" | "pending")
                                    ) {
                                        "Log (when ready)"
                                    } else {
                                        "View full log"
                                    },
                                )
                                .clicked()
                                {
                                    self.open_job_log(job.id, &job.name, job.status.as_deref());
                                }
                                if crate::ui::chrome_icons::chrome_icon_button(
                                    ui,
                                    crate::ui::chrome_icons::ChromeIcon::Download,
                                    32.0,
                                    "Open job on GitHub",
                                    false,
                                    true,
                                    pal.accent,
                                )
                                .clicked()
                                {
                                    if let Some(url) = &job.html_url {
                                        let _ = open::that(url);
                                    }
                                }
                                if crate::ui::chrome_icons::chrome_icon_button(
                                    ui,
                                    crate::ui::chrome_icons::ChromeIcon::Copy,
                                    32.0,
                                    "Copy job URL",
                                    false,
                                    true,
                                    pal.accent,
                                )
                                .clicked()
                                {
                                    if let Some(url) = &job.html_url {
                                        ui.ctx().copy_text(url.clone());
                                    }
                                }
                            });
                            if let Some(steps) = &job.steps {
                                if !steps.is_empty() {
                                    ui.add_space(8.0);
                                    ui.label(
                                        egui::RichText::new("Steps")
                                            .size(12.0)
                                            .strong()
                                            .color(pal.muted),
                                    );
                                    for step in steps {
                                        let s_status = step.status.as_deref().unwrap_or("");
                                        let s_conc = step.conclusion.as_deref();
                                        let s_color = match (s_status, s_conc) {
                                            (_, Some("success")) => success_c,
                                            (_, Some("failure")) | (_, Some("timed_out")) => fail_c,
                                            ("in_progress", _) | ("queued", _) => progress_c,
                                            _ => pal.muted,
                                        };
                                        let num = step.number.unwrap_or(0);
                                        // Stacked step row: name wraps, status underneath
                                        ui.add_space(4.0);
                                        ui.horizontal(|ui| {
                                            let (dot, _) = ui.allocate_exact_size(
                                                egui::vec2(10.0, 10.0),
                                                egui::Sense::hover(),
                                            );
                                            ui.painter().circle_filled(dot.center(), 4.0, s_color);
                                            ui.vertical(|ui| {
                                                ui.set_width(ui.available_width());
                                                ui.add(
                                                    egui::Label::new(
                                                        egui::RichText::new(format!(
                                                            "{num}. {}",
                                                            step.name
                                                        ))
                                                        .size(12.5)
                                                        .color(pal.text),
                                                    )
                                                    .wrap(),
                                                );
                                                ui.label(
                                                    egui::RichText::new(format!(
                                                        "{} · {}",
                                                        s_status,
                                                        s_conc.unwrap_or("—")
                                                    ))
                                                    .size(11.0)
                                                    .color(s_color),
                                                );
                                            });
                                        });
                                    }
                                }
                            }
                        });
                    ui.add_space(8.0);
                }
            });
    }

    /// Centered Run workflow dialog matching Kotlin.
    fn ui_run_workflow_dialog(&mut self, ui: &mut egui::Ui) {
        let pal = crate::ui::theme::current();
        let mut close = false;
        let mut do_run = false;

        let wf_name = self
            .workflows
            .iter()
            .find(|w| Some(w.id) == self.workflow_selected)
            .map(|w| w.name.clone())
            .unwrap_or_else(|| "workflow".into());

        let modal_resp = egui::Area::new(egui::Id::new("run_wf_modal"))
            .order(egui::Order::Foreground)
            .anchor(egui::Align2::CENTER_CENTER, egui::vec2(0.0, 0.0))
            .interactable(true)
            .show(ui.ctx(), |ui| {
                egui::Frame::none()
                    .fill(pal.panel)
                    .rounding(egui::Rounding::same(16.0_f32))
                    .stroke(egui::Stroke::NONE)
                    .inner_margin(egui::Margin::symmetric(20.0_f32, 16.0_f32))
                    .show(ui, |ui| {
                        ui.set_width(480.0_f32.min(ui.ctx().screen_rect().width() - 64.0));
                        ui.label(
                            egui::RichText::new(format!("Run \"{wf_name}\""))
                                .size(18.0)
                                .strong()
                                .color(pal.text),
                        );
                        ui.add_space(6.0);
                        ui.label(
                            egui::RichText::new(
                                "Triggers workflow_dispatch. Set the ref and any inputs defined in the workflow YAML.",
                            )
                            .size(12.5)
                            .color(pal.muted),
                        );
                        ui.add_space(12.0);
                        ui.label(
                            egui::RichText::new("Ref (branch / tag / SHA)")
                                .size(12.0)
                                .color(pal.muted),
                        );
                        ui.add(
                            egui::TextEdit::singleline(&mut self.workflow_ref)
                                .desired_width(ui.available_width())
                                .hint_text("main")
                                .margin(egui::vec2(12.0, 8.0)),
                        );
                        ui.add_space(10.0);
                        ui.label(
                            egui::RichText::new("Inputs")
                                .size(13.0)
                                .strong()
                                .color(pal.text),
                        );
                        ui.add_space(4.0);
                        for (k, v) in self.workflow_inputs.iter_mut() {
                            ui.label(
                                egui::RichText::new(k.as_str())
                                    .size(12.0)
                                    .color(pal.muted),
                            );
                            ui.add(
                                egui::TextEdit::singleline(v)
                                    .desired_width(ui.available_width())
                                    .margin(egui::vec2(12.0, 8.0)),
                            );
                            ui.add_space(6.0);
                        }
                        ui.add_space(8.0);
                        ui.horizontal(|ui| {
                            ui.with_layout(
                                egui::Layout::right_to_left(egui::Align::Center),
                                |ui| {
                                    if Self::primary_button(ui, "Run workflow").clicked() {
                                        do_run = true;
                                    }
                                    if ui
                                        .add(
                                            egui::Button::new(
                                                egui::RichText::new("Cancel").color(pal.accent),
                                            )
                                            .fill(egui::Color32::TRANSPARENT),
                                        )
                                        .clicked()
                                    {
                                        close = true;
                                    }
                                },
                            );
                        });
                    });
            });

        if do_run {
            if let (Some(o), Some(n), Some(client), Some(wid)) = (
                self.gh_owner.clone(),
                self.gh_name.clone(),
                self.github_client(),
                self.workflow_selected,
            ) {
                let r#ref = if self.workflow_ref.trim().is_empty() {
                    "main".to_string()
                } else {
                    self.workflow_ref.trim().to_string()
                };
                let inputs = self.workflow_inputs.clone();
                match client.dispatch_workflow(&o, &n, wid, &r#ref, &inputs) {
                    Ok(()) => {
                        self.status_msg = "Workflow dispatched. Watching newest runs…".into();
                        self.show_run_workflow = false;
                        self.load_actions();
                    }
                    Err(e) => {
                        self.error_msg = format!(
                            "Dispatch failed (need workflow_dispatch + actions:write): {e}"
                        );
                    }
                }
            } else {
                self.error_msg = "Select a workflow and ensure GitHub remote/token are set.".into();
            }
        }
        if close || self.modal_dim_wants_close(ui.ctx(), "run_wf_dim", modal_resp.response.rect) {
            ui.ctx().memory_mut(|m| {
                if let Some(id) = m.focused() {
                    m.surrender_focus(id);
                }
            });
            self.show_run_workflow = false;
        }
    }

    fn ui_actions(&mut self, ui: &mut egui::Ui) {
        if self.prefs.chromebook_mode {
            self.ui_actions_chromebook(ui);
            return;
        }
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

                // ---- Job log viewer (in-app, Kotlin parity) ----
                if self.job_log_id.is_some() {
                    self.ui_job_log_viewer(ui);
                    return;
                }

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
                                        j.id,
                                        j.name.clone(),
                                        j.status.clone(),
                                        j.conclusion.clone(),
                                        j.steps.clone(),
                                    )
                                })
                                .collect();
                            for (job_id, name, status, conclusion, steps) in job_rows {
                                let job_bg = crate::ui::theme::current().card;
                                egui::Frame::none()
                                    .fill(job_bg)
                                    .rounding(egui::Rounding::same(8.0_f32))
                                    .inner_margin(egui::Margin::symmetric(12.0_f32, 10.0_f32))
                                    .stroke(egui::Stroke::NONE)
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
                                            ui.with_layout(
                                                egui::Layout::right_to_left(egui::Align::Center),
                                                |ui| {
                                                    let live = matches!(
                                                        status
                                                            .as_deref()
                                                            .map(|s| s.to_lowercase())
                                                            .as_deref(),
                                                        Some(
                                                            "in_progress"
                                                                | "queued"
                                                                | "waiting"
                                                                | "pending",
                                                        )
                                                    );
                                                    let label = if live {
                                                        "Log (when ready)"
                                                    } else {
                                                        "View full log"
                                                    };
                                                    if ui.button(label).clicked() {
                                                        self.open_job_log(
                                                            job_id,
                                                            &name,
                                                            status.as_deref(),
                                                        );
                                                    }
                                                },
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
                        let card = ui.group(|ui| {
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
                                if ui.small_button("Browser").clicked() {
                                    open_url = Some(html_url.clone());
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
                        })
                        .response;
                        // Tap the whole run card to open/watch it in-app.
                        if card.interact(egui::Sense::click()).clicked() {
                            watch_id = Some(i);
                        }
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
        if self.prefs.chromebook_mode {
            let pal = crate::ui::theme::current();

            // Detail view when a release is selected (Kotlin: tap name → notes + assets).
            if let Some(rid) = self.release_detail_id {
                if let Some(r) = self.releases.iter().find(|x| x.id == rid).cloned() {
                    let title = r.name.clone().unwrap_or_else(|| r.tag_name.clone());
                    ui.horizontal(|ui| {
                        if crate::ui::chrome_icons::chrome_icon_button(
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
                            self.release_detail_id = None;
                        }
                        ui.label(egui::RichText::new(&title).strong().size(16.0));
                        ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                            if ui.small_button("↻").clicked() {
                                self.load_releases();
                            }
                        });
                    });
                    ui.add_space(6.0);
                    ui.label(
                        egui::RichText::new(format!(
                            "{}  {}",
                            r.tag_name,
                            r.published_at.as_deref().unwrap_or("")
                        ))
                        .size(12.0)
                        .color(pal.muted),
                    );
                    if let Some(body) = &r.body {
                        ui.add_space(8.0);
                        ui.label(egui::RichText::new(body).size(13.0));
                    }
                    ui.add_space(12.0);
                    ui.label(
                        egui::RichText::new("Assets")
                            .size(13.0)
                            .strong()
                            .color(pal.muted),
                    );
                    ui.add_space(6.0);
                    if let Some(assets) = &r.assets {
                        for a in assets {
                            Self::chrome_card(ui, |ui| {
                                ui.horizontal(|ui| {
                                    ui.vertical(|ui| {
                                        ui.label(egui::RichText::new(&a.name).strong());
                                        let size = a
                                            .size
                                            .map(|s| {
                                                if s > 1_000_000 {
                                                    format!("{:.1} MB", s as f64 / 1e6)
                                                } else {
                                                    format!("{} KB", s / 1000)
                                                }
                                            })
                                            .unwrap_or_default();
                                        let dl = a.download_count.unwrap_or(0);
                                        ui.label(
                                            egui::RichText::new(format!("{size} · {dl} downloads"))
                                                .size(11.5)
                                                .color(pal.muted),
                                        );
                                    });
                                    ui.with_layout(
                                        egui::Layout::right_to_left(egui::Align::Center),
                                        |ui| {
                                            if Self::primary_button(ui, "Download").clicked() {
                                                let dest = Prefs::download_path(&a.name);
                                                let (Some(o), Some(n), Some(client)) = (
                                                    self.gh_owner.clone(),
                                                    self.gh_name.clone(),
                                                    self.github_client(),
                                                ) else {
                                                    self.set_error(
                                                        "GitHub login required to download assets.",
                                                    );
                                                    return;
                                                };
                                                match client
                                                    .download_release_asset(&o, &n, a.id, &dest)
                                                {
                                                    Ok(()) => self.set_status(format!(
                                                        "Downloaded {}",
                                                        dest.display()
                                                    )),
                                                    Err(e) => self.set_error(e.to_string()),
                                                }
                                            }
                                        },
                                    );
                                });
                            });
                            ui.add_space(6.0);
                        }
                    }
                    ui.add_space(8.0);
                    ui.horizontal(|ui| {
                        if let Some(url) = &r.zipball_url {
                            if Self::outline_button(ui, "Source zip").clicked() {
                                let dest = Prefs::download_path(&format!("{}.zip", r.tag_name));
                                if let Some(client) = self.github_client() {
                                    match client.download_url_to_file(url, &dest) {
                                        Ok(()) => self
                                            .set_status(format!("Downloaded {}", dest.display())),
                                        Err(e) => self.set_error(e.to_string()),
                                    }
                                } else {
                                    self.set_error("GitHub login required to download source.");
                                }
                            }
                        }
                        if let Some(url) = &r.tarball_url {
                            if Self::outline_button(ui, "Source tar").clicked() {
                                let dest = Prefs::download_path(&format!("{}.tar.gz", r.tag_name));
                                if let Some(client) = self.github_client() {
                                    match client.download_url_to_file(url, &dest) {
                                        Ok(()) => self
                                            .set_status(format!("Downloaded {}", dest.display())),
                                        Err(e) => self.set_error(e.to_string()),
                                    }
                                } else {
                                    self.set_error("GitHub login required to download source.");
                                }
                            }
                        }
                        if Self::outline_button(ui, "Open on GitHub").clicked() {
                            let _ = open::that(&r.html_url);
                        }
                    });
                    return;
                } else {
                    self.release_detail_id = None;
                }
            }

            ui.horizontal(|ui| {
                ui.label(
                    egui::RichText::new("Releases")
                        .size(14.0)
                        .strong()
                        .color(pal.muted),
                );
                ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                    if ui.small_button("↻").clicked() {
                        self.load_releases();
                    }
                });
            });
            ui.add_space(10.0);
            if self.releases.is_empty() {
                ui.label(
                    egui::RichText::new("No releases yet")
                        .size(13.0)
                        .color(pal.muted),
                );
                return;
            }
            for r in self.releases.clone() {
                let title = r.name.clone().unwrap_or_else(|| r.tag_name.clone());
                let published = r
                    .published_at
                    .as_deref()
                    .unwrap_or("")
                    .chars()
                    .take(10)
                    .collect::<String>();
                let resp = ui.add(
                    egui::Button::new("")
                        .fill(pal.panel)
                        .rounding(egui::Rounding::same(10.0))
                        .min_size(egui::vec2(ui.available_width(), 56.0)),
                );
                // Paint title inside the button area
                let rect = resp.rect;
                ui.painter().text(
                    egui::pos2(rect.left() + 14.0, rect.top() + 12.0),
                    egui::Align2::LEFT_TOP,
                    &title,
                    egui::FontId::proportional(14.0),
                    pal.text,
                );
                ui.painter().text(
                    egui::pos2(rect.left() + 14.0, rect.top() + 32.0),
                    egui::Align2::LEFT_TOP,
                    format!("{}  {}", r.tag_name, published),
                    egui::FontId::proportional(12.0),
                    pal.muted,
                );
                if resp.clicked() {
                    self.release_detail_id = Some(r.id);
                }
                ui.add_space(6.0);
            }
            return;
        }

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
        let (Some(o), Some(n)) = (self.gh_owner.clone(), self.gh_name.clone()) else {
            if self.prefs.chromebook_mode {
                ui.label(
                    egui::RichText::new("GitHub Wiki")
                        .size(14.0)
                        .strong()
                        .color(crate::ui::theme::current().muted),
                );
                ui.add_space(12.0);
                ui.horizontal(|ui| {
                    let _ = Self::outline_button(ui, "Refresh").clicked();
                    let _ = Self::outline_button(ui, "New page").clicked();
                    let _ = Self::primary_button(ui, "Save & push").clicked();
                });
                ui.add_space(24.0);
                ui.label(
                    egui::RichText::new(
                        "Could not open wiki (disabled, empty, or no access): Invalid remote: origin",
                    )
                    .color(crate::ui::theme::current().danger),
                );
            } else {
                ui.label("No GitHub remote detected. Add a github.com remote to use the wiki.");
            }
            return;
        };
        if !self.prefs.chromebook_mode {
            Self::page_title(ui, "Wiki", self.prefs.dark);
        } else {
            ui.label(
                egui::RichText::new("GitHub Wiki")
                    .size(14.0)
                    .strong()
                    .color(crate::ui::theme::current().muted),
            );
        }
        ui.label(format!("Repository: {o}/{n}"));
        ui.horizontal(|ui| {
            if self.prefs.chromebook_mode {
                if Self::outline_button(ui, "Refresh").clicked() {
                    self.wiki_scan_pages();
                }
                // "New page" focuses the name field below; no extra action yet.
                let _ = Self::outline_button(ui, "New page").clicked();
                if Self::primary_button(ui, "Save & push").clicked() {
                    self.wiki_save_page(ui.ctx());
                }
            } else {
                if ui.button("Clone / update wiki").clicked() {
                    self.wiki_clone_or_open();
                }
                if ui.button("Open on GitHub").clicked() {
                    let _ = open::that(format!("https://github.com/{o}/{n}/wiki"));
                }
                if ui.button("↻ Rescan pages").clicked() {
                    self.wiki_scan_pages();
                }
            }
        });
        if self.wiki_dir.is_none() {
            if self.prefs.chromebook_mode {
                ui.add_space(16.0);
                if Self::primary_button(ui, "Clone / update wiki").clicked() {
                    self.wiki_clone_or_open();
                }
            }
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
        let stacked = self.phone;
        Self::split(ui, stacked, 2, |column, col| {
            if column == 0 {
                col.heading("Pages");
                egui::ScrollArea::vertical()
                    .id_salt("wiki_pages")
                    .max_height(if stacked { 220.0 } else { f32::INFINITY })
                    .show(col, |ui| {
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
            } else {
                col.horizontal(|ui| {
                    ui.heading("Editor");
                    if self.wiki_dirty {
                        ui.colored_label(egui::Color32::from_rgb(220, 160, 80), "• unsaved");
                    }
                });
                if let Some(cur) = &self.wiki_current {
                    col.label(cur);
                } else {
                    col.label("Select a page to edit.");
                }
                col.horizontal(|ui| {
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
                egui::ScrollArea::both().id_salt("wiki_ed").show(col, |ui| {
                    let resp = ui.add(
                        egui::TextEdit::multiline(&mut self.wiki_buf)
                            .code_editor()
                            .desired_width(f32::INFINITY)
                            .desired_rows(if stacked { 14 } else { 24 }),
                    );
                    if resp.changed() {
                        self.wiki_dirty = true;
                    }
                });
            }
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

impl QuickGitApp {
    /// Material 3 Expressive floating bottom nav.
    /// Hides when the user scrolls down; reappears when they scroll up.
    fn ui_material_bottom_nav(&mut self, ctx: &egui::Context) {
        use crate::ui::chrome_icons::ChromeIcon;
        use crate::ui::chromebook_shell::{material_floating_nav, MaterialNavItem};

        // Scroll / drag direction → show / hide the bar (mouse wheel + touch).
        let dy = ctx.input(|i| {
            let scroll = i.raw_scroll_delta.y;
            let drag = if i.pointer.is_decidedly_dragging() {
                i.pointer.delta().y
            } else {
                0.0_f32
            };
            scroll + drag
        });
        if dy < -4.0_f32 {
            self.material_nav_visible = false;
            self.material_more_open = false;
        } else if dy > 4.0_f32 {
            self.material_nav_visible = true;
        }

        let in_repo = self.repo.is_some() && Self::is_repo_panel(self.panel);
        let entries: &[(&str, ChromeIcon, Panel)] = if in_repo {
            &[
                ("Status", ChromeIcon::Status, Panel::Status),
                ("Files", ChromeIcon::Folder, Panel::Files),
                ("Branches", ChromeIcon::Branches, Panel::Branches),
                ("Actions", ChromeIcon::Actions, Panel::Actions),
            ]
        } else {
            &[
                ("Repos", ChromeIcon::Home, Panel::Home),
                ("Browse", ChromeIcon::Cloud, Panel::Browse),
                ("Profiles", ChromeIcon::Edit, Panel::Profile),
                ("Search", ChromeIcon::Search, Panel::Search),
            ]
        };

        let mut items: Vec<MaterialNavItem> = entries
            .iter()
            .map(|&(label, icon, panel)| MaterialNavItem {
                icon,
                label,
                selected: self.panel == panel
                    || (label == "Browse" && matches!(self.panel, Panel::Browse | Panel::Clone)),
            })
            .collect();
        // Classic A11 has no Settings FAB — expose Settings as a tab on home chrome.
        if self.prefs.is_material_classic_layout() && !in_repo {
            items.push(MaterialNavItem {
                icon: ChromeIcon::Settings,
                label: "Settings",
                selected: self.panel == Panel::Settings,
            });
        }

        let accent = crate::ui::theme::current().accent;
        let screen = ctx.screen_rect();

        // Home screens (Repos/Browse/Profiles/Search/Settings): Settings FAB.
        // In-repo screens: More FAB with Issues/PRs/Releases/Wiki menu.
        let settings_fab = !in_repo;

        if self.material_nav_visible {
            // M3 floating needs room for the pill + FAB; A11 is a fixed 56dp bar.
            let classic = self.prefs.is_material_classic_layout();
            let bar_h = if classic { 60.0_f32 } else { 96.0_f32 };
            let mut outcome = None;
            egui::Area::new(egui::Id::new("material_nav_overlay"))
                .fixed_pos(egui::pos2(screen.left(), screen.bottom() - bar_h))
                .order(egui::Order::Foreground)
                .interactable(true)
                .show(ctx, |ui| {
                    ui.set_min_width(screen.width());
                    ui.set_max_width(screen.width());
                    if classic {
                        use crate::ui::chromebook_shell::classic_a11_bottom_nav;
                        outcome = Some(classic_a11_bottom_nav(ui, &items, accent));
                    } else {
                        outcome = Some(material_floating_nav(
                            ui,
                            &items,
                            accent,
                            true,
                            settings_fab,
                        ));
                    }
                });
            if let Some(out) = outcome {
                if let Some(i) = out.main {
                    if let Some(&(_, _, panel)) = entries.get(i) {
                        self.material_more_open = false;
                        self.show_panel(panel);
                    } else if self.prefs.is_material_classic_layout()
                        && !in_repo
                        && i == entries.len()
                    {
                        // Extra Settings tab appended for Classic A11 home chrome.
                        self.material_more_open = false;
                        self.show_panel(Panel::Settings);
                    }
                }
                if out.more_clicked {
                    if settings_fab {
                        self.material_more_open = false;
                        self.show_panel(Panel::Settings);
                    } else {
                        self.material_more_open = !self.material_more_open;
                        // Same-frame outside-tap must not dismiss the menu we just opened.
                        if self.material_more_open {
                            self.modal_suppress_outside = true;
                        }
                    }
                }
            }
        } else {
            self.material_more_open = false;
        }

        // In-repo More menu (Issues / PRs / Releases / Wiki).
        if self.material_more_open && in_repo {
            let pal = crate::ui::theme::current();
            let popup_w = 200.0_f32;
            let popup_h = 220.0_f32;
            let rect = egui::Rect::from_min_size(
                egui::pos2(
                    screen.right() - popup_w - 16.0_f32,
                    screen.bottom() - popup_h - 100.0_f32,
                ),
                egui::vec2(popup_w, popup_h),
            );
            let mut go: Option<Panel> = None;
            let mut popup_rect = rect;
            egui::Area::new(egui::Id::new("material_more_popup"))
                .fixed_pos(rect.min)
                .order(egui::Order::Foreground)
                .interactable(true)
                .show(ctx, |ui| {
                    // Frosted blur container for More / Settings sheet.
                    let sum = u16::from(pal.bg.r()) + u16::from(pal.bg.g()) + u16::from(pal.bg.b());
                    let glass = if sum < 380 {
                        egui::Color32::from_rgba_unmultiplied(
                            pal.panel.r(),
                            pal.panel.g(),
                            pal.panel.b(),
                            155,
                        )
                    } else {
                        egui::Color32::from_rgba_unmultiplied(255, 255, 255, 165)
                    };
                    let sheet =
                        egui::Rect::from_min_size(ui.cursor().min, egui::vec2(popup_w, popup_h));
                    crate::ui::chromebook_shell::paint_frosted_rect(
                        ui.painter(),
                        sheet,
                        egui::Rounding::same(28.0),
                        glass,
                    );
                    let r = egui::Frame::none().inner_margin(12.0_f32).show(ui, |ui| {
                        ui.set_min_width(popup_w - 24.0_f32);
                        ui.set_min_height(popup_h - 24.0_f32);
                        ui.label(egui::RichText::new("More").strong().color(pal.muted));
                        ui.add_space(6.0_f32);
                        for (label, panel) in [
                            ("Issues", Panel::Issues),
                            ("Pull requests", Panel::Pulls),
                            ("Releases", Panel::Releases),
                            ("Wiki", Panel::Wiki),
                        ] {
                            if ui
                                .add_sized(
                                    egui::vec2(popup_w - 32.0, 36.0),
                                    egui::Button::new(label)
                                        .fill(if self.panel == panel {
                                            pal.high
                                        } else {
                                            pal.card
                                        })
                                        .stroke(egui::Stroke::NONE),
                                )
                                .clicked()
                            {
                                go = Some(panel);
                            }
                        }
                    });
                    popup_rect = r.response.rect;
                });
            if let Some(panel) = go {
                self.material_more_open = false;
                self.modal_suppress_outside = false;
                self.show_panel(panel);
            } else if self.modal_suppress_outside {
                // Swallow the opening tap; clear on next frame without pointer press.
                if !ctx.input(|i| i.pointer.any_pressed()) {
                    self.modal_suppress_outside = false;
                }
            } else if ctx.input(|i| i.pointer.any_click()) {
                if let Some(pos) = ctx.input(|i| i.pointer.interact_pos()) {
                    if !popup_rect.expand(8.0).contains(pos) {
                        self.material_more_open = false;
                    }
                }
            }
        } else if !in_repo {
            self.material_more_open = false;
        }

        // Escape dismisses menus. Outside taps are handled by
        // PopupCloseBehavior::CloseOnClickOutside on ComboBox / title-bar menus
        // and by the Material More popup rect check above — do not force-close
        // here or selecting a theme / menu row will dismiss the popup first.
        if ctx.input(|i| i.key_pressed(egui::Key::Escape)) {
            ctx.memory_mut(|m| m.close_popup());
            self.material_more_open = false;
        }
    }

    /// Android entry: Chromebook shell. Phone vs desktop chrome is chosen from
    /// the physical screen size (see `apply_android_screen_class`).
    pub fn new_for_android(cc: &eframe::CreationContext<'_>) -> Self {
        // Handset default; tablets drop toward 1.0 in apply_android_screen_class.
        cc.egui_ctx.set_zoom_factor(1.15);
        // Load prefs so Material / Chromebook selection is preserved across launches.
        let mut app = Self::default();
        // Rust layout is not available under 8″; map classic → Chromebook once.
        if app.prefs.layout_mode_id() == "classic" {
            app.prefs.set_layout_mode("chromebook");
            let _ = app.prefs.save();
        }
        app.phone = true;
        // Optional folder name under the clone base — not a full path.
        app.clone_dest.clear();
        app
    }

    /// Pick phone vs desktop Chromebook chrome from approximate diagonal inches.
    /// 8" and larger (typical tablets) use the desktop Chromebook layout; smaller
    /// devices keep the compact phone chrome. Safe to call every frame so rotation
    /// between portrait and landscape is reflected immediately.
    pub fn apply_android_screen_class(&mut self, ctx: &egui::Context) {
        let large = android_screen_at_least_inches(ctx, 8.0);
        let want_phone = !large;
        if self.phone != want_phone {
            self.phone = want_phone;
            // Force theme / spacing refresh for the new class.
            self.theme_applied = None;
            ctx.set_zoom_factor(if want_phone { 1.15_f32 } else { 1.0_f32 });
        }
        // Rust (classic) needs ≥ 8″; Material is phone-only (≤ 7″).
        let force_chromebook = (!allows_classic_layout(ctx)
            && self.prefs.layout_mode_id() == "classic")
            || (!allows_material_layout(ctx)
                && matches!(self.prefs.layout_mode_id(), "material" | "material_classic"));
        if force_chromebook {
            self.prefs.set_layout_mode("chromebook");
            self.theme_applied = None;
            let _ = self.prefs.save();
        } else if !allows_classic_layout(ctx) {
            // Keep chromebook_mode true for chrome-shell paths when not classic.
            if self.prefs.layout_mode_id() != "classic" {
                self.prefs.chromebook_mode = true;
            }
        }
    }
}

/// Approximate physical diagonal in inches from egui's screen rect + pixels_per_point.
/// On Android, `pixels_per_point` tracks density, so `dpi ≈ ppp * 160`.
fn screen_diagonal_inches(ctx: &egui::Context) -> f32 {
    let rect = ctx.screen_rect();
    let ppp = ctx.pixels_per_point().max(0.1);
    let w_px = rect.width() * ppp;
    let h_px = rect.height() * ppp;
    let dpi = (ppp * 160.0).max(120.0);
    (w_px * w_px + h_px * h_px).sqrt() / dpi
}

fn android_screen_at_least_inches(ctx: &egui::Context, min_inches: f32) -> bool {
    screen_diagonal_inches(ctx) + f32::EPSILON >= min_inches
}

/// Rust (classic) sidebar/menu layout needs ≥ 8″. Smaller phones hide it.
fn allows_classic_layout(ctx: &egui::Context) -> bool {
    android_screen_at_least_inches(ctx, 8.0)
}

/// Material floating-nav layout is for compact phones (≤ 7″ diagonal).
fn allows_material_layout(ctx: &egui::Context) -> bool {
    screen_diagonal_inches(ctx) <= 7.0
}

pub fn run_gui() -> eframe::Result<()> {
    // app_id / WM_CLASS must match StartupWMClass in the .desktop file so the
    // panel (Cinnamon, GNOME, etc.) groups the window with the pinned launcher
    // instead of showing a second icon.
    let icon = eframe::icon_data::from_png_bytes(include_bytes!("../../assets/icon-rust.png")).ok();
    let mut viewport = egui::ViewportBuilder::default()
        .with_inner_size([1100.0_f32, 720.0_f32])
        .with_title("QuickGitNext")
        .with_app_id("quickgitnext")
        .with_decorations(!crate::prefs::Prefs::load().chromebook_mode);
    if let Some(icon) = icon {
        viewport = viewport.with_icon(icon);
    }
    let options = eframe::NativeOptions {
        viewport,
        ..Default::default()
    };
    eframe::run_native(
        "quickgitnext",
        options,
        Box::new(|_cc| Ok(Box::new(QuickGitApp::default()))),
    )
}
