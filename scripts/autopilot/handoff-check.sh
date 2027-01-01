#!/usr/bin/env bash
# The checks before the WORK COMPLETE handoff.
#
# Usage: handoff-check.sh <ledger> [--close] [--done <done-message.yml>] [extra-pr...]
# The ledger is YAML (schemas/ledger.yml). A `done` message (schemas/done.yml) is
# validated; its prs must read MERGED and its shas be on origin/main (fields, not text matching).
# Also checks the ledger's `tasks`: every task `done`, and each task has gate entries with a result or reason.
# A plan ledger (flow plan) also needs its epic open and a task for every milestone; see tasks/handoff.md.
# After OK it prints the `Tokens:` and `Wall:` lines the `done` message must carry.
# Read-only without --close, so a status poll (run-status.sh, verify-run.sh) never changes a run. --close is for
# the run's own handoff (#2724): when all is done and git does not track the ledger, it first appends the last
# phase's phase_times and tokens rows (record_phase.py).
# Prints OK, or NOT DONE and one line per thing that remains. Exit 0 or 1.
set -uo pipefail
. "$(dirname "$0")/ledger-of.sh"
. "$(dirname "$0")/unmerged-of.sh"
ledger="${1:?usage: handoff-check.sh <ledger> [--close] [--done <file>] [extra-pr...]}"; shift
left=()
donemsg=""; close=0; extra=()
while [ $# -gt 0 ]; do
  case "$1" in --close) close=1; shift ;; --done) donemsg="${2:?--done needs a file}"; shift 2 ;; *) extra+=("$1"); shift ;; esac
done
[ -f "$ledger" ] || { echo "NOT DONE"; echo "- ledger $ledger not found"; exit 1; }

dirty="$(git status --porcelain)"
[ -n "$dirty" ] && left+=("uncommitted work: $(echo "$dirty" | wc -l) path(s)")

if ! git fetch -q origin; then
  left+=("git fetch origin failed")
elif ! n="$(unmerged_count 2>&1)"; then
  left+=("${n:-unmerged check failed}")
elif [ "$n" -gt 0 ]; then
  left+=("$n commit(s) not on origin/main")
fi

if ! verr="$("$(dirname "${BASH_SOURCE[0]}")/schema.sh" json "$ledger" 2>&1 >/dev/null)"; then
  left+=("ledger is not readable YAML: $(printf '%s' "$verr" | sed -n 1p)")
fi
while IFS= read -r msg; do [ -n "$msg" ] && left+=("$msg"); done < <(
  ledger_json "$ledger" | jq -r '.tasks[]? | . as $t
    | (if .state != "done" then "task \(.id) is \(.state // "unset"), not done" else empty end),
      (if ((.gates // []) | length) == 0 then "task \(.id) has no gate entry" else empty end),
      ((.gates // [])[] | select((.status == "run" and ((.result // "") == "")) or (.status == "excluded" and ((.reason // "") == "")))
        | "task \($t.id): gate \"\(.gate)\" has no result or reason")')

# The plan flow (#2485): the plan is the whole job. The epic must still be open, and every
# milestone must have a task. Issue mode opens no PR, so no PR or SHA is required.
dkind=done
if [ "$(ledger_flow "$ledger")" = plan ]; then
  dkind=plan-done
  epic="$(ledger_issue "$ledger")"
  if [ -z "$epic" ]; then left+=("plan ledger names no epic issue")
  else
    es="$(gh issue view "$epic" --json state -q .state 2>/dev/null || echo UNKNOWN)"
    [ "$es" = OPEN ] || left+=("epic #$epic is $es: a plan unit leaves it open")
  fi
  nm=0
  while IFS=$'\t' read -r mid mt; do
    [ -n "$mid" ] || continue; nm=$((nm + 1))
    grep -qE 'task ([0-9]+|[A-Z][A-Z0-9]*-[0-9]+)' <<<"$mt" || left+=("milestone $mid has no task")
  done < <(ledger_milestones "$ledger")
  [ "$nm" -gt 0 ] || left+=("plan ledger lists no milestone")
fi

prs="$(ledger_prs "$ledger")"
if [ -n "$donemsg" ]; then
  if ! v="$("$(dirname "$0")/schema.sh" validate "$dkind" "$donemsg" 2>&1)"; then
    while IFS= read -r l; do left+=("done message: $l"); done <<<"$v"
  else
    while IFS=$'\t' read -r pr sha; do
      prs="$prs $pr"
      git merge-base --is-ancestor "$sha" origin/main 2>/dev/null || left+=("sha $sha of PR #$pr is not on origin/main")
    done < <("$(dirname "$0")/schema.sh" json "$donemsg" | jq -r '.prs[]? | [.pr, .sha] | @tsv')
    if [ "$dkind" = done ]; then
      while IFS= read -r k; do left+=("done message: no $k line (this check prints it without --done)"); done < <(
        "$(dirname "$0")/schema.sh" json "$donemsg" | jq -r '. as $m | ("tokens", "wall") | select(($m[.] // "") == "")')
    fi
    if [ "$dkind" = plan-done ] && [ "$("$(dirname "$0")/schema.sh" json "$donemsg" | jq -r '.epic_open')" != true ]; then
      left+=("done message: epic_open is not true")
    fi
  fi
fi
for pr in $(printf '%s\n' $prs | sort -un) ${extra[@]+"${extra[@]}"}; do
  st="$(pr_state_of "$pr")"
  [ "$st" = MERGED ] || left+=("PR #$pr is $st")
done

if [ "${#left[@]}" -eq 0 ]; then
  echo OK
  here="$(cd "$(dirname "$0")" && pwd)"
  if [ "$close" = 1 ] && ! git ls-files --error-unmatch -- "$ledger" >/dev/null 2>&1; then
    python3 -B "$here/record_phase.py" "$ledger" --close >&2
  fi
  python3 -I "$here/autopilot-tokens.py" --done-line "$ledger"
  "$here/time-report.sh" --done-line "$ledger"
  exit 0
fi
echo "NOT DONE"
printf -- '- %s\n' "${left[@]}"
exit 1
