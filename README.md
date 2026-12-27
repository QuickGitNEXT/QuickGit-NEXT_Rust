# QuickGitRust

Native **graphical** Git client written in Rust — rewrite track of QuickGit / QuickGit-NEXT.

## Features (v0.3 GUI)

| Area | GUI | CLI |
|------|-----|-----|
| Open / recent repos / multi-tab | Yes | Yes |
| Status + stage / unstage + commit | Yes | Yes |
| Branches create / checkout | Yes | Yes |
| Log / history | Yes | Yes |
| **Click commit → view code changes & diff** | Yes | — |
| **Revert commit from History** | Yes | — |
| **Cherry-pick commit from History** | Yes | — |
| Diff (workdir + per-commit) | Yes | Yes |
| Remotes + fetch / pull / push | Yes | Yes |
| **Add remote (fork) + pull from fork** | Yes | — |
| Tags | Yes | Yes |
| Stash list / push | Yes | Yes |
| Clone / init | Yes | Yes |
| In-repo file manager + editor | Yes | — |
| Wiki pages (local wiki clone) | Yes | — |
| Dark / light + layout prefs | Yes | Yes |
| Switchable Rust Mode / Chromebook Mode layouts | Yes | — |
| Git identity (name / email) | Yes | — |
| GitHub login (PAT) | Yes | — |
| Browse personal / org repos + clone | Yes | — |
| GitHub profile (repos / followers) | Yes | — |
| Hosted Issues (list / create / comment / close) | Yes | — |
| Hosted Pull Requests (list / create) | Yes | — |
| Hosted Actions (list / dispatch / live watch) | Yes | — |
| **Cancel workflow run** | Yes | — |
| **Restart workflow run (full / failed jobs)** | Yes | — |
| Hosted Releases (list / create / download) | Yes | — |
| Git LFS (track / pull / push / install) | Yes | — |
| App activity log (exportable) | Yes | — |
| Themes / NamedPalettes | Planned | — |
| Chromebook-style browser shell (egui port) | Yes | — |

## UI modes

The GUI includes two layouts, switchable immediately from **Settings → Layout**:

- **Rust Mode** keeps the original left navigation sidebar and repository tab strip.
- **Chromebook Mode** uses a browser-style title bar with repository tabs, a Home control, and a menu for app destinations or repository sections.

The selected layout is saved in the `chromebook_mode` field in the QuickGitRust `prefs.json` file. Existing preference files without this field continue to use Rust Mode. Both layouts share the same panels and Git operations.

## Run

```bash
cargo run --release          # opens the GUI
cargo run --release -- about # CLI still available
cargo run --release -- status .
```

Desktop entry launches the **GUI** (`Terminal=false`).

## Build / package

See `.github/workflows/rust.yml` and `package.yml` for CI (`.deb`, `.rpm`, `.AppImage`, `.msi`).

## License

MIT

## Manual version + release tag

**Package and Release** workflow:

1. Actions → *Package and Release* → *Run workflow*
2. Set **version** (e.g. `0.3.1` or `v0.3.1`)
3. Leave **release** checked

CI will:
- Write that version into `Cargo.toml` (and WiX) for the build
- Build `.deb` / `.rpm` / `.AppImage` / `.msi`
- Publish a GitHub Release whose **tag is the version** (`v0.3.1`)

Pushing an existing tag `v0.3.1` also builds and releases under that same tag.
