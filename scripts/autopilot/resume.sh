#!/usr/bin/env bash
# Find this worktree's autopilot ledger and the state of every PR it records.
#
# Prints the ledger, its Phase and Next step, then one line per recorded PR with GitHub's state.
# GitHub wins over the ledger: a PR the ledger calls merged that GitHub reports OPEN is a step to redo.
#
# Exit: 0 one unfinished ledger · 2 none · 3 several (each printed; ask the user) ·
#       4 a ledger that reads done while the run's last PR (which sets done) never merged: prints
#         its open PR or `none` (merge the PR, or dispatch a unit to open it, then hand off).
set -uo pipefail

b="$(git branch --show-current)"
. "$(dirname "$0")/ledger-of.sh"
ledgers() { ledgers_of .; }

report() {
  local f="$1"
  echo "LEDGER $f"
  echo "PHASE $(phase_of "$f")"
  echo "NEXT $(next_step_of "$f")"
  ledger_note "$f" escalation | sed 's/^/ESCALATION /' | sed -n 1,5p
  ledger_note "$f" handover | sed 's/^/HANDOVER /' | sed -n 1,5p
  local pr state sha last="" last_state=""
  for pr in $(ledger_prs "$f"); do
    state="$(pr_state_of "$pr")"
    echo "PR #$pr $state"
    last="$pr"; last_state="$state"
  done
  # #2601: a wait-merge.sh killed by a daemon restart leaves nothing to wake the unit, so the
  # latest PR may have merged while it idled. Say so: no second wait, record the SHA and go on.
  if [ -n "$last" ] && [ "$last_state" = MERGED ]; then
    sha="$(gh pr view "$last" --json mergeCommit -q .mergeCommit.oid 2>/dev/null)"
    echo "MERGED-WHILE-AWAY #$last ${sha:-UNKNOWN} (the latest PR is already merged: do not wait again, record the SHA in the ledger if missing and continue)"
  fi
}

open=()  # bash 3.2 (macOS) has no mapfile
while read -r f; do [ -n "$f" ] && [ "$(phase_of "$f")" != done ] && open+=("$f"); done < <(ledgers)
case "${#open[@]}" in
  1) report "${open[0]}"; exit 0 ;;
  0) ;;
  *) for f in "${open[@]}"; do report "$f"; echo; done; exit 3 ;;
esac

git fetch -q origin
. "$(dirname "$0")/unmerged-of.sh"
# A failed check counts as unmerged (the message is on stderr): never hide a pending final PR.
if n="$(unmerged_count)"; [ "${n:-1}" -gt 0 ]; then
  done_ledger="$(ledgers | grep -v '^specs/quick/' | sed -n 1p)"  # a quick run commits no ledger
  if [ -n "$done_ledger" ]; then
    pr="$(final_pr_open "$b")"
    echo "FINAL-PR-PENDING $done_ledger ${pr:-none}"
    exit 4
  fi
fi

found="$(ledger_on_main "$b")"
if [ -n "$found" ]; then
  echo "LEDGER-ON-MAIN $found: run scripts/autopilot/branch-start.sh, then resume.sh again"
  exit 0
fi
echo "NONE: no autopilot run to resume in this worktree"
exit 2
