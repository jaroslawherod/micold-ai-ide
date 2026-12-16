#!/usr/bin/env bash
# The checks before the WORK COMPLETE handoff.
#
# Usage: handoff-check.sh <ledger> [--done <done-message.yml>] [extra-pr...]
# The ledger is Markdown or YAML (schemas/ledger.yml). A `done` message (schemas/done.yml) is
# validated; its prs must read MERGED and its shas be on origin/main (fields, not text matching).
# Also checks the ledger's `## Tasks` table (when it has one): every task `done`, and each task has
# gate entries `<gate>: <result or reason>` in its run or excluded cells.
# A plan ledger (flow plan) also needs its epic open and a task for every milestone; see tasks/handoff.md.
# Prints OK, or NOT DONE and one line per thing that remains. Exit 0 or 1.
set -uo pipefail
. "$(dirname "$0")/ledger-of.sh"
ledger="${1:?usage: handoff-check.sh <ledger> [--done <file>] [extra-pr...]}"; shift
left=()
donemsg=""; extra=()
while [ $# -gt 0 ]; do
  case "$1" in --done) donemsg="${2:?--done needs a file}"; shift 2 ;; *) extra+=("$1"); shift ;; esac
done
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

if ledger_is_yaml "$ledger"; then
  if ! verr="$("$(dirname "${BASH_SOURCE[0]}")/schema.sh" json "$ledger" 2>&1 >/dev/null)"; then
    left+=("ledger is not readable YAML: $(printf '%s' "$verr" | head -1)")
  fi
  while IFS= read -r msg; do [ -n "$msg" ] && left+=("$msg"); done < <(
    ledger_json "$ledger" | jq -r '.tasks[]? | . as $t
      | (if .state != "done" then "task \(.id) is \(.state // "unset"), not done" else empty end),
        (if ((.gates // []) | length) == 0 then "task \(.id) has no gate entry" else empty end),
        ((.gates // [])[] | select((.status == "run" and ((.result // "") == "")) or (.status == "excluded" and ((.reason // "") == "")))
          | "task \($t.id): gate \"\(.gate)\" has no result or reason")')
else
# The ledger's Tasks table: columns Task, Assignee, Model, Executes, State, PR, Gates run, Gates excluded.
while IFS= read -r msg; do [ -n "$msg" ] && left+=("$msg"); done < <(
  sed -n '/^## Tasks/,/^## /p' "$ledger" | awk -F'|' '
    function trim(s) { gsub(/^[ \t]+|[ \t]+$/, "", s); return s }
    /^\|/ && !/^\|[-: ]*(\|[-: ]*)+$/ {
      task = trim($2); if (task == "Task") next
      state = trim($6); run = trim($8); excl = trim($9)
      if (state != "done") print "task " task " is " (state == "" ? "unset" : state) ", not done"
      if ((run == "" || run == "-") && (excl == "" || excl == "-")) { print "task " task " has no gate entry"; next }
      n = split(run ";" excl, g, ";")
      for (i = 1; i <= n; i++) {
        e = trim(g[i]); if (e == "" || e == "-") continue
        c = index(e, ":"); name = trim(substr(e, 1, c - 1)); rest = (c ? trim(substr(e, c + 1)) : "")
        if (c == 0) name = e
        if (rest == "") print "task " task ": gate \"" name "\" has no result or reason"
      }
    }')
fi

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
    if [ "$dkind" = plan-done ] && [ "$("$(dirname "$0")/schema.sh" json "$donemsg" | jq -r '.epic_open')" != true ]; then
      left+=("done message: epic_open is not true")
    fi
  fi
fi
for pr in $(printf '%s\n' $prs | sort -un) ${extra[@]+"${extra[@]}"}; do
  st="$(pr_state_of "$pr")"
  [ "$st" = MERGED ] || left+=("PR #$pr is $st")
done

if [ "${#left[@]}" -eq 0 ]; then echo OK; exit 0; fi
echo "NOT DONE"
printf -- '- %s\n' "${left[@]}"
exit 1
