#!/usr/bin/env bash
# Lists which finished runs' worktrees are safe to remove. It removes nothing: removal stays the
# user's click.
#
# Usage: safe-to-remove.sh <worktree-dir>... [--live <path>]... [--no-live-sessions]
# One line per worktree: `SAFE <path>` or `KEEP <path> <reason>`. A worktree is SAFE when verify-run.sh
# says VERIFIED (merged, clean, nothing unpushed, issue closed) and no session is live in it.
# --live <path>: a worktree a live session works in (repeatable). --no-live-sessions: the caller
# checked and none is live. Neither: every worktree is KEEP `no session list given`.
# Exit: 0 · 2 usage.
# Env: AUTOPILOT_VERIFY_RUN replaces verify-run.sh.
set -uo pipefail

here="$(cd "$(dirname "$0")" && pwd)"
dirs=() live=() nolive=no
usage() { echo "safe-to-remove.sh: $1" >&2; exit 2; }
while [ $# -gt 0 ]; do
  case "$1" in
    -h|--help) sed -n '2,10p' "$0" | sed 's/^# \{0,1\}//'; exit 0 ;;
    --no-live-sessions) nolive=yes; shift ;;
    --live) [ $# -ge 2 ] || usage "$1 needs a value"; live+=("$2"); shift 2 ;;
    -*) usage "unknown option $1" ;;
    *) dirs+=("$1"); shift ;;
  esac
done
abs() { (cd "$1" 2>/dev/null && pwd -P) || printf '%s' "$1"; }
is_live() {
  local a p; a="$(abs "$1")"
  for p in ${live[@]+"${live[@]}"}; do [ "$(abs "$p")" = "$a" ] && return 0; done
  return 1
}

for dir in ${dirs[@]+"${dirs[@]}"}; do
  if ! git -C "$dir" rev-parse --show-toplevel >/dev/null 2>&1; then echo "KEEP $dir not a git worktree"; continue; fi
  vout="$("${AUTOPILOT_VERIFY_RUN:-$here/verify-run.sh}" "$dir" 2>/dev/null)"; rc=$?
  case "$rc" in
    0) ;;
    1) echo "KEEP $dir not verified: $(sed -n 's/^- //p' <<<"$vout" | sed -n 1p)"; continue ;;
    2) echo "KEEP $dir not a git worktree"; continue ;;
    3) echo "KEEP $dir several ledgers"; continue ;;
    *) echo "KEEP $dir not verified: verify-run.sh failed (exit $rc)"; continue ;;
  esac
  if is_live "$dir"; then echo "KEEP $dir live session"; continue; fi
  if [ "$nolive" = no ] && [ "${#live[@]}" -eq 0 ]; then echo "KEEP $dir no session list given"; continue; fi
  echo "SAFE $dir"
done
exit 0
