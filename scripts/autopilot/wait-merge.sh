#!/usr/bin/env bash
# Wait for a PR's `ci complete` check on its current head, then squash-merge it on green.
# Logs go to $AUTOPILOT_LOG_DIR, by default <worktree>/.autopilot/logs/ (${TMPDIR:-/tmp} outside a work tree).
#
# Usage: wait-merge.sh <pr> [--no-merge|--squash]
#   --squash   the default, kept for callers that name it: branches take main by merge, so the PR
#              lands as one squash commit (a rebase-merge cannot replay a merge from main)
#   --no-merge stop at green and merge nothing (the verdict guard is skipped)
# Tooling-only diffs: when `ci complete` is red, the diff is autopilot tooling only (diff-class.sh) and an
# optional local gate (scripts/dev/gate.sh / `mise run gate`, run by a human) is recorded for the head's tree, the merge proceeds with
# `--admin`, after SKIPPED-CI is printed, written to <log-dir>/pr-<pr>-skipped-checks.txt and commented on the
# PR. The caller records it in the ledger and the epic checklist. Any product change keeps the full CI requirement.
# A draft (#2849) cannot merge and its run reports no `ci complete`, so a draft is marked ready first (`gh pr ready`, which
# starts the full run without a push; `--no-merge` too, as it waits for that run). The draft run's checks are never read as
# the PR's result (draft-runs.sh): the wait is for the full run's `ci complete`, the tooling bypass included.
# Nor is a result, green or red, from before the PR was last marked ready, by this script or by anyone else (a
# `workflow_dispatch` run, an earlier ready period on the same head): the PR's timeline says when, and no check that
# started before it and has finished counts. A PR never marked ready from draft has no such time. While the timeline cannot
# be read, or does not show this script's own ready yet, nothing is reported, merged or bypassed (TIMEOUT at the cap).
# Before any merge it runs verdict-guard.sh: a head whose approved review covers another head is refused.
# Runs for as long as CI does, so start it detached and wait on its last line (see SKILL.md).
#
# Last line, and exit code:
#   READY <pr>                          printed once when the PR was a draft and is now marked ready
#   MERGED <pr> <merge-sha>          0  merged (or already merged)
#   GREEN <pr>                       0  green, --no-merge given
#   SKIPPED-CI <pr> <head> <checks>  printed before MERGED when a red CI was bypassed (tooling-only diff, local gate green)
#   RED <pr> <run-id> <log-file>     1  failed checks listed above it; failing log tail in <log-file>
#   CHECKLESS <pr> <reason>          3  no check at all after AUTOPILOT_CHECKLESS_AFTER seconds;
#                                       reason: conflicting | action_required <run-ids> | no-run
#   QUEUED <pr>                         the base branch requires a merge queue (#3131): printed once, then the wait goes on
#   MERGE-FAILED <pr> <message>      4  green, but `gh pr merge` refused, or the merge queue dropped the PR
#   CLOSED <pr>                      5  the PR was closed while waiting
#   DRAFT <pr> <message>             8  the PR is a draft and `gh pr ready` refused: mark it ready, run this again
#   VERDICT-REFUSED <pr> ...         7  green, but the review verdict does not cover the head (see verdict-guard.sh)
#   TIMEOUT <pr> <what>              6  no result within AUTOPILOT_MAX_WAIT seconds (default 6 h; gh failing, CI stuck).
#                                       Each wake after a timeout re-writes the orchestrator's cache (about 170k cost_eq at 100k of
#                                       context): a 2 h cap woke it four times in one run while CI sat queued for 2 h 44 min.
#
# Watcher file: .autopilot/watcher-<pr>.json (worktree) holds its pid and a beat (epoch seconds), rewritten on
# each poll and removed when the script exits with a terminal line; a SIGKILLed watcher leaves it, stale.
# Logs default to .autopilot/logs/ in the worktree, never /tmp (AUTOPILOT_LOG_DIR overrides).
#
# Never approves runs, closes, reopens or pushes: those stay with the caller.
set -uo pipefail

pr="${1:?usage: wait-merge.sh <pr> [--no-merge|--squash]}"
. "$(dirname "${BASH_SOURCE[0]}")/draft-runs.sh"
merge=1; method=--squash
case "${2:-}" in --no-merge) merge=0 ;; esac
poll="${AUTOPILOT_POLL:-20}"
checkless_after="${AUTOPILOT_CHECKLESS_AFTER:-300}"
max_wait="${AUTOPILOT_MAX_WAIT:-21600}"
top="$(git rev-parse --show-toplevel 2>/dev/null)"
state="${top:+$top/.autopilot}"
logdir="${AUTOPILOT_LOG_DIR:-${state:+$state/logs}}"
logdir="${logdir:-${TMPDIR:-/tmp}}"
mkdir -p "$logdir" 2>/dev/null
waited=0
watcher="${state:+$state/watcher-$pr.json}"
# A watcher beat: the pid and the poll's time, atomic so a reader never sees half a file.
beat() {
  [ -n "$watcher" ] || return 0
  mkdir -p "$state" 2>/dev/null && printf '{"pr": %s, "pid": %s, "beat": %s}\n' "$pr" "$$" "$(date +%s)" >"$watcher.tmp" \
    && mv -f "$watcher.tmp" "$watcher"
  return 0
}
[ -n "$watcher" ] && trap 'rm -f "$watcher" "$watcher.tmp"' EXIT

view() { gh pr view "$pr" --json "$1" -q "$2"; }
merged_line() { echo "MERGED $pr $(view mergeCommit '.mergeCommit.oid' 2>/dev/null)"; }
# `current`: the full run's checks, less the finished ones that started before $ready, when the PR was last marked ready
# from draft (empty: never, so all count). An unfinished check and a commit status always count.
ready=""
current_jq() {
  echo "$FULL_CHECKS_JQ def current: full_checks | [.[] | select(.status != \"COMPLETED\" or (.startedAt // \"\") >= \"$ready\")];"
}
# The current `ci complete` run on the head: a relabel re-run leaves a superseded one. A run not yet
# completed wins (a queued run may carry a zero startedAt); otherwise the latest started.
ci_state() {
  view statusCheckRollup \
    "$(current_jq)"' [.statusCheckRollup | current | .[] | select(.name=="ci complete")] | sort_by([(.status != "COMPLETED"), (.startedAt // "")]) | last
     | select(. != null) | "\(.status) \(.conclusion // "")"' 2>/dev/null
}
# Exits when the PR is no longer open; otherwise sleeps one poll, bounded by max_wait.
tick() {
  beat
  case "$(view state .state 2>/dev/null)" in
    MERGED) merged_line; exit 0 ;;
    CLOSED) echo "CLOSED $pr"; exit 5 ;;
  esac
  if [ "$waited" -ge "$max_wait" ]; then echo "TIMEOUT $pr $1"; exit 6; fi
  sleep "$poll"; waited=$((waited + poll))
}

any_checks() { [ "$(view statusCheckRollup "$(current_jq) .statusCheckRollup | current | length" 2>/dev/null)" -gt 0 ] 2>/dev/null; }

# Sets $marks to the times the PR was marked ready from draft, oldest first; waits while the timeline cannot be read (a
# failed `gh api` prints the error body on stdout, so only its exit status tells).
read_marks() {
  until marks="$(gh api "repos/{owner}/{repo}/issues/$pr/timeline?per_page=100" --paginate \
    -q '.[] | select(.event == "ready_for_review") | .created_at' 2>/dev/null)"; do
    tick "reading the PR's timeline"
  done
}

tick "before checks"
expected=0  # the ready times the timeline must hold: one more than before when this script marks the PR ready
if [ "$(view isDraft .isDraft 2>/dev/null)" = true ]; then
  read_marks; expected=$(($(grep -c . <<<"$marks") + 1))
  if ! err="$(gh pr ready "$pr" 2>&1)"; then
    echo "DRAFT $pr $(echo "$err" | grep -v '^\s*$' | sed -n 1p)"; exit 8
  fi
  echo "READY $pr"
fi
read_marks
while [ "$(grep -c . <<<"$marks")" -lt "$expected" ]; do
  tick "waiting for the timeline to show ready"
  read_marks
done
ready="$(tail -n 1 <<<"$marks")"
# `ci complete` needs every other job, so it appears only when they finish: while other checks run,
# keep waiting. Only a PR with no check at all (a draft run's aside, #2849) is checkless.
while [ -z "$(ci_state)" ]; do
  if [ "$waited" -ge "$checkless_after" ] && ! any_checks; then
    if [ "$(view mergeable .mergeable)" = CONFLICTING ]; then
      echo "CHECKLESS $pr conflicting"; exit 3
    fi
    branch="$(view headRefName .headRefName)"; head="$(view headRefOid .headRefOid)"
    if [ -z "$branch" ] || [ -z "$head" ]; then echo "TIMEOUT $pr gh pr view failing"; exit 6; fi
    pending="$(gh run list --branch "$branch" --limit 10 --json databaseId,conclusion,headSha \
      -q ".[] | select(.conclusion==\"action_required\" and .headSha==\"$head\") | .databaseId" | tr '\n' ' ')"
    if [ -n "$pending" ]; then echo "CHECKLESS $pr action_required ${pending% }"; exit 3; fi
    echo "CHECKLESS $pr no-run"; exit 3
  fi
  tick "waiting for ci complete to appear"
done

# A failed `ci complete` is not final while another run on the same head is still going: a second
# event (a recreated branch, a relabel) cancels the first run, and the newer run's `ci complete`
# appears only when its other jobs finish.
active_run() {
  local branch head
  branch="$(view headRefName .headRefName 2>/dev/null)"; head="$(view headRefOid .headRefOid 2>/dev/null)"
  [ -n "$branch" ] && [ -n "$head" ] || return 0
  gh run list --branch "$branch" --limit 10 --json databaseId,status,headSha \
    -q ".[] | select(.headSha==\"$head\" and (.status==\"in_progress\" or .status==\"queued\")) | .databaseId" 2>/dev/null
}
while :; do
  while :; do
    read -r status conclusion <<<"$(ci_state)"
    [ "${status:-}" = COMPLETED ] && break
    tick "waiting for ci complete to finish"
  done
  [ "$conclusion" = SUCCESS ] && break
  [ -n "$(active_run)" ] || break
  tick "waiting for a newer run on the same head"
done

# A red `ci complete` may be bypassed only for a tooling-only diff whose head tree a green local gate
# recorded. Never silent: the skipped checks are printed, written to a file and commented on the PR.
admin=""; skipped=""
tooling_bypass() {
  local self head tree stamps names class
  self="$(dirname "${BASH_SOURCE[0]}")"
  head="$(view headRefOid .headRefOid 2>/dev/null)"; [ -n "$head" ] || return 1
  git fetch -q origin "$(view headRefName .headRefName)" 2>/dev/null || return 1
  [ "$(git rev-parse FETCH_HEAD 2>/dev/null)" = "$head" ] || return 1
  class="$("$self/diff-class.sh" "$pr" "$head" 2>&1)" || return 1
  grep -q '^TOOLING ' <<<"${class##*$'\n'}" || return 1
  tree="$(git rev-parse "$head^{tree}" 2>/dev/null)" || return 1
  stamps="$(git rev-parse --git-path autopilot-gate-ok)"
  grep -qxF "$tree" "$stamps" 2>/dev/null || return 1
  names="$( { view statusCheckRollup "$checks | $bad | .name"
              view statusCheckRollup '.statusCheckRollup[] | select(.context != null and (.state=="FAILURE" or .state=="ERROR")) | .context'
              echo "ci complete"; } | paste -sd, -)"
  skipped="SKIPPED-CI $pr $head $names"; skipped_names="$names"
  return 0
}
# Announced only once the merge went through, so a failed merge leaves no false record.
announce_skip() {
  [ -n "$skipped" ] || return 0
  echo "$skipped"
  echo "$skipped" >"$logdir/pr-$pr-skipped-checks.txt"
  gh pr comment "$pr" --body "Merged past red CI: tooling-only diff, local gate green. Skipped checks: $skipped_names. Record it in the run ledger and the epic checklist." >/dev/null 2>&1 || true
}

if [ "$conclusion" != SUCCESS ]; then
  # The full run's checks only: a cancelled or red draft run on the same head is not this PR's result (#2849).
  checks="$(current_jq) .statusCheckRollup | current | .[]"
  bad='select(.name != null and .name != "ci complete" and (.conclusion // "") != ""
              and ([.conclusion] | inside(["SUCCESS","SKIPPED","NEUTRAL"]) | not))'
  echo "Failed checks:"
  view statusCheckRollup "$checks | $bad | \"- \(.name) \(.conclusion) \(.detailsUrl)\""
  view statusCheckRollup '.statusCheckRollup[] | select(.context != null and (.state=="FAILURE" or .state=="ERROR"))
    | "- \(.context) \(.state) \(.targetUrl // "")"'
  run="$( { view statusCheckRollup "$checks | $bad | .detailsUrl"
            view statusCheckRollup "$checks | select(.name==\"ci complete\") | .detailsUrl"; } \
    | grep -oE 'runs/[0-9]+' | sed -n 1p | cut -d/ -f2)"
  out="$logdir/pr-$pr-failed.log"
  if [ -n "$run" ]; then gh run view "$run" --log-failed 2>&1 | tail -200 >"$out"; else : >"$out"; fi
  if [ "$merge" -eq 1 ] && tooling_bypass; then
    admin=--admin
  else
    echo "RED $pr ${run:-none} $out"
    exit 1
  fi
fi

[ "$merge" -eq 0 ] && { echo "GREEN $pr"; exit 0; }
# The guard reads the head fresh; the merge is pinned to that head, so a push in between is refused.
guard="$("$(dirname "${BASH_SOURCE[0]}")/verdict-guard.sh" "$pr" 2>&1)"; gcode=$?
glast="$(tail -n 1 <<<"$guard")"
if [ "$gcode" -ne 0 ]; then
  case "$glast" in VERDICT-REFUSED*) echo "$glast" ;; *) echo "VERDICT-REFUSED $pr reviewed none current unknown re-review: guard failed: $glast" ;; esac
  exit 7
fi
case "$glast" in
  ALLOWED*|CARRIED*) head="${glast##* }" ;;
  UNGUARDED*) head="$(view headRefOid .headRefOid)" ;;
esac
if [ -z "${head:-}" ]; then
  echo "VERDICT-REFUSED $pr reviewed none current unknown re-review: guard gave no head ($glast)"; exit 7
fi
if ! err="$(gh pr merge "$pr" "$method" ${admin:+"$admin"} --match-head-commit "$head" 2>&1)"; then
  [ "$(view state .state)" = MERGED ] && { announce_skip; merged_line; exit 0; }
  echo "MERGE-FAILED $pr $(echo "$err" | grep -v '^\s*$' | sed -n 1p)"
  exit 4
fi
[ "$(view state .state)" = MERGED ] && { announce_skip; merged_line; exit 0; }
# #3131: on a branch that requires a merge queue, `gh pr merge` only queues the PR: wait for the queue's merge.
base="$(view baseRefName .baseRefName 2>/dev/null)"
until rules="$(gh api "repos/{owner}/{repo}/rules/branches/${base:-main}" -q '.[].type' 2>/dev/null)"; do
  tick "reading the base branch's rules"  # an unreadable answer is not "no queue"
done
if grep -qx merge_queue <<<"$rules"; then
  echo "QUEUED $pr"
  out=0
  while :; do
    tick "waiting in the merge queue"  # exits once merged or closed
    # Auto-merge outlives a push by someone with write access: never let an unreviewed head queue.
    now="$(view headRefOid .headRefOid 2>/dev/null)"
    if [ -n "$now" ] && [ "$now" != "$head" ]; then
      gh pr merge "$pr" --disable-auto >/dev/null 2>&1
      echo "VERDICT-REFUSED $pr reviewed $head current $now re-review: the head moved while queued"; exit 7
    fi
    # Queued, or waiting to be (auto-merge); a failed query is not "out of the queue".
    queued="$(gh api graphql -f query='query($o:String!,$r:String!,$n:Int!){repository(owner:$o,name:$r){pullRequest(number:$n){isInMergeQueue autoMergeRequest{enabledAt}}}}' \
      -F o='{owner}' -F r='{repo}' -F n="$pr" -q '.data.repository.pullRequest | .isInMergeQueue or (.autoMergeRequest != null)' 2>/dev/null)"
    # Twice in a row: the queue may merge between the state read and this query.
    if [ "$queued" = false ]; then out=$((out + 1)); else out=0; fi
    if [ "$out" -ge 2 ]; then
      [ "$(view state .state)" = MERGED ] && { merged_line; exit 0; }
      echo "MERGE-FAILED $pr removed from the merge queue (see its merge_group run)"; exit 4
    fi
  done
fi
echo "MERGE-FAILED $pr state is $(view state .state) after merge"
exit 4
