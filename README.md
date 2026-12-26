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
