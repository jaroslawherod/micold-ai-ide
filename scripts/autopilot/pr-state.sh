#!/usr/bin/env bash
# Report which state a PR sits in, how long it has been there, and the action once it is stuck.
#
# Usage: pr-state.sh <pr>
# Prints one line:  PR <n> STATE <state> DWELL <s> LIMIT <s> <OK|STUCK> ACTION <action>
# Exit: 0 within its limit (or MERGED/CLOSED) · 1 stuck past its limit · 2 usage or gh failure.
#
# States, limits (seconds; override with AUTOPILOT_LIMIT_<STATE>, `-` as `_`) and actions are the table
# in rules/waiting.md. Dwell is measured from the latest of the head commit's date, a finished check and a
# started full check: an upper-bound proxy, as GitHub keeps no per-state timestamp. A ready PR that still
# carries a draft run's checks (#2849) also counts from its latest "ready for review" (the PR's timeline);
# when that cannot be read, it is not reported stuck.
# AUTOPILOT_NOW (epoch seconds) replaces the clock, for tests.
set -uo pipefail

pr="${1:?usage: pr-state.sh <pr>}"
now="${AUTOPILOT_NOW:-$(date +%s)}"
. "$(dirname "${BASH_SOURCE[0]}")/draft-runs.sh"

json="$(gh pr view "$pr" --json state,isDraft,mergeable,autoMergeRequest,statusCheckRollup,commits 2>/dev/null)" \
  || { echo "PR $pr STATE UNKNOWN gh failed" >&2; exit 2; }

# Marking a draft ready pushes nothing: without this time the wait would start when the draft run ended.
ready=""; ready_unknown=0
if jq -e '.state == "OPEN" and (.isDraft | not) and any((.statusCheckRollup // [])[]; .name == "draft checks")' <<<"$json" >/dev/null 2>&1; then
  ready="$(gh api "repos/{owner}/{repo}/issues/$pr/timeline?per_page=100" --paginate \
    -q '.[] | select(.event == "ready_for_review") | .created_at' 2>/dev/null | tail -n 1)" \
    || ready=""  # a failed `gh api` prints the error body on stdout
  [ -n "$ready" ] || ready_unknown=1
fi

# A draft run's checks are not a state of the ready PR (draft-runs.sh); they still count for the dwell.
parsed="$(jq -r --arg ready "$ready" "$FULL_CHECKS_JQ"'
  def ts: if . == null or . == "" or startswith("0001") then 0 else (sub("\\.[0-9]+Z$";"Z") | fromdateiso8601) end;
  (.statusCheckRollup // []) as $all
  | ($all | full_checks) as $c
  | ([$c[] | select((.conclusion // "") | IN("FAILURE","TIMED_OUT","CANCELLED","STARTUP_FAILURE"))
          , select((.state // "") | IN("FAILURE","ERROR"))]) as $red
  | ([$c[] | select((.status // "COMPLETED") != "COMPLETED"), select((.state // "") == "PENDING")]) as $run
  | (([.commits[-1].committedDate // "", $ready] + [$all[] | (.completedAt // "")] + [$c[] | (.startedAt // "")]) | map(ts) | max) as $since
  | (if .state != "OPEN" then .state
     elif .isDraft then "DRAFT"
     elif .mergeable == "CONFLICTING" then "CONFLICTING"
     elif ($c | length) == 0 then "CHECKLESS"
     elif ($red | length) > 0 then "CI-RED"
     elif ($run | length) > 0 then "CI-RUNNING"
     elif .autoMergeRequest != null then "ARMED"
     else "GREEN" end) as $s
  | "\($s) \($since)"' <<<"$json" 2>/dev/null)" || { echo "PR $pr STATE UNKNOWN unparsable gh output" >&2; exit 2; }
read -r state since <<<"$parsed"
[ -n "${state:-}" ] || { echo "PR $pr STATE UNKNOWN empty state" >&2; exit 2; }
[ "$ready_unknown" = 0 ] || since="$now"

case "$state" in
  DRAFT)       limit=1800; action="ready: wait-merge.sh marks it ready once its review covers the head, else escalate blocked" ;;
  CHECKLESS)   limit=300;  action="unblock: tasks/ci.md, no-checks section" ;;
  CI-RUNNING)  limit=3600; action="cancel and rerun: gh run cancel <run>, gh run rerun <run>, else escalate blocked" ;;
  CI-RED)      limit=1800; action="fix: tasks/red-ci.md, else escalate blocked" ;;
  CONFLICTING) limit=900;  action="update: git merge origin/main, resolve, cheap checks, fast-forward push" ;;
  ARMED)       limit=1800; action="merge: wait-merge.sh, else disarm and escalate blocked" ;;
  GREEN)       limit=600;  action="merge: wait-merge.sh" ;;
  *)           echo "PR $pr STATE $state DWELL 0 LIMIT 0 OK ACTION none"; exit 0 ;;
esac
var="AUTOPILOT_LIMIT_${state//-/_}"
limit="${!var:-$limit}"
dwell=$((now - since)); [ "$dwell" -lt 0 ] && dwell=0
verdict=OK; [ "$dwell" -gt "$limit" ] && verdict=STUCK
echo "PR $pr STATE $state DWELL $dwell LIMIT $limit $verdict ACTION $action"
[ "$verdict" = OK ]
