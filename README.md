# QuickGitNext (Rust monorepo)

One repository for the **Rust** desktop and Android clients, sharing a common core.

```
QuickGit-NEXT_Rust/
├── crates/
│   ├── quickgit-core/       # Git, GitHub, prefs, theme (shared)
│   ├── quickgit-desktop/    # egui desktop app → binary `quickgitnext`
│   └── quickgit-android/    # mobile UI + APK packaging
├── .github/workflows/
│   ├── ci.yml               # fmt, clippy, test, build all crates
│   ├── release-desktop.yml  # Linux / Windows / macOS on tag v*
│   └── release-android.yml  # Android APK on tag v*
└── README.md
```

## Crates

| Crate | Role |
|-------|------|
| **quickgit-core** | libgit2 services, GitHub API, prefs, shared themes |
| **quickgit-desktop** | Full desktop GUI (status, history, branches, remotes, Chromebook shell, …) |
| **quickgit-android** | Phone bottom-nav shell (Repos · Status · History · Branches · More) |

## Develop

```bash
# Desktop app
cargo run -p quickgit-desktop

# Mobile UI preview (desktop window, phone-sized)
cargo run -p quickgit-android

# Core tests only
cargo test -p quickgit-core
```

## Release

1. Tag a version: `git tag v3.0.0 && git push origin v3.0.0`
2. **Release Desktop** builds Linux, Windows, and macOS (Intel + Apple Silicon) archives and attaches them to the GitHub Release.
3. **Release Android** builds the mobile crate and attempts an aarch64 APK via `cargo-apk` + NDK.

Manual runs: Actions → *Release Desktop* / *Release Android* → Run workflow.

## Relation to other repos

- **Kotlin Android** remains a separate product UI (Compose). This Android crate is the native Rust mobile path.
- Desktop Kotlin/Compose lives elsewhere; this desktop crate is the **Rust egui** rewrite.

## License

MIT
