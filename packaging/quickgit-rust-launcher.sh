#!/bin/sh
# Desktop launcher for the CLI: show a short intro, keep the terminal open.
set -eu

BIN="quickgit-rust"
if [ -x /usr/bin/quickgit-rust ]; then
  BIN=/usr/bin/quickgit-rust
elif command -v quickgit-rust >/dev/null 2>&1; then
  BIN="$(command -v quickgit-rust)"
fi

echo "QuickGitRust — native Git CLI (not a graphical window yet)"
echo "=========================================================="
echo

if ! "$BIN" about 2>&1; then
  echo
  echo "ERROR: quickgit-rust failed to start."
  echo "Try in a terminal:  quickgit-rust about"
  echo "If you see missing libraries, install openssl/libssl."
fi

echo
echo "Examples:"
echo "  quickgit-rust status ."
echo "  quickgit-rust log . 20"
echo "  quickgit-rust --help"
echo
printf "Press Enter to close…"
# read may fail if stdin is not a tty; ignore
read -r _ || true
