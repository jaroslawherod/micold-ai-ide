#!/usr/bin/env bash
# The base a push to main is planned against (#2578): the newest earlier commit of main that has a CI
# run, so the commits #2577 skipped (superseded while waiting) are inside the range.
#
#   REPO=owner/name SHA=<pushed commit> RUN_ID=<this run> scripts/ci/ci-main-base.sh
#
# Prints the commit, or nothing when there is none: ci.yml then plans against the all-zero SHA, which
# `ci-plan.sh` and `classify-change.sh` read as "base unavailable" and select everything. Every doubt
# is nothing: the API failing, no usable run, or no run on an ancestor of $SHA. A run counts when it
# has finished and was not cancelled or skipped (a cancelled run proved nothing, so its commit stays in
# the range; one still running could yet be cancelled). A run on a commit that is not an ancestor of $SHA is ignored.
# CI_MAIN_RUNS_FILE: a runs JSON (`{workflow_runs: [...]}`) to read instead of the API (the test).
# Tested by scripts/tests/ci-main-base.test.sh.
set -uo pipefail

: "${SHA:?}" "${RUN_ID:?}"
if [ -n "${CI_MAIN_RUNS_FILE:-}" ]; then
  runs="$(cat -- "$CI_MAIN_RUNS_FILE" 2>/dev/null)" || exit 0
else
  : "${REPO:?}"
  runs="$(gh api "repos/$REPO/actions/workflows/ci.yml/runs?branch=main&per_page=50" 2>/dev/null)" || exit 0
fi

while IFS= read -r c; do
  [ -n "$c" ] || continue
  git cat-file -e "$c^{commit}" 2>/dev/null || continue
  git merge-base --is-ancestor "$c" "$SHA" 2>/dev/null || continue
  echo "$c"
  exit 0
done < <(jq -r --arg sha "$SHA" --argjson id "$RUN_ID" '
  [.workflow_runs[]? | select(.id != $id and .head_sha != $sha and .status == "completed"
      and (.conclusion // "") != "cancelled" and (.conclusion // "") != "skipped"
      and (.conclusion // "") != "startup_failure")]
  | sort_by(.run_number) | reverse | .[].head_sha' <<<"$runs" 2>/dev/null)
exit 0
