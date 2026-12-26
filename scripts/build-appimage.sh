#!/usr/bin/env bash
# Build a QuickGitRust AppImage from a release binary (Linux x86_64).
set -euo pipefail

ROOT="$(cd "$(dirname "$0")/.." && pwd)"
VERSION="${VERSION:-$(grep -m1 '^version' "$ROOT/Cargo.toml" | sed 's/.*"\(.*\)"/\1/')}"
ARCH="${ARCH:-x86_64}"
APP="QuickGitRust"
OUT_DIR="${OUT_DIR:-$ROOT/dist}"
BIN="${BIN:-$ROOT/target/release/quickgit-rust}"

mkdir -p "$OUT_DIR"
WORKDIR="$(mktemp -d)"
trap 'rm -rf "$WORKDIR"' EXIT

APPDIR="$WORKDIR/${APP}.AppDir"
mkdir -p "$APPDIR/usr/bin" "$APPDIR/usr/share/applications" "$APPDIR/usr/share/icons/hicolor/256x256/apps"

install -m755 "$BIN" "$APPDIR/usr/bin/quickgit-rust"
cp "$ROOT/packaging/quickgit-rust.desktop" "$APPDIR/usr/share/applications/"
cp "$ROOT/packaging/quickgit-rust.desktop" "$APPDIR/"

# Minimal placeholder icon (1x1 PNG) if none provided
if [[ -f "$ROOT/packaging/icon.png" ]]; then
  cp "$ROOT/packaging/icon.png" "$APPDIR/usr/share/icons/hicolor/256x256/apps/quickgit-rust.png"
  cp "$ROOT/packaging/icon.png" "$APPDIR/quickgit-rust.png"
else
  # tiny valid PNG
  printf '\x89PNG\r\n\x1a\n\x00\x00\x00\rIHDR\x00\x00\x00\x01\x00\x00\x00\x01\x08\x02\x00\x00\x00\x90wS\xde\x00\x00\x00\x0cIDATx\x9cc\xf8\x0f\x00\x00\x01\x01\x00\x05\x18\xd8N\x00\x00\x00\x00IEND\xaeB`\x82' \
    > "$APPDIR/quickgit-rust.png"
  cp "$APPDIR/quickgit-rust.png" "$APPDIR/usr/share/icons/hicolor/256x256/apps/quickgit-rust.png"
fi

cat > "$APPDIR/AppRun" << 'APPRUN'
#!/bin/sh
HERE="$(dirname "$(readlink -f "$0")")"
exec "$HERE/usr/bin/quickgit-rust" "$@"
APPRUN
chmod +x "$APPDIR/AppRun"

# Download appimagetool if needed
TOOL="$WORKDIR/appimagetool"
if [[ ! -x /usr/local/bin/appimagetool ]]; then
  curl -fsSL -o "$TOOL" \
    "https://github.com/AppImage/appimagetool/releases/download/continuous/appimagetool-${ARCH}.AppImage"
  chmod +x "$TOOL"
  APPIMAGETOOL="$TOOL"
else
  APPIMAGETOOL=appimagetool
fi

export ARCH
# Extract runtime if FUSE unavailable on runner
if ! "$APPIMAGETOOL" --appimage-extract-and-run "$APPDIR" \
    "$OUT_DIR/${APP}-${VERSION}-${ARCH}.AppImage" 2>/dev/null; then
  "$APPIMAGETOOL" "$APPDIR" "$OUT_DIR/${APP}-${VERSION}-${ARCH}.AppImage"
fi

echo "Built $OUT_DIR/${APP}-${VERSION}-${ARCH}.AppImage"
