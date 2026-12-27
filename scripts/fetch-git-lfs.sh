#!/usr/bin/env bash
# Download a portable git-lfs binary into packaging/vendor/git-lfs/ for bundling.
# Usage: ./scripts/fetch-git-lfs.sh [windows|linux]
set -euo pipefail

ROOT="$(cd "$(dirname "$0")/.." && pwd)"
# Pin for reproducible packages; bump intentionally.
GIT_LFS_VERSION="${GIT_LFS_VERSION:-3.6.1}"
TARGET="${1:-linux}"
OUT_DIR="$ROOT/packaging/vendor/git-lfs"
mkdir -p "$OUT_DIR"

extract_zip() {
  local zip="$1"
  local dest="$2"
  # Prefer tools available on GitHub-hosted runners (no unzip on windows-latest bash).
  if command -v tar >/dev/null 2>&1 && tar -tf "$zip" >/dev/null 2>&1; then
    tar -xf "$zip" -C "$dest"
  elif command -v powershell.exe >/dev/null 2>&1; then
    powershell.exe -NoProfile -Command \
      "Expand-Archive -LiteralPath '$zip' -DestinationPath '$dest' -Force"
  elif command -v unzip >/dev/null 2>&1; then
    unzip -q "$zip" -d "$dest"
  else
    echo "No zip extractor found (need tar, powershell, or unzip)" >&2
    exit 1
  fi
}

case "$TARGET" in
  linux|Linux)
    ARCHIVE="git-lfs-linux-amd64-v${GIT_LFS_VERSION}.tar.gz"
    URL="https://github.com/git-lfs/git-lfs/releases/download/v${GIT_LFS_VERSION}/${ARCHIVE}"
    TMP="$(mktemp -d)"
    trap 'rm -rf "$TMP"' EXIT
    echo "Downloading $URL"
    curl -fsSL -o "$TMP/$ARCHIVE" "$URL"
    tar -xzf "$TMP/$ARCHIVE" -C "$TMP"
    # tarball contains git-lfs-${VERSION}/git-lfs
    BIN="$(find "$TMP" -type f -name git-lfs | head -1)"
    if [[ -z "$BIN" ]]; then
      echo "git-lfs binary not found in archive" >&2
      exit 1
    fi
    install -m755 "$BIN" "$OUT_DIR/git-lfs"
    echo "Installed $OUT_DIR/git-lfs"
    "$OUT_DIR/git-lfs" version || true
    ;;
  windows|Windows)
    ARCHIVE="git-lfs-windows-amd64-v${GIT_LFS_VERSION}.zip"
    URL="https://github.com/git-lfs/git-lfs/releases/download/v${GIT_LFS_VERSION}/${ARCHIVE}"
    TMP="$(mktemp -d)"
    trap 'rm -rf "$TMP"' EXIT
    echo "Downloading $URL"
    curl -fsSL -o "$TMP/$ARCHIVE" "$URL"
    extract_zip "$TMP/$ARCHIVE" "$TMP"
    BIN="$(find "$TMP" -type f -name 'git-lfs.exe' | head -1)"
    if [[ -z "$BIN" ]]; then
      echo "git-lfs.exe not found in archive" >&2
      find "$TMP" -type f | head -50 >&2
      exit 1
    fi
    # `install` may not exist the same way; cp is enough for Windows packaging.
    if command -v install >/dev/null 2>&1; then
      install -m755 "$BIN" "$OUT_DIR/git-lfs.exe"
    else
      cp -f "$BIN" "$OUT_DIR/git-lfs.exe"
      chmod +x "$OUT_DIR/git-lfs.exe" 2>/dev/null || true
    fi
    echo "Installed $OUT_DIR/git-lfs.exe"
    ls -la "$OUT_DIR"
    ;;
  *)
    echo "Usage: $0 [linux|windows]" >&2
    exit 1
    ;;
esac
