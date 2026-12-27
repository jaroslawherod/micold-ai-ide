#!/usr/bin/env bash
# Drives scripts/autopilot/verify-run.sh against fixture runs: the verdict, the remaining lines, the
# exit codes and read-only behaviour. `gh` is the fixture stub (pr-<n>.json, issue-<n>.json) and
# pr-state.sh is stubbed through AUTOPILOT_PR_STATE. Spec: specs/1816-supervisor-verify-report.
set -uo pipefail
# shellcheck source=lib/autopilot-fixtures.sh
. "$(dirname "$0")/lib/autopilot-fixtures.sh"
unset AUTOPILOT_SUPERVISED
export AUTOPILOT_NOW=2000000000
cat > "$tmp/prstate.sh" <<'STUB'
#!/usr/bin/env bash
echo "PR $1 STATE OPEN DWELL 10 LIMIT 3600 OK ACTION none"
STUB
chmod +x "$tmp/prstate.sh"
export AUTOPILOT_PR_STATE="$tmp/prstate.sh"
VR="$S/verify-run.sh"

# fresh: a clean repo on branch $BR (wt) with a done ledger (issue $ISSUE (42), kind feature) naming PR 7
# (or $PRS), merged, with $DECS (agent) as the decisions' by values and $TOKENS as one unit token row's cost,
# committed and pushed to origin/wt's main line, and its closed, labelled issue.
fresh() {
  local n="${ISSUE:-42}" br="${BR:-wt}" dec
  d="$(new_repo)"; cd "$d/wt" || exit 1; export GH_FIXTURES="$d/fx"
  [ "$br" = wt ] || git switch -q -c "$br"
  mkdir -p specs/0$n-x
  {
    echo "flow: feature"; echo "issue: $n"; echo "worktree_branch: $br"; echo "phase: ${PHASE:-done}"; echo "next_step: handoff"
    if [ -n "${PRS-7}" ]; then echo "prs:"; for p in ${PRS-7}; do printf '  - pr: %s\n    purpose: x\n    state: merged\n' "$p"; done; else echo "prs: []"; fi
    echo "decisions:"; for dec in ${DECS:-agent}; do printf '  - id: D1\n    phase: spec\n    question: q\n    answer: a\n    by: %s\n    evidence: e\n' "$dec"; done
    if [ -n "${TOKENS:-}" ]; then echo "tokens:"
      printf '  - {phase: chore, kind: unit, unit: orchestrator, model_name: sonnet, effort_level: medium, executes: self, input: 1, cache_read: 1, cache_write: 1, output: 1, cost_eq: %s, wall_s: 1, tool_calls: 1, rebuilds: 0}\n' "$TOKENS"
      printf '  - {phase: chore, kind: total, unit: all, model_name: sonnet, effort_level: medium, executes: self, input: 1, cache_read: 1, cache_write: 1, output: 1, cost_eq: %s, wall_s: 1, tool_calls: 1, rebuilds: 0}\n' "$TOKENS"
    fi
    echo "handover: None."; echo "escalation: None."; echo "followups: []"
  } > specs/0$n-x/autopilot.yml
  git add -A; git commit -qm "record the run"; git push -q origin HEAD:main 2>/dev/null
  for p in ${PRS-7}; do pr_json "$d/fx" "$p" MERGED > "$d/fx/pr-$p.json"; done
  issue_json CLOSED in-progress= flow:feature > "$d/fx/issue-$n.json"
}
# issue_json <state> <label...>: a label spelled `x=` is omitted (a readable way to say "without x").
issue_json() {
  local st="$1" l ls=""; shift
  for l in "$@"; do case "$l" in *=) ;; *) ls="$ls${ls:+,}{\"name\":\"$l\"}" ;; esac; done
  printf '{"state":"%s","labels":[%s]}\n' "$st" "$ls"
}
# verdict <name> <want-exit> <regex>: the verdict text for the current worktree, run from $tmp.
verdict() { check "$1" "$2" "$3" bash -c 'cd "$2" && "$0" "$1"' "$VR" "$PWD" "$tmp"; }
# one <name> <regex>: NOT DONE with exactly this line among the remaining ones, exit 1.
notdone() { verdict "$1" 1 "^- $2\$"; }

# --- US1.1: all merged, clean, issue closed with its flow label -----------------------------------
fresh
verdict "all merged, clean, issue closed: VERIFIED" 0 '^VERIFIED$'
check "VERIFIED prints no remaining line" 0 '^VERIFIED$' bash -c '[ "$("$0" "$1" | wc -l)" = 1 ] && "$0" "$1"' "$VR" "$PWD"

# --- US1.2, US1.3: what remains in the run ----------------------------------------------------------
fresh; pr_json "$d/fx" 7 OPEN > "$d/fx/pr-7.json"
notdone "an open PR is listed" 'PR #7 is OPEN'
verdict "an open PR starts with NOT DONE" 1 '^NOT DONE$'
fresh; rm "$d/fx/pr-7.json"
notdone "a PR gh cannot see is UNKNOWN, never done" 'PR #7 is UNKNOWN'
fresh; echo x > new.txt
notdone "a dirty tree is listed" 'uncommitted work: 1 path\(s\)'
fresh; echo x > new.txt; git add -A; git commit -qm local
notdone "an unmerged commit is listed" '1 commit\(s\) not on origin/main'
PHASE=4-milestones fresh
notdone "a phase other than done is listed" 'ledger phase is 4-milestones'
PHASE=4-milestones fresh; pr_json "$d/fx" 7 OPEN > "$d/fx/pr-7.json"
notdone "an open PR is listed while the phase is open" 'PR #7 is OPEN'
fresh; git rm -q specs/042-x/autopilot.yml; git commit -qm drop; git push -q origin HEAD:main 2>/dev/null
notdone "no ledger is listed" 'no ledger'
PRS="" fresh
verdict "a done ledger with no PRs is verified on the other checks" 0 '^VERIFIED$'
PHASE=4-milestones fresh; cp specs/042-x/autopilot.yml specs/042-x/autopilot-2.yml
 git add -A; git commit -qm two; git push -q origin HEAD:main 2>/dev/null
verdict "several ledgers are exit 3 and are listed" 3 'autopilot-2\.yml'
check "not a worktree is exit 2" 2 'not a git worktree' "$VR" "$tmp"
check "an unknown option is exit 2" 2 'unknown option' "$VR" --nope

# --- review A: a PR only GitHub knows, several done ledgers, a failing run-status -------------------
fresh; echo '[{"number":9}]' > "$d/fx/pr-list.json"; pr_json "$d/fx" 9 OPEN > "$d/fx/pr-9.json"
notdone "the branch's open PR missing from the ledger is listed" 'PR #9 is OPEN'
fresh; cp specs/042-x/autopilot.yml specs/042-x/autopilot-2.yml; git add -A; git commit -qm two; git push -q origin HEAD:main 2>/dev/null
verdict "several done ledgers are exit 3 too" 3 'autopilot-2\.yml'
fresh; printf '#!/usr/bin/env bash\nexit 5\n' > "$tmp/rs-fail.sh"; chmod +x "$tmp/rs-fail.sh"
check "a failing run-status.sh is NOT DONE, never a bare exit" 1 'run-status.sh failed \(exit 5\)' \
  env AUTOPILOT_RUN_STATUS="$tmp/rs-fail.sh" "$VR" "$d/wt"

# --- US1.4: the issue -------------------------------------------------------------------------------
fresh; issue_json OPEN in-progress flow:feature > "$d/fx/issue-42.json"
notdone "an open issue is listed" 'issue #42 is open'
fresh; issue_json OPEN in-progress flow:feature > "$d/fx/issue-42.json"
notdone "in-progress left is listed" 'issue #42 still labelled in-progress'
fresh; issue_json CLOSED flow:feature in-progress > "$d/fx/issue-42.json"
notdone "in-progress left on a closed issue is listed" 'issue #42 still labelled in-progress'
fresh; issue_json CLOSED bug > "$d/fx/issue-42.json"
notdone "a missing flow label is listed" 'issue #42 lacks flow:feature'
fresh; rm "$d/fx/issue-42.json"
notdone "an issue gh cannot read is UNKNOWN" 'issue #42 state UNKNOWN'

# --- US1.5, FR-005: the target is verified, the caller untouched --------------------------------------
fresh; target="$d/wt"; echo x > "$target/new.txt"
caller="$(new_repo)/wt"; ( cd "$caller" && echo dirty > c.txt )
check "verifying from a clean second clone reflects the dirty target" 1 'uncommitted work: 1 path' \
  bash -c 'cd "$2" && "$0" "$1"' "$VR" "$target" "$caller"
fresh; target="$d/wt"; caller="$(new_repo)/wt"; ( cd "$caller" && echo dirty > c.txt )
check "verifying from a dirty second clone reflects the clean target" 0 '^VERIFIED$' \
  bash -c 'cd "$2" && "$0" "$1"' "$VR" "$target" "$caller"
fresh; echo x > new.txt
snap() { ( cd "$d/wt" && sha256sum specs/042-x/autopilot.yml; git rev-parse HEAD; git status --porcelain ); }
before="$(snap)"; "$VR" "$d/wt" >/dev/null 2>&1; after="$(snap)"
cases=$((cases + 1)); [ "$before" = "$after" ] || { failures=$((failures + 1)); echo "FAIL verifying changed the ledger, HEAD or tree"; }

# newrun <issue> <branch>: a fresh run whose worktree is $RUN; its fixtures join the shared $FX.
newrun() {
  ISSUE="$1" BR="$2" fresh; RUN="$d/wt"
  if [ -z "${FX:-}" ]; then FX="$d/fx"; else cp "$d/fx/"* "$FX/"; fi
  export GH_FIXTURES="$FX"
}

# --- US4, FR-011..FR-013, FR-016, SC-005: safe-to-remove.sh ---------------------------------------------
SR="$S/safe-to-remove.sh"
# safe <args...>: the list, run from $tmp.
safe() { ( cd "$tmp" && "$SR" "$@" ); }
# want_lines <name> <want> <got>: the two multi-line texts are equal.
want_lines() { cases=$((cases + 1)); [ "$2" = "$3" ] || { failures=$((failures + 1)); echo "FAIL $1:"; printf '%s\n' "$3" | sed 's/^/    /'; }; }

# US4.1: a clean verified run with no live session is SAFE; a session elsewhere does not matter
FX=""; newrun 42 clean; r1="$RUN"; unset FX
want_lines "a clean verified run is SAFE" "SAFE $r1" "$(safe "$r1" --live "$tmp/elsewhere")"
want_lines "--no-live-sessions says nobody is live" "SAFE $r1" "$(safe "$r1" --no-live-sessions)"

# US4.2: every reason to keep a worktree is named
want_lines "a live session keeps it" "KEEP $r1 live session" "$(safe "$r1" --live "$r1")"
want_lines "a live session under a relative or odd path keeps it" "KEEP $r1 live session" "$(safe "$r1" --live "$r1/../wt")"
want_lines "no session list keeps it" "KEEP $r1 no session list given" "$(safe "$r1")"
(cd "$r1" && echo x > new.txt)
want_lines "a dirty tree keeps it" "KEEP $r1 not verified: uncommitted work: 1 path(s)" "$(safe "$r1" --no-live-sessions)"
(cd "$r1" && rm new.txt && echo x > new.txt && git add -A && git commit -qm local)
want_lines "an unmerged commit keeps it" "KEEP $r1 not verified: 1 commit(s) not on origin/main" "$(safe "$r1" --no-live-sessions)"
FX=""; newrun 44 twin; r3="$RUN"; unset FX
(cd "$r3" && cp specs/044-x/autopilot.yml specs/044-x/autopilot-2.yml && git add -A && git commit -qm two -q && git push -q origin HEAD:main 2>/dev/null)
want_lines "several ledgers keep it" "KEEP $r3 several ledgers" "$(safe "$r3" --no-live-sessions 2>/dev/null)"
FX=""; PRS=8 newrun 43 open; r2="$RUN"; pr_json "$d/fx" 8 OPEN > "$d/fx/pr-8.json"; newrun 45 ready; r4="$RUN"; unset FX
want_lines "a run that is not verified keeps it, with the first remaining line" "KEEP $r2 not verified: PR #8 is OPEN" "$(safe "$r2" --no-live-sessions)"
want_lines "a non-worktree keeps it" "KEEP $tmp/nowhere not a git worktree" "$(safe "$tmp/nowhere" --no-live-sessions)"
check "no directory is exit 0 with no lines" 0 '^OK$' bash -c '[ -z "$("$0")" ] && echo OK' "$SR"
check "an unknown option is exit 2" 2 'unknown option' "$SR" --nope

# US4.3, SC-005: nothing is removed
cases=$((cases + 1)); [ -d "$r4" ] && [ -d "$r2" ] || { failures=$((failures + 1)); echo "FAIL a worktree disappeared"; }
cases=$((cases + 1)); ! grep -nE 'worktree[[:space:]]+(remove|prune)|delete_worktree|(^|[^[:alnum:]_.-])rm[[:space:]]|git[[:space:]]+branch[[:space:]]+-[dD]' <(grep -v '^[[:space:]]*#' "$SR") >/dev/null \
  || { failures=$((failures + 1)); echo "FAIL safe-to-remove.sh has a removal command"; }

echo "close-out: $cases cases, $failures failed"
[ "$failures" -eq 0 ]
