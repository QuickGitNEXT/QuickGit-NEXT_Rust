#!/usr/bin/env bash
# Run a command, tee full output into ci-logs/<name>.log, and exit with the
# command's status. Used so failure artifacts always have something to download.
set -uo pipefail
NAME="${1:?usage: ci-run.sh <log-name> <command...>}"
shift
mkdir -p ci-logs
LOG="ci-logs/${NAME}.log"
{
  echo "=== ${NAME} ==="
  echo "cwd: $(pwd)"
  echo "cmd: $*"
  echo "started: $(date -u +%Y-%m-%dT%H:%M:%SZ)"
  echo
} >"$LOG"
set -o pipefail
# shellcheck disable=SC2068
$@ 2>&1 | tee -a "$LOG"
status=${PIPESTATUS[0]}
{
  echo
  echo "finished: $(date -u +%Y-%m-%dT%H:%M:%SZ)"
  echo "exit: ${status}"
} >>"$LOG"
exit "$status"
