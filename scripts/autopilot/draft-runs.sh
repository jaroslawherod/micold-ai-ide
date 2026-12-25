# shellcheck shell=bash
# Telling a draft run's checks from the full run's (#2849). Sourced by wait-merge.sh and pr-state.sh.
#
# ci.yml runs a draft pull request's fast lane and names its gate `draft checks`, never `ci complete`. Its other jobs share
# their names with the full run's, and marking the pull request ready cancels a draft run still going, so the checks of one
# head mix both. `$FULL_CHECKS_JQ` defines the jq filter `full_checks`: of a `statusCheckRollup` array, every entry but
# those of a draft run (same Actions run id as a `draft checks` entry). Commit statuses, with no run, are kept.
# shellcheck disable=SC2034 # read by the scripts that source this
FULL_CHECKS_JQ='def run_id: (.detailsUrl // "") | (capture("/runs/(?<r>[0-9]+)").r // "?");
def full_checks: (. // []) as $all
  | [$all[] | select(.name == "draft checks") | run_id | select(. != "?")] as $draft
  | [$all[] | select(run_id as $r | $draft | index($r) | not)];'
