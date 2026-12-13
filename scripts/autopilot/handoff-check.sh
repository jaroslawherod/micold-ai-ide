#!/usr/bin/env bash
# The three checks before the WORK COMPLETE handoff.
#
# Usage: handoff-check.sh <ledger> [extra-pr...]
# Prints OK, or NOT DONE and one line per thing that remains. Exit 0 or 1.
set -uo pipefail
. "$(dirname "$0")/ledger-of.sh"
ledger="${1:?usage: handoff-check.sh <ledger> [extra-pr...]}"; shift
left=()
[ -f "$ledger" ] || { echo "NOT DONE"; echo "- ledger $ledger not found"; exit 1; }

dirty="$(git status --porcelain)"
[ -n "$dirty" ] && left+=("uncommitted work: $(echo "$dirty" | wc -l) path(s)")

if ! git fetch -q origin; then
  left+=("git fetch origin failed")
elif ! base="$(git merge-base origin/main HEAD)"; then
  left+=("git merge-base origin/main HEAD failed")
else
  # Compare trees, not commits: `git cherry` pairs commits one to one, so a squash-merged branch
  # shows every commit as unmerged. Work is on main when the paths this branch changed match it.
  # NUL-separated (a name may need quoting), literal pathspecs (a name may look like `:(top)x`), and
  # a temp file because `$(...)` drops NULs.
  tmp="$(mktemp)"; trap 'rm -f "$tmp"' EXIT
  if ! git -c core.quotePath=false diff -z --no-renames --name-only "$base" HEAD >"$tmp"; then
    left+=("git diff $base HEAD failed")
  else
    if ! mapfile -d '' changed <"$tmp"; then
      left+=("reading the changed paths failed")
    elif [ "${#changed[@]}" -gt 0 ]; then
      if ! git --literal-pathspecs diff -z --no-renames --name-only origin/main HEAD -- "${changed[@]}" >"$tmp"; then
        left+=("git diff origin/main HEAD failed")
      elif [ -s "$tmp" ]; then
        left+=("$(git rev-list --count origin/main..HEAD) commit(s) not on origin/main")
      fi
    fi
  fi
  rm -f "$tmp"
fi

prs="$(ledger_prs "$ledger")"
for pr in $prs "$@"; do
  st="$(pr_state_of "$pr")"
  [ "$st" = MERGED ] || left+=("PR #$pr is $st")
done

if [ "${#left[@]}" -eq 0 ]; then echo OK; exit 0; fi
echo "NOT DONE"
printf -- '- %s\n' "${left[@]}"
exit 1
