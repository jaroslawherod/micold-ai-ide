#!/usr/bin/env bash
# Drives scripts/ci/ci-run-report.sh (#2382 M5): the per-job timings, critical path and peak memory in
# the `ci complete` summary. A stand-in `gh` serves the run's jobs and each job's annotations from
# files, so what is checked is the arithmetic and the table, not GitHub.
set -uo pipefail
ROOT="$(git rev-parse --show-toplevel)"
S="$ROOT/scripts/ci/ci-run-report.sh"
failures=0
pass() { printf 'ok    %s\n' "$1"; }
fail() { printf 'FAIL  %s\n' "$1"; [ $# -gt 1 ] && printf '%s\n' "$2" | sed 's/^/      /'; failures=$((failures + 1)); }

work="$(mktemp -d)"
trap 'rm -rf "$work"' EXIT
mkdir -p "$work/bin" "$work/ann"
cat >"$work/bin/gh" <<'STANDIN'
#!/usr/bin/env bash
echo "gh $*" >>"$GH_LOG"
case "$*" in
  "api --paginate repos/o/r/actions/runs/7/jobs"*) [ -f "$GH_JOBS" ] || exit 1; jq -c '.jobs[]' "$GH_JOBS" ;;
  "api repos/o/r/check-runs/"*"/annotations"*)
    all="$*"; id="${all#api repos/o/r/check-runs/}"; id="${id%%/*}"
    if [ -f "$GH_ANN/$id" ]; then jq -r '.[] | select(.title == "peak memory") | .message' "$GH_ANN/$id"; fi ;;
  *) exit 1 ;;
esac
STANDIN
chmod +x "$work/bin/gh"

# job <id> <name> <status> <conclusion> <created> <started> <completed|null>
job() {
  local done=null
  [ "$7" != null ] && done="\"2026-12-11T$7Z\""
  printf '{"id":%s,"name":"%s","status":"%s","conclusion":%s,"created_at":"2026-12-11T%sZ","started_at":"2026-12-11T%sZ","completed_at":%s}\n' \
    "$1" "$2" "$3" "$([ "$4" = null ] && echo null || echo "\"$4\"")" "$5" "$6" "$done"
}
{
  job 1 "classify change" completed success 10:00:00 10:00:10 10:01:00
  job 2 "fmt + clippy" completed success 10:01:00 10:01:30 10:05:00
  job 3 "e2e images, built once (linux)" completed success 10:01:00 10:01:20 10:08:00
  job 4 "orchestrator end to end on kind (linux, base)" completed success 10:08:00 10:09:00 10:15:00
  job 5 "orchestrator end to end on kind (linux, auth)" completed failure 10:08:00 10:08:30 10:20:00
  job 6 "build + test (ubuntu-latest)" completed success 10:01:00 10:01:40 10:12:00
  job 7 "shell suites" completed success 10:01:00 10:01:30 10:05:30
  job 8 "mutants on the diff (1/4)" completed skipped 10:01:00 10:01:00 10:01:00
  # Finishes after the archive and before the kind legs start, but they do not need it (ci.yml).
  job 10 "docs check" completed success 10:00:00 10:07:00 10:08:20
  job 9 "ci complete" in_progress null 10:20:00 10:20:30 null
} | jq -s '{total_count: length, jobs: .}' >"$work/jobs.json"
echo '[{"title":"peak memory","message":"6000 MiB of 16000 MiB (37%)"},{"title":"other","message":"x"}]' >"$work/ann/4"

run() {
  : >"$work/log"
  REPO=o/r RUN_ID=7 PATH="$work/bin:$PATH" GH_LOG="$work/log" GH_JOBS="$work/jobs.json" GH_ANN="$work/ann" \
    "$S" >"$work/out" 2>&1
}
has() { # <name> <fixed line>
  if grep -qxF -- "$2" "$work/out"; then pass "$1"; else fail "$1" "want: $2
$(cat "$work/out")"; fi
}
lacks() { # <name> <fixed text>
  if grep -qF -- "$2" "$work/out"; then fail "$1" "$(cat "$work/out")"; else pass "$1"; fi
}

run; rc=$?
[ "$rc" -eq 0 ] && pass "exit 0" || fail "exit 0" "rc=$rc"
has "heading" "### Job timings"
has "wall time and critical path" \
  "Wall time to \`ci complete\`: 20.5 min. Critical path: classify change (0.8) → e2e images, built once (linux) (6.7) → orchestrator end to end on kind (linux, auth) (11.5)."
has "table header" "| Job | Result | Queued (min) | Ran (min) | Finished at (min) | Peak memory |"
has "a row: queue, duration, finish offset" "| fmt + clippy | success | 0.5 | 3.5 | 5.0 | - |"
has "a row with its peak memory" "| orchestrator end to end on kind (linux, base) | success | 1.0 | 6.0 | 15.0 | 6000 MiB of 16000 MiB (37%) |"
has "a failed job is listed with its result" "| orchestrator end to end on kind (linux, auth) | failure | 0.5 | 11.5 | 20.0 | - |"
lacks "a skipped job is left out" "mutants on the diff"
lacks "ci complete itself is left out" "| ci complete |"
if [ "$(grep -c '^| ' "$work/out")" -eq 9 ]; then pass "one row per job that ran (8) plus the header"; else fail "one row per job that ran (8) plus the header" "$(cat "$work/out")"; fi
first_row="$(grep '^| ' "$work/out" | sed -n 2p)"
[ "$first_row" = "| classify change | success | 0.2 | 0.8 | 1.0 | - |" ] && pass "rows sorted by start" || fail "rows sorted by start" "$first_row"

# A finished `ci complete` (a past run) is the end point, not a row or a step of the path.
jq '.jobs |= map(if .name == "ci complete" then .status = "completed" | .conclusion = "success" | .completed_at = "2026-12-11T10:21:00Z" else . end)' \
  "$work/jobs.json" >"$work/j2" && mv "$work/j2" "$work/jobs.json"
run
lacks "a finished ci complete is not a row" "| ci complete |"
lacks "a finished ci complete is not on the path" "→ ci complete"

# The jobs cannot be read: say so and exit 0; the report never fails `ci complete`.
rm -f "$work/jobs.json"
run; rc=$?
if [ "$rc" -eq 0 ] && grep -q 'Job timings unavailable' "$work/out"; then pass "no jobs: exit 0 with a note"; else fail "no jobs: exit 0 with a note" "rc=$rc $(cat "$work/out")"; fi

echo
if [ "$failures" -eq 0 ]; then echo "ci-run-report: all passed"; else echo "ci-run-report: $failures failed"; exit 1; fi
