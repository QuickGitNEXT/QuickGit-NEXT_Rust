//! QuickGitRust — graphical Git client with CLI compatibility.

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
    about = "QuickGitRust — native graphical Git client (Rust rewrite of QuickGit)"
)]
struct Cli {
    #[command(subcommand)]
    command: Option<Commands>,
}

#[derive(Subcommand, Debug)]
enum Commands {
    /// Launch the graphical application (default when no subcommand)
    Gui,
    About,
    Repos,
    Open { path: PathBuf },
    Status { path: PathBuf },
    Branches {
        path: PathBuf,
        #[arg(long)]
        remotes: bool,
    },
    BranchCreate { path: PathBuf, name: String },
    Checkout { path: PathBuf, name: String },
    Log {
        path: PathBuf,
        #[arg(short = 'n', long, default_value_t = 20)]
        limit: usize,
    },
    StageAll { path: PathBuf },
    Stage {
        path: PathBuf,
        #[arg(required = true)]
        files: Vec<String>,
    },
    Commit { path: PathBuf, message: String },
    Diff { path: PathBuf },
    Remotes { path: PathBuf },
    Fetch {
        path: PathBuf,
        #[arg(default_value = "origin")]
        remote: String,
    },
    Tags { path: PathBuf },
    StashList { path: PathBuf },
    StashPush {
        path: PathBuf,
        #[arg(short, long)]
        message: Option<String>,
    },
    Clone {
        url: String,
        #[arg(default_value = ".")]
        dest: PathBuf,
    },
    Init { path: PathBuf },
    Remember { path: PathBuf },
    SetMode { mode: String },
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
        None | Some(Commands::Gui) => {
            ui::run_gui().map_err(|e| anyhow::anyhow!("GUI error: {e}"))?;
            Ok(())
        }
        Some(Commands::About) => {
            println!("{} v{}", ui::APP_NAME, env!("CARGO_PKG_VERSION"));
            println!("{}", ui::APP_TAGLINE);
            println!("Config: {}", Prefs::path().display());
            let p = Prefs::load();
            println!("UI mode: {:?} · dark={}", p.ui_mode, p.dark);
            Ok(())
        }
        Some(Commands::Repos) => {
            let prefs = Prefs::load();
            if prefs.recent_repos.is_empty() {
                println!("(no recent repositories)");
            } else {
                for r in prefs.recent_repos {
                    println!("{r}");
                }
            }
            Ok(())
        }
        Some(Commands::Open { path }) => {
            let repo = OpenRepo::open(&path)?;
            let mut prefs = Prefs::load();
            prefs.remember_repo(&repo.path.display().to_string());
            println!("{}", StatusService::summary(&repo)?);
            Ok(())
        }
        Some(Commands::Status { path }) => {
            let repo = OpenRepo::open(&path)?;
            let s = StatusService::snapshot(&repo)?;
            println!("branch: {}", s.branch);
            if s.entries.is_empty() {
                println!("Working tree clean.");
            } else {
                for e in s.entries {
                    println!("{:>4}  {}", e.status, e.path);
                }
            }
            Ok(())
        }
        Some(Commands::Branches { path, remotes }) => {
            let repo = OpenRepo::open(&path)?;
            for b in BranchService::list(&repo, remotes)? {
                let mark = if b.is_head { "*" } else { " " };
                println!("{mark} {}", b.name);
            }
            Ok(())
        }
        Some(Commands::BranchCreate { path, name }) => {
            BranchService::create(&OpenRepo::open(&path)?, &name)?;
            println!("created {name}");
            Ok(())
        }
        Some(Commands::Checkout { path, name }) => {
            BranchService::checkout(&OpenRepo::open(&path)?, &name)?;
            println!("checked out {name}");
            Ok(())
        }
        Some(Commands::Log { path, limit }) => {
            for c in HistoryService::log(&OpenRepo::open(&path)?, limit)? {
                println!("{} {} ({}) {}", c.id, c.time, c.author, c.summary);
            }
            Ok(())
        }
        Some(Commands::StageAll { path }) => {
            CommitService::stage_all(&OpenRepo::open(&path)?)?;
            println!("staged all");
            Ok(())
        }
        Some(Commands::Stage { path, files }) => {
            let refs: Vec<&str> = files.iter().map(|s| s.as_str()).collect();
            CommitService::stage_paths(&OpenRepo::open(&path)?, &refs)?;
            println!("staged");
            Ok(())
        }
        Some(Commands::Commit { path, message }) => {
            let prefs = Prefs::load();
            let (name, email) = prefs.git_identity();
            let id = CommitService::commit(&OpenRepo::open(&path)?, &message, name, email)?;
            println!("committed {id}");
            Ok(())
        }
        Some(Commands::Diff { path }) => {
            print!("{}", DiffService::workdir(&OpenRepo::open(&path)?)?);
            Ok(())
        }
        Some(Commands::Remotes { path }) => {
            for r in RemoteService::list(&OpenRepo::open(&path)?)? {
                println!("{}\t{}", r.name, r.url);
            }
            Ok(())
        }
        Some(Commands::Fetch { path, remote }) => {
            RemoteService::fetch(&OpenRepo::open(&path)?, &remote)?;
            println!("fetched {remote}");
            Ok(())
        }
        Some(Commands::Tags { path }) => {
            for t in TagService::list(&OpenRepo::open(&path)?)? {
                println!("{}\t{}", t.name, t.target);
            }
            Ok(())
        }
        Some(Commands::StashList { path }) => {
            for s in StashService::list(&OpenRepo::open(&path)?)? {
                println!("{s}");
            }
            Ok(())
        }
        Some(Commands::StashPush { path, message }) => {
            StashService::push(&OpenRepo::open(&path)?, message.as_deref())?;
            println!("stash saved");
            Ok(())
        }
        Some(Commands::Clone { url, dest }) => {
            let prefs = Prefs::load();
            let token = prefs.github_token.as_deref();
            CloneService::clone(&url, &dest, token)?;
            println!("cloned into {}", dest.display());
            Ok(())
        }
        Some(Commands::Init { path }) => {
            let repo = OpenRepo::init(&path)?;
            println!("initialized {}", repo.path.display());
            Ok(())
        }
        Some(Commands::Remember { path }) => {
            let repo = OpenRepo::open(&path)?;
            let mut prefs = Prefs::load();
            prefs.remember_repo(&repo.path.display().to_string());
            println!("remembered {}", repo.path.display());
            Ok(())
        }
        Some(Commands::SetMode { mode }) => {
            let mut prefs = Prefs::load();
            prefs.ui_mode = match mode.to_lowercase().as_str() {
                "material" => UiMode::Material,
                "classic" | "a11" | "material_classic" => UiMode::MaterialClassicA11,
                "chrome" => UiMode::Chrome,
                other => bail!("unknown mode '{other}'"),
            };
            prefs.save().context("save prefs")?;
            println!("ui mode {:?}", prefs.ui_mode);
            Ok(())
        }
        Some(Commands::ToggleDark) => {
            let mut prefs = Prefs::load();
            prefs.dark = !prefs.dark;
            prefs.save().context("save prefs")?;
            println!("dark={}", prefs.dark);
            Ok(())
        }
    }
}
