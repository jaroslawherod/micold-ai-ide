#!/usr/bin/env bash
# Per-job timings, the critical path and each job's peak memory, as markdown for the `ci complete`
# job summary (#2382 M5).
#
#   REPO=<owner/name> RUN_ID=<id> scripts/ci/ci-run-report.sh
#
# Reads the run's jobs (`gh api .../actions/runs/<id>/jobs`) and each job's `peak memory` annotation
# (scripts/ci/ci-peak-memory.sh, through .github/actions/peak-memory). Lists every job that ran: its
# result, how long it queued, how long it ran and when it finished, in minutes from the run's first
# job. Skipped jobs and `ci complete` itself (the end point) are left out.
#
# Critical path: from the job that finished last, step back along its `needs:` in the workflow
# ($CI_WORKFLOW, default ci.yml) to the needed job that finished last, until a job needs nothing that
# ran. A job is matched to its workflow entry by its name, or by the name's text before `${{` (or before
# the " (<leg>)" GitHub adds) for a matrix job. Wall time is from the first job's creation to the start of `ci complete`.
#
# Never fails: when the jobs cannot be read it prints a note and exits 0.
# Tested by scripts/tests/ci-run-report.test.sh.
set -uo pipefail
: "${REPO:?}" "${RUN_ID:?}"

if ! jobs="$(gh api --paginate "repos/$REPO/actions/runs/$RUN_ID/jobs" --jq '.jobs[]' 2>/dev/null | jq -s .)" \
  || [ "$(jq 'length' <<<"$jobs" 2>/dev/null || echo 0)" -eq 0 ]; then
  printf '### Job timings\n\nJob timings unavailable: the run'"'"'s jobs could not be read.\n'
  exit 0
fi

# The peak memory of every job that ran, as {"<id>": "<message>"}.
mem='{}'
for id in $(jq -r '.[] | select(.status == "completed" and .conclusion != "skipped") | .id' <<<"$jobs"); do
  m="$(gh api "repos/$REPO/check-runs/$id/annotations" --jq '.[] | select(.title == "peak memory") | .message' 2>/dev/null | sed -n 1p)"
  [ -n "$m" ] && mem="$(jq -c --arg id "$id" --arg m "$m" '. + {($id): $m}' <<<"$mem")"
done

# The workflow's jobs as [{id, name, needs}]: `name` is the text before any `${{`.
workflow="${CI_WORKFLOW:-$(cd "$(dirname "${BASH_SOURCE[0]}")/../.." && pwd)/.github/workflows/ci.yml}"
graph="$(awk '
  /^jobs:/ { in_jobs = 1; next }
  in_jobs && /^[^ #]/ { in_jobs = 0 }
  in_jobs && /^  [a-z0-9_-]+:[ ]*$/ { id = $1; sub(/:.*/, "", id); print "J\t" id; next }
  in_jobs && /^    name: / { n = $0; sub(/^    name: /, "", n); sub(/\$\{\{.*/, "", n); print "N\t" id "\t" n; next }
  in_jobs && /^    needs: / { d = $0; sub(/^    needs: /, "", d); gsub(/[][ ]/, "", d); print "D\t" id "\t" d }
' "$workflow" 2>/dev/null | jq -R -s '
  split("\n") | map(select(length > 0) | split("\t"))
  | reduce .[] as $r ({}; if $r[0] == "J" then .[$r[1]] = {id: $r[1], name: $r[1], needs: []}
      elif $r[0] == "N" then .[$r[1]].name = $r[2]
      else .[$r[1]].needs = ($r[2] | split(",")) end)
  | [.[]]')" || graph='[]'

jq -r --argjson mem "$mem" --argjson graph "${graph:-[]}" '
  def t: fromdateiso8601;
  def mins: (. / 6 | round / 10 | tostring) | if test("\\.") then . else . + ".0" end;
  # wid: the workflow job id of a run job, by exact name, by the text before a matrix expression, or by the name before the
  # " (<leg>)" GitHub adds to a matrix job whose name has no expression.
  def wid: .name as $n | [$graph[] | .name as $p | select($p == $n or (($p | test("\\([^()]*$")) and ($n | startswith($p))) or ($n | startswith($p + " (")))] | .[0].id // null;
  (map(.created_at | t) | min) as $t0
  | (map(select(.status == "completed" and .conclusion != "skipped" and .started_at != null and .completed_at != null and .name != "ci complete")
      | . + {s: (.started_at | t), e: (.completed_at | t), c: (.created_at | t), w: wid}) | sort_by(.s, .name)) as $ran
  | (map(select(.name == "ci complete") | .started_at | select(. != null) | t) | first // ($ran | map(.e) | max)) as $fin
  | def back($j): (($graph | map(select(.id == $j.w)) | .[0].needs) // []) as $needs
      | ($ran | map(select(.w as $w | $w != null and ($needs | index($w)) != null)) | max_by(.e)) as $p
      | if $p == null then [$j] else back($p) + [$j] end;
    (if ($ran | length) > 0 then back($ran | max_by(.e)) else [] end) as $path
  | "### Job timings",
    "",
    "Wall time to `ci complete`: \(($fin - $t0) | mins) min. Critical path: "
      + ($path | map("\(.name) (\((.e - .s) | mins))") | join(" → ")) + ".",
    "",
    "| Job | Result | Queued (min) | Ran (min) | Finished at (min) | Peak memory |",
    "|---|---|---|---|---|---|",
    ($ran[] | "| \(.name) | \(.conclusion) | \((.s - .c) | mins) | \((.e - .s) | mins) | \((.e - $t0) | mins) | \($mem[.id | tostring] // "-") |")
' <<<"$jobs"
