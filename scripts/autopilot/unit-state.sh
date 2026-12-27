#!/usr/bin/env bash
# A unit's durable state record and beat under its worktree's .autopilot/ (never /tmp), so they
# survive a killed writer and a deleted $TMPDIR (#2720, epic #2674).
#
#   unit-state.sh write [<ledger>]   .autopilot/unit-state.json: branch, head, task, pr (null when none),
#                                    ledger, written, gh_auth (schema unit-state). The ledger defaults to
#                                    the one naming the branch. checkpoint.sh calls it.
#   unit-state.sh beat               .autopilot/beat = epoch seconds now; nothing is written when no
#                                    record exists. No network call. A background wait loop calls it.
#   unit-state.sh show               the record, the beat's age and every watcher-<pr>.json
# Run in the worktree. The PostToolUse hook (context-hook.py) writes the same beat on each tool call.
set -uo pipefail
here="$(cd "$(dirname "$0")" && pwd)"
. "$here/ledger-of.sh"
top="$(git rev-parse --show-toplevel 2>/dev/null)" || { echo "unit-state: not in a git worktree" >&2; exit 2; }
dir="$top/.autopilot"
record="$dir/unit-state.json"

# Atomic: a temp file in the same directory, then rename, so a killed writer leaves the old content.
put() { mkdir -p "$dir" && local t; t="$(mktemp "$dir/.$1.XXXXXX")" && cat >"$t" && mv -f "$t" "$dir/$1"; }

cmd_write() {
  local ledger="${1:-}" branch head task pr rel auth
  [ -n "$ledger" ] || ledger="$(ledger_of "$top")"
  [ -n "$ledger" ] && [ -f "$ledger" ] || { echo "unit-state: no ledger names this branch" >&2; return 2; }
  branch="$(git -C "$top" branch --show-current)"
  head="$(git -C "$top" rev-parse HEAD)"
  local json; json="$(ledger_json "$ledger")"
  task="$(jq -r '([.tasks[]? | select(.state != "merged" and .state != "done") | .id][0]) // .phase // "none"' <<<"$json")"
  pr="$(jq -r '([.prs[]? | select(.state != "merged" and .state != "done") | .pr] | last) // "null"' <<<"$json")"
  rel="$(realpath --relative-to="$top" "$ledger")"
  if gh auth status >/dev/null 2>&1; then auth=ok
  elif command -v gh >/dev/null 2>&1; then auth=failed
  else auth=unknown; fi
  jq -n --arg branch "$branch" --arg head "$head" --arg task "$task" --argjson pr "$pr" --arg ledger "$rel" \
    --arg written "$(date -u +%Y-%m-%dT%H:%M:%SZ)" --arg gh_auth "$auth" \
    '{branch: $branch, head: $head, task: $task, pr: $pr, ledger: $ledger, written: $written, gh_auth: $gh_auth}' \
    | put unit-state.json
}

cmd_beat() {
  [ -f "$record" ] || return 0
  date +%s | put beat
}

cmd_show() {
  [ -f "$record" ] || { echo "RECORD none"; return 0; }
  echo "RECORD $(jq -c . "$record" 2>/dev/null || echo unreadable)"
  if [ -f "$dir/beat" ]; then
    local b; b="$(cat "$dir/beat")"
    echo "BEAT $b ($(( $(date +%s) - b ))s ago)"
  else
    echo "BEAT none"
  fi
  local w
  for w in "$dir"/watcher-*.json; do
    [ -f "$w" ] || continue
    echo "WATCHER $(basename "$w") $(jq -c . "$w" 2>/dev/null || echo unreadable)"
  done
  return 0
}

case "${1:-}" in
  write) shift; cmd_write "$@" ;;
  beat) cmd_beat ;;
  show) cmd_show ;;
  *) echo "usage: unit-state.sh write [<ledger>] | beat | show" >&2; exit 2 ;;
esac
