# shellcheck shell=bash
# Which checks of one head are its result. Sourced by wait-merge.sh and pr-state.sh. `$FULL_CHECKS_JQ` defines the jq
# filter `full_checks`: of a `statusCheckRollup` array, every entry but those of two kinds of Actions run. Commit
# statuses, with no run, are kept.
#
# A draft run (#2849): ci.yml runs a draft pull request's fast lane and names its gate `draft checks`, never
# `ci complete`. Its other jobs share their names with the full run's, and marking the pull request ready cancels a
# draft run still going, so the checks of one head mix both. It is every entry with the run id of a `draft checks` one.
#
# A superseded run (#3391): a run with a cancelled check, when a later run reports a check of one of its names. A
# label added to the pull request starts a run that cancels the one going, whose failed gate and unexpanded matrix
# names stay on the head for good. The daemon reads them the same way (`superseded_runs` in pr_monitor.rs).
# shellcheck disable=SC2034 # read by the scripts that source this
FULL_CHECKS_JQ='def run_id: (.detailsUrl // "") | (capture("/runs/(?<r>[0-9]+)").r // "?");
def full_checks: (. // []) as $all
  | [$all[] | select(.name == "draft checks") | run_id | select(. != "?")] as $draft
  | [$all[] | select((.detailsUrl // "") | test("/actions/runs/")) | {run: run_id, name, conclusion}] as $jobs
  | [$jobs[] | select(.conclusion == "CANCELLED") | .run] as $cancelled
  | [$cancelled | unique[] | . as $old | [$jobs[] | select(.run == $old) | .name] as $names
     | select(any($jobs[]; (.run | tonumber) > ($old | tonumber) and (.name as $n | $names | index($n) != null)))] as $replaced
  | [$all[] | select(run_id as $r | $draft + $replaced | index($r) | not)];'
