# Windows MSI

CI builds the MSI with [cargo-wix](https://github.com/volks73/cargo-wix) on `windows-latest`.

Locally (Windows + WiX Toolset v3):

```bat
cargo install cargo-wix
cargo wix init
cargo build --release
cargo wix --nocapture
```

The product name is **QuickGitRust**. Output lands under `target/wix/`.
