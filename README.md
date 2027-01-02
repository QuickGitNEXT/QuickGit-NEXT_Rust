# QuickGitNEXT

A Git client with GitHub, GitLab and Gerrit support, written in Rust (egui) for Android, Linux and Windows.

**Stable since 10.00.00.**

## Platforms

| Platform | Packages |
|---|---|
| Android 8.0+ (arm64) | `QuickGitNEXT.apk`, `QuickGitNEXT-debug.apk` |
| Linux (x86_64) | `.deb`, `.rpm`, AppImage, `.tar.gz` |
| Windows (x86_64) | Installer (`-setup.exe`), `.zip` |

macOS and iOS are not built.

## Features (all platforms unless noted)

### Repositories
- Create, initialise a folder, open and clone (HTTPS or SSH), with a recent list and tabs
- Browse personal, organisation and group repositories; search GitHub users, repositories and organisations
- Browse remote code without cloning; download source as zip or tar

### Git
- **Changes:** stage, unstage, commit, stash, diffs
- **Push and pull:** fetch, pull, pull with rebase, force pull, push, force push, force with lease, push with rebase
- **Branches and remotes:** create and check out branches; add and remove remotes
- **History:** commit log and diffs, cherry-pick, revert, soft, mixed and hard reset
- **Tags**
- **Git LFS:** install, track, list, pull, push
- **Signing and identity:** GPG commit signing, author and Git identity

### Files
- Upload files and folders (matching names are overwritten), create files, browse folders
- Built-in editor
- View Markdown as source or rendered
- Android has its own file picker for shared storage; desktop uses the system dialogs

### Hosting services
- **GitHub:** issues and comments, pull requests, Actions (run with inputs, cancel, re-run, logs), releases and assets, wiki, profiles
- **GitLab:** accounts, project and group browsing, cloning
- **Gerrit:** accounts, project browsing, cloning

### App
- Searchable colour themes by category, dark and light
- Themes & layout popup
- Credentials management
- Application log (from Settings) and update check

## Layouts

| Layout | Navigation | Available on |
|---|---|---|
| Rust | Menu bar and sidebar | 8″ and larger |
| Chromebook | Browser-style tabs, Home and ☰ menu | All sizes |
| Material | Material 3 Expressive floating bar with backdrop blur | 7″ and smaller |
| Material Classic (A11) | Android 11-style fixed bottom bar | 7″ and smaller |

Until you choose a layout, Android picks one by screen diagonal: Material up to 7″, Chromebook above 7″ and under 12″, Rust at 12″ and above. Desktop starts in Rust.

In Rust layout, repository screens offer the same features and buttons as Chromebook layout.

## Limitations

- Android builds are arm64 only and are sideloaded (not distributed for Google Play).
- The APKs use a signing key stored in this repository, so a signature does not prove who built an APK. Install only from a source you trust.
- Some file features on Android need the **All files access** permission.
- Screen size is estimated from display density, so some devices may get a different default layout.
- Git LFS depends on a `git-lfs` binary and may not work on every device, particularly on Android.
- GitHub has the fullest integration. Issues, Actions, releases and wiki tools are built around GitHub.
- GitHub features need a network connection and a token with suitable permissions, and are subject to API rate limits.
- Desktop window size, not monitor size, decides which layouts are offered.

## Build

```bash
cargo run -p quickgit-desktop      # desktop app
cargo run -p quickgit-android      # phone UI preview in a desktop window
cargo test -p quickgit-core        # core tests
```

## Release

Push a `v*` tag, or run **Release Desktop** / **Release Android** from Actions. Leading zeros are removed from the Cargo version (`10.00.00` becomes `10.0.0`).

## License

MIT