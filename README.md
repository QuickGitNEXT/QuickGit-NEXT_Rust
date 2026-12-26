# QuickGitRust

Native **graphical** Git client written in Rust — rewrite track of QuickGit / QuickGit-NEXT.

## Features (v0.3 GUI)

| Area | GUI | CLI |
|------|-----|-----|
| Open / recent repos | Yes | Yes |
| Status + stage all + commit | Yes | Yes |
| Branches create / checkout | Yes | Yes |
| Log / history | Yes | Yes |
| Diff (workdir) | Yes | Yes |
| Remotes + fetch | Yes | Yes |
| Tags | Yes | Yes |
| Stash list / push | Yes | Yes |
| Clone | Yes | Yes |
| Dark / light + layout prefs | Yes | Yes |
| GitHub login (PAT) | Yes | — |
| Browse personal / org repos + clone | Yes | — |
| Hosted PR / Issues / Actions | Planned | — |
| Full theme catalogue / Chrome shell | Planned | — |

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
