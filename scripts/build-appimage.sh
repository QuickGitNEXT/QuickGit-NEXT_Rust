#!/usr/bin/env bash
# Build a QuickGitRust AppImage from a release binary (Linux x86_64).
set -euo pipefail

ROOT="$(cd "$(dirname "$0")/.." && pwd)"
VERSION="${VERSION:-$(grep -m1 '^version' "$ROOT/Cargo.toml" | sed 's/.*"\(.*\)"/\1/')}"
ARCH="${ARCH:-x86_64}"
APP="QuickGitRust"
OUT_DIR="${OUT_DIR:-$ROOT/dist}"
BIN="${BIN:-$ROOT/target/release/quickgit-rust}"

if [[ ! -x "$BIN" ]]; then
  echo "missing binary: $BIN (run cargo build --release first)" >&2
  exit 1
fi

mkdir -p "$OUT_DIR"
WORKDIR="$(mktemp -d)"
trap 'rm -rf "$WORKDIR"' EXIT

APPDIR="$WORKDIR/${APP}.AppDir"
mkdir -p "$APPDIR/usr/bin" "$APPDIR/usr/share/applications" "$APPDIR/usr/share/icons/hicolor/256x256/apps"

install -m755 "$BIN" "$APPDIR/usr/bin/quickgit-rust"
# Bundled git-lfs (fetched by CI via scripts/fetch-git-lfs.sh)
LFS_BIN="$ROOT/packaging/vendor/git-lfs/git-lfs"
if [[ -f "$LFS_BIN" ]]; then
  install -m755 "$LFS_BIN" "$APPDIR/usr/bin/git-lfs"
else
  echo "warning: $LFS_BIN missing — AppImage will need system git-lfs" >&2
fi
cp "$ROOT/packaging/quickgit-rust.desktop" "$APPDIR/usr/share/applications/quickgit-rust.desktop"
cp "$ROOT/packaging/quickgit-rust.desktop" "$APPDIR/quickgit-rust.desktop"

ICON_SRC="$ROOT/packaging/icons/hicolor/256x256/apps/quickgit-rust.png"
if [[ ! -f "$ICON_SRC" ]]; then
  ICON_SRC="$ROOT/packaging/icon.png"
fi
if [[ -f "$ICON_SRC" ]]; then
  cp "$ICON_SRC" "$APPDIR/usr/share/icons/hicolor/256x256/apps/quickgit-rust.png"
  cp "$ICON_SRC" "$APPDIR/quickgit-rust.png"
else
  printf '\x89PNG\r\n\x1a\n\x00\x00\x00\rIHDR\x00\x00\x00\x01\x00\x00\x00\x01\x08\x02\x00\x00\x00\x90wS\xde\x00\x00\x00\x0cIDATx\x9cc\xf8\x0f\x00\x00\x01\x01\x00\x05\x18\xd8N\x00\x00\x00\x00IEND\xaeB`\x82' \
    > "$APPDIR/quickgit-rust.png"
  cp "$APPDIR/quickgit-rust.png" "$APPDIR/usr/share/icons/hicolor/256x256/apps/quickgit-rust.png"
fi

cat > "$APPDIR/AppRun" << 'APPRUN'
#!/bin/sh
HERE="$(dirname "$(readlink -f "$0")")"
# Prefer bundled git-lfs for `git lfs` subcommands
export PATH="$HERE/usr/bin:${PATH}"
exec "$HERE/usr/bin/quickgit-rust" "$@"
APPRUN
chmod +x "$APPDIR/AppRun"

TOOL="$WORKDIR/appimagetool"
curl -fsSL -o "$TOOL" \
  "https://github.com/AppImage/appimagetool/releases/download/continuous/appimagetool-${ARCH}.AppImage"
chmod +x "$TOOL"

export ARCH
export APPIMAGE_EXTRACT_AND_RUN=1
OUT_FILE="$OUT_DIR/${APP}-${VERSION}-${ARCH}.AppImage"

# CI runners often lack FUSE; extract-and-run avoids mounting the tool AppImage.
if ! "$TOOL" --appimage-extract-and-run "$APPDIR" "$OUT_FILE"; then
  # Fallback: extract tool, run the inner binary
  cd "$WORKDIR"
  "$TOOL" --appimage-extract
  ./squashfs-root/AppRun "$APPDIR" "$OUT_FILE"
fi

chmod +x "$OUT_FILE"
echo "Built $OUT_FILE"
ls -lah "$OUT_FILE"
