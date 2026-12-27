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
    unzip -q "$TMP/$ARCHIVE" -d "$TMP"
    BIN="$(find "$TMP" -type f -name 'git-lfs.exe' | head -1)"
    if [[ -z "$BIN" ]]; then
      echo "git-lfs.exe not found in archive" >&2
      exit 1
    fi
    install -m755 "$BIN" "$OUT_DIR/git-lfs.exe"
    echo "Installed $OUT_DIR/git-lfs.exe"
    ;;
  *)
    echo "Usage: $0 [linux|windows]" >&2
    exit 1
    ;;
esac
