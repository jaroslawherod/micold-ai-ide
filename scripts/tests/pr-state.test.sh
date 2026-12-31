#!/usr/bin/env bash
# Drives scripts/autopilot/pr-state.sh with a `gh` stub that prints a JSON fixture.
set -uo pipefail

ROOT="$(git rev-parse --show-toplevel)"
S="$ROOT/scripts/autopilot/pr-state.sh"
failures=0
tmp="$(mktemp -d)"
trap 'rm -rf "$tmp"' EXIT
mkdir -p "$tmp/bin"
# `gh api` (the PR's timeline) prints $GH_READY, the ready_for_review times; every other call prints $GH_FIXTURE.
# Without $GH_READY, `gh api` fails as the real one does on an HTTP error: the error body on stdout, exit 1.
cat > "$tmp/bin/gh" <<'STUB'
#!/usr/bin/env bash
[ "$1" = api ] && f="$GH_READY" || f="$GH_FIXTURE"
[ -f "$f" ] && exec cat "$f"
[ "$1" = api ] && echo '{"message":"Server Error","status":"502"}'
exit 1
STUB
chmod +x "$tmp/bin/gh"
export PATH="$tmp/bin:$PATH" GH_FIXTURE="$tmp/pr.json" GH_READY="$tmp/ready"
export AUTOPILOT_NOW=1000000000   # 2001-09-09T01:46:40Z
unset AUTOPILOT_LIMIT_DRAFT AUTOPILOT_LIMIT_CI_RED

PUSH="2001-09-09T01:36:40Z"   # 600 s before now
LATE="2001-09-09T01:26:40Z"   # 1200 s before now

# fixture <state> <draft> <mergeable> <auto> <commit-date> <checks-json>
fixture() {
  jq -n --arg st "$1" --argjson d "$2" --arg m "$3" --argjson a "$4" --arg c "$5" --argjson k "$6" \
    '{state:$st,isDraft:$d,mergeable:$m,autoMergeRequest:$a,commits:[{committedDate:$c}],statusCheckRollup:$k}' > "$GH_FIXTURE"
}
# expect <name> <exit> <expected-line-prefix>
expect() {
  local out code
  out="$("$S" 7 2>&1)"; code=$?
  if [ "$code" = "$2" ] && [[ "$out" == "$3"* ]]; then echo "ok   $1"; else
    echo "FAIL $1: exit $code, got: $out (want $2, $3...)"; failures=$((failures + 1)); fi
}

OK_CHECK='[{"name":"ci complete","status":"COMPLETED","conclusion":"SUCCESS","completedAt":"'$PUSH'"}]'
RED_CHECK='[{"name":"test","status":"COMPLETED","conclusion":"FAILURE","completedAt":"'$PUSH'"}]'
RUN_CHECK='[{"name":"test","status":"IN_PROGRESS","conclusion":"","completedAt":"0001-01-01T00:00:00Z"}]'
CTX_PENDING='[{"__typename":"StatusContext","state":"PENDING"}]'
CTX_ERROR='[{"__typename":"StatusContext","state":"ERROR"}]'

fixture OPEN true MERGEABLE null "$PUSH" '[]'
expect "draft within limit" 0 "PR 7 STATE DRAFT DWELL 600 LIMIT 1800 OK"
fixture OPEN true MERGEABLE null "$LATE" '[]'
AUTOPILOT_LIMIT_DRAFT=900 expect "draft past an overridden limit is stuck" 1 "PR 7 STATE DRAFT DWELL 1200 LIMIT 900 STUCK ACTION ready"
fixture OPEN false MERGEABLE null "$PUSH" '[]'
expect "no checks for 10 min is stuck" 1 "PR 7 STATE CHECKLESS DWELL 600 LIMIT 300 STUCK"
fixture OPEN false MERGEABLE null "$PUSH" "$RUN_CHECK"
expect "ci running" 0 "PR 7 STATE CI-RUNNING DWELL 600 LIMIT 3600 OK"
fixture OPEN false MERGEABLE null "$PUSH" "$CTX_PENDING"
expect "status context pending" 0 "PR 7 STATE CI-RUNNING"
fixture OPEN false MERGEABLE null "$PUSH" "$CTX_ERROR"
expect "status context error" 0 "PR 7 STATE CI-RED"
fixture OPEN false MERGEABLE null "2001-09-09T01:36:40.123Z" "$RUN_CHECK"
expect "fractional seconds parse" 0 "PR 7 STATE CI-RUNNING DWELL 600"
echo '{"state":' > "$GH_FIXTURE"
expect "garbage json" 2 "PR 7 STATE UNKNOWN"
fixture OPEN false MERGEABLE null "$PUSH" "$RED_CHECK"
expect "ci red within limit" 0 "PR 7 STATE CI-RED DWELL 600 LIMIT 1800 OK"
fixture OPEN false MERGEABLE null "$LATE" '[{"name":"test","status":"COMPLETED","conclusion":"FAILURE","completedAt":"'$LATE'"}]'
AUTOPILOT_LIMIT_CI_RED=1000 expect "ci red past limit" 1 "PR 7 STATE CI-RED DWELL 1200 LIMIT 1000 STUCK ACTION fix"
fixture OPEN false CONFLICTING null "$LATE" "$OK_CHECK"
expect "conflicting beats green checks; dwell from the later of push and check" 0 "PR 7 STATE CONFLICTING DWELL 600 LIMIT 900 OK"
fixture OPEN false CONFLICTING null "$LATE" '[]'
expect "conflicting past 15 min" 1 "PR 7 STATE CONFLICTING DWELL 1200 LIMIT 900 STUCK ACTION update: git merge origin/main"
fixture OPEN false MERGEABLE '{"mergeMethod":"REBASE"}' "$PUSH" "$OK_CHECK"
expect "armed" 0 "PR 7 STATE ARMED DWELL 600 LIMIT 1800 OK"
fixture OPEN false MERGEABLE null "$LATE" '[{"name":"ci complete","status":"COMPLETED","conclusion":"SUCCESS","completedAt":"'$LATE'"}]'
expect "green unmerged past 10 min" 1 "PR 7 STATE GREEN DWELL 1200 LIMIT 600 STUCK ACTION merge"
fixture MERGED false UNKNOWN null "$LATE" "$OK_CHECK"
expect "merged is terminal" 0 "PR 7 STATE MERGED DWELL 0 LIMIT 0 OK ACTION none"
# #2849: the draft run's cancelled and red checks are not the ready pull request's result.
DRAFT_RUN='[{"name":"fmt + clippy","status":"COMPLETED","conclusion":"CANCELLED","detailsUrl":"https://x/actions/runs/60/job/1","completedAt":"'$PUSH'"},{"name":"draft checks","status":"COMPLETED","conclusion":"FAILURE","detailsUrl":"https://x/actions/runs/60/job/2","completedAt":"'$PUSH'"}]'
fixture OPEN false MERGEABLE null "$PUSH" "$(jq -c '. + [{"name":"test","status":"IN_PROGRESS","conclusion":"","detailsUrl":"https://x/actions/runs/71/job/1"}]' <<<"$DRAFT_RUN")"
expect "the full run running over a cancelled draft run" 0 "PR 7 STATE CI-RUNNING"
# A draft run that ended 3 h ago, then "ready for review" with no push: the wait starts when it is marked ready.
OLD="2001-09-08T22:46:40Z"   # 10800 s before now
OLD_DRAFT="$(sed "s/$PUSH/$OLD/g" <<<"$DRAFT_RUN")"
fixture OPEN false MERGEABLE null "$OLD" "$OLD_DRAFT"
echo "2001-09-09T01:45:00Z" > "$GH_READY"
expect "just marked ready: checkless, not yet stuck" 0 "PR 7 STATE CHECKLESS DWELL 100 LIMIT 300 OK"
printf '%s\n%s\n' "$OLD" "$PUSH" > "$GH_READY"
expect "no full run 10 min after the latest ready is stuck" 1 "PR 7 STATE CHECKLESS DWELL 600 LIMIT 300 STUCK"
rm -f "$GH_READY"
expect "an unreadable ready time is not stuck" 0 "PR 7 STATE CHECKLESS DWELL 0 LIMIT 300 OK"
echo "$OLD" > "$GH_READY"
fixture OPEN false MERGEABLE null "$OLD" "$(jq -c '. + [{"name":"test","status":"IN_PROGRESS","conclusion":"","startedAt":"'$PUSH'","detailsUrl":"https://x/actions/runs/71/job/1"}]' <<<"$OLD_DRAFT")"
expect "dwell from a running full check's start" 0 "PR 7 STATE CI-RUNNING DWELL 600 LIMIT 3600 OK"
fixture OPEN false MERGEABLE null "$OLD" "$(jq -c '. + [{"name":"test","status":"QUEUED","conclusion":"","startedAt":"0001-01-01T00:00:00Z","detailsUrl":"https://x/actions/runs/71/job/1"}]' <<<"$OLD_DRAFT")"
echo "$PUSH" > "$GH_READY"
expect "a queued full run counts from the ready time" 0 "PR 7 STATE CI-RUNNING DWELL 600 LIMIT 3600 OK"
rm -f "$GH_READY"
fixture OPEN false MERGEABLE null "$OLD" '[{"name":"test","status":"IN_PROGRESS","conclusion":"","startedAt":"'$PUSH'"}]'
expect "with no draft run too, a running check's start counts" 0 "PR 7 STATE CI-RUNNING DWELL 600 LIMIT 3600 OK"
fixture OPEN true MERGEABLE null "$LATE" '[]'
AUTOPILOT_LIMIT_DRAFT=900 expect "a stuck draft: the wait marks it ready" 1 "PR 7 STATE DRAFT DWELL 1200 LIMIT 900 STUCK ACTION ready: wait-merge.sh"

# #3391: a `labeled` run cancels the `opened` one; the cancelled run's checks stay on the head.
relabeled() { # relabeled <newer run's conclusion>
  jq -nc --arg t "$PUSH" --arg c "$1" 'def check($run; $n; $c): {name:$n,status:"COMPLETED",conclusion:$c,completedAt:$t,
    detailsUrl:"https://x/actions/runs/\($run)/job/1"};
    [check(80; "classify change"; "CANCELLED"), check(80; "ci complete"; "FAILURE"),
     check(81; "classify change"; $c), check(81; "ci complete"; $c)]'
}
fixture OPEN false MERGEABLE null "$PUSH" "$(relabeled SUCCESS)"
expect "a cancelled run a newer one replaced is not red" 0 "PR 7 STATE GREEN"
fixture OPEN false MERGEABLE null "$PUSH" "$(relabeled FAILURE)"
expect "the newer run's red still counts" 0 "PR 7 STATE CI-RED"
fixture OPEN false MERGEABLE null "$PUSH" "$(relabeled SUCCESS | jq -c 'map(select(.detailsUrl | contains("/80/")))')"
expect "a cancelled run nothing replaced is red" 0 "PR 7 STATE CI-RED"

rm -f "$GH_FIXTURE"
expect "gh failure" 2 "PR 7 STATE UNKNOWN"

[ "$failures" = 0 ] && echo "pr-state: all passed" || { echo "pr-state: $failures failed"; exit 1; }
