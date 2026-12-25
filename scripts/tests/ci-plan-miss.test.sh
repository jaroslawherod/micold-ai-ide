#!/usr/bin/env bash
# Drives scripts/ci/ci-plan-miss.sh (#2382 M5): the nightly check that a full run on main failed a job
# the build plan for the same range would have skipped on a pull request. A stand-in `gh` serves the
# previous nightly's commit, the run's jobs and the open issues, and records what the script files;
# the plan comes in $PLAN, so what is checked is the decision, not GitHub or cargo.
set -uo pipefail
ROOT="$(git rev-parse --show-toplevel)"
S="$ROOT/scripts/ci/ci-plan-miss.sh"
failures=0
pass() { printf 'ok    %s\n' "$1"; }
fail() { printf 'FAIL  %s\n' "$1"; [ $# -gt 1 ] && printf '%s\n' "$2" | sed 's/^/      /'; failures=$((failures + 1)); }

work="$(mktemp -d)"
trap 'rm -rf "$work"' EXIT
mkdir -p "$work/bin"
cat >"$work/bin/gh" <<'STANDIN'
#!/usr/bin/env bash
echo "gh $*" >>"$GH_LOG"
case "$*" in
  "api repos/o/r/actions/workflows/ci.yml/runs?event=schedule"*) cat "$GH_PREV" 2>/dev/null || true ;;
  "api --paginate repos/o/r/actions/runs/7/jobs"*) jq -c '.jobs[]' "$GH_JOBS" ;;
  "issue list"*) cat "$GH_ISSUE" 2>/dev/null || true ;;
  "issue create"* | "issue comment"* | "label create"*) printf '%s\n' "$@" >"$GH_FILED" ;;
  *) exit 1 ;;
esac
STANDIN
chmod +x "$work/bin/gh"

plan_core='{"rust":{"crates":["micold-core"]},"client":{"jest":[],"e2e":[]},"shell":[],"docs_only":false,"reason":"pull request","full":false,"e2e":{"full":false,"images":false,"kube":[],"prod":false,"policy":false,"compose":false,"local":false,"sandbox":false,"browsers":["chromium"]}}'
plan_none='{"rust":{"crates":[]},"client":{"jest":[],"e2e":[]},"shell":[],"docs_only":false,"reason":"pull request","full":false,"e2e":{"full":false,"images":false,"kube":[],"prod":false,"policy":false,"compose":false,"local":false,"sandbox":false,"browsers":["chromium"]}}'
plan_full='{"rust":{"crates":["*"]},"client":{"jest":["*"],"e2e":["*"]},"shell":[],"docs_only":false,"reason":"workflow changed","full":true,"e2e":{"full":true,"images":true,"kube":["base"],"prod":true,"policy":true,"compose":true,"local":true,"sandbox":true,"browsers":["chromium","firefox","webkit"]}}'

# jobs <name>=<conclusion>...: the run's jobs file.
jobs() {
  local i=0 kv
  for kv in "$@"; do
    i=$((i + 1))
    jq -nc --arg n "${kv%=*}" --arg c "${kv##*=}" --argjson id "$i" '{id: $id, name: $n, status: "completed", conclusion: $c}'
  done | jq -s '{jobs: .}' >"$work/jobs.json"
}
# run <plan>: the previous nightly tested `old`, this one `new`, unless a case changes $work/prev.
run() {
  : >"$work/log"; rm -f "$work/filed"
  REPO=o/r RUN_ID=7 SHA=new RUN_URL=https://x/run/7 PLAN="$1" PATH="$work/bin:$PATH" GH_LOG="$work/log" \
    GH_PREV="$work/prev" GH_JOBS="$work/jobs.json" GH_ISSUE="$work/issue" GH_FILED="$work/filed" \
    "$S" >"$work/out" 2>&1
}
reset() { echo old >"$work/prev"; rm -f "$work/issue"; }
filed() { # <name> <verb: create|comment|none> [text in the body]
  if [ "$2" = none ]; then
    if ! grep -q '^gh issue \(create\|comment\)' "$work/log"; then pass "$1"; else fail "$1" "$(cat "$work/log" "$work/out")"; fi
    return
  fi
  if grep -q "^gh issue $2" "$work/log" && { [ -z "${3:-}" ] || grep -qF -- "$3" "$work/filed"; }; then pass "$1"; else fail "$1" "$(cat "$work/log" "$work/out" "$work/filed" 2>/dev/null)"; fi
}

reset
jobs "classify change=success" "fmt + clippy=failure" "docs check=success"
run "$plan_none"; rc=$?
[ "$rc" -eq 0 ] && pass "exit 0 on a miss" || fail "exit 0 on a miss" "rc=$rc"
filed "lint failed, plan selected no crate: an issue is opened" create "fmt + clippy"
if grep -q -- '--label' "$work/log" && grep -q 'ci-plan-miss' "$work/log"; then pass "the issue carries the ci-plan-miss label"; else fail "the issue carries the ci-plan-miss label" "$(cat "$work/log")"; fi
if grep -qF 'https://x/run/7' "$work/filed" && grep -qF 'old..new' "$work/filed"; then pass "the body names the run and the range"; else fail "the body names the run and the range" "$(cat "$work/filed")"; fi

reset
echo 42 >"$work/issue"
run "$plan_none"
filed "an open ci-plan-miss issue gets a comment instead" comment "fmt + clippy"

reset
run "$plan_core"
filed "lint failed, plan selected a crate: no miss" none
grep -q 'No plan miss' "$work/out" && pass "says there is no miss" || fail "says there is no miss" "$(cat "$work/out")"

reset
run "$plan_full"
filed "a full plan skips nothing: no miss" none

reset
echo new >"$work/prev"
run "$plan_none"
filed "no commit since the last nightly: nothing to compare" none
grep -qi 'no change since' "$work/out" && pass "says why it did not compare" || fail "says why it did not compare" "$(cat "$work/out")"

reset
: >"$work/prev"
run "$plan_none"
filed "no previous nightly: nothing to compare" none

reset
jobs "classify change=success" "docs check=failure" "assertion freeze=failure"
run "$plan_none"
filed "a job that always runs is never a miss" none

reset
jobs "orchestrator end to end on kind (linux)=failure" "sandbox against a real runtime (linux)=timed_out" "web client=cancelled"
run "$plan_core"
filed "kube and sandbox failures the plan skips are misses" create "orchestrator end to end on kind (linux)"
grep -qF 'sandbox against a real runtime' "$work/filed" && pass "timed_out counts as a failure" || fail "timed_out counts as a failure" "$(cat "$work/filed")"
grep -qF -- '- `web client` ' "$work/filed" && fail "cancelled is not a failure" "$(cat "$work/filed")" || pass "cancelled is not a failure"

# #2657: the production-path job is a per-shard matrix: its legs are named "production path end to end on kind (linux) (<shard>)".
for shard in prod local; do
  reset
  jobs "production path end to end on kind (linux) ($shard)=failure"
  run "$plan_core"
  filed "a production path leg ($shard) the plan skipped is a miss, not unknown" create "production path end to end on kind (linux) ($shard)"
done

# #2618: the web client e2e job is a per-browser matrix; its legs are named "web client e2e (<browser>)".
reset
jobs "web client e2e (webkit)=failure"
run "$plan_core"
filed "a web client e2e browser leg the plan skipped is a miss, not unknown" create "web client e2e (webkit)"

reset
jobs "build + test (ubuntu-latest)=failure" "build the real-runtime test archive=failure"
run "$plan_none"
filed "the test job and the real-runtime archive, both skipped by the plan" create "build + test (ubuntu-latest)"

reset
jobs "shell suites=failure"
run "$plan_none"
filed "#2463: shell suites the plan skips are a miss" create "shell suites"

# Every job of ci.yml is known to the mapping: a renamed job would otherwise go unchecked. The gate's name is an
# expression (#2849), so both names it can take are checked.
unknown=""
while IFS= read -r name; do
  [ "$("$S" need "$name")" = unknown ] && unknown="$unknown [$name]"
done < <(sed -n 's/^    name: //p' "$ROOT/.github/workflows/ci.yml" \
  | sed "s/^\${{ github.event.pull_request.draft && '\(.*\)' || '\(.*\)' }}\$/\1\n\2/")
[ -z "$unknown" ] && pass "every ci.yml job name maps to a plan need" || fail "every ci.yml job name maps to a plan need" "$unknown"

echo
if [ "$failures" -eq 0 ]; then echo "ci-plan-miss: all passed"; else echo "ci-plan-miss: $failures failed"; exit 1; fi
