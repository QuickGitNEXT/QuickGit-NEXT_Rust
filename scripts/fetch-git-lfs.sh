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

# Convert a path to a Windows path when running under Git Bash / MSYS.
to_win_path() {
  local p="$1"
  if command -v cygpath >/dev/null 2>&1; then
    cygpath -w "$p"
  else
    # Best-effort for non-MSYS environments
    echo "$p"
  fi
}

# Extract a .zip into dest. Avoid depending on `unzip` (missing on windows-latest bash)
# and avoid feeding MSYS /tmp paths into PowerShell.
extract_zip() {
  local zip="$1"
  local dest="$2"

  # 1) bsdtar / Windows tar — handles zip and understands MSYS paths
  if command -v tar >/dev/null 2>&1; then
    if tar -xf "$zip" -C "$dest"; then
      return 0
    fi
    echo "tar extract failed, trying other tools..." >&2
  fi

  # 2) Python (always present on GitHub-hosted runners)
  local py=""
  if command -v python3 >/dev/null 2>&1; then
    py="$(command -v python3)"
  elif command -v python >/dev/null 2>&1; then
    py="$(command -v python)"
  fi
  if [[ -n "$py" ]]; then
    if "$py" -c "import zipfile; zipfile.ZipFile(r'''${zip}''').extractall(r'''${dest}''')"; then
      return 0
    fi
    echo "python zip extract failed, trying other tools..." >&2
  fi

  # 3) PowerShell Expand-Archive with Windows paths (cygpath)
  if command -v powershell.exe >/dev/null 2>&1; then
    local win_zip win_dest
    win_zip="$(to_win_path "$zip")"
    win_dest="$(to_win_path "$dest")"
    echo "Trying PowerShell Expand-Archive with $win_zip -> $win_dest"
    if powershell.exe -NoProfile -Command \
      "Expand-Archive -LiteralPath '$win_zip' -DestinationPath '$win_dest' -Force"; then
      return 0
    fi
  fi

  # 4) unzip if available
  if command -v unzip >/dev/null 2>&1; then
    unzip -q "$zip" -d "$dest"
    return 0
  fi

  echo "Failed to extract $zip — no working zip tool (tar/python/powershell/unzip)" >&2
  exit 1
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
    # Prefer a path under the workspace so Windows tools can open it (not /tmp)
    TMP="$ROOT/packaging/vendor/.git-lfs-tmp-$$"
    rm -rf "$TMP"
    mkdir -p "$TMP"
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
