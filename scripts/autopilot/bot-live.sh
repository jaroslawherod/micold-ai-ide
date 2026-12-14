#!/usr/bin/env bash
# The live state bot-status.sh takes via --live (#2552), built from the bot ledger, the
# `list_sessions` result and `gh`, so the bot does not write it by hand each tick.
#   bot-live.sh --ledger .orchestrator/<bot>.yml [--sessions <list_sessions.json>] [--gate PASS|FAIL]
# Prints JSON: time, gate, memory_gib, uptime and per unit {activity, checks}. Activity is the unit's
# session `activity` in --sessions (a JSON array or {"sessions": [...]} of rows with `id`), else n/a.
# Checks come from `gh pr view <pr> --json statusCheckRollup`: "pass 3, pending 1, failed none".
# The gate is --gate, else the first word of `supervisor.sh gate --running 0` (resources only; the
# cap is the status form's own queue reason). `gh` gets the repo from --repo, $GH_REPO or `gh repo view`;
# a PR with no resolvable repo is exit 2. Legacy commit statuses (`.state`) count: FAILURE/ERROR red,
# PENDING/EXPECTED running. Exit 2: usage or unreadable input.
set -uo pipefail
here="$(dirname "$0")"
ledger=""; sessions=""; gate=""; repo="${GH_REPO:-}"
while [ $# -gt 0 ]; do
  case "$1" in
    --ledger|--sessions|--gate|--repo) [ $# -ge 2 ] || { echo "$1 needs a value" >&2; exit 2; } ;;
  esac
  case "$1" in
    --ledger) ledger="$2"; shift 2 ;; --sessions) sessions="$2"; shift 2 ;; --gate) gate="$2"; shift 2 ;; --repo) repo="$2"; shift 2 ;;
    *) echo "usage: bot-live.sh --ledger <bot.yml> [--sessions <file>] [--gate PASS|FAIL] [--repo <owner/name>]" >&2; exit 2 ;;
  esac
done
[ -n "$ledger" ] || { echo "usage: bot-live.sh --ledger <bot.yml> [--sessions <file>] [--gate PASS|FAIL] [--repo <owner/name>]" >&2; exit 2; }
sess='[]'
[ -z "$sessions" ] || sess="$(jq -c 'if type == "object" then .sessions else . end' "$sessions")" || exit 2
# one "<unit> <session|-> <pr|->" line per ledger unit
rows="$(python3 -B -c '
import sys; sys.path.insert(0, sys.argv[1])
import schema
for u in schema.parse(open(sys.argv[2]).read()).get("units", []):
    if u["state"] != "queued": print(u["unit"], u.get("session") or "-", u.get("pr") or "-")
' "$here" "$ledger")" || exit 2
if [ -z "$gate" ]; then
  gate="$("$here/supervisor.sh" gate --cap 1 --running 0 2>/dev/null | awk '{print $1; exit}')"
  [ -n "$gate" ] || gate="n/a"
fi
units='{}'
while read -r unit sid pr; do
  [ -n "$unit" ] || continue
  act="$(jq -r --arg s "$sid" '[.[] | select(.id == $s) | .activity][0] // "n/a"' <<<"$sess")"
  checks=none
  if [ "$pr" != - ]; then
    if [ -z "$repo" ]; then
      repo="$(gh repo view --json nameWithOwner -q .nameWithOwner 2>/dev/null)"
      [ -n "$repo" ] || { echo "bot-live.sh: no repo: pass --repo <owner/name> or set GH_REPO" >&2; exit 2; }
    fi
    checks="$(gh pr view "$pr" --repo "$repo" --json statusCheckRollup 2>/dev/null | jq -r '
      (.statusCheckRollup // []) as $c
      | ([$c[] | select((.conclusion // "") | IN("FAILURE","TIMED_OUT","CANCELLED","STARTUP_FAILURE"))
              | (.name // .context // "check")]) as $red0
      | ([$c[] | select((.state // "") | IN("FAILURE","ERROR")) | (.context // .name // "check")]) as $red1
      | ($red0 + $red1) as $red
      | ([$c[] | select(((.status // "COMPLETED") != "COMPLETED") or ((.state // "") | IN("PENDING","EXPECTED")))]) as $run
      | "pass \(($c | length) - ($red | length) - ($run | length)), pending \($run | length), failed \(if $red == [] then "none" else $red | join("/") end)"')" \
      || checks="n/a"
    [ -n "$checks" ] || checks="n/a"
  fi
  units="$(jq -c --arg u "$unit" --arg a "$act" --arg c "$checks" '.[$u] = {activity: $a, checks: $c}' <<<"$units")"
done <<<"$rows"
mem="n/a"; up="n/a"
[ -r /proc/meminfo ] && mem="$(awk '/^AnonPages:/ {printf "%.1f", $2 / 1048576}' /proc/meminfo)"
[ -r /proc/uptime ] && up="$(awk '{s = int($1); printf "%dd %dh", s / 86400, (s % 86400) / 3600}' /proc/uptime)"
jq -n --arg t "$(date -u +%Y-%m-%dT%H:%M:%SZ)" --arg g "$gate" --arg m "$mem" --arg up "$up" --argjson u "$units" \
  '{time: $t, gate: $g, memory_gib: $m, uptime: $up, units: $u}'
