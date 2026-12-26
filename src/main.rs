//! QuickGitRust CLI — full rewrite command surface.

use anyhow::{bail, Context, Result};
use clap::{Parser, Subcommand};
use quickgit_rust::features::{
    BranchService, CloneService, CommitService, DiffService, HistoryService, RemoteService,
    StashService, StatusService, TagService,
};
use quickgit_rust::git::OpenRepo;
use quickgit_rust::prefs::{Prefs, UiMode};
use quickgit_rust::ui;
use std::path::PathBuf;

#[derive(Parser, Debug)]
#[command(
    name = "quickgit-rust",
    version,
    about = "QuickGitRust — native Git client (Rust rewrite of QuickGit)"
)]
struct Cli {
    #[command(subcommand)]
    command: Commands,
}

#[derive(Subcommand, Debug)]
enum Commands {
    /// App name, version, config path
    About,
    /// List remembered repositories
    Repos,
    /// Open a repository and print summary
    Open { path: PathBuf },
    /// Working tree status
    Status { path: PathBuf },
    /// List branches
    Branches {
        path: PathBuf,
        #[arg(long)]
        remotes: bool,
    },
    /// Create a branch
    BranchCreate { path: PathBuf, name: String },
    /// Checkout a branch
    Checkout { path: PathBuf, name: String },
    /// Commit history
    Log {
        path: PathBuf,
        #[arg(short = 'n', long, default_value_t = 20)]
        limit: usize,
    },
    /// Stage all changes
    StageAll { path: PathBuf },
    /// Stage specific paths
    Stage {
        path: PathBuf,
        #[arg(required = true)]
        files: Vec<String>,
    },
    /// Create a commit
    Commit { path: PathBuf, message: String },
    /// Show workdir diff
    Diff { path: PathBuf },
    /// List remotes
    Remotes { path: PathBuf },
    /// Fetch a remote
    Fetch {
        path: PathBuf,
        #[arg(default_value = "origin")]
        remote: String,
    },
    /// List tags
    Tags { path: PathBuf },
    /// List stashes
    StashList { path: PathBuf },
    /// Save a stash
    StashPush {
        path: PathBuf,
        #[arg(short, long)]
        message: Option<String>,
    },
    /// Clone a repository
    Clone {
        url: String,
        #[arg(default_value = ".")]
        dest: PathBuf,
    },
    /// Initialize a new repository
    Init { path: PathBuf },
    /// Remember a repository path
    Remember { path: PathBuf },
    /// Set UI mode preference (material|classic|chrome)
    SetMode { mode: String },
    /// Toggle dark preference
    ToggleDark,
}

fn main() {
    tracing_subscriber::fmt()
        .with_env_filter(
            tracing_subscriber::EnvFilter::try_from_default_env()
                .unwrap_or_else(|_| tracing_subscriber::EnvFilter::new("warn")),
        )
        .init();

    if let Err(e) = run() {
        eprintln!("error: {e:#}");
        std::process::exit(1);
    }
}

fn run() -> Result<()> {
    let cli = Cli::parse();
    match cli.command {
        Commands::About => {
            println!("{} v{}", ui::APP_NAME, env!("CARGO_PKG_VERSION"));
            println!("{}", ui::APP_TAGLINE);
            println!("Config: {}", Prefs::path().display());
            let p = Prefs::load();
            println!("UI mode: {:?} · dark={}", p.ui_mode, p.dark);
        }
        Commands::Repos => {
            let prefs = Prefs::load();
            if prefs.recent_repos.is_empty() {
                println!("(no recent repositories)");
            } else {
                for r in prefs.recent_repos {
                    println!("{r}");
                }
            }
        }
        Commands::Open { path } => {
            let repo = OpenRepo::open(&path)?;
            let mut prefs = Prefs::load();
            prefs.remember_repo(&repo.path.display().to_string());
            println!("{}", StatusService::summary(&repo)?);
            println!("path: {}", repo.path.display());
        }
        Commands::Status { path } => {
            let repo = OpenRepo::open(&path)?;
            let s = StatusService::snapshot(&repo)?;
            println!("branch: {}", s.branch);
            if let Some(u) = &s.upstream {
                println!("upstream: {u} (ahead {}, behind {})", s.ahead, s.behind);
            }
            if s.entries.is_empty() {
                println!("Working tree clean.");
            } else {
                for e in s.entries {
                    println!("{:>4}  {}", e.status, e.path);
                }
            }
        }
        Commands::Branches { path, remotes } => {
            let repo = OpenRepo::open(&path)?;
            for b in BranchService::list(&repo, remotes)? {
                let mark = if b.is_head { "*" } else { " " };
                let kind = if b.is_remote { "rem" } else { "loc" };
                println!("{mark} [{kind}] {}", b.name);
            }
        }
        Commands::BranchCreate { path, name } => {
            let repo = OpenRepo::open(&path)?;
            BranchService::create(&repo, &name)?;
            println!("created branch {name}");
        }
        Commands::Checkout { path, name } => {
            let repo = OpenRepo::open(&path)?;
            BranchService::checkout(&repo, &name)?;
            println!("checked out {name}");
        }
        Commands::Log { path, limit } => {
            let repo = OpenRepo::open(&path)?;
            for c in HistoryService::log(&repo, limit)? {
                println!("{} {} ({}) {}", c.id, c.time, c.author, c.summary);
            }
        }
        Commands::StageAll { path } => {
            let repo = OpenRepo::open(&path)?;
            CommitService::stage_all(&repo)?;
            println!("staged all");
        }
        Commands::Stage { path, files } => {
            let repo = OpenRepo::open(&path)?;
            let refs: Vec<&str> = files.iter().map(|s| s.as_str()).collect();
            CommitService::stage_paths(&repo, &refs)?;
            println!("staged {} path(s)", files.len());
        }
        Commands::Commit { path, message } => {
            let repo = OpenRepo::open(&path)?;
            let id = CommitService::commit(&repo, &message)?;
            println!("committed {id}");
        }
        Commands::Diff { path } => {
            let repo = OpenRepo::open(&path)?;
            print!("{}", DiffService::workdir(&repo)?);
        }
        Commands::Remotes { path } => {
            let repo = OpenRepo::open(&path)?;
            for r in RemoteService::list(&repo)? {
                println!("{}\t{}", r.name, r.url);
            }
        }
        Commands::Fetch { path, remote } => {
            let repo = OpenRepo::open(&path)?;
            RemoteService::fetch(&repo, &remote)?;
            println!("fetched {remote}");
        }
        Commands::Tags { path } => {
            let repo = OpenRepo::open(&path)?;
            for t in TagService::list(&repo)? {
                println!("{}\t{}", t.name, t.target);
            }
        }
        Commands::StashList { path } => {
            let repo = OpenRepo::open(&path)?;
            let list = StashService::list(&repo)?;
            if list.is_empty() {
                println!("(no stashes)");
            } else {
                for s in list {
                    println!("{s}");
                }
            }
        }
        Commands::StashPush { path, message } => {
            let repo = OpenRepo::open(&path)?;
            StashService::push(&repo, message.as_deref())?;
            println!("stash saved");
        }
        Commands::Clone { url, dest } => {
            CloneService::clone(&url, &dest)?;
            println!("cloned into {}", dest.display());
            let mut prefs = Prefs::load();
            if let Ok(repo) = OpenRepo::open(&dest) {
                prefs.remember_repo(&repo.path.display().to_string());
            }
        }
        Commands::Init { path } => {
            let repo = OpenRepo::init(&path)?;
            let mut prefs = Prefs::load();
            prefs.remember_repo(&repo.path.display().to_string());
            println!("initialized {}", repo.path.display());
        }
        Commands::Remember { path } => {
            let repo = OpenRepo::open(&path)?;
            let mut prefs = Prefs::load();
            prefs.remember_repo(&repo.path.display().to_string());
            println!("remembered {}", repo.path.display());
        }
        Commands::SetMode { mode } => {
            let mut prefs = Prefs::load();
            prefs.ui_mode = match mode.to_lowercase().as_str() {
                "material" => UiMode::Material,
                "classic" | "a11" | "material_classic" => UiMode::MaterialClassicA11,
                "chrome" => UiMode::Chrome,
                other => bail!("unknown mode '{other}' (material|classic|chrome)"),
            };
            prefs.save().context("save prefs")?;
            println!("ui mode set to {:?}", prefs.ui_mode);
        }
        Commands::ToggleDark => {
            let mut prefs = Prefs::load();
            prefs.dark = !prefs.dark;
            prefs.save().context("save prefs")?;
            println!("dark={}", prefs.dark);
        }
    }
    Ok(())
}
