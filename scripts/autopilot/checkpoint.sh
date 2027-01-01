#!/usr/bin/env bash
# One call for what a unit checks at every checkpoint, instead of one probe per call.
#
#   checkpoint.sh "<unit description>" [<ledger>]
#
# Prints the branch and how it stands against origin/main (no fetch), up to 10 changed files, the
# commits not on origin/main (by tree: a squash merge counts as merged), the ledger's Phase, Next step and open Handover or
# escalation, and last the CONTEXT line of context.py. With a ledger it also writes the unit's durable
# state record, .autopilot/unit-state.json (unit-state.sh write), and once the ledger's phase moved on, the
# finished phase's phase_times and tokens rows (record_phase.py; it prints RECORDED: commit the ledger). A
# failed write never fails the checkpoint.
# Exit: context.py's (0 OK, 3 OVER: hand over, 2 context unknown).
set -uo pipefail
desc="${1:?usage: checkpoint.sh \"<unit description>\" [<ledger>]}"
ledger="${2:-}"
here="$(cd "$(dirname "$0")" && pwd)"

git status -sb | sed -n 1p | sed 's/^## /BRANCH /'
changed="$(git status --porcelain)"
if [ -n "$changed" ]; then
  echo "CHANGED $(wc -l <<<"$changed" | tr -d ' ') file(s)"
  head -10 <<<"$changed" | sed 's/^/  /'
else
  echo "CHANGED none"
fi
. "$here/unmerged-of.sh"
unmerged="$(unmerged_count 2>/dev/null)" || unmerged=unknown
echo "UNMERGED $unmerged commit(s)"
git log --oneline -3 | sed 's/^/  /'

if [ -n "$ledger" ] && [ -f "$ledger" ]; then
  . "$here/ledger-of.sh"
  echo "PHASE $(phase_of "$ledger")"
  echo "NEXT $(next_step_of "$ledger")"
  ledger_note "$ledger" handover | sed -n 1,5p | sed "s/^/HANDOVER /"
  ledger_note "$ledger" escalation | sed -n 1,5p | sed "s/^/OPEN_ESCALATION /"
  "$here/unit-state.sh" write "$ledger" 2>/dev/null || true
  python3 -B "$here/record_phase.py" "$ledger" 2>&1 || true
elif [ -n "$ledger" ]; then
  echo "LEDGER missing: $ledger"
fi

"$here/context.py" "$desc"
