# QuickGitRust

Native **Rust rewrite** of the QuickGit desktop client. Separate from the Kotlin
Multiplatform app; builds in its **own GitHub Actions workflow**.

## Features (v0.2 library + CLI)

- Open / init repositories (libgit2)
- Status with upstream ahead/behind
- Stage paths / stage all / commit
- Branches (list, create, checkout, remotes)
- Log, diff, tags, stash
- Remotes + fetch
- Clone
- Preferences (recent repos, UI mode, dark)

See [docs/FEATURES.md](docs/FEATURES.md) for the map against QuickGit-NEXT.

## Build

```bash
cargo build --release
cargo test
./target/release/quickgit-rust about
./target/release/quickgit-rust status .
```

## CI

Workflow: `.github/workflows/rust.yml` (job name **QuickGitRust**).

Runs on Ubuntu, Windows, and macOS: `fmt`, `clippy`, `test`, `build --release`,
uploads binaries as artifacts.

When this tree lives inside the QuickGit-NEXT monorepo, keep the workflow under
`QuickGitRust/.github/workflows/rust.yml` **or** copy it to the monorepo root as
`.github/workflows/quickgit-rust.yml` with `working-directory: QuickGitRust`.

## Layout

```
src/
  lib.rs           public API
  main.rs          CLI (clap)
  git/             libgit2 wrappers
  features/        Status, Branch, Commit, Clone, …
  prefs.rs
  ui/              placeholders for future GUI
```

## License

MIT

Co-authored with Grok AI.

## Packages (.deb / .rpm / .AppImage / .msi)

GitHub Actions workflow **Package** (`.github/workflows/package.yml`) builds:

| Format | Runner | Tool |
|--------|--------|------|
| `.deb` | Ubuntu | `cargo-deb` |
| `.rpm` | Ubuntu + rpm | `cargo-generate-rpm` |
| `.AppImage` | Ubuntu | `scripts/build-appimage.sh` + appimagetool |
| `.msi` | Windows | `cargo-wix` |

See **Release packages** below for publishing.

Local (Linux):

```bash
cargo install cargo-deb cargo-generate-rpm
cargo deb
cargo build --release && cargo generate-rpm
./scripts/build-appimage.sh
```

Local (Windows): install [WiX Toolset](https://wixtoolset.org/), then `cargo install cargo-wix && cargo wix`.

## Release packages

Workflow: **Package and Release** (`.github/workflows/package.yml`).

**Automatic:** push a tag `v0.2.0` (must match `Cargo.toml` version preferred):

```bash
git tag v0.2.0
git push origin v0.2.0
```

CI builds `.deb`, `.rpm`, `.AppImage`, and `.msi`, then publishes a GitHub Release
with those files attached.

**Manual:** Actions → *Package and Release* → *Run workflow* (release enabled by default).

Artifacts are also available on the workflow run page if you only need downloads.
