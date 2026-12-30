use quickgit_core::features::upload::copy_merge;
use quickgit_core::features::CommitService;
use quickgit_core::git::OpenRepo;
use std::fs;
use std::process::Command;
use tempfile::tempdir;

#[test]
fn upload_merges_includes_hidden_and_stages() {
    let dir = tempdir().unwrap();
    let (src, root) = (dir.path().join("pkg"), dir.path().join("repo"));
    fs::create_dir_all(src.join(".git")).unwrap();
    fs::create_dir_all(root.join("pkg")).unwrap();
    assert!(Command::new("git")
        .arg("init")
        .arg(&root)
        .status()
        .unwrap()
        .success());
    fs::write(root.join(".gitignore"), ".env\n").unwrap();
    fs::write(root.join("pkg/keep.txt"), "keep").unwrap();
    fs::write(root.join("pkg/a.txt"), "old").unwrap();
    for (name, body) in [
        ("a.txt", "new"),
        (".hidden", "h"),
        (".env", "secret"),
        (".git/x", "no"),
    ] {
        fs::write(src.join(name), body).unwrap();
    }

    let written = copy_merge(&src, &root.join("pkg")).unwrap().written;

    assert_eq!(written.len(), 3);
    assert_eq!(
        fs::read_to_string(root.join("pkg/keep.txt")).unwrap(),
        "keep"
    );
    assert_eq!(fs::read_to_string(root.join("pkg/a.txt")).unwrap(), "new");
    assert!(!root.join("pkg/.git").exists());

    let repo = OpenRepo::open(&root).unwrap();
    let ignored = CommitService::stage_uploaded(&repo, &written).unwrap();
    assert_eq!(ignored, 1);
    let out = Command::new("git")
        .args(["diff", "--cached", "--name-only"])
        .current_dir(&root)
        .output()
        .unwrap();
    assert_eq!(
        String::from_utf8_lossy(&out.stdout),
        "pkg/.hidden\npkg/a.txt\n"
    );

    // Copying a folder into itself must be refused.
    assert!(copy_merge(&root, &root.join("pkg/loop")).is_err());
}

/// A repository already damaged by the old delete-then-copy upload.
#[cfg(unix)]
#[test]
fn reupload_restores_staged_deletions() {
    use std::os::unix::fs::{symlink, PermissionsExt};
    let dir = tempdir().unwrap();
    let (src, root) = (dir.path().join("pkg"), dir.path().join("repo"));
    fs::create_dir_all(src.join("sub")).unwrap();
    fs::create_dir_all(root.join("pkg/sub")).unwrap();
    let git = |args: &[&str]| {
        let out = Command::new("git")
            .args(args)
            .current_dir(&root)
            .env("GIT_AUTHOR_NAME", "T")
            .env("GIT_AUTHOR_EMAIL", "t@example.com")
            .env("GIT_COMMITTER_NAME", "T")
            .env("GIT_COMMITTER_EMAIL", "t@example.com")
            .output()
            .unwrap();
        assert!(out.status.success(), "git {args:?}");
        String::from_utf8(out.stdout).unwrap()
    };
    git(&["init"]);
    for name in ["run.sh", "sub/deep.txt", ".env"] {
        fs::write(root.join("pkg").join(name), "v1").unwrap();
        fs::write(src.join(name), "v1").unwrap();
    }
    fs::set_permissions(root.join("pkg/run.sh"), fs::Permissions::from_mode(0o755)).unwrap();
    git(&["add", "-A"]);
    git(&["commit", "-m", "base"]);
    // Ignored after being committed, then every file staged as deleted.
    fs::write(root.join(".git/info/exclude"), ".env\n").unwrap();
    git(&["rm", "-r", "-q", "pkg"]);
    // Something unreadable in the source must not stop the rest.
    symlink("missing", src.join("broken")).unwrap();

    let upload = copy_merge(&src, &root.join("pkg")).unwrap();
    assert_eq!(upload.failed.len(), 1);
    assert_eq!(upload.written.len(), 3);
    let repo = OpenRepo::open(&root).unwrap();
    assert_eq!(
        CommitService::stage_uploaded(&repo, &upload.written).unwrap(),
        0
    );
    // `rm` lost run.sh's mode along with the file, so compare contents only.
    git(&["config", "core.filemode", "false"]);
    assert_eq!(
        git(&["diff", "--cached", "--name-status", "--diff-filter=D"]),
        ""
    );

    // Overwriting an existing script keeps its executable bit.
    fs::set_permissions(root.join("pkg/run.sh"), fs::Permissions::from_mode(0o755)).unwrap();
    fs::set_permissions(src.join("run.sh"), fs::Permissions::from_mode(0o644)).unwrap();
    copy_merge(&src, &root.join("pkg")).unwrap();
    let mode = fs::metadata(root.join("pkg/run.sh"))
        .unwrap()
        .permissions()
        .mode();
    assert_eq!(mode & 0o777, 0o755);
}
