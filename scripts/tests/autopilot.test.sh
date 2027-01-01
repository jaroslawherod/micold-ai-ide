#!/usr/bin/env bash
# Drives the autopilot helper scripts in scripts/autopilot/ against throwaway repositories.
#
# Each case builds a bare `origin` and a clone in a temp dir; the fixtures and the `gh` stub are in
# lib/autopilot-fixtures.sh.

set -uo pipefail

# shellcheck source=lib/autopilot-fixtures.sh
. "$(dirname "$0")/lib/autopilot-fixtures.sh"

# --- branch-start.sh ---------------------------------------------------------------------------
d="$(new_repo)"; cd "$d/wt"
check "branch-start resets when nothing is unmerged" 0 '^RESET wt' "$S/branch-start.sh"

d="$(new_repo)"; cd "$d/wt"
echo a > a.txt; git add -A; git commit -qm "clarify round"
(cd "$d" && git clone -q origin.git other && cd other && git config user.email t@e && git config user.name t \
  && echo b > b.txt && git add -A && git commit -qm other && git push -q origin main)
mine="$(git rev-parse HEAD)"
check "branch-start merges origin/main into unmerged work" 0 '^MERGED origin/main into wt, 1 unmerged' "$S/branch-start.sh"
check "branch-start kept the unmerged commit unrewritten" 0 '^yes$' bash -c "git merge-base --is-ancestor $mine HEAD && echo yes"
check "branch-start is on top of origin/main" 0 '^yes$' bash -c 'git merge-base --is-ancestor origin/main HEAD && echo yes'

d="$(new_repo)"; cd "$d/wt"
echo x > dirty.txt
check "branch-start refuses a dirty tree" 1 '^DIRTY' "$S/branch-start.sh"

d="$(new_repo)"; cd "$d/wt"
echo mine > seed.txt; git commit -qam mine
(cd "$d" && git clone -q origin.git other && cd other && git config user.email t@e && git config user.name t \
  && echo theirs > seed.txt && git commit -qam theirs && git push -q origin main)
check "branch-start reports a conflict" 1 '^CONFLICT' "$S/branch-start.sh"
git merge --abort 2>/dev/null

d="$(new_repo)"; cd "$d/wt"; git switch -q --detach
check "branch-start refuses a detached HEAD" 1 '^DETACHED' "$S/branch-start.sh"

d="$(new_repo)"; cd "$d/wt"; export GH_FIXTURES="$d/fx"
pr_json "$d/fx" 9 OPEN > "$d/fx/pr-9.json"
check "branch-start refuses while the previous PR is open" 1 '^PREVIOUS-PR-OPEN: #9 is OPEN' "$S/branch-start.sh" 9
pr_json "$d/fx" 9 MERGED > "$d/fx/pr-9.json"
check "branch-start proceeds once the previous PR merged" 0 '^RESET' "$S/branch-start.sh" 9

# --- resume.sh ---------------------------------------------------------------------------------
d="$(new_repo)"; cd "$d/wt"; export GH_FIXTURES="$d/fx"
ledger specs/042-x/autopilot.yml wt 3-design 10 11
pr_json "$d/fx" 10 MERGED > "$d/fx/pr-10.json"; pr_json "$d/fx" 11 OPEN > "$d/fx/pr-11.json"
check "resume finds the one ledger" 0 '^LEDGER specs/042-x/autopilot.yml' "$S/resume.sh"
check "resume reports GitHub's PR state" 0 '^PR #11 OPEN' "$S/resume.sh"
check "resume prints no handover while it reads None" 0 '^ok$' \
  bash -c "out=\$('$S/resume.sh') && ! grep -q '^HANDOVER' <<<\"\$out\" && echo ok"
HANDOVER="M2: T010 done, next T011." ledger specs/042-x/autopilot.yml wt 3-design 10 11
check "resume prints an open handover" 0 '^HANDOVER M2: T010 done, next T011\.$' "$S/resume.sh"

# #2601: a wait-merge.sh killed by a daemon restart leaves the unit idle; resume says the PR merged.
pr_json "$d/fx" 11 MERGED > "$d/fx/pr-11.json"
check "resume says the latest PR merged while the unit was away" 0 '^MERGED-WHILE-AWAY #11 abc123 ' "$S/resume.sh"
pr_json "$d/fx" 11 OPEN > "$d/fx/pr-11.json"
check "resume says nothing of a merge while the latest PR is open" 0 '^ok$' \
  bash -c "out=\$('$S/resume.sh') && ! grep -q '^MERGED-WHILE-AWAY' <<<\"\$out\" && echo ok"

d="$(new_repo)"; cd "$d/wt"; export GH_FIXTURES="$d/fx"
ledger specs/042-x/autopilot-77.yml wt 3-design
check "resume finds a per-issue autopilot-<issue>.yml ledger" 0 '^LEDGER specs/042-x/autopilot-77.yml' "$S/resume.sh"

d="$(new_repo)"; cd "$d/wt"; export GH_FIXTURES="$d/fx"
ledger specs/042-x/autopilot.yml other-branch 3-design
check "resume finds nothing for another branch" 2 '^NONE' "$S/resume.sh"

d="$(new_repo)"; cd "$d/wt"; export GH_FIXTURES="$d/fx"
ledger specs/042-x/autopilot.yml wt 2-clarify; ledger specs/043-y/bugs/BUG-1.autopilot.yml wt 4-milestones
check "resume reports several ledgers" 3 'BUG-1.autopilot.yml' "$S/resume.sh"

d="$(new_repo)"; cd "$d/wt"; export GH_FIXTURES="$d/fx"
ledger specs/042-x/autopilot.yml wt done; git add -A; git commit -qm "record the run"
check "resume spots an unmerged final PR" 4 '^FINAL-PR-PENDING specs/042-x/autopilot.yml none$' "$S/resume.sh"

d="$(new_repo)"; cd "$d/wt"; export GH_FIXTURES="$d/fx"
ledger specs/042-x/autopilot.yml wt done; git add -A; git commit -qm "record the run"
echo '[{"number": 470}]' > "$d/fx/pr-list.json"
check "resume names the open final PR" 4 '^FINAL-PR-PENDING specs/042-x/autopilot.yml 470$' "$S/resume.sh"

d="$(new_repo)"; cd "$d/wt"; export GH_FIXTURES="$d/fx"
git switch -q main; ledger specs/042-x/autopilot.yml wt 4-milestones; git add -A; git commit -qm ledger
git push -q origin main; git switch -q wt
check "resume falls back to a ledger only on origin/main" 0 '^LEDGER-ON-MAIN specs/042-x/autopilot.yml \(phase 4-milestones\)' "$S/resume.sh"

d="$(new_repo)"; cd "$d/wt"; export GH_FIXTURES="$d/fx"
git switch -q main; ledger specs/042-x/autopilot.yml wt-longer 4-milestones; git add -A; git commit -qm ledger
git push -q origin main; git switch -q wt
check "resume does not match another branch by prefix" 2 '^NONE' "$S/resume.sh"

d="$(new_repo)"; cd "$d/wt"; export GH_FIXTURES="$d/fx"
ledger specs/quick/2026-09-30-flaky.autopilot.yml wt 4-milestones
check "resume finds a quick run's local ledger" 0 '^LEDGER specs/quick/2026-09-30-flaky\.autopilot\.yml$' "$S/resume.sh"

d="$(new_repo)"; cd "$d/wt"; export GH_FIXTURES="$d/fx"
ledger specs/quick/2026-09-30-flaky.autopilot.yml wt done; echo fix > fix.txt; git add -A; git commit -qm fix
check "resume expects no final PR for a quick run" 2 '^NONE' "$S/resume.sh"

# --- ledger-of.sh helpers ------------------------------------------------------------------------
d="$(new_repo)"; cd "$d/wt"; export GH_FIXTURES="$d/fx"
ledger specs/042-x/autopilot.yml wt 3-design 10 11
ledger specs/043-y/bugs/BUG-1.autopilot.yml wt done 12
ledger specs/044-z/autopilot.yml other 2-clarify
loh() { ( . "$S/ledger-of.sh"; "$@" ); }
check "ledgers_of lists every ledger of the branch, relative" 0 '^specs/042-x/autopilot.yml
specs/043-y/bugs/BUG-1.autopilot.yml$' loh ledgers_of .
check "ledger_of keeps its absolute prefix" 0 "^$PWD/specs/042-x/autopilot.yml\$" loh ledger_of .
check "ledger_prs lists the PR numbers" 0 '^10
11$' loh ledger_prs specs/042-x/autopilot.yml
check "phase_of reads the phase" 0 '^3-design$' loh phase_of specs/042-x/autopilot.yml
pr_json "$d/fx" 10 MERGED > "$d/fx/pr-10.json"
check "pr_state_of asks GitHub" 0 '^MERGED$' loh pr_state_of 10
check "pr_state_of is UNKNOWN when gh fails" 0 '^UNKNOWN$' loh pr_state_of 99
check "final_pr_open is empty without an open PR" 0 '^$' loh final_pr_open wt
echo '[{"number":470}]' > "$d/fx/pr-list.json"
check "final_pr_open names the open PR" 0 '^470$' loh final_pr_open wt
check "ledger_on_main finds nothing before a push" 1 '^$' loh ledger_on_main wt
git add -A; git commit -qm "ledgers"; git push -q origin HEAD:main
check "ledger_on_main finds an open ledger on origin/main" 0 '^specs/042-x/autopilot.yml \(phase 3-design\)$' loh ledger_on_main wt

# --- scoped-gate.sh: picks the crates the branch changed, against the merge base -----------------
d="$(new_repo)"; cd "$d/wt"; G="$S/scoped-gate.sh"
check "scoped gate with nothing changed runs fmt only" 0 '^SCOPE none' "$G" --dry-run
check "scoped gate with nothing changed builds nothing" 0 '^RUN cargo fmt --all -- --check$' "$G" --dry-run
mkdir -p crates/micold-client/src crates/micold-daemon/src; echo x > crates/micold-client/src/a.rs; git add -A; git commit -qm client
echo y > crates/micold-daemon/src/b.rs  # untracked counts too
check "scoped gate names the changed crates" 0 '^SCOPE micold-client micold-daemon$' "$G" --dry-run
check "scoped gate tests only the changed crates" 0 'cargo test -p micold-client -p micold-daemon' "$G" --dry-run
check "scoped gate leaves the shell suites out" 0 '^ok$' bash -c "! grep -q test-scripts < <('$G' --dry-run) && echo ok"
mkdir -p scripts; echo z > scripts/c.sh
check "scoped gate runs the shell suites for scripts/" 0 '^RUN mise run test-scripts$' "$G" --dry-run
mkdir -p crates/micold-core/src; echo w > crates/micold-core/src/c.rs
check "scoped gate widens to the workspace for micold-core" 0 '^SCOPE workspace$' "$G" --dry-run
check "scoped gate runs CI's clippy order for the workspace" 0 'clippy -p micold-core --all-targets.*' "$G" --dry-run
check "scoped gate records no green gate" 0 '^ok$' bash -c "'$G' --dry-run >/dev/null; [ ! -e \"\$(git rev-parse --git-path autopilot-gate-ok)\" ] && echo ok"
cd "$ROOT"

# --- handoff-check.sh --------------------------------------------------------------------------
d="$(new_repo)"; cd "$d/wt"; export GH_FIXTURES="$d/fx"
ledger "$d/ledger.yml" wt done 10
pr_json "$d/fx" 10 MERGED > "$d/fx/pr-10.json"
check "handoff passes when all is merged" 0 '^OK$' "$S/handoff-check.sh" "$d/ledger.yml"
pr_json "$d/fx" 12 OPEN > "$d/fx/pr-12.json"
check "handoff lists an open extra PR" 1 'PR #12 is OPEN' "$S/handoff-check.sh" "$d/ledger.yml" 12
echo z > z.txt; git add -A; git commit -qm unpushed
check "handoff fails on a missing ledger" 1 'ledger nope.yml not found' "$S/handoff-check.sh" nope.yml
check "handoff lists an unmerged commit" 1 '1 commit\(s\) not on origin/main' "$S/handoff-check.sh" "$d/ledger.yml"

# The per-task table: every task `done`, every task with a gate entry that has a result or a reason.
d="$(new_repo)"; cd "$d/wt"; export GH_FIXTURES="$d/fx"
ledger "$d/ledger.yml" wt done 10
pr_json "$d/fx" 10 MERGED > "$d/fx/pr-10.json"
tasks_ledger() {  # tasks_ledger <state> <run gate result> <excluded gate reason>; an empty result and reason leave no gates
  cp "$d/ledger.yml" "$d/tasks.yml"
  if [ -z "$2$3" ]; then gates='    gates: []'
  else gates="$(printf '    gates:\n      - gate: scoped-gate\n        status: run\n        result: "%s"\n      - gate: e2e\n        status: excluded\n        reason: "%s"' "$2" "$3")"; fi
  printf 'tasks:\n  - id: T001\n    unit: M1 unit\n    state: %s\n    pr: 10\n%s\n' "$1" "$gates" >> "$d/tasks.yml"
}
tasks_ledger done "green" "on demand (#2475)"
check "handoff passes when every task is done with gates" 0 '^OK$' "$S/handoff-check.sh" "$d/tasks.yml"
tasks_ledger done "" ""
check "handoff lists a task with no gate entry" 1 'task T001 has no gate' "$S/handoff-check.sh" "$d/tasks.yml"
tasks_ledger done "green" ""
check "handoff lists an empty reason" 1 'task T001: gate "e2e" has no result or reason' "$S/handoff-check.sh" "$d/tasks.yml"

# A squash-merged multi-commit branch has no one-to-one commits on main (git cherry shows `+`), but the trees match.
d="$(new_repo)"; cd "$d/wt"; export GH_FIXTURES="$d/fx"
ledger "$d/ledger.yml" wt done 10
pr_json "$d/fx" 10 MERGED > "$d/fx/pr-10.json"
echo one > f1.txt; git add -A; git commit -qm "step one"; echo two > f2.txt; git add -A; git commit -qm "step two"
(cd "$d" && git clone -q origin.git other && cd other && git config user.email t@e && git config user.name t \
  && echo one > f1.txt && echo two > f2.txt && git add -A && git commit -qm "squash of the branch" && git push -q origin main)
check "handoff tolerates a squash-merged branch" 0 '^OK$' "$S/handoff-check.sh" "$d/ledger.yml"
echo three > f3.txt; git add -A; git commit -qm "after the squash"
check "handoff still catches work added after the squash" 1 'commit\(s\) not on origin/main' "$S/handoff-check.sh" "$d/ledger.yml"

# Unmerged work under names a naive diff misses: non-ASCII (C-quoted), pathspec magic, a deletion.
d="$(new_repo)"; cd "$d/wt"; export GH_FIXTURES="$d/fx"
ledger "$d/ledger.yml" wt done 10
pr_json "$d/fx" 10 MERGED > "$d/fx/pr-10.json"
echo u > "é.txt"; git add -A; git commit -qm "non-ascii name"
check "handoff catches an unmerged non-ASCII file" 1 'commit\(s\) not on origin/main' "$S/handoff-check.sh" "$d/ledger.yml"
d="$(new_repo)"; cd "$d/wt"; export GH_FIXTURES="$d/fx"
ledger "$d/ledger.yml" wt done 10
pr_json "$d/fx" 10 MERGED > "$d/fx/pr-10.json"
echo u > ":(top)z"; git add -A; git commit -qm "magic name"
check "handoff catches an unmerged pathspec-magic name" 1 'commit\(s\) not on origin/main' "$S/handoff-check.sh" "$d/ledger.yml"
d="$(new_repo)"; cd "$d/wt"; export GH_FIXTURES="$d/fx"
ledger "$d/ledger.yml" wt done 10
pr_json "$d/fx" 10 MERGED > "$d/fx/pr-10.json"
git rm -q seed.txt; git commit -qm "delete"
check "handoff catches an unmerged deletion" 1 'commit\(s\) not on origin/main' "$S/handoff-check.sh" "$d/ledger.yml"

# #2519: branch-start.sh, checkpoint.sh and resume.sh read a squash-merged multi-commit branch as merged too.
# squash_wt_onto_main: main gets one commit holding the branch's tree, as a squash merge does.
squash_wt_onto_main() {
  (cd "$d" && git clone -q origin.git other && cd other && git config user.email t@e && git config user.name t \
    && git -C "$d/wt" archive HEAD | tar -x && git add -A && git commit -qm "squash of the branch" && git push -q origin main)
}
d="$(new_repo)"; cd "$d/wt"
echo one > f1.txt; git add -A; git commit -qm "step one"; echo two > f2.txt; git add -A; git commit -qm "step two"
squash_wt_onto_main
check "branch-start resets a squash-merged branch" 0 '^RESET wt' "$S/branch-start.sh"

d="$(new_repo)"; cd "$d/wt"
echo one > f1.txt; git add -A; git commit -qm "step one"; echo two > f2.txt; git add -A; git commit -qm "step two"
squash_wt_onto_main; git fetch -q origin   # checkpoint.sh does not fetch
check "checkpoint reports a squash-merged branch as merged" 2 '^UNMERGED 0 commit' env HOME="$d/home" "$S/checkpoint.sh" "none"

d="$(new_repo)"; cd "$d/wt"; export GH_FIXTURES="$d/fx"
ledger specs/042-x/autopilot.yml wt done; git add -A; git commit -qm "record the run"
echo two > f2.txt; git add -A; git commit -qm "step two"
squash_wt_onto_main
check "resume expects no final PR once the branch was squash-merged" 2 '^NONE' "$S/resume.sh"

# --- wait-merge.sh -----------------------------------------------------------------------------
export AUTOPILOT_POLL=0 AUTOPILOT_CHECKLESS_AFTER=0
wm() { d="$(new_repo)"; export GH_FIXTURES="$d/fx" AUTOPILOT_LOG_DIR="$d"; }
# A merge runs verdict-guard.sh, which needs a real-looking head and a pushed branch (no ledger: unguarded).
merge_ready() { local f; for f in "$d/fx"/pr-5.json*; do sed 's/"h1"/"1111111111111111111111111111111111111111"/' "$f" > "$f.x" && mv "$f.x" "$f"; done
  git -C "$d/wt" push -q origin wt; cd "$d/wt"; }

wm; pr_json "$d/fx" 5 MERGED > "$d/fx/pr-5.json"
check "wait-merge: already merged" 0 '^MERGED 5 abc123' "$S/wait-merge.sh" 5

wm; pr_json "$d/fx" 5 OPEN IN_PROGRESS "" > "$d/fx/pr-5.json"
pr_json "$d/fx" 5 OPEN COMPLETED SUCCESS > "$d/fx/pr-5.json.8"
pr_json "$d/fx" 5 MERGED COMPLETED SUCCESS > "$d/fx/pr-5.merged.json"; merge_ready
check "wait-merge: waits, then merges on green" 0 '^MERGED 5 abc123' "$S/wait-merge.sh" 5

wm; pr_json "$d/fx" 5 OPEN > "$d/fx/pr-5.json"
jq '.statusCheckRollup = [{"name":"build + test","status":"IN_PROGRESS","conclusion":""}]' "$d/fx/pr-5.json" > "$d/fx/x" \
  && mv "$d/fx/x" "$d/fx/pr-5.json"
pr_json "$d/fx" 5 OPEN COMPLETED SUCCESS > "$d/fx/pr-5.json.9"
check "wait-merge: other checks running is not checkless" 0 '^GREEN 5' "$S/wait-merge.sh" 5 --no-merge

wm; pr_json "$d/fx" 5 OPEN COMPLETED SUCCESS > "$d/fx/pr-5.json"
check "wait-merge: --no-merge stops at green" 0 '^GREEN 5' "$S/wait-merge.sh" 5 --no-merge

wm; pr_json "$d/fx" 5 OPEN COMPLETED FAILURE > "$d/fx/pr-5.json"
check "wait-merge: red names the failing check" 1 'build \+ test' "$S/wait-merge.sh" 5
check "wait-merge: red saves the failing log" 0 'E0308' cat "$d/pr-5-failed.log"

wm; pr_json "$d/fx" 5 OPEN "" "" CONFLICTING > "$d/fx/pr-5.json"
check "wait-merge: checkless from a conflict" 3 '^CHECKLESS 5 conflicting' "$S/wait-merge.sh" 5

wm; pr_json "$d/fx" 5 OPEN > "$d/fx/pr-5.json"
echo '[{"databaseId":91,"conclusion":"action_required","headSha":"h1"}]' > "$d/fx/runs.json"
check "wait-merge: checkless awaiting approval" 3 '^CHECKLESS 5 action_required 91' "$S/wait-merge.sh" 5

wm; pr_json "$d/fx" 5 OPEN > "$d/fx/pr-5.json"; echo '[]' > "$d/fx/runs.json"
check "wait-merge: checkless with no run" 3 '^CHECKLESS 5 no-run' "$S/wait-merge.sh" 5

wm; pr_json "$d/fx" 5 OPEN COMPLETED SUCCESS > "$d/fx/pr-5.json"
echo "This branch can't be rebased" > "$d/fx/merge-5.fail"; merge_ready
check "wait-merge: reports a refused merge" 4 "^MERGE-FAILED 5 This branch can't be rebased" "$S/wait-merge.sh" 5

wm; pr_json "$d/fx" 5 OPEN COMPLETED SUCCESS > "$d/fx/pr-5.json"
jq '.statusCheckRollup = [
  {"name":"ci complete","status":"COMPLETED","conclusion":"FAILURE","startedAt":"2026-01-01T10:00:00Z","detailsUrl":"https://x/actions/runs/70/job/1"},
  {"name":"ci complete","status":"COMPLETED","conclusion":"SUCCESS","startedAt":"2026-01-01T10:05:00Z","detailsUrl":"https://x/actions/runs/71/job/1"},
  {"context":"some/status","state":"SUCCESS"}]' "$d/fx/pr-5.json" > "$d/fx/x" && mv "$d/fx/x" "$d/fx/pr-5.json"
check "wait-merge: the newest ci complete wins over a superseded one" 0 '^GREEN 5' "$S/wait-merge.sh" 5 --no-merge

wm; pr_json "$d/fx" 5 OPEN COMPLETED SUCCESS > "$d/fx/pr-5.json"
jq '.statusCheckRollup = [
  {"name":"ci complete","status":"COMPLETED","conclusion":"SUCCESS","startedAt":"2026-01-01T10:00:00Z","detailsUrl":"https://x/actions/runs/70/job/1"},
  {"name":"ci complete","status":"QUEUED","conclusion":"","startedAt":"0001-01-01T00:00:00Z","detailsUrl":"https://x/actions/runs/71/job/1"}]' \
  "$d/fx/pr-5.json" > "$d/fx/x" && mv "$d/fx/x" "$d/fx/pr-5.json"
check "wait-merge: a queued re-run is not overtaken by an older green" 6 '^TIMEOUT 5 ' \
  env AUTOPILOT_MAX_WAIT=0 "$S/wait-merge.sh" 5 --no-merge

wm; pr_json "$d/fx" 5 OPEN COMPLETED FAILURE > "$d/fx/pr-5.json"
echo '[{"databaseId":92,"status":"in_progress","conclusion":"","headSha":"h1"}]' > "$d/fx/runs.json"
check "wait-merge: a failed run is not final while a newer run on the head is active" 6 '^TIMEOUT 5 waiting for a newer run' \
  env AUTOPILOT_POLL=1 AUTOPILOT_MAX_WAIT=2 "$S/wait-merge.sh" 5

wm; pr_json "$d/fx" 5 OPEN COMPLETED FAILURE > "$d/fx/pr-5.json"
echo '[{"databaseId":92,"status":"in_progress","conclusion":"","headSha":"other"}]' > "$d/fx/runs.json"
check "wait-merge: a run on another head does not hold a red" 1 '^RED 5 ' "$S/wait-merge.sh" 5

wm; pr_json "$d/fx" 5 OPEN COMPLETED FAILURE > "$d/fx/pr-5.json"
jq '.statusCheckRollup += [{"context":"ext/lint","state":"ERROR","targetUrl":"https://ext/1"}]' "$d/fx/pr-5.json" > "$d/fx/x" && mv "$d/fx/x" "$d/fx/pr-5.json"
check "wait-merge: red lists a failed commit status" 1 '^- ext/lint ERROR https://ext/1' "$S/wait-merge.sh" 5

wm; pr_json "$d/fx" 5 OPEN COMPLETED FAILURE > "$d/fx/pr-5.json"
jq '.statusCheckRollup[0].conclusion = "CANCELLED"' "$d/fx/pr-5.json" > "$d/fx/x" && mv "$d/fx/x" "$d/fx/pr-5.json"
check "wait-merge: red names a cancelled check" 1 'build \+ test CANCELLED' "$S/wait-merge.sh" 5
check "wait-merge: red finds the cancelled check's run" 1 '^RED 5 77 ' "$S/wait-merge.sh" 5

wm; pr_json "$d/fx" 5 OPEN IN_PROGRESS "" > "$d/fx/pr-5.json"; pr_json "$d/fx" 5 CLOSED > "$d/fx/pr-5.json.6"
check "wait-merge: a PR closed while waiting" 5 '^CLOSED 5' "$S/wait-merge.sh" 5

wm; pr_json "$d/fx" 5 OPEN IN_PROGRESS "" > "$d/fx/pr-5.json"
check "wait-merge: gives up after the max wait" 6 '^TIMEOUT 5 ' \
  env AUTOPILOT_POLL=1 AUTOPILOT_MAX_WAIT=2 "$S/wait-merge.sh" 5

wm; pr_json "$d/fx" 5 OPEN > "$d/fx/pr-5.json"
echo '[{"databaseId":91,"conclusion":"action_required","headSha":"old"}]' > "$d/fx/runs.json"
check "wait-merge: ignores approvals pending on an older head" 3 '^CHECKLESS 5 no-run' "$S/wait-merge.sh" 5

# --- diff-class.sh and the tooling-only merge past a red CI ---------------------------------------
files_json() { # files_json <fx> <path...>: the PR's changed files, on every view of pr-5
  local f p arr='[]'; for p in "${@:2}"; do arr="$(jq -c --arg p "$p" '. + [{"path":$p}]' <<<"$arr")"; done
  for f in "$1"/pr-5.json*; do jq --argjson a "$arr" '.files = $a' "$f" > "$f.x" && mv "$f.x" "$f"; done
}
cls() { wm; pr_json "$d/fx" 5 OPEN COMPLETED FAILURE > "$d/fx/pr-5.json"; files_json "$d/fx" "$@"; }
cls .claude/skills/speckit-autopilot/tasks/ci.md scripts/autopilot/wait-merge.sh scripts/tests/autopilot.test.sh docs/x.md specs/quick/a.md
check "diff-class: autopilot tooling only" 0 '^TOOLING 5' "$S/diff-class.sh" 5
cls scripts/autopilot/wait-merge.sh crates/micold-core/src/lib.rs
check "diff-class: a crates/ file makes it product" 1 '^PRODUCT 5 crates/micold-core/src/lib.rs' "$S/diff-class.sh" 5
cls scripts/tests/other.test.sh
check "diff-class: a suite of another script is product" 1 '^PRODUCT 5 scripts/tests/other.test.sh' "$S/diff-class.sh" 5
cls .github/workflows/ci.yml
check "diff-class: CI config is product" 1 '^PRODUCT 5 ' "$S/diff-class.sh" 5
cls docs/../crates/a.rs
check "diff-class: a path with .. is product" 1 '^PRODUCT 5 ' "$S/diff-class.sh" 5
cls
check "diff-class: an empty file list is product" 1 '^PRODUCT 5 no changed files' "$S/diff-class.sh" 5
wm; pr_json "$d/fx" 5 OPEN > "$d/fx/pr-5.json"; jq 'del(.files)' "$d/fx/pr-5.json" > "$d/fx/x" && mv "$d/fx/x" "$d/fx/pr-5.json"
check "diff-class: a missing file list is product" 1 '^PRODUCT 5 ' "$S/diff-class.sh" 5

# Red CI, merge_ready pushes the head: the fixture head becomes the real one so the gate stamp can name its tree.
bypass_case() { # bypass_case <stamp: yes|no> <path...>
  local stamp="$1"; shift; cls "$@"; merge_ready
  local head; head="$(git rev-parse wt)"
  for f in "$d/fx"/pr-5.json*; do sed "s/\"1111111111111111111111111111111111111111\"/\"$head\"/" "$f" > "$f.x" && mv "$f.x" "$f"; done
  pr_json "$d/fx" 5 MERGED COMPLETED FAILURE > "$d/fx/pr-5.merged.json"
  [ "$stamp" = yes ] && git rev-parse 'wt^{tree}' >> "$(git rev-parse --git-path autopilot-gate-ok)"
  true
}
bypass_case yes scripts/autopilot/wait-merge.sh docs/a.md
check "wait-merge: tooling diff, red CI, green local gate merges with --admin" 0 '^SKIPPED-CI 5 [0-9a-f]{40} build \+ test,ci complete
MERGED 5 abc123' "$S/wait-merge.sh" 5
check "wait-merge: the bypass merge used --admin" 0 'pr merge 5 --squash --admin --match-head-commit' cat "$d/fx/gh.log"
check "wait-merge: the skipped checks are recorded in a file" 0 'build \+ test,ci complete' cat "$d/pr-5-skipped-checks.txt"
check "wait-merge: the skipped checks are commented on the PR" 0 'pr comment 5 .*Skipped checks' cat "$d/fx/gh.log"
bypass_case no scripts/autopilot/wait-merge.sh
check "wait-merge: tooling diff without a recorded local gate stays red" 1 '^RED 5 ' "$S/wait-merge.sh" 5
check "wait-merge: no bypass without a local gate leaves no skip record" 0 '^ok$' bash -c "! test -e '$d/pr-5-skipped-checks.txt' && echo ok"
bypass_case yes scripts/autopilot/wait-merge.sh crates/micold-core/src/lib.rs
check "wait-merge: a crates/ diff stays red despite a green local gate" 1 '^RED 5 ' "$S/wait-merge.sh" 5
bypass_case yes scripts/autopilot/wait-merge.sh
check "wait-merge: --no-merge never bypasses" 1 '^RED 5 ' "$S/wait-merge.sh" 5 --no-merge
bypass_case yes docs/a.md; echo "msg" > "$d/fx/merge-5.fail"
check "wait-merge: a failed --admin merge prints MERGE-FAILED" 4 '^MERGE-FAILED 5 ' "$S/wait-merge.sh" 5
check "wait-merge: a failed --admin merge leaves no skip record" 0 '^ok$' bash -c "! test -e '$d/pr-5-skipped-checks.txt' && echo ok"
# A rename lists only the new path in `gh pr view`; the local diff of the head must still count the deletion.
cls docs/a.md; merge_ready; mkdir -p crates; echo x > crates/old.rs; git add crates/old.rs; git commit -qm c; git push -q origin wt
head="$(git rev-parse wt)"; for f in "$d/fx"/pr-5.json*; do sed "s/\"1111111111111111111111111111111111111111\"/\"$head\"/" "$f" > "$f.x" && mv "$f.x" "$f"; done
check "diff-class: a local diff file outside the tooling paths makes it product" 1 '^PRODUCT 5 crates/old.rs' "$S/diff-class.sh" 5 "$head"
wm; pr_json "$d/fx" 5 OPEN COMPLETED SUCCESS > "$d/fx/pr-5.json"; files_json "$d/fx" crates/a.rs
pr_json "$d/fx" 5 MERGED COMPLETED SUCCESS > "$d/fx/pr-5.merged.json"; merge_ready
check "wait-merge: a crates/ diff merges on green CI without --admin" 0 '^MERGED 5 abc123' "$S/wait-merge.sh" 5
check "wait-merge: a green merge does not use --admin" 0 '^ok$' bash -c "! grep -q admin '$d/fx/gh.log' && echo ok"

# --- wait-merge.sh and a required merge queue (#3131) ----------------------------------------------
# `gh pr merge` only queues the PR there: it is still open after the call.
queue_repo() {
  wm; pr_json "$d/fx" 5 OPEN COMPLETED SUCCESS > "$d/fx/pr-5.json"
  echo '[{"type":"merge_queue"}]' > "$d/fx/rules.json"; merge_ready; cp "$d/fx/pr-5.json" "$d/fx/pr-5.merged.json"
}
queue_repo; echo true > "$d/fx/queued"
pr_json "$d/fx" 5 MERGED COMPLETED SUCCESS > "$d/fx/queue-lands.json"
check "wait-merge: a queued PR is waited on until the queue merges it" 0 '^QUEUED 5
MERGED 5 abc123' "$S/wait-merge.sh" 5
queue_repo
check "wait-merge: a PR that left the queue unmerged fails" 4 '^MERGE-FAILED 5 removed from the merge queue' "$S/wait-merge.sh" 5
queue_repo; echo true > "$d/fx/queued"
check "wait-merge: a queue that never lands times out" 6 '^TIMEOUT 5 waiting in the merge queue' \
  env AUTOPILOT_POLL=1 AUTOPILOT_MAX_WAIT=2 "$S/wait-merge.sh" 5
queue_repo; echo true > "$d/fx/queued"
jq -c '.headRefOid = "2222222222222222222222222222222222222222"' "$d/fx/pr-5.json" > "$d/fx/queue-lands.json"
check "wait-merge: a head pushed while queued is refused" 7 '^VERDICT-REFUSED 5 reviewed 1{40} current 2{40}' "$S/wait-merge.sh" 5
check "wait-merge: and auto-merge is turned off" 0 'pr merge 5 --disable-auto' cat "$d/fx/gh.log"
queue_repo; echo '[]' > "$d/fx/rules.json"
check "wait-merge: without a queue a PR still open after the merge fails" 4 '^MERGE-FAILED 5 state is OPEN after merge' "$S/wait-merge.sh" 5

# --- wait-merge.sh and a draft pull request (#2849) ------------------------------------------------
# A draft run's gate is `draft checks`; marking ready starts the full run, whose gate is `ci complete`.
# A real poll and a cap, so a wait that never ends fails its case instead of holding the suite.
export AUTOPILOT_POLL=1 AUTOPILOT_MAX_WAIT=20
draft_json() { # draft_json <file> <isDraft> <checks-json>
  pr_json "$d/fx" 5 OPEN | jq -c --argjson d "$2" --argjson r "$3" '.isDraft = $d | .statusCheckRollup = $r' > "$1"
}
run_check() { # run_check <name> <conclusion> <run-id> [start-hour]: 10 is before the stub's "ready" (11:00), 12 after
  printf '{"name":"%s","status":"COMPLETED","conclusion":"%s","startedAt":"2026-01-01T%s:00:00Z","detailsUrl":"https://x/actions/runs/%s/job/1"}' \
    "$1" "$2" "${4:-10}" "$3"
}
green_draft="[$(run_check 'fmt + clippy' SUCCESS 60),$(run_check 'draft checks' SUCCESS 60)]"
red_draft="[$(run_check 'fmt + clippy' CANCELLED 60),$(run_check 'draft checks' FAILURE 60)]"
full_green="[$(run_check 'fmt + clippy' CANCELLED 60),$(run_check 'draft checks' FAILURE 60),$(run_check 'ci complete' SUCCESS 71 12)]"

wm; draft_json "$d/fx/pr-5.json" true "$green_draft"; draft_json "$d/fx/pr-5.json.6" false "$full_green"
pr_json "$d/fx" 5 MERGED COMPLETED SUCCESS > "$d/fx/pr-5.merged.json"; merge_ready
check "wait-merge: marks a draft ready, waits for the full run and merges" 0 '^READY 5
MERGED 5 abc123' env AUTOPILOT_CHECKLESS_AFTER=60 "$S/wait-merge.sh" 5
check "wait-merge: marked it ready before merging" 0 '^pr ready 5' head -1 "$d/fx/gh.log"

wm; draft_json "$d/fx/pr-5.json" true "$green_draft"; echo "GraphQL: Resource not accessible" > "$d/fx/ready-5.fail"
check "wait-merge: a draft it cannot mark ready is reported, not waited on" 8 '^DRAFT 5 GraphQL: Resource not accessible' "$S/wait-merge.sh" 5

wm; draft_json "$d/fx/pr-5.json" false "$red_draft"
check "wait-merge: right after ready, the draft's red result is not the PR's" 6 '^TIMEOUT 5 waiting for ci complete to appear' \
  env AUTOPILOT_POLL=1 AUTOPILOT_MAX_WAIT=2 AUTOPILOT_CHECKLESS_AFTER=60 "$S/wait-merge.sh" 5
check "wait-merge: only a draft run's checks is checkless" 3 '^CHECKLESS 5 no-run' "$S/wait-merge.sh" 5

wm; draft_json "$d/fx/pr-5.json" false "$red_draft"; files_json "$d/fx" docs/a.md; merge_ready
head="$(git rev-parse wt)"; for f in "$d/fx"/pr-5.json*; do sed "s/\"h1\"/\"$head\"/;s/1111111111111111111111111111111111111111/$head/" "$f" > "$f.x" && mv "$f.x" "$f"; done
git rev-parse 'wt^{tree}' >> "$(git rev-parse --git-path autopilot-gate-ok)"
check "wait-merge: the CI bypass never uses a draft's result" 6 '^TIMEOUT 5 ' \
  env AUTOPILOT_POLL=1 AUTOPILOT_MAX_WAIT=2 AUTOPILOT_CHECKLESS_AFTER=60 "$S/wait-merge.sh" 5
check "wait-merge: no merge came of the draft's result" 0 '^ok$' bash -c "! grep -q 'pr merge' '$d/fx/gh.log' 2>/dev/null && echo ok"

wm; draft_json "$d/fx/pr-5.json" false "[$(run_check 'fmt + clippy' CANCELLED 60),$(run_check 'draft checks' FAILURE 60),$(run_check 'build + test' FAILURE 71 12),$(run_check 'ci complete' FAILURE 71 12)]"
check "wait-merge: red names the full run's run id" 1 '^RED 5 71 ' "$S/wait-merge.sh" 5
check "wait-merge: red does not list the draft run's checks" 0 '^ok$' bash -c \
  "out=\$('$S/wait-merge.sh' 5); grep -q 'build + test FAILURE' <<<\"\$out\" && ! grep -qE 'draft checks|fmt \+ clippy' <<<\"\$out\" && echo ok"
# A full run of the same head from before "ready" (workflow_dispatch, an earlier ready period) is not the ready run's result.
old_red="$(run_check 'build + test' FAILURE 50),$(run_check 'ci complete' FAILURE 50)"
stale_draft() { draft_json "$d/fx/pr-5.json" true "[$(run_check 'draft checks' SUCCESS 60),$old_red]"; }
newer_run() { draft_json "$d/fx/pr-5.json.8" false "[$(run_check 'draft checks' SUCCESS 60),$old_red,$1]"; }

wm; stale_draft; newer_run "$(run_check 'ci complete' SUCCESS 71 12)"
pr_json "$d/fx" 5 MERGED COMPLETED SUCCESS > "$d/fx/pr-5.merged.json"; merge_ready
check "wait-merge: an older red run is not the result of the ready run" 0 '^READY 5
MERGED 5 abc123' env AUTOPILOT_CHECKLESS_AFTER=60 "$S/wait-merge.sh" 5

wm; stale_draft; newer_run "$(run_check 'lint' FAILURE 71 12),$(run_check 'ci complete' FAILURE 71 12)"
check "wait-merge: the newer run's red is reported as its own" 1 '^RED 5 71 ' env AUTOPILOT_CHECKLESS_AFTER=60 "$S/wait-merge.sh" 5
wm; stale_draft; newer_run "$(run_check 'lint' FAILURE 71 12),$(run_check 'ci complete' FAILURE 71 12)"
check "wait-merge: the older run's failed checks are not listed" 0 '^ok$' bash -c \
  "out=\$(AUTOPILOT_CHECKLESS_AFTER=60 '$S/wait-merge.sh' 5); grep -q 'lint FAILURE' <<<\"\$out\" && ! grep -q 'runs/50' <<<\"\$out\" && echo ok"

wm; stale_draft; echo '[]' > "$d/fx/runs.json"
check "wait-merge: no run after ready is checkless despite an older one" 3 'CHECKLESS 5 no-run' "$S/wait-merge.sh" 5

wm; stale_draft; files_json "$d/fx" docs/a.md; merge_ready
head="$(git rev-parse wt)"; for f in "$d/fx"/pr-5.json*; do sed "s/\"h1\"/\"$head\"/;s/1111111111111111111111111111111111111111/$head/" "$f" > "$f.x" && mv "$f.x" "$f"; done
git rev-parse 'wt^{tree}' >> "$(git rev-parse --git-path autopilot-gate-ok)"
check "wait-merge: the CI bypass never uses an older run's red" 6 'TIMEOUT 5 ' \
  env AUTOPILOT_POLL=1 AUTOPILOT_MAX_WAIT=2 AUTOPILOT_CHECKLESS_AFTER=60 "$S/wait-merge.sh" 5

# Two old results on one head: neither the older green nor the later red is the ready run's.
old_green_red="[$(run_check 'draft checks' SUCCESS 60),$(run_check 'ci complete' SUCCESS 40),$old_red]"
wm; draft_json "$d/fx/pr-5.json" true "$old_green_red"
draft_json "$d/fx/pr-5.json.8" false "[$(run_check 'draft checks' SUCCESS 60),$(run_check 'ci complete' SUCCESS 40),$old_red,$(run_check 'ci complete' FAILURE 71 12)]"
check "wait-merge: an old green under an old red does not pass for the ready run" 1 'RED 5 71 ' \
  env AUTOPILOT_CHECKLESS_AFTER=60 "$S/wait-merge.sh" 5 --no-merge

# Something else marked the PR ready (merge.md's DRAFT line, the PR page): the timeline says when.
marked_ready() { echo '[{"event":"ready_for_review","created_at":"2026-01-01T11:00:00Z"}]' > "$d/fx/timeline-5.json"; }
old_result() { draft_json "$d/fx/pr-5.json" false "[$(run_check 'draft checks' SUCCESS 60),$1]"; marked_ready; }
wm; old_result "$old_red"; draft_json "$d/fx/pr-5.json.6" false "[$(run_check 'draft checks' SUCCESS 60),$old_red,$(run_check 'ci complete' SUCCESS 71 12)]"
pr_json "$d/fx" 5 MERGED COMPLETED SUCCESS > "$d/fx/pr-5.merged.json"; merge_ready
check "wait-merge: marked ready elsewhere, an older red is not reported" 0 '^MERGED 5 abc123' \
  env AUTOPILOT_CHECKLESS_AFTER=60 "$S/wait-merge.sh" 5
wm; old_result "$(run_check 'ci complete' SUCCESS 50)"; merge_ready
check "wait-merge: marked ready elsewhere, an older green is not merged" 6 'TIMEOUT 5 waiting for ci complete to appear' \
  env AUTOPILOT_MAX_WAIT=2 AUTOPILOT_CHECKLESS_AFTER=60 "$S/wait-merge.sh" 5
check "wait-merge: no merge came of the older green" 0 '^ok$' bash -c "! grep -q 'pr merge' '$d/fx/gh.log' 2>/dev/null && echo ok"
# tooling_red <fx-setup...>: a tooling-only diff with a recorded local gate, so only the wait keeps it from --admin.
tooling_red() {
  old_result "$old_red"; files_json "$d/fx" docs/a.md; merge_ready
  head="$(git rev-parse wt)"; sed -i "s/\"h1\"/\"$head\"/;s/1111111111111111111111111111111111111111/$head/" "$d/fx/pr-5.json"
  git rev-parse 'wt^{tree}' >> "$(git rev-parse --git-path autopilot-gate-ok)"
}
wm; tooling_red
check "wait-merge: marked ready elsewhere, the CI bypass never uses an older red" 6 'TIMEOUT 5 ' \
  env AUTOPILOT_MAX_WAIT=2 AUTOPILOT_CHECKLESS_AFTER=60 "$S/wait-merge.sh" 5
check "wait-merge: no bypass came of the older red" 0 '^ok$' bash -c "! grep -q 'pr merge' '$d/fx/gh.log' 2>/dev/null && echo ok"

wm; old_result "$(run_check 'ci complete' SUCCESS 71 12),{\"name\":\"ci complete\",\"status\":\"QUEUED\",\"conclusion\":\"\",\"startedAt\":\"0001-01-01T00:00:00Z\"}"
check "wait-merge: a queued run is not dropped as older than ready" 6 '^TIMEOUT 5 waiting for ci complete to finish' \
  env AUTOPILOT_MAX_WAIT=2 "$S/wait-merge.sh" 5 --no-merge

# An unreadable timeline: no old result is told from a new one, so nothing is merged, bypassed or reported; the wait ends.
error_body='{"message":"Server Error","status":"502"}'
wm; old_result "$(run_check 'ci complete' SUCCESS 71 12)"; echo "$error_body" > "$d/fx/timeline-5.fail"; merge_ready
check "wait-merge: an unreadable timeline is not merged past, and times out" 6 "^TIMEOUT 5 reading the PR's timeline" \
  env AUTOPILOT_MAX_WAIT=2 "$S/wait-merge.sh" 5
check "wait-merge: no merge came with the timeline unreadable" 0 '^ok$' bash -c "! grep -q 'pr merge' '$d/fx/gh.log' 2>/dev/null && echo ok"
# This script marked it ready and the timeline does not show it yet: the latest event there is an older one.
wm; stale_draft; echo '[{"event":"ready_for_review","created_at":"2026-01-01T09:00:00Z"}]' > "$d/fx/timeline-5.json"; : > "$d/fx/ready-5.unseen"
check "wait-merge: waits until the timeline shows its own ready" 6 'TIMEOUT 5 waiting for the timeline to show ready' \
  env AUTOPILOT_MAX_WAIT=2 AUTOPILOT_CHECKLESS_AFTER=60 "$S/wait-merge.sh" 5
export AUTOPILOT_POLL=0; unset AUTOPILOT_MAX_WAIT

# --- brief.py ---------------------------------------------------------------------------------
d="$(mktemp -d "$tmp/brief.XXXX")"; mkdir -p "$d/f"
cat > "$d/f/spec.md" <<'MD'
# Spec
## User Scenarios
### User Story 1 - Open a link (Priority: P1)
Scenario: click opens it.
### User Story 2 - Copy a link (Priority: P2)
Scenario: menu copies it.
## Requirements
- **FR-001**: MUST open links,
  across wrapped rows.
- **FR-002**: MUST copy links.
- **FR-003**: MUST show a hover.
- **FR-003a**: MUST underline on hover.
- **FR-004**: MUST fade.
- **FR-005**: MUST restore.
- **SC-001**: One gesture.
### User Story 3 - Hover a link (Priority: P3)
Scenario: hover underlines it.
MD
cat > "$d/f/tasks.md" <<'MD'
# Tasks
## Phase 3: US1
- [X] T001 [US1] Test opening
  - sub-bullet of T001
- [ ] T002 [US1] Implement opening
- [ ] T003 [US2] Copy
- [ ] T004 Hover test
- [ ] T005 Hover
- [ ] T006 Fade
- [ ] T007 Restore
- [ ] T007 Restore (duplicate id)
## Milestones
### M1 — Open links
- **Tasks**: T001–T002
- **Satisfies**: FR-001, SC-001
### M2 — Copy
- **Tasks**: T003
- **Satisfies**: FR-002
### M3 — Hover
- **Tasks**: T004,
  T005
- **Satisfies**: FR-001–FR-003,
  FR-003a, US3
### M4: Fade
- **Tasks**: T006-T007
- **Satisfies**: FR-003a–FR-005
## Dependencies
- T004 and T005 together
MD
B="$S/brief.py"
check "brief: milestone block" 0 '^### M1 — Open links' "$B" milestone "$d/f" M1
check "brief: milestone tasks with sub-bullets" 0 'sub-bullet of T001' "$B" milestone "$d/f" M1
check "brief: milestone counts its tasks" 0 '^## Tasks of M1 \(2 of 2\)' "$B" milestone "$d/f" M1
check "brief: requirement with its wrapped line" 0 'across wrapped rows' "$B" milestone "$d/f" M1
check "brief: the story the tasks tag" 0 'click opens it' "$B" milestone "$d/f" M1
check "brief: leaves out other milestones' tasks" 0 '^ok$' bash -c "! grep -qE '[]] T003|[*]FR-002|menu copies' < <('$B' milestone '$d/f' M1) && echo ok"
check "brief: the leave-out check can see a task line" 0 '^ok$' bash -c "grep -qE '[]] T003' < <('$B' milestone '$d/f' M2) && echo ok"
check "brief: wrapped Tasks field" 0 '^## Tasks of M3 \(2 of 2\)' "$B" milestone "$d/f" M3
check "brief: requirement range and suffixed ID" 0 '^ok$' bash -c "out=\$('$B' milestone '$d/f' M3); grep -q '^- [*][*]FR-002[*][*]' <<<\"\$out\" && grep -q '^- [*][*]FR-003a[*][*]' <<<\"\$out\" && ! grep -q 'Not found' <<<\"\$out\" && echo ok"
check "brief: hyphen range, colon heading, suffixed range start" 0 '^ok$' bash -c "out=\$('$B' milestone '$d/f' M4); grep -q '^## Tasks of M4 (2 of 2)' <<<\"\$out\" && grep -q '^- [*][*]FR-004[*][*]' <<<\"\$out\" && grep -q '^- [*][*]FR-005[*][*]' <<<\"\$out\" && echo ok"
check "brief: flags a task ID found twice" 0 'more than once.*T007' "$B" milestone "$d/f" M4
check "brief: story named only in Satisfies" 0 'hover underlines it' "$B" milestone "$d/f" M3
check "brief: non-checkbox bullets are not tasks" 0 '^ok$' bash -c "! grep -q 'together' < <('$B' milestone '$d/f' M3) && echo ok"
check "brief: lists other milestones' task ranges" 0 '^- M1 — Open links: T001–T002' "$B" milestone "$d/f" M3
check "brief: unknown milestone fails" 1 'no milestone M9' "$B" milestone "$d/f" M9
# The milestones are read as the board reads them (flow/micold_flow/milestones.py, #3062).
mkdir -p "$d/g"; cp "$d/f/spec.md" "$d/g/spec.md"
cat > "$d/g/tasks.md" <<'MD'
# Tasks
- [ ] T001 One
- [ ] T001a One more
- [-] T002 Withdrawn
- [ ] T003 Three
- [ ] T004 Four
## Milestones
### M1 — Lettered
- **Tasks**: T001–T003
### M1a2 — Numbered after its letter
- **Tasks**: T004
MD
check "brief: a range holds its lettered task and not its withdrawn one" 0 '^ok$' bash -c "out=\$('$B' milestone '$d/g' M1); grep -q '^## Tasks of M1 (3 of 3)' <<<\"\$out\" && grep -q 'T001a One more' <<<\"\$out\" && ! grep -q 'Withdrawn\|Not found' <<<\"\$out\" && echo ok"
check "brief: a milestone id with a number after its letter" 0 '^## Tasks of M1a2 \(1 of 1\)' "$B" milestone "$d/g" M1a2
check "brief: section stops at a sibling heading" 0 '^ok$' bash -c "out=\$('$B' section '$d/f/spec.md' 'User Story 1'); grep -q 'click opens' <<<\"\$out\" && ! grep -q 'Story 2' <<<\"\$out\" && echo ok"
check "brief: items by ID" 0 '^- \*\*SC-001' "$B" items "$d/f/spec.md" FR-002 SC-001
check "brief: missing item fails" 1 'not found.*FR-009' "$B" items "$d/f/spec.md" FR-009

# review-snapshot.sh: a snapshot takes uncommitted and untracked files, and leaves the index,
# HEAD and stash alone; it refuses a snapshot a rebase made stale. Run inside a real git worktree.
R="$S/review-snapshot.sh"
d="$(new_repo)"; cd "$d/wt"; git worktree add -q "$d/lwt" -b lwt; cd "$d/lwt"
echo one > seed.txt; echo new > added.txt; echo gone > doomed.txt; git add doomed.txt; git commit -qm doomed
head_before="$(git rev-parse HEAD)"
snap="$("$R")"
echo two > seed.txt; echo later > later.txt; rm doomed.txt
check "review-snapshot prints tree:head" 0 "^[0-9a-f]{40}:$head_before\$" echo "$snap"
check "review-snapshot diffs a changed file" 0 '^\+two$' "$R" diff "$snap"
check "review-snapshot diffs an untracked file added after" 0 '^\+later$' "$R" diff "$snap"
check "review-snapshot diffs a deleted file" 0 '^-gone$' "$R" diff "$snap"
check "review-snapshot leaves out what the snapshot already held" 0 '^ok$' \
  bash -c "out=\$('$R' diff '$snap') && ! grep -q '^+new\$' <<<\"\$out\" && echo ok"
check "review-snapshot leaves index, HEAD and stash alone" 0 '^ok$' bash -c \
  "[ -z \"\$(git diff --cached --name-only)\" ] && [ \"\$(git rev-parse HEAD)\" = $head_before ] \
   && [ -z \"\$(git stash list)\" ] && echo ok"
check "review-snapshot refuses an unknown snapshot" 2 'UNKNOWN-SNAPSHOT' bash -c "'$R' diff 0123:4567 2>&1"
git add -A; git commit -qm wip; git reset -q --hard HEAD~2; echo rebased > seed.txt; git commit -qam rebased
check "review-snapshot refuses a snapshot a rebase made stale" 2 'STALE-SNAPSHOT' bash -c "'$R' diff '$snap' 2>&1"
cd "$d/wt"

# review-facts.py: facts of a diff by code alone. Reuse points: new_repo builds the origin + clone,
# `check` runs a command and matches exit and output, review-snapshot.sh is the snapshot it keys on.
F="$S/review-facts.py"
d="$(new_repo)"; cd "$d/wt"; git switch -q main
mkdir -p src
cat > src/a.rs <<'RS'
pub struct Foo { x: i32 }
impl Foo {
    pub fn bump(&self) -> i32 {
        self.x + 1
    }
    pub fn other(&self) {}
}
pub fn helper() -> i32 {
    1
}
const LIMIT: u32 = 3;
RS
printf 'pub fn run() {\n    helper();\n}\n' > src/b.rs
printf 'fn user() {\n    helper();\n    helper();\n}\n' > src/c.rs
echo "docs" > README.md
git add -A; git commit -qm rust; git push -q origin main; git switch -q wt; git reset -q --hard main
sed -i 's/self.x + 1/self.x + 2/; s/^    1$/    2/; s/= 3;/= 4;/' src/a.rs
sed -i 's|helper();|helper(); // changed|' src/b.rs
out="$d/out"
facts="$("$F" --out-dir "$out" 2>&1)"
check "facts: lists each changed file with its changed ranges" 0 'src/a\.rs: 4, 9, 11' cat "$facts"
check "facts: lists the other changed file" 0 'src/b\.rs: 2$' cat "$facts"
check "facts: names the nested impl method, the fn and the const" 0 'Foo::bump \(fn.*helper \(fn.*LIMIT \(const' bash -c "tr '\n' ' ' < '$facts'"
check "facts: leaves out the impl method nobody changed" 0 '^ok$' bash -c "! grep -q 'Foo::other' '$facts' && echo ok"
check "facts: lists callers by file and line with a count" 0 'helper: 3 callers' cat "$facts"
check "facts: a caller is file:line" 0 'src/c\.rs:2' cat "$facts"
check "facts: calls the callers approximate" 0 'approximate textual matches' cat "$facts"
check "facts: caps the callers shown and flags truncation" 0 'truncated' bash -c "
  cd '$d/wt'; for i in 1 2 3 4 5 6 7 8 9 10; do echo \"fn t\$i() { bump(); }\" >> src/c.rs; done
  '$F' --out-dir '$d/out2' | xargs cat"
git checkout -q src/c.rs
check "facts: callers output stays within the line budget however many symbols change" 0 '^ok$' bash -c "
  cd '$d/wt'; cp src/a.rs '$d/a.bak'; cp src/c.rs '$d/c.bak'; for i in \$(seq 1 60); do echo \"pub fn many\$i() {}\" >> src/a.rs; done; echo \"fn callers() {\" >> src/c.rs; for i in \$(seq 1 60); do for j in \$(seq 1 9); do echo \"    many\$i();\" >> src/c.rs; done; done; echo \"}\" >> src/c.rs
  n=\$(wc -l < \$('$F' --out-dir '$d/o9')); cp '$d/a.bak' src/a.rs; cp '$d/c.bak' src/c.rs; [ \$n -le 400 ] && echo ok"
check "facts: coverage is unknown without data, never covered" 0 'src/a\.rs: unknown \(no coverage data\)' cat "$facts"
check "facts: without data the word covered does not appear" 0 '^ok$' bash -c "! grep -qv 'uncovered\|coverage' < <(grep -i 'covered' '$facts') && echo ok"
cat > "$d/rel.lcov" <<'L'
SF:src/a.rs
DA:4,5
DA:9,0
end_of_record
L
sed "s|SF:src|SF:$(pwd -P)/src|" "$d/rel.lcov" > "$d/abs.lcov"
check "facts: lcov marks uncovered changed lines (relative path)" 0 'src/a\.rs: covered 4; uncovered 9' bash -c "'$F' --out-dir '$d/o3' --lcov '$d/rel.lcov' | xargs cat"
check "facts: lcov marks uncovered changed lines (absolute path)" 0 'src/a\.rs: covered 4; uncovered 9' bash -c "'$F' --out-dir '$d/o4' --lcov '$d/abs.lcov' | xargs cat"
check "facts: a file the lcov data lacks stays unknown" 0 'src/b\.rs: unknown \(not in coverage data\)' bash -c "'$F' --out-dir '$d/o5' --lcov '$d/rel.lcov' | xargs cat"
# file name, overwrite, no collision, tree untouched
snap1="$("$S/review-snapshot.sh")"; tr1="${snap1%%:*}"; hd1="${snap1#*:}"
check "facts: file is review-facts-<tree>-<head>.md in --out-dir, path on stdout" 0 "^$out/review-facts-$tr1-$hd1\.md\$" "$F" --out-dir "$out"
check "facts: a rerun overwrites the same file" 0 '^1$' bash -c "'$F' --out-dir '$out' >/dev/null; ls '$out' | grep -c '$tr1'"
echo "// more" >> src/a.rs
check "facts: a different snapshot gets its own file" 0 '^2$' bash -c "'$F' --out-dir '$out' >/dev/null; ls '$out' | grep -c '^review-facts-'"
check "facts: the tracked tree, index and stash are untouched" 0 '^ok$' bash -c \
  "[ -z \"\$(git diff --cached --name-only)\" ] && [ -z \"\$(git stash list)\" ] && [ \"\$(git rev-parse HEAD)\" = '$hd1' ] && echo ok"
git checkout -q src/a.rs; git checkout -q src/b.rs
# docs-only and empty diffs
echo more >> README.md
check "facts: docs-only diff skips Symbols and Callers and succeeds" 0 'skipped: no Rust files' bash -c "'$F' --out-dir '$d/o6' | xargs cat"
git checkout -q README.md
check "facts: an empty diff succeeds with no files" 0 '^none$' bash -c "'$F' --out-dir '$d/o7' | xargs cat"
# failures: one-line reason on stderr, exit 1
check "facts: a stale --base-snapshot exits 1 with a reason" 1 'STALE-SNAPSHOT' bash -c "
  cd '$d/wt'; echo k > k.txt; git add -A; git commit -qm k; s=\$('$S/review-snapshot.sh'); git reset -q --hard HEAD~1; echo r > r.txt; git add -A; git commit -qm r
  grep -q '^1\$' < <('$F' --out-dir '$d/o8' --base-snapshot \"\$s\" 2>&1 >/dev/null | wc -l) && '$F' --out-dir '$d/o8' --base-snapshot \"\$s\" 2>&1"
check "facts: a missing origin/main exits 1 with a reason" 1 'no nope/main ref' "$F" --out-dir "$d/o9" --base nope/main
check "facts: a detached HEAD exits 1 with a reason" 1 'detached HEAD' bash -c "git checkout -q --detach; '$F' --out-dir '$d/o9' 2>&1; r=\$?; git switch -q wt; exit \$r"
# a brace in a char literal, and a pure deletion, still find the enclosing fn
git switch -q main; printf 'fn q() {\n    let c = %s;\n    go();\n    stop();\n}\n' "'{'" > src/q.rs
git add -A; git commit -qm q; git push -q origin main; git switch -q -c quirks
sed -i 's/go();/go2();/' src/q.rs
check "facts: a brace in a char literal does not hide the fn" 0 'q \(fn' bash -c "'$F' --out-dir '$d/o11' | xargs cat"
git checkout -q src/q.rs; sed -i '/stop();/d' src/q.rs
check "facts: a pure deletion still names its fn" 0 'q \(fn' bash -c "'$F' --out-dir '$d/o12' | xargs cat"
git checkout -q src/q.rs; git switch -q wt
# SC-003: 50 files in under a minute, and no network or model
git switch -q main; mkdir -p many
for i in $(seq 1 50); do printf 'pub fn f%s() {\n    1;\n}\n' "$i" > "many/m$i.rs"; done
git add -A; git commit -qm many; git push -q origin main; git switch -q -c wide
for i in $(seq 1 50); do sed -i 's/1;/2;/' "many/m$i.rs"; done
t0=$SECONDS
check "facts: a 50-file diff lists every file" 0 '^50$' bash -c "'$F' --out-dir '$d/o10' | xargs grep -c '^- many/m[0-9]*\.rs: 2\$'"
check "facts: a 50-file diff finishes in under 60 s" 0 '^ok$' bash -c "[ $((SECONDS - t0)) -lt 60 ] && echo ok"
check "facts: imports no network module and calls no model" 1 '^$' grep -nE '^\s*(import|from)\s+(socket|urllib|http|requests|ssl|ftplib|smtplib|anthropic|openai)' "$F"
check "facts: calls only git" 1 '^$' grep -nE 'claude|curl|wget' "$F"
# SC-004: a staged verdict is read by the ledger readers unchanged
cat > "$d/autopilot.yml" <<'Y'
worktree_branch: wide
phase: 4-milestone M1
next_step: review
reviews:
  - review: A M1
    round: 1
    scope: M1
    head: abc1234
    snapshot: t
    verdict: "CHANGES: 1 MAJOR, F1 [MAJOR] src/a.rs:4 wrong"
handover: None.
escalation: None.
Y
check "staged verdict: brief.py reads the ledger unchanged" 0 '^reviews:$' "$S/brief.py" ledger "$d/autopilot.yml" M1
check "staged verdict: brief.py shows the verdict and finding lines" 0 'F1 \[MAJOR\] src/a\.rs:4' "$S/brief.py" ledger "$d/autopilot.yml" M1
check "staged verdict: checkpoint.sh reads the ledger unchanged" 2 '^PHASE 4-milestone M1$' env HOME="$d/home" "$S/checkpoint.sh" "Milestone M1 042" "$d/autopilot.yml"
cd "$d/wt"

# autopilot-tokens.py: a request that re-writes most of a large context counts as a rebuild; the
# first request, a cached one and a small one do not.
d="$(new_repo)"
msg() { printf '{"type":"assistant","message":{"id":"%s","model":"claude-x","usage":{"input_tokens":1,"cache_creation_input_tokens":%s,"cache_read_input_tokens":%s,"output_tokens":1}}}\n' "$@"; }
{ msg m1 40000 0; msg m2 500 40000; msg m3 41000 0; msg m3 41000 0; msg m4 9000 1000; } > "$d/s.jsonl"
check "autopilot-tokens counts one cache rebuild" 0 '^\| orchestrator \(main session\) \| x \| 4 \| [^|]+\| [^|]+\| [^|]+\| 1 \|' \
  "$S/autopilot-tokens.py" "$d/s.jsonl"
check "autopilot-tokens prices the rebuild's cache write" 0 '^\| orchestrator \(main session\) .*\| 51k \| 100% \|$' \
  "$S/autopilot-tokens.py" "$d/s.jsonl"
# --rebuilds lists each one with the idle time before it and what the request before it called.
tmsg() { printf '{"type":"assistant","timestamp":"2026-01-01T00:%s:00Z","message":{"id":"%s","model":"claude-x","content":[%s],"usage":{"input_tokens":1,"cache_creation_input_tokens":%s,"cache_read_input_tokens":%s,"output_tokens":1}}}\n' "$@"; }
gate='{"type":"tool_use","name":"Bash","input":{"command":"cd /w && X=1 scripts/dev/build-lock.sh mise run gate"}}'
{ tmsg 00 m1 '' 40000 0; tmsg 01 m2 "$gate" 500 40000; tmsg 01 m2 '{"type":"tool_use","name":"Edit","input":{}}' 500 40000
  tmsg 08 m3 '' 41000 0; tmsg 09 m4 '' 500 41000; tmsg 30 m5 '' 42000 0; } > "$d/r.jsonl"
check "autopilot-tokens --rebuilds names what a rebuild waited on" 0 '^\| orchestrator \(main session\) \| 41k \| 51k \| 7 \| Bash:build-lock.sh, Edit \|$' \
  "$S/autopilot-tokens.py" --rebuilds "$d/r.jsonl"
check "autopilot-tokens --rebuilds marks a rebuild after a turn ended" 0 '^\| orchestrator \(main session\) \| 42k \| 52k \| 21 \| \(turn ended\) \|$' \
  "$S/autopilot-tokens.py" --rebuilds "$d/r.jsonl"
check "autopilot-tokens --rebuilds totals them" 0 '2 rebuild\(s\), 104k cost_eq' \
  "$S/autopilot-tokens.py" --rebuilds "$d/r.jsonl"

# context.py: finds a unit's transcript by its description (the newest one) under a fake HOME,
# and reports the last request's context against the cap.
d="$(new_repo)"; cd "$d/wt"
proj="$d/home/.claude/projects/$(pwd -P | sed 's/[^A-Za-z0-9]/-/g')"
mkdir -p "$proj/s1/subagents"
cmsg() { printf '{"type":"assistant","message":{"id":"%s","model":"claude-x","usage":{"input_tokens":%s,"cache_creation_input_tokens":0,"cache_read_input_tokens":0,"output_tokens":1}}}\n' "$@"; }
{ cmsg a 200000; cmsg b 90000; } > "$proj/s1/subagents/agent-old.jsonl"
echo '{"description":"Milestone M2 042"}' > "$proj/s1/subagents/agent-old.meta.json"
{ cmsg c 100000; cmsg d 160000; } > "$proj/s1/subagents/agent-new.jsonl"
echo '{"description":"Milestone M2 042"}' > "$proj/s1/subagents/agent-new.meta.json"
touch -d '1 hour ago' "$proj/s1/subagents/agent-old.jsonl"
cmsg e 42000 > "$proj/s1.jsonl"
C="$S/context.py"
check "context reports the newest unit's last request" 3 '^CONTEXT 160000 OVER 150000$' env HOME="$d/home" "$C" Milestone M2 042
check "context honours the cap setting" 0 '^CONTEXT 160000 OK 200000$' env HOME="$d/home" AUTOPILOT_CONTEXT_CAP=200000 "$C" "Milestone M2 042"
check "context reports the main session" 0 '^CONTEXT 42000 OK' env HOME="$d/home" "$C"
check "context fails for an unknown unit" 2 'no transcript' bash -c "HOME='$d/home' '$C' 'Milestone M9 042' 2>&1"
cd "$ROOT"

# autopilot-tokens.py: a lone read-only call right after another counts as unbatched; the first of
# a run, a batched message and a write do not.
d="$(new_repo)"
tmsg() {  # tmsg <id> <tool json>...
  local id="$1"; shift; local blocks; blocks="$(IFS=,; echo "$*")"
  printf '{"type":"assistant","message":{"id":"%s","model":"claude-x","content":[%s],"usage":{"input_tokens":1,"cache_creation_input_tokens":0,"cache_read_input_tokens":0,"output_tokens":1}}}\n' "$id" "$blocks"
}
rd='{"type":"tool_use","name":"Read","input":{"file_path":"a"}}'
gr='{"type":"tool_use","name":"Bash","input":{"command":"grep -n x y"}}'
wr='{"type":"tool_use","name":"Bash","input":{"command":"cargo test"}}'
{ tmsg u1 "$rd"; tmsg u2 "$gr"; tmsg u3 "$rd"; tmsg u4 "$rd" "$gr"; tmsg u5 "$rd"; tmsg u6 "$wr"; tmsg u7 "$rd"; } > "$d/b.jsonl"
check "autopilot-tokens counts unbatched reads" 0 '^\| orchestrator \(main session\) \| x \| 7 \| [^|]+\| [^|]+\| [^|]+\| 0 \| 2 \|' \
  "$S/autopilot-tokens.py" "$d/b.jsonl"

check "autopilot-tokens classifies shell reads and writes" 0 '^ok$' python3 - "$S/autopilot-tokens.py" <<'PY'
import importlib.util, sys
spec = importlib.util.spec_from_file_location("t", sys.argv[1]); t = importlib.util.module_from_spec(spec)
spec.loader.exec_module(t)
cases = {"cd /a/b && git status -sb": True, "git -C d log --oneline": True, "env X=1 grep -n a b": True,
         "grep x f 2>/dev/null | sed -n 1,10p": True, "cat > f <<EOF": False, "find . -delete": False,
         "git branch -D x": False, "ls; cargo build": False, "sed -i s/a/b/ f": False, "mise run gate": False,
         "grep -n 'a|b -> c' f": True, 'grep -rn "a\\|b; c" .': True, 'echo "x" > f': False}
bad = [c for c, want in cases.items() if t.read_only_bash(c) != want]
print("ok" if not bad else "misclassified: %s" % bad)
PY

# checkpoint.sh: one call reports branch, changes, unmerged commits, the ledger and the context.
d="$(new_repo)"; cd "$d/wt"
proj="$d/home/.claude/projects/$(pwd -P | sed 's/[^A-Za-z0-9]/-/g')"
mkdir -p "$proj/s1/subagents"
printf '{"type":"assistant","message":{"id":"a","model":"claude-x","usage":{"input_tokens":170000,"cache_creation_input_tokens":0,"cache_read_input_tokens":0,"output_tokens":1}}}\n' > "$proj/s1/subagents/agent-u.jsonl"
echo '{"description":"Milestone M1 042"}' > "$proj/s1/subagents/agent-u.meta.json"
ledger specs/042-x/autopilot.yml wt 4-milestones; git add -A; git commit -qm "M1 work"; echo x > dirty.txt
K="$S/checkpoint.sh"
check "checkpoint exits OVER past the cap" 3 '^CONTEXT 170000 OVER' env HOME="$d/home" "$K" "Milestone M1 042" specs/042-x/autopilot.yml
check "checkpoint reports unmerged commits" 3 '^UNMERGED 1 commit' env HOME="$d/home" "$K" "Milestone M1 042" specs/042-x/autopilot.yml
check "checkpoint reports changed files" 3 '^  \?\? dirty\.txt' env HOME="$d/home" "$K" "Milestone M1 042" specs/042-x/autopilot.yml
check "checkpoint reports the ledger phase" 3 '^PHASE 4-milestones$' env HOME="$d/home" "$K" "Milestone M1 042" specs/042-x/autopilot.yml
check "checkpoint prints no escalation while it reads None" 0 '^ok$' bash -c \
  "out=\$(HOME='$d/home' AUTOPILOT_CONTEXT_CAP=900000 '$K' 'Milestone M1 042' specs/042-x/autopilot.yml) && ! grep -q '^OPEN_ESCALATION' <<<\"\$out\" && echo ok"
HANDOVER="M1: gate green, next review B." yaml_ledger specs/042-x/autopilot.yml wt 4-milestones "Which locale wins?"
check "checkpoint reports an open handover" 3 '^HANDOVER M1: gate green, next review B\.$' env HOME="$d/home" "$K" "Milestone M1 042" specs/042-x/autopilot.yml
check "checkpoint reports an open escalation" 3 '^OPEN_ESCALATION Which locale wins\?$' env HOME="$d/home" "$K" "Milestone M1 042" specs/042-x/autopilot.yml
check "checkpoint reports the next step" 3 '^NEXT open PR 2$' env HOME="$d/home" "$K" "Milestone M1 042" specs/042-x/autopilot.yml
cd "$ROOT"

# measure-skill.sh: tokens per role, and the delta against a ref (also one from before the split).
d="$(new_repo)"; cd "$d/wt"; M="$S/measure-skill.sh"; k=.claude/skills/speckit-autopilot
mkdir -p $k/phases $k/references $k/tests
printf -- '---\ndescription: %s\n---\n%s\n' "$(printf 'd%.0s' $(seq 1 39))" "$(printf 'o%.0s' $(seq 1 391))" > $k/SKILL.md
printf '%0400d' 0 > $k/unit.md; printf '%0800d' 0 > $k/phases/1-spec.md
printf '%0400d' 0 > $k/references/r.md; printf '%09000d' 0 > $k/README.md; printf '%09000d' 0 > $k/tests/t.md
git add -A; git commit -qm skill
check "measure-skill counts the description" 0 '^description +10$' "$M"
check "measure-skill counts SKILL.md for the orchestrator" 0 '^orchestrator +113$' "$M"
check "measure-skill adds unit.md to each phase file of an old layout" 0 '^unit:1-spec +300$' "$M"
check "measure-skill leaves README and tests out of on-demand" 0 '^on-demand +100$' "$M"
mkdir -p $k/rules $k/flows $k/tasks $k/rubrics
printf '%0400d' 0 > $k/rules/unit.md; printf '%0400d' 0 > $k/rules/context.md; printf '%0200d' 0 > $k/rules/waiting.md
printf '%0400d' 0 > $k/flows/choose.md; printf '%0400d' 0 > $k/flows/bug.md; printf '%0200d' 0 > $k/flows/switch.md
printf '%0800d' 0 > $k/tasks/bug.md; printf '%0400d' 0 > $k/rubrics/spec.md
check "measure-skill counts the two rule files every unit reads" 0 '^unit +200$' "$M"
check "measure-skill adds choose.md to each flow file" 0 '^flow:bug +200$' "$M"
check "measure-skill counts each task file alone" 0 '^task:bug +200$' "$M"
check "measure-skill puts other rules, the switch file and rubrics on demand" 0 '^on-demand +200$' "$M"
check "measure-skill shows the delta against a ref" 0 '^task:bug +0 +200 +\+200$' "$M" HEAD
check "measure-skill shows an old ref's rows as gone" 0 '^unit:1-spec +300 +0 +-300$' "$M" HEAD
check "measure-skill refuses an unknown ref" 2 'unknown ref' "$M" no-such-ref
cd "$ROOT"

# gate-hook.sh: the PreToolUse hook that enforces the hard rules inside an autopilot worktree.
hook() { jq -n --arg c "$1" --arg d "${2:-$PWD}" '{tool_input:{command:$c},cwd:$d}' | "$S/gate-hook.sh"; }
d="$(new_repo)"; cd "$d/wt"; export GH_FIXTURES="$d/fx"
check "hook ignores a branch without a ledger" 0 '' hook "gh pr merge 5 --admin"
ledger specs/042-x/autopilot.yml wt 4-milestones 11; git add -A; git commit -qm ledger
echo '{"headRefName":"wt"}' > "$d/fx/pr-12.json"; echo '{"headRefName":"other"}' > "$d/fx/pr-13.json"
check "hook blocks --delete-branch" 2 'never pass --delete-branch' hook "gh pr merge 11 --rebase --delete-branch"
check "hook blocks -d" 2 'never pass --delete-branch' hook "gh pr merge 11 -d"
check "hook reads -d only from the merge call's own arguments" 2 'use scripts/autopilot/wait-merge.sh' hook "test -d x; gh pr merge 11 --rebase"
check "hook blocks --admin" 2 'never merge with --admin' hook "gh pr merge 11 --admin"
check "hook blocks removing the worktree" 2 'never remove a worktree' hook "git worktree remove ."
check "hook allows a PR in the ledger" 0 '' hook "scripts/autopilot/wait-merge.sh 11"
check "hook blocks a direct merge of a PR in the ledger" 2 'use scripts/autopilot/wait-merge.sh' hook "test -d x && gh pr merge 11 --rebase"
check "hook blocks a direct merge of this branch's PR" 2 'use scripts/autopilot/wait-merge.sh' hook "gh pr merge 12 --rebase"
check "hook allows wait-merge.sh for this branch's PR" 0 '' hook "scripts/autopilot/wait-merge.sh 12"
check "hook allows wait-merge.sh --squash for this branch's PR" 0 '' hook "scripts/autopilot/wait-merge.sh 12 --squash"
check "hook allows gh pr merge --help" 0 '' hook "gh pr merge --help"
check "hook blocks a merge chained after --help" 2 'use scripts/autopilot/wait-merge.sh' hook "gh pr merge --help; gh pr merge 12"
check "hook blocks a merge on a later line" 2 'use scripts/autopilot/wait-merge.sh' hook "echo hi
gh pr merge 12"
check "hook blocks a merge after then" 2 'use scripts/autopilot/wait-merge.sh' hook "if true; then gh pr merge 12; fi"
check "hook allows merge text inside echo" 0 '' hook "gh pr view 12 && echo gh pr merge now"
check "hook allows quoted merge text" 0 '' hook "grep 'gh pr merge' notes.md"
check "hook blocks another flow's PR" 2 '#13 is not this flow' hook "gh pr comment 13 --body hi"
check "hook blocks waiting on another flow's PR" 2 '#13 is not this flow' hook "scripts/autopilot/wait-merge.sh 13"
check "hook blocks a merge through gh api" 2 'do not merge through gh api' hook "gh api -X PUT repos/o/r/pulls/11/merge"
check "hook allows pushing docs without a gate" 0 '' hook "git push -u origin wt"
echo 'fn main() {}' > main.rs; git add -A; git commit -qm code
check "hook allows pushing code no local gate saw: CI is the gate" 0 '' hook "git push -u origin wt"
check "hook blocks --force-with-lease" 2 'never force-push' hook "git push --force-with-lease -u origin HEAD"
check "hook blocks --force" 2 'never force-push' hook "git push --force origin wt"
check "hook blocks -f" 2 'never force-push' hook "git push -uf origin wt"
check "hook blocks a +refspec" 2 'never force-push' hook "git push origin +wt"
check "hook blocks a force push through git -C" 2 'never force-push' hook "git -C $d/wt push -f" "$d/wt"
check "hook allows a push whose branch name holds an f" 0 '' hook "git push -u origin fix-flag"
check "hook blocks a force push chained after a plain one" 2 'never force-push' hook "git push origin wt && git push --force origin wt"
check "hook blocks a force push after a git -c option" 2 'never force-push' hook "git -c push.default=current push -f"
check "hook allows --follow-tags" 0 '' hook "git push --follow-tags origin wt"
# The unit wait rule: a subagent's foreground call may not outlive its 5-minute prompt cache.
thook() { jq -n --arg c "$1" --arg d "${4:-$PWD}" --arg a "$2" --argjson t "$3" --argjson b "${5:-false}" '{tool_input:{command:$c,timeout:$t,run_in_background:$b},cwd:$d} + (if $a == "" then {} else {agent_id:$a} end)' | "$S/gate-hook.sh"; }
check "hook blocks a unit's long foreground call" 2 'may wait 250 s at most.*hold.sh' thook "mise run gate" u1 600000
check "hook allows a unit's short foreground call" 0 '^$' thook "cargo test -p x" u1 240000
check "hook allows a unit's hold" 0 '^$' thook "scripts/autopilot/hold.sh /tmp/log" u1 300000
check "hook allows a unit's long background call" 0 '^$' thook "mise run gate" u1 600000 "$PWD" true
check "hook leaves the orchestrator's long call alone" 0 '^$' thook "mise run gate" "" 600000
git clone -q "$d/wt" "$d/prep"; git -C "$d/prep" checkout -qb prep
check "hook ignores a long call outside any run" 0 '^$' thook "mise run gate" u1 600000 "$d/prep"
check "hook holds a prep unit in another worktree to the wait rule" 2 'may wait 250 s' env CLAUDE_PROJECT_DIR="$d/wt" bash -c "$(declare -f thook); S='$S' thook 'mise run gate' u1 600000 '$d/prep'"
# agent-hook.sh: a subagent of a run spawns the small agent types.
ahook() { jq -n --arg d "${3:-$PWD}" --arg a "$1" --arg t "$2" '{tool_input:(if $t == "" then {} else {subagent_type:$t} end),cwd:$d} + (if $a == "" then {} else {agent_id:$a} end)' | "$S/agent-hook.sh"; }
check "agent hook is silent before the agent types exist" 0 '^$' ahook u1 general-purpose
mkdir -p .claude/agents; echo worker > .claude/agents/autopilot-worker.md
check "agent hook blocks a unit spawning general-purpose" 2 "do not spawn 'general-purpose'.*autopilot-worker" ahook u1 general-purpose
check "agent hook blocks a unit spawning the default type" 2 "do not spawn 'general-purpose'" ahook u1 ""
check "agent hook allows the small types" 0 '^$' ahook u1 autopilot-worker
check "agent hook allows Explore" 0 '^$' ahook u1 Explore
check "agent hook never blocks the orchestrator" 0 '^$' ahook "" general-purpose
check "agent hook ignores a subagent outside any run" 0 '^$' ahook u1 general-purpose "$d/prep"
rm -rf .claude/agents
cd "$ROOT"

# context-hook.py: tells the caller its context passed the cap, on a ledger branch, without nagging.
d="$(new_repo)"; cd "$d/wt"; C="$S/context-hook.py"; export TMPDIR="$d/tmp" AUTOPILOT_CLOUD=0; mkdir -p "$TMPDIR" "$d/s1/subagents"
usage() { printf '{"type":"assistant","message":{"id":"%s","model":"claude-x","usage":{"input_tokens":%s,"cache_creation_input_tokens":0,"cache_read_input_tokens":0,"output_tokens":1}}}\n' "$1" "$2"; }
usage a 170000 > "$d/s1/subagents/agent-u1.jsonl"; usage a 90000 > "$d/s1/subagents/agent-u2.jsonl"; usage a 160000 > "$d/s1.jsonl"
chook() { jq -n --arg t "$d/s1.jsonl" --arg c "$PWD" --arg a "${1:-}" '{transcript_path:$t,cwd:$c,session_id:"s1"} + (if $a == "" then {} else {agent_id:$a} end)' | "$C"; }
check "context hook is silent without a ledger" 0 '^$' chook u1
ledger specs/042-x/autopilot.yml wt 4-milestones
check "context hook tells a unit over the cap to hand over" 0 'additionalContext.*170000 tokens.*STATUS: HANDOVER' chook u1
check "context hook does not repeat at the same size" 0 '^$' chook u1
usage b 185000 >> "$d/s1/subagents/agent-u1.jsonl"
check "context hook waits for a full step of growth" 0 '^$' chook u1
usage c 195000 >> "$d/s1/subagents/agent-u1.jsonl"
check "context hook repeats after the context grew a step" 0 '195000 tokens' chook u1
check "context hook is silent under the cap" 0 '^$' chook u2
check "context hook tells the orchestrator to suggest /clear" 0 '160000 tokens.*/speckit-autopilot resume.*do not call .AskUserQuestion' chook
check "context hook honours the cap override" 0 '90000 tokens, over the 50000 cap' env AUTOPILOT_CONTEXT_CAP=50000 bash -c "$(declare -f chook); d='$d' C='$C' chook u2"
git clone -q "$d/wt" "$d/prep" 2>/dev/null; git -C "$d/prep" checkout -qb prep
usage a 240000 > "$d/s1/subagents/agent-p1.jsonl"
pchook() { jq -n --arg t "$d/s1.jsonl" --arg c "$d/prep" '{transcript_path:$t,cwd:$c,session_id:"s1",agent_id:"p1"}' | "$C"; }
check "context hook is silent in a worktree outside any run" 0 '^$' pchook
check "context hook tells a prep unit in another worktree to hand over" 0 '240000 tokens.*STATUS: HANDOVER' env CLAUDE_PROJECT_DIR="$d/wt" bash -c "$(declare -f pchook); d='$d' C='$C' pchook"
usage a 150000 > "$d/s1.jsonl"
check "context hook: cloud orchestrator is silent under 180k" 0 '^$' env AUTOPILOT_CLOUD=1 bash -c "$(declare -f chook); d='$d' C='$C' chook"
usage a 185000 > "$d/s1.jsonl"
check "context hook: cloud orchestrator default cap is 180k, with a hard handover" 0 '185000 tokens, over the 180000 cap.*Handover.*commit, push.*fresh thread.*/speckit-autopilot resume.*stop' env AUTOPILOT_CLOUD=1 bash -c "$(declare -f chook); d='$d' C='$C' chook"
rm -f "$TMPDIR"/autopilot-context-s1
check "context hook: cloud orchestrator cap can be overridden" 0 'over the 100000 cap' env AUTOPILOT_CLOUD=1 AUTOPILOT_ORCH_CAP=100000 bash -c "$(declare -f chook); d='$d' C='$C' chook"
rm -f "$TMPDIR"/autopilot-context-s1
mv specs/042-x/autopilot.yml specs/042-x/elsewhere.txt
check "context hook: cloud main thread fires without a ledger" 0 '185000 tokens.*Handover' env AUTOPILOT_CLOUD=1 bash -c "$(declare -f chook); d='$d' C='$C' chook"
rm -f "$TMPDIR"/autopilot-context-s1
check "context hook: local orchestrator without a ledger stays silent" 0 '^$' chook
mv specs/042-x/elsewhere.txt specs/042-x/autopilot.yml
usage a 160000 > "$d/s1.jsonl"
check "context hook ignores a missing transcript" 0 '^$' chook nope
check "ask.md skips AskUserQuestion over the cap" 0 'do not call' grep -A3 'Restart small' "$ROOT/.claude/skills/speckit-autopilot/tasks/ask.md"

# Supervised escalation prose (US2 AC1-AC3, FR-010, FR-011b, FR-013, SC-003): tasks/ask.md and tasks/resume.md.
AK="$ROOT/.claude/skills/speckit-autopilot/tasks/ask.md"; RM="$ROOT/.claude/skills/speckit-autopilot/tasks/resume.md"
check "speckit-autopilot documents the supervised argument" 0 'supervised' grep -n -i 'trailing `supervised`' "$ROOT/.claude/skills/speckit-autopilot/SKILL.md"
check "supervised.md: the ledger line is the one supervised.sh matches" 0 '^ok$' bash -c "grep -qF 'supervised: true' '$ROOT/.claude/skills/speckit-autopilot/rules/supervised.md' && grep -qF 'supervised: true' '$S/supervised.sh' && echo ok"
check "ask.md: a supervised run asks through supervised.sh" 0 '^ok$' bash -c "grep -q 'supervised.sh <ledger>' '$AK' && grep -q 'exits 0' '$AK' && echo ok"
check "ask.md: supervised sends the banner, no AskUserQuestion, ends the turn" 0 '^ok$' bash -c "grep -qi 'no .AskUserQuestion' < <(grep -A3 'Supervised?' '$AK' | tr -s ' \n' '  ') && grep -qi 'end the turn' < <(grep -A3 'Supervised?' '$AK' | tr -s ' \n' '  ') && echo ok"
check "ask.md: no ledger or not supervised keeps asking as before" 0 '^ok$' bash -c "grep -qi 'No ledger yet or not supervised: ask as below' < <(tr -s ' \n' '  ' < '$AK') && echo ok"
check "ask.md: the answer returns as resume <answer>" 0 '^ok$' bash -c "grep -q 'resume <answer>' '$AK' && echo ok"
check "ask.md: a supervised run sends no notification, its parent does" 0 '^ok$' bash -c "grep -qi 'no notification (the parent session sends the only one)' < <(grep -A5 'Supervised?' '$AK' | tr -s ' \n' '  ') && echo ok"
check "ask.md: an unsupervised run still notifies" 0 '^ok$' bash -c "grep -qi 'ask as below, notification included' < <(tr -s ' \n' '  ' < '$AK') && echo ok"
check "supervised.md: says who notifies" 0 'Who notifies' grep -n 'Who notifies' "$ROOT/.claude/skills/speckit-autopilot/rules/supervised.md"
check "ask.md: supervised, answer.sh records the answer" 0 '^ok$' bash -c "grep -q 'answer.sh. records the answer' '$AK' && echo ok"
check "resume.md: resume <answer> calls answer.sh then continues" 0 '^ok$' bash -c "grep -q 'resume <answer>' '$RM' && grep -q 'answer.sh <ledger>' '$RM' && grep -qi 'apply the answer' '$RM' && echo ok"
check "resume.md: a refused batch is relayed and a repeat is ignored" 0 '^ok$' bash -c "grep -q 'Exit 2' '$RM' && grep -q 'ignored: no open escalation' '$RM' && echo ok"
check "resume.md: resume alone re-sends the banner and ends the turn" 0 '^ok$' bash -c "grep -qi 'resume. alone.*banner again and end the turn' < <(tr -s ' \n' '  ' < '$RM') && echo ok"
check "resume.md: run-status.sh reports the run as asking" 0 '^ok$' bash -c "grep -q 'run-status.sh --json. reports a run as .asking. with the question' < <(tr -s ' \n' '  ' < '$RM') && echo ok"

# The same hook: after three requests in a row that each made one read-only call, it says to batch.
tuse() {  # tuse <id> <context> <tool json>...
  local id="$1" ctx="$2"; shift 2; local blocks; blocks="$(IFS=,; echo "$*")"
  printf '{"type":"assistant","message":{"id":"%s","model":"claude-x","content":[%s],"usage":{"input_tokens":%s,"cache_creation_input_tokens":0,"cache_read_input_tokens":0,"output_tokens":1}}}\n' "$id" "$blocks" "$ctx"
}
gr='{"type":"tool_use","name":"Bash","input":{"command":"grep -n x y"}}'
rd='{"type":"tool_use","name":"Read","input":{"file_path":"a"}}'
wr='{"type":"tool_use","name":"Bash","input":{"command":"cargo test"}}'
sub="$d/s1/subagents"
{ tuse a 90000 "$gr"; tuse b 90000 "$rd"; } > "$sub/agent-b1.jsonl"
check "batching: two lone reads are not yet a run" 0 '^$' chook b1
tuse c 91000 "$gr" >> "$sub/agent-b1.jsonl"
check "batching: three lone reads in a row" 0 'autopilot batching: your last 3 calls.*91000 tokens.*Explore' chook b1
tuse e 92000 "$gr" >> "$sub/agent-b1.jsonl"
check "batching: quiet right after it spoke" 0 '^$' chook b1
for i in 1 2 3 4 5 6 7; do tuse "q$i" 93000 "$gr"; done >> "$sub/agent-b1.jsonl"
check "batching: speaks again after eight more requests" 0 'autopilot batching: your last 11 calls' chook b1
{ tuse a 90000 "$gr"; tuse b 90000 "$gr"; tuse c 90000 "$rd" "$gr"; tuse e 90000 "$gr"; tuse f 90000 "$rd"; } > "$sub/agent-b2.jsonl"
check "batching: a batched message ends the run" 0 '^$' chook b2
{ tuse a 90000 "$gr"; tuse b 90000 "$wr"; tuse c 90000 "$gr"; tuse e 90000 "$rd"; } > "$sub/agent-b3.jsonl"
check "batching: a build is not a read" 0 '^$' chook b3
{ tuse a 20000 "$gr"; tuse b 20000 "$gr"; tuse c 20000 "$gr"; } > "$sub/agent-b4.jsonl"
check "batching: silent while the context is small" 0 '^$' chook b4
check "batching: honours the context setting" 0 'autopilot batching' env AUTOPILOT_BATCH_CTX=10000 bash -c "$(declare -f chook); d='$d' C='$C' chook b4"
{ tuse a 90000 "$gr"; tuse b 90000 "$gr"; } > "$sub/agent-b5.jsonl"
check "batching: honours the run setting" 0 'your last 2 calls' env AUTOPILOT_BATCH_RUN=2 bash -c "$(declare -f chook); d='$d' C='$C' chook b5"
{ tuse a 170000 "$gr"; tuse b 170000 "$gr"; tuse c 170000 "$gr"; } > "$sub/agent-b6.jsonl"
check "batching and the cap in one message" 0 'autopilot batching.*autopilot context: 170000' chook b6
git mv -q specs/042-x/autopilot.yml specs/042-x/elsewhere.txt 2>/dev/null || mv specs/042-x/autopilot.yml specs/042-x/elsewhere.txt
{ tuse a 90000 "$gr"; tuse b 90000 "$gr"; tuse c 90000 "$gr"; } > "$sub/agent-b7.jsonl"
check "batching: silent without a ledger" 0 '^$' chook b7
unset TMPDIR; cd "$ROOT"

# hold.sh: comes back when the log has its result line or the hold time passed, counts the holds
# per file, and says STOP once more holds would cost more than a rebuild.
d="$(new_repo)"; H="$S/hold.sh"
hold() { env TMPDIR="$d" AUTOPILOT_HOLD_SECS=1 "$H" "$@"; }
printf 'building\nGATE_EXIT=0\n' > "$d/done.log"; echo building > "$d/run.log"
check "hold reports a finished log at once" 0 '^DONE GATE_EXIT=0$' hold "$d/done.log"
check "hold comes back while the log has no result" 0 '^HOLD 1/10$' hold "$d/run.log"
check "hold counts the holds on one file" 0 '^HOLD 2/10$' hold "$d/run.log"
check "hold says stop at the limit" 3 '^STOP 2/2$' env AUTOPILOT_HOLD_MAX=2 TMPDIR="$d" AUTOPILOT_HOLD_SECS=1 "$H" "$d/run.log"
check "hold holds on a file nothing writes" 0 '^HOLD 1/10$' hold "$d/no-such-file"
check "hold --long has its own limit" 0 '^HOLD 1/12$' hold --long "$d/long.log"
check "hold takes a pattern" 0 '^DONE building$' hold "$d/run.log" '^build'
(sleep 1; echo "WAIT_EXIT=7" >> "$d/late.log") &
check "hold sees a result that arrives during the hold" 0 '^DONE WAIT_EXIT=7$' env TMPDIR="$d" AUTOPILOT_HOLD_SECS=20 "$H" "$d/late.log"
wait
echo "GATE_EXIT=1" >> "$d/run.log"
check "hold reports a red gate's exit code" 0 '^DONE GATE_EXIT=1$' hold "$d/run.log"
echo building > "$d/again.log"; hold "$d/again.log" >/dev/null; echo "GATE_EXIT=0" >> "$d/again.log"
hold "$d/again.log" >/dev/null; echo building > "$d/again.log"
check "hold starts counting again after DONE" 0 '^HOLD 1/10$' hold "$d/again.log"
echo building > "$d/run.log"; hold "$d/run.log" >/dev/null
sleep 4
check "hold forgets a count older than three hold times" 0 '^HOLD 1/10$' hold "$d/run.log"

# brief.py ledger: the state in full, of the history only the rows that name the milestone.
d="$(mktemp -d "$tmp/ledger.XXXX")"
cat > "$d/autopilot.yml" <<'Y'
worktree_branch: wt
phase: 4-milestone M2
prs:
  - pr: 11
    purpose: Spec
    state: merged
    sha: abc
decisions:
  - id: D1
    phase: clarify
    question: old question
    answer: old answer
  - id: D2
    phase: 4-milestone M2
    question: mine
    answer: yes
  - id: D3
    phase: 4-milestone M21
    question: not mine
    answer: no
handover: T031 done; next T032.
escalation: |
  None.

  Resolved 2026-01-02: disk was full.
followups:
  - a defect elsewhere (M1 review A)
  - another one
Y
B="$S/brief.py"
check "brief ledger: state fields in full" 0 '^ok$' bash -c "out=\$('$B' ledger '$d/autopilot.yml' M2); grep -q '^phase: 4-milestone M2' <<<\"\$out\" && grep -q 'pr: 11' <<<\"\$out\" && grep -q '^handover: T031 done; next T032' <<<\"\$out\" && echo ok"
check "brief ledger: the milestone's history items, under the list head" 0 '^ok$' bash -c "out=\$('$B' ledger '$d/autopilot.yml' M2); grep -q 'id: D2' <<<\"\$out\" && grep -q '^decisions:' <<<\"\$out\" && echo ok"
check "brief ledger: leaves out other milestones' items" 0 '^ok$' bash -c "out=\$('$B' ledger '$d/autopilot.yml' M2); ! grep -qE 'id: D1|id: D3' <<<\"\$out\" && echo ok"
check "brief ledger: counts what it left out and says how to get it" 0 '^# \(2 other item\(s\) not shown: schema.sh json .*autopilot.yml \| jq \.decisions\)$' "$B" ledger "$d/autopilot.yml" M2
check "brief ledger: no milestone, no history items" 0 '^# \(3 item\(s\) not shown: .*jq \.decisions\)$' "$B" ledger "$d/autopilot.yml"
check "brief ledger: a resolved escalation is not open" 0 '^ok$' bash -c "out=\$('$B' ledger '$d/autopilot.yml'); grep -q '^(1 resolved, not shown)' <<<\"\$out\" && ! grep -q 'disk was full' <<<\"\$out\" && echo ok"

# read-hook.sh: on a ledger branch, blocks a Read without limit of a long file or a grown ledger.
d="$(new_repo)"; cd "$d/wt"; RH="$S/read-hook.sh"
seq 1 500 > long.rs; seq 1 50 > short.rs; seq 1 500 > shot.png
rhook() {  # rhook <file> [<limit>]
  jq -cn --arg f "$1" --arg l "${2:-}" --arg cwd "$PWD" \
    '{cwd: $cwd, tool_name: "Read", tool_input: ({file_path: $f} + (if $l == "" then {} else {limit: ($l | tonumber)} end))}' | "$RH"
}
check "read hook is silent off a ledger branch" 0 '^$' rhook "$PWD/long.rs"
ledger specs/042-x/autopilot.yml wt 4-milestone 11
check "read hook blocks a whole Read of a long file" 2 'long.rs has 500 lines.*limit: 500' rhook "$PWD/long.rs"
check "read hook passes a Read with a limit" 0 '^$' rhook "$PWD/long.rs" 500
check "read hook passes a short file" 0 '^$' rhook "$PWD/short.rs"
check "read hook passes an image" 0 '^$' rhook "$PWD/shot.png"
check "read hook passes a missing file" 0 '^$' rhook "$PWD/nope.rs"
check "read hook honours the line limit setting" 2 'short.rs has 50 lines' env AUTOPILOT_READ_LINES=40 bash -c "$(declare -f rhook); RH='$RH' rhook '$PWD/short.rs'"
check "read hook passes a young ledger" 0 '^$' rhook "$PWD/specs/042-x/autopilot.yml"
seq 1 100 >> specs/042-x/autopilot.yml
check "read hook sends a grown ledger to brief.py" 2 'ledger has 1[0-9][0-9] lines.*brief.py ledger' rhook "$PWD/specs/042-x/autopilot.yml"
mkdir -p .claude/skills/x; seq 1 500 > .claude/skills/x/unit.md
check "read hook passes the skill's own files" 0 '^$' rhook "$PWD/.claude/skills/x/unit.md"
git clone -q . "$d/prep"; git -C "$d/prep" checkout -qb prep; seq 1 500 > "$d/prep/long.rs"
check "read hook ignores a worktree outside any run" 0 '^$' bash -c "cd '$d/prep' && $(declare -f rhook); RH='$RH' rhook '$d/prep/long.rs'"
check "read hook covers a prep unit in another worktree" 2 'long.rs has 500 lines' env CLAUDE_PROJECT_DIR="$PWD" bash -c "cd '$d/prep' && $(declare -f rhook); RH='$RH' rhook '$d/prep/long.rs'"
cd "$ROOT"

# issue.sh: claims the issue a run starts from, refuses another flow's, closes it at handoff.
d="$(new_repo)"; export GH_FIXTURES="$d/fx"; I="$S/issue.sh"
echo '{"labels":[{"name":"bug"}],"assignees":[{"login":"me"}]}' > "$d/fx/issue-7.json"
echo '{"labels":[{"name":"in-progress"}],"assignees":[]}' > "$d/fx/issue-8.json"
echo '{"labels":[],"assignees":[{"login":"someone"}]}' > "$d/fx/issue-9.json"
check "issue start claims a free issue" 0 '^ISSUE_STARTED #7$' "$I" start 7 feat/x
check "issue start labels, assigns and comments the branch" 0 'add-label in-progress --add-assignee @me' cat "$d/fx/gh.log"
check "issue start names the branch" 0 'issue comment 7 --body .*`feat/x`' cat "$d/fx/gh.log"
check "issue start refuses an issue in progress" 1 '^ISSUE_TAKEN #8$' "$I" start 8 feat/x
check "issue start refuses an issue assigned to someone else" 1 '^ISSUE_TAKEN #9$' "$I" start 9 feat/x
check "issue start leaves a taken issue untouched" 0 '^ok$' bash -c "! grep -qE ' (8|9) ' '$d/fx/gh.log' && echo ok"
check "issue done closes it citing every PR" 0 '^ISSUE_CLOSED #7$' "$I" done 7 11 12
check "issue done lists the PRs" 0 'issue close 7 --reason completed --comment .*#11, #12\.' cat "$d/fx/gh.log"
check "issue done needs a PR" 2 'Usage: issue.sh' "$I" done 7
# Flow and effort labels: written on start, on a new issue and on a switch; older ones removed.
echo '{"labels":[{"name":"bug"},{"name":"flow:chore"},{"name":"effort:high"}],"assignees":[]}' > "$d/fx/issue-10.json"
: > "$d/fx/gh.log"
check "issue labels prints the issue's labels" 0 '^LABELS #10: bug, flow:chore, effort:high$' "$I" labels 10
check "issue labels says none on a bare issue" 0 '^LABELS #9: none$' "$I" labels 9
check "issue start writes the chosen flow and level" 0 '^ISSUE_STARTED #10$' "$I" start 10 feat/x bugfix low
check "issue start replaces the older flow and effort labels" 0 'issue edit 10 --add-label in-progress,flow:bugfix,effort:low --remove-label flow:chore,effort:high' cat "$d/fx/gh.log"
check "issue start creates the labels the repo lacks" 0 'label create flow:bugfix' cat "$d/fx/gh.log"
: > "$d/fx/gh.log"
check "issue flow moves the flow label" 0 '^ISSUE_FLOW #10 feature$' "$I" flow 10 feature
check "issue flow without a level keeps the effort label" 0 'issue edit 10 --add-label flow:feature --remove-label flow:chore$' cat "$d/fx/gh.log"
check "issue start refuses an unknown flow" 2 "unknown flow 'quick'" "$I" start 7 feat/x quick
check "issue start refuses an unknown effort" 2 "unknown effort 'medium'" "$I" start 7 feat/x bug medium
echo body > "$d/body.md"; : > "$d/fx/gh.log"
check "issue new opens the run's issue" 0 '^ISSUE_NEW #42$' "$I" new feat/x "Fix the flaky test" "$d/body.md" chore low
check "issue new labels and claims it" 0 'issue create --title Fix the flaky test .*--assignee @me --label in-progress,flow:chore,effort:low' cat "$d/fx/gh.log"
check "issue new marks a bugfix as a bug" 0 '^ISSUE_NEW #42$' "$I" new feat/x "Scrollback lost" "$d/body.md" bugfix
check "issue new adds the bug label beside the flow" 0 '--label in-progress,flow:bugfix,bug$' cat "$d/fx/gh.log"
check "issue new marks a feature as an enhancement" 0 '^ISSUE_NEW #42$' "$I" new feat/x "Folders" "$d/body.md" feature high
check "issue new adds the enhancement label" 0 '--label in-progress,flow:feature,effort:high,enhancement$' cat "$d/fx/gh.log"
check "issue new names the branch" 0 'issue comment 42 --body .*`feat/x`' cat "$d/fx/gh.log"
check "issue flow stops when the issue cannot be read" 2 '^$' bash -c "'$I' flow 99 bug 2>/dev/null"
IY="$d/issue.yml"; "$S/schema.sh" new issue flow=bug effort=low >"$IY"; : > "$d/fx/gh.log"
check "issue file opens an issue from the template" 0 '^ISSUE_NEW #42$' "$I" file feat/x "$IY"
check "issue file labels flow and effort from the template" 0 'issue create --title ci\(autopilot\): a task in one line .*in-progress,flow:bug,effort:low,bug$' cat "$d/fx/gh.log"
check "issue file rejects a template with a missing field" 2 'invalid goal: missing' bash -c "grep -v '^goal:' '$IY' >'$d/issue-bad.yml'; '$I' file feat/x '$d/issue-bad.yml'"
check "issue new needs the body file" 2 'issue.sh new' "$I" new feat/x "t" "$d/none.md" chore

# Status: a board when configured, else one status comment that is posted, then edited.
cd "$ROOT"; : > "$d/fx/gh.log"; unset AUTOPILOT_PROJECT_ID
check "issue status posts the marked comment without a board" 0 '^ISSUE_STATUS #7 ci-waiting$' "$I" status 7 ci-waiting 11
check "issue status comment carries the marker, state and PR" 0 'issue comment 7 --body <!-- autopilot-status --> .*waiting on CI.*PR: #11' bash -c "tr '\\n' ' ' < '$d/fx/gh.log'"
echo '[{"id":55,"body":"<!-- autopilot-status -->\nold"}]' > "$d/fx/comments.json"; : > "$d/fx/gh.log"
check "issue status edits the existing comment" 0 '^ISSUE_STATUS #7 ci-green$' "$I" status 7 ci-green 11
check "issue status patches comment 55, posts no second" 0 'issues/comments/55' cat "$d/fx/gh.log"
check "issue status posts no second comment" 0 '^ok$' bash -c "! grep -q 'issue comment' '$d/fx/gh.log' && echo ok"
check "issue status refuses an unknown state" 2 "unknown state 'bogus'" "$I" status 7 bogus
echo '{"data":{"node":{"field":{"id":"F1","options":[{"id":"O1","name":"Todo"},{"id":"O2","name":"In progress"},{"id":"O3","name":"Done"}]}}}}' > "$d/fx/board.json"
: > "$d/fx/gh.log"; export AUTOPILOT_PROJECT_ID=PVT_1
check "issue status moves the issue on the board" 0 '^ISSUE_STATUS #7 pr-open$' "$I" status 7 pr-open 11
check "board: item added and In progress option set" 0 'addProjectV2ItemById.*updateProjectV2ItemFieldValue.* o=O2' bash -c "tr '\n' ' ' < '$d/fx/gh.log'"
check "board: no status comment when a board is set" 0 '^ok$' bash -c "! grep -q 'issues/7/comments' '$d/fx/gh.log' && echo ok"
: > "$d/fx/gh.log"
check "issue done sets the board to Done" 0 '^ISSUE_CLOSED #7$' "$I" done 7 11
check "board: done picks the Done option" 0 ' o=O3' cat "$d/fx/gh.log"
echo 'GraphQL: Your token has not been granted the required scopes (INSUFFICIENT_SCOPES)' > "$d/fx/graphql.fail"
check "board without the project scope escalates" 3 '^ISSUE_BOARD_NO_SCOPE' "$I" status 7 pr-open
rm -f "$d/fx/graphql.fail" "$d/fx/comments.json"; unset AUTOPILOT_PROJECT_ID

# The skill's own shape: SKILL.md routes, every step is a small file, each flow lists what it reads.
cd "$ROOT"; k=.claude/skills/speckit-autopilot; MAX_LINES=60
modules() { ls $k/SKILL.md $k/flows/*.md $k/tasks/*.md $k/rules/*.md $k/rubrics/*.md; }
too_long() { for f in $(modules); do n=$(wc -l < "$f"); [ "$n" -le "$MAX_LINES" ] || echo "$f $n"; done; }
none() { local out; out="$("$@")"; [ -z "$out" ] && echo none || echo "$out"; }
check "no skill module is over the line ceiling" 0 '^none$' none too_long
broken_links() {
  for f in $(modules) $k/phases/*.md $k/references/*.md $k/unit.md $k/README.md; do
    grep -o '](\([^)#]*\)' "$f" | sed 's/^](//' | grep -v '^http' | sort -u | while read -r l; do
      [ -e "$(dirname "$f")/$l" ] || echo "$f -> $l"
    done
  done
}
check "every link between skill files resolves" 0 '^none$' none broken_links
unlisted() {
  for f in $k/tasks/*.md $k/rules/*.md $k/rubrics/*.md $k/flows/*.md; do
    grep -qs "$(basename "$(dirname "$f")")/$(basename "$f")\|($(basename "$f"))" $(modules | grep -vx "$f") || echo "$f"
  done
}
check "every module is reachable from another" 0 '^none$' none unlisted
tasks_of() { grep -o '(\.\./tasks/[a-z-]*\.md)' "$k/flows/$1.md" | sed 's|.*/||; s|\.md)||' | sort -u | paste -sd' ' -; }
check "the bug flow reads only its own tasks" 0 '^bug gate pr red-ci$' tasks_of bug
check "the chore flow reads only its own tasks" 0 '^chore gate pr red-ci$' tasks_of chore
check "the bugfix flow skips spec, plan, tasks and close" 0 '^bugfix gate implement pr red-ci review review-rounds verify$' tasks_of bugfix
check "the feature flow reads every Spec Kit task" 0 '^clarify close gate implement milestone-format milestones plan pr red-ci review review-rounds spec tasks verify$' tasks_of feature
check "SKILL.md routes to every flow" 0 '^4$' bash -c "grep -o 'flows/\(bug\|bugfix\|feature\|chore\)\.md' $k/SKILL.md | sort -u | wc -l"
check "SKILL.md holds no rubric and no gate command" 0 '^ok$' bash -c "! grep -q 'mise run gate\|rubrics/\|BLOCKER' $k/SKILL.md && echo ok"
check "the labels table names every flow and effort label" 0 '^6$' bash -c "grep -o 'flow:bug\b\|flow:bugfix\|flow:feature\|flow:chore\|effort:high\|effort:low' $k/flows/choose.md | sort -u | wc -l"

# plan-drift.sh: the milestone's diff against the paths its tasks name.
d="$(new_repo)"; cd "$d/wt"
mkdir -p specs/001-x src; echo "# Spec" > specs/001-x/spec.md
cat > specs/001-x/tasks.md <<'MD'
# Tasks
- [ ] T001 Add the icon in src/icons.rs
- [ ] T002 Test it in tests/icons.rs
## Milestones
### M1 — Icon
- **Tasks**: T001–T002
MD
git add -A; git commit -qm plan; git push -q origin HEAD:main 2>/dev/null; git fetch -q origin
mkdir -p tests; echo a > src/icons.rs; echo b > src/stray.rs; git add -A; git commit -qm work
P="$S/plan-drift.sh"
check "plan-drift: a changed file no task names" 0 '^UNPLANNED src/stray.rs$' bash -c "'$P' specs/001-x M1 origin/main; true"
check "plan-drift: a planned file the diff lacks" 0 '^MISSING tests/icons.rs$' bash -c "'$P' specs/001-x M1 origin/main; true"
check "plan-drift: exits 1 on drift" 1 'UNPLANNED' "$P" specs/001-x M1 origin/main
check "plan-drift: an unknown milestone fails" 2 'no plan for M9' "$P" specs/001-x M9 origin/main
check "plan-drift: a note naming a longer path does not record" 1 'UNPLANNED src/stray.rs' bash -c "printf 'src/stray.rs.bak x\\ntests/icons.rs y\\n' > specs/001-x/drift-M1.md; '$P' specs/001-x M1 origin/main"
printf 'src/stray.rs — needed by the icon\ntests/icons.rs — covered in src/icons.rs\n' > specs/001-x/drift-M1.md
check "plan-drift: recorded reasons are accepted" 0 '^no plan drift for M1$' "$P" specs/001-x M1 origin/main

# supervised.sh: the marker, from the environment or the ledger.
d="$(new_repo)"; cd "$d/wt"
SV="$S/supervised.sh"; SC="$S/schema.sh"; ledger "$d/plain.yml" wt milestones; SUPERVISED=true ledger "$d/sup.yml" wt milestones
unset AUTOPILOT_SUPERVISED
check "supervised: exit 1 with neither marker" 1 '^$' "$SV" "$d/plain.yml"
check "supervised: exit 1 without a ledger" 1 '^$' "$SV"
check "supervised: the ledger field" 0 '^$' "$SV" "$d/sup.yml"
check "supervised: the variable" 0 '^$' env AUTOPILOT_SUPERVISED=1 "$SV" "$d/plain.yml"
check "supervised: the variable without a ledger" 0 '^$' env AUTOPILOT_SUPERVISED=yes "$SV"
check "supervised: 0 does not mark it" 1 '^$' env AUTOPILOT_SUPERVISED=0 "$SV" "$d/plain.yml"
check "supervised: empty does not mark it" 1 '^$' env AUTOPILOT_SUPERVISED= "$SV" "$d/plain.yml"

# answer.sh: the only writer of the answer rows.
A="$S/answer.sh"
esc_ledger() {  # esc_ledger <file> <escalation-text>; two earlier decisions, so the next is D3
  yaml_ledger "$1" wt milestones "$2"
}
ONE='- **Category**: 1 Product or scope decision
- **Question**: Which store?
- **Options**:
  1. SQLite (Recommended) — local
  2. Postgres — remote
- **Recommended**: SQLite — simple
- **Evidence**: spec.md
- **Banner**: sent 2026-11-10'
BATCH='- **Category**: 1 Product or scope decision
- **Banner**: sent 2026-11-10
### Q1
- **Question**: Which store?
- **Recommended**: SQLite — simple
### Q2
- **Question**: Which port?
- **Recommended**: 80 — usual'
l="$d/one.yml"; esc_ledger "$l" "$ONE"
check "answer: a single answer exits 0 and prints the row" 0 '^\| D3 \| milestones \| Which store\? \| Postgres \| user \|' "$A" "$l" "Postgres"
check "answer: the decision is D3 after D2, by user" 0 '^D1 D2 D3 user$' bash -c "'$SC' json '$l' | jq -r '([.decisions[].id] | join(\" \")) + \" \" + .decisions[2].by'"
check "answer: the escalation is None." 0 '^None\.$' bash -c "'$SC' json '$l' | jq -r .escalation"
check "answer: the field after it survives" 0 '^\[\]$' bash -c "'$SC' json '$l' | jq -c .followups"
before="$(cat "$l")"
check "answer: a second call is ignored" 3 '^ignored: no open escalation$' "$A" "$l" "Postgres"
check "answer: the ignored call leaves the ledger alone" 0 '^same$' bash -c "[ \"\$(cat '$l')\" = '$(sed "s/'/'\\\\''/g" <<<"$before")' ] && echo same"
l="$d/pipe.yml"; esc_ledger "$l" "$ONE"
check "answer: a pipe is escaped and newlines become spaces" 0 '\| a\\\|b c \| user \|' "$A" "$l" $'a|b\nc'
check "answer: the pipe answer is stored as typed" 0 '^a\|b,c$' bash -c "'$SC' json '$l' | jq -r '.decisions[2].answer' | paste -sd,"
l="$d/free.yml"; esc_ledger "$l" "Which flow fits?"
check "answer: a free-text escalation uses its first line" 0 '\| Which flow fits\? \| bug \|' "$A" "$l" bug
l="$d/none.yml"; esc_ledger "$l" "None."
check "answer: no open escalation exits 3" 3 '^ignored: no open escalation$' "$A" "$l" "x"
l="$d/batch.yml"; esc_ledger "$l" "$BATCH"
check "answer: a batch gets one row per question" 0 '^\| D3 .*Which store\? \| SQLite \| user .*' "$A" "$l" $'1. SQLite\n2: 8080'
check "answer: the second question's decision" 0 '^D4 Which port\? +8080$' bash -c "'$SC' json '$l' | jq -r '.decisions[3] | \"\(.id) \(.question) \(.answer)\"'"
l="$d/batch2.yml"; esc_ledger "$l" "$BATCH"; before="$(cat "$l")"
check "answer: a missing question number exits 2" 2 'missing answer to question 2' "$A" "$l" "1. SQLite"
check "answer: a repeated number exits 2" 2 'question 1 answered twice' "$A" "$l" $'1. a\n1. b\n2. c'
check "answer: a refused batch leaves the ledger alone" 0 '^same$' bash -c "[ \"\$(cat '$l')\" = '$(sed "s/'/'\\\\''/g" <<<"$before")' ] && echo same"
check "answer: a refused batch keeps the escalation open" 0 'Which port' bash -c "'$SC' json '$l' | jq -r .escalation"
check "answer: a wrapped batch answer joins its lines" 0 'SQLite and more' bash -c "'$A' '$l' \$'1. SQLite\nand more\n2. 80' | sed -n 1p"
# --by <who> (#1815 FR-005a)
l="$d/by.yml"; esc_ledger "$l" "$ONE"
check "answer --by supervisor: the By cell holds supervisor" 0 '^\| D3 \| milestones \| Which store\? \| Postgres \| supervisor \|' "$A" --by supervisor "$l" "Postgres"
l="$d/by2.yml"; esc_ledger "$l" "$BATCH"
check "answer --by supervisor: a batch writes it on every row" 0 '^2$' bash -c "'$A' --by supervisor '$l' \$'1. SQLite\n2. 80' >/dev/null; '$SC' json '$l' | jq '[.decisions[] | select(.by == \"supervisor\")] | length'"
l="$d/by3.yml"; esc_ledger "$l" "$ONE"
check "answer --by: no open escalation still exits 3" 3 '^ignored' "$A" --by supervisor "$d/none.yml" "x"
l="$d/by4.yml"; esc_ledger "$l" "$BATCH"
check "answer --by: a bad batch still exits 2" 2 'missing answer' "$A" --by supervisor "$l" '1. a'
check "answer --by: without a value is a usage error" 2 'usage' "$A" --by

# Code diffs use the single-agent review; the staged flow was dropped (specs/1804-staged-review/shadow.md).
RV="$ROOT/.claude/skills/speckit-autopilot/tasks/review.md"
check "review.md: code diffs use the single-agent review and point to shadow.md" 0 '^ok$' bash -c "grep -qi 'single-agent review' '$RV' && grep -q 'shadow.md' '$RV' && echo ok"
check "review.md: round 1 of an artifact review passes model opus explicitly" 0 '^ok$' bash -c "grep -q 'round 1 of an artifact review in the feature flow' '$RV' && grep -q 'model.: .\"opus\".' '$RV' && echo ok"
CL="$ROOT/.claude/skills/speckit-autopilot/rules/cloud.md"
DP="$ROOT/.claude/skills/speckit-autopilot/tasks/dispatch.md"
check "cloud.md: milestone, close-out and take-over threads run on Sonnet at low effort" 0 '^ok$' bash -c "grep -q 'milestone, close-out or take-over' '$CL' && grep -q 'Sonnet at low effort' '$CL' && echo ok"
check "dispatch.md: a FAILED planning unit on sonnet retries with model opus explicitly" 0 '^ok$' bash -c "grep -q 'planning unit.*sonnet.*retry once with .model: \"opus\"' '$DP' && echo ok"
check "dispatch.md: a FAILED implementation unit retries once on sonnet, then escalates" 0 '^ok$' bash -c "grep -q 'implementation unit: retry once as a fresh .\"sonnet\". unit.*escalate' '$DP' && echo ok"
check "dispatch.md: every dispatch passes the table's model" 0 '^ok$' bash -c "grep -q 'on every dispatch, whatever the session runs on' '$DP' && echo ok"
FL="$ROOT/.claude/skills/speckit-autopilot/flows"
SK="$ROOT/.claude/skills/speckit-autopilot"
# Prints "<flow> <phase>|<model cell>" for every phase-table row a unit executes.
unit_models() { local f; for f in feature bug bugfix chore plan; do awk -F'|' -v f="$f" '$3 ~ /^ unit $/ { gsub(/^ +| +$/, "", $2); print f " " $2 "|" $4 }' "$FL/$f.md"; done; }
export FL; export -f unit_models
check "flow tables: no unit's model is omitted or the session's" 0 '^ok$' bash -c '[ "$(unit_models | wc -l)" -ge 13 ] && ! grep -qiE "omit|session" < <(unit_models | cut -d"|" -f2) && echo ok'
check "flow tables: implementation units run on sonnet only" 0 '^ok$' bash -c 'rows="$(unit_models | grep -E "^(feature (Tasks|Milestone|Close)|bug Bug|bugfix Milestone|chore Chore|plan Tasks)")"; [ "$(wc -l <<<"$rows")" -eq 7 ] && ! grep -q opus < <(cut -d"|" -f2 <<<"$rows") && ! grep -qv "\"sonnet\"" < <(cut -d"|" -f2 <<<"$rows") && echo ok'
check "flow tables: planning units run on opus" 0 '^ok$' bash -c 'rows="$(unit_models | grep -E "^(feature (Spec|Clarify|Plan)|bugfix Bugfix|plan Plan)\|")"; [ "$(wc -l <<<"$rows")" -eq 5 ] && ! grep -qv "\"opus\"" < <(cut -d"|" -f2 <<<"$rows") && echo ok'
check "autopilot guidance: nothing dispatches by omitting the model" 1 '^$' grep -rnwE 'omit|omit:' "$SK/flows" "$SK/rules/phases.md" "$SK/tasks/dispatch.md"

# --- the YAML ledger readers (#2484) --------------------------------------------------------------
d="$(new_repo)"; cd "$d/wt"; export GH_FIXTURES="$d/fx"
mkdir -p specs/quick
yledger() {  # yledger <task state> <gate status> <gate text key> <gate text>
  cat >specs/quick/2026-12-14-7-y.autopilot.yml <<Y
flow: chore
issue: 7
worktree_branch: wt
phase: done
next_step: "hand off"
prs:
  - pr: 10
    purpose: Chore
    state: merged
tasks:
  - id: C
    unit: C unit
    state: $1
    gates:
      - gate: scoped-gate
        status: $2
        $3: "$4"
handover: None.
escalation: "Category 5: a question"
Y
}
yledger done run result "green"
YL=specs/quick/2026-12-14-7-y.autopilot.yml
pr_json "$d/fx" 10 MERGED > "$d/fx/pr-10.json"
git add -A; git commit -qm yl; git push -q origin HEAD:main
check "ledgers_of finds a YAML ledger by its branch" 0 "^$YL\$" loh ledgers_of .
check "phase_of reads a YAML ledger" 0 '^done$' loh phase_of "$YL"
check "ledger_prs reads a YAML ledger" 0 '^10$' loh ledger_prs "$YL"
check "next_step_of reads a YAML ledger" 0 '^hand off$' loh next_step_of "$YL"
check "ledger_note reads a YAML ledger's escalation" 0 '^Category 5: a question$' loh ledger_note "$YL" escalation
check "handoff passes a YAML ledger" 0 '^OK$' "$S/handoff-check.sh" "$YL"
yledger running run result "green"
check "handoff lists a YAML task that is not done" 1 'task C is running, not done' "$S/handoff-check.sh" "$YL"
yledger done run result ""
check "handoff lists a YAML gate without a result" 1 'task C: gate "scoped-gate" has no result or reason' "$S/handoff-check.sh" "$YL"
cp "$YL" "$YL.bak"; printf 'tasks: [unclosed\n  - x: "\n' >> "$YL"
check "handoff refuses a YAML ledger that does not parse" 1 'not readable YAML' "$S/handoff-check.sh" "$YL"
mv "$YL.bak" "$YL"
yledger done excluded reason "on demand"
git add -A; git commit -qm yl2; git push -q origin HEAD:main
FXS="$ROOT/scripts/tests/fixtures/schema"
sha="$(git rev-parse HEAD)"; sed "s/483fefbad/$sha/" "$FXS/done-valid.yml" | sed '/^  - pr: 2551/,/^    sha: 7a7a/d' > "$d/done.yml"
sed -i 's/pr: 2550/pr: 10/' "$d/done.yml"
check "handoff reads PRs and SHAs from a DONE message" 0 '^OK$' "$S/handoff-check.sh" "$YL" --done "$d/done.yml"
sed -i "s/sha: \"$sha\"/sha: \"1111111\"/" "$d/done.yml"
check "handoff lists a DONE sha that is not on main" 1 'sha 1111111 of PR #10 is not on origin/main' "$S/handoff-check.sh" "$YL" --done "$d/done.yml"
check "handoff rejects an invalid DONE message" 1 'done message: invalid prs\[0\].sha' "$S/handoff-check.sh" "$YL" --done "$FXS/done-bad-sha.yml"
# --- the YAML ledger writers and the readers on top of them (#2552) ------------------------------
d="$(new_repo)"; cd "$d/wt"; export GH_FIXTURES="$d/fx"; unset AUTOPILOT_SUPERVISED
SC="$S/schema.sh"
yaml_ledger "$d/e.yml" wt milestones "$ONE" 11
check "schema decision-add appends the next D row and prints its id" 0 '^D3$' "$SC" decision-add "$d/e.yml" plan "Which store?" "Postgres" supervisor "answered today"
check "schema decision-add keeps the ledger valid" 1 'invalid (tasks|slug|input|started)' "$SC" validate ledger "$d/e.yml"
check "schema decision-add: the row reads back" 0 '^supervisor Postgres$' bash -c "'$SC' json '$d/e.yml' | jq -r '.decisions[2] | \"\(.by) \(.answer)\"'"
check "schema escalation clear sets None." 0 '^None\.$' bash -c "'$SC' escalation '$d/e.yml' clear && '$SC' json '$d/e.yml' | jq -r .escalation"
check "schema escalation set takes a block" 0 '^a,b$' bash -c "'$SC' escalation '$d/e.yml' set \$'a\nb' && '$SC' json '$d/e.yml' | jq -r .escalation | paste -sd,"
check "schema escalation leaves the fields after it" 0 '^\[\]$' bash -c "'$SC' json '$d/e.yml' | jq -c .followups"
check "schema escalation needs clear or set" 2 'usage' "$SC" escalation "$d/e.yml" wipe

# checkpoint.sh, brief.py, resume.sh, context-hook.py
mkdir -p specs/quick
yaml_ledger specs/quick/2026-12-15-42-y.autopilot.yml wt milestones "Which locale wins?" 11
HANDOVER="M1: gate green" yaml_ledger specs/quick/2026-12-15-42-y.autopilot.yml wt milestones "Which locale wins?" 11
YK=specs/quick/2026-12-15-42-y.autopilot.yml
check "checkpoint reads a YAML ledger's phase" 2 '^PHASE milestones$' env AUTOPILOT_CONTEXT_CAP=900000 "$K" "none" "$YK"
check "checkpoint reads a YAML ledger's next step" 2 '^NEXT open PR 2$' env AUTOPILOT_CONTEXT_CAP=900000 "$K" "none" "$YK"
check "checkpoint reads a YAML ledger's handover" 2 '^HANDOVER M1: gate green$' env AUTOPILOT_CONTEXT_CAP=900000 "$K" "none" "$YK"
check "checkpoint reads a YAML ledger's escalation" 2 '^OPEN_ESCALATION Which locale wins\?$' env AUTOPILOT_CONTEXT_CAP=900000 "$K" "none" "$YK"
check "brief ledger: a YAML ledger shows its state lists in full" 0 '^ok$' bash -c "out=\$('$S/brief.py' ledger '$YK' M2); grep -q '^next_step: open PR 2' <<<\"\$out\" && grep -q 'pr: 11' <<<\"\$out\" && grep -q '^handover: M1: gate green' <<<\"\$out\" && echo ok"
yaml_ledger "$d/h.yml" wt milestones "None." 11
printf 'reviews:\n  - review: A M2\n    round: 1\n    scope: M2\n    head: abc1234\n    snapshot: t\n    verdict: ok\n  - review: A M1\n    round: 1\n    scope: M1\n    head: abc1234\n    snapshot: t\n    verdict: ok\n' >> "$d/h.yml"
check "brief ledger: a YAML history list keeps only the milestone's items" 0 '^ok$' bash -c "out=\$('$S/brief.py' ledger '$d/h.yml' M2); grep -q 'review: A M2' <<<\"\$out\" && ! grep -q 'review: A M1' <<<\"\$out\" && grep -q '^# (1 other item(s) not shown' <<<\"\$out\" && echo ok"
check "brief ledger: a YAML ledger without a milestone hides every history item" 0 '^# \(2 item\(s\) not shown: schema.sh json .*jq \.decisions\)$' "$S/brief.py" ledger "$d/h.yml"
check "resume finds a YAML ledger and its phase" 0 '^PHASE milestones$' "$S/resume.sh"
check "resume lists a YAML ledger's open escalation" 0 '^ESCALATION Which locale wins\?$' "$S/resume.sh"
check "resume names the YAML ledger's PR" 0 '^PR #11 ' "$S/resume.sh"
d2="$(new_repo)"; cd "$d2/wt"; seed="$(git rev-parse HEAD)"
yaml_ledger specs/quick/2026-12-15-42-y.autopilot.yml wt milestones None.
git add -A; git commit -qm "ledger on main"; git push -q origin HEAD:main; git reset -q --hard "$seed"; git fetch -q origin
check "resume falls back to a YAML ledger only on origin/main" 0 '^LEDGER-ON-MAIN specs/quick/2026-12-15-42-y.autopilot.yml' "$S/resume.sh"
git merge -q origin/main; sed -i 's/^phase: .*/phase: done/' specs/quick/2026-12-15-42-y.autopilot.yml
git commit -qam done; git push -q origin HEAD:main; git reset -q --hard "$seed"; git fetch -q origin
check "resume ignores a finished YAML ledger on origin/main" 2 '^NONE' "$S/resume.sh"
d="$(new_repo)"; cd "$d/wt"; C="$S/context-hook.py"
yaml_ledger specs/quick/2026-12-15-42-y.autopilot.yml wt milestones None.
check "context hook: a YAML ledger names the branch" 0 '^True$' python3 -c "import importlib.util as u; sp = u.spec_from_file_location('ch', '$C'); m = u.module_from_spec(sp); sp.loader.exec_module(m); print(m.names_branch('$PWD'))"
cd "$ROOT"

echo "autopilot: $cases case(s), $failures failure(s)"
[ "$failures" -eq 0 ]
