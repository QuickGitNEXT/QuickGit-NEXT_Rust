# Windows MSI

CI builds the MSI with [cargo-wix](https://github.com/volks73/cargo-wix) on `windows-latest`.

Locally (Windows + WiX Toolset v3):

```bat
cargo install cargo-wix
cargo wix init
cargo build --release
bash scripts/fetch-git-lfs.sh windows
python scripts/bundle-git.py
cargo wix --nocapture -L -sice:ICE38 -L -sice:ICE43 -L -sice:ICE57
```

The product name is **QuickGitRust**. Output lands under `target/wix/`.

The installer is per-machine (x64), adds `quickgit-rust.exe` to the system PATH, and creates **Start Menu** and **Desktop** shortcuts (all users when elevated). ICE38/43/57 are suppressed via `cargo-wix` `-L` / `[package.metadata.wix] linker-args` because those shortcuts live under the MSI “user profile” directory tree even for `InstallScope=perMachine`.

## Bundled Git

The MSI installs [MinGit](https://github.com/git-for-windows/git/releases) into
`git\\` beside the app, with its `LICENSE.txt` (GPLv2). A system Git is preferred
when one is found. The bundled copy is not added to PATH, and is updated only by
shipping a new QuickGitRust release.

## Troubleshooting: MSI “does nothing”

1. **Accept the UAC prompt** — the installer is per-machine and needs admin rights.
2. Rebuild with the current `wix/main.wxs` (includes an InstallDir wizard, Start Menu + Desktop shortcuts).
3. If an older version is installed, uninstall it from **Settings → Apps** first, or install a higher version.
4. Run from an elevated prompt for logs:
   ```bat
   msiexec /i QuickGitRust-*.msi /l*v install.log
   ```
   Then open `install.log` for the failure reason.
5. Confirm you are on **64-bit Windows**; this MSI is `Platform=x64`.
6. After install, look for **QuickGitRust** in the Start Menu or on the Desktop. You can also run `quickgit-rust` from any terminal (PATH is updated for new sessions).
