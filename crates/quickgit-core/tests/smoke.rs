use quickgit_core::features::{CommitService, HistoryService, StatusService};
use quickgit_core::git::OpenRepo;
use std::fs;
use std::process::Command;
use tempfile::tempdir;

fn git(cwd: &std::path::Path, args: &[&str]) {
    let st = Command::new("git")
        .args(args)
        .current_dir(cwd)
        .env("GIT_AUTHOR_NAME", "Test")
        .env("GIT_AUTHOR_EMAIL", "test@example.com")
        .env("GIT_COMMITTER_NAME", "Test")
        .env("GIT_COMMITTER_EMAIL", "test@example.com")
        .status()
        .expect("git");
    assert!(st.success(), "git {args:?} failed");
}

#[test]
fn init_status_commit_log() {
    let dir = tempdir().unwrap();
    let root = dir.path().join("repo");
    fs::create_dir_all(&root).unwrap();
    git(&root, &["init"]);
    git(&root, &["config", "user.email", "test@example.com"]);
    git(&root, &["config", "user.name", "Test"]);
    fs::write(root.join("README.md"), "# test\n").unwrap();

    let repo = OpenRepo::open(&root).expect("open");
    let st = StatusService::snapshot(&repo).expect("status");
    assert!(!st.entries.is_empty());

    CommitService::stage_all(&repo).expect("stage");
    let id = CommitService::commit(&repo, "initial", Some("Test"), Some("test@example.com"))
        .expect("commit");
    assert!(!id.is_empty());

    let log = HistoryService::log(&repo, 5).expect("log");
    assert_eq!(log.len(), 1);
    assert!(log[0].summary.contains("initial"));
}
