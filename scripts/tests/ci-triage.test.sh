#!/usr/bin/env bash
# Drives scripts/ci-triage.sh (#2716): INFRA, KNOWN_FLAKE and CODE for a red PR's failed jobs. A
# stand-in `gh` serves the PR, its run, the run's jobs and each job's log from fixtures under
# scripts/tests/fixtures/ci-triage/, so what is checked is the classification, not GitHub.
set -uo pipefail
ROOT="$(git rev-parse --show-toplevel)"
S="$ROOT/scripts/ci-triage.sh"
FX="$ROOT/scripts/tests/fixtures/ci-triage"
failures=0
pass() { printf 'ok    %s\n' "$1"; }
fail() { printf 'FAIL  %s\n' "$1"; [ $# -gt 1 ] && printf '%s\n' "$2" | sed 's/^/      /'; failures=$((failures + 1)); }

work="$(mktemp -d)"
trap 'rm -rf "$work"' EXIT
mkdir -p "$work/bin" "$work/logs"
cat >"$work/bin/gh" <<'STANDIN'
#!/usr/bin/env bash
echo "gh $*" >>"$GH_LOG"
all="$*"
case "$all" in
  "pr view 9 "*) [ -z "${GH_NOPR:-}" ] || exit 1; echo abc123 ;;
  "api repos/o/r/actions/runs?head_sha=abc123"*) [ -z "${GH_NORUN:-}" ] && echo 77 ;;
  "api --paginate repos/o/r/actions/runs/77/jobs"*) jq -c '.jobs[]' "$GH_JOBS" ;;
  "run view 77 --repo o/r --job "*" --log-failed") id="${all#*--job }"; id="${id%% *}"
    [ -f "$GH_LOGS/$id.run" ] && cat "$GH_LOGS/$id.run" ;;
  "api repos/o/r/actions/jobs/"*"/logs") id="${all#api repos/o/r/actions/jobs/}"; id="${id%%/*}"
    [ -f "$GH_LOGS/$id.api" ] && cat "$GH_LOGS/$id.api" ;;
  *) exit 1 ;;
esac
STANDIN
chmod +x "$work/bin/gh"

# jobs <id|name|conclusion|run-log|api-log>...: the run's jobs; a log is a fixture name or "-" for none.
jobs() {
  local spec id name concl rl al
  rm -f "$work/logs"/*
  for spec in "$@"; do
    IFS='|' read -r id name concl rl al <<<"$spec"
    [ "${rl:--}" = - ] || cp "$FX/$rl" "$work/logs/$id.run"
    [ "${al:--}" = - ] || cp "$FX/$al" "$work/logs/$id.api"
    jq -cn --argjson id "$id" --arg name "$name" --arg c "$concl" '{id: $id, name: $name, conclusion: $c}'
  done | jq -s '{jobs: .}' >"$work/jobs.json"
}
# run <flakes fixture> [pr]: sets $out, $code.
run() {
  : >"$work/log"
  out="$(REPO=o/r CI_FLAKES="$FX/$1" PATH="$work/bin:$PATH" GH_LOG="$work/log" GH_JOBS="$work/jobs.json" GH_LOGS="$work/logs" \
    "$S" "${2:-9}" 2>"$work/err")"
  code=$?
}
is() { # <name> <jq expr true on $out>
  if jq -e "$2" <<<"$out" >/dev/null 2>&1; then pass "$1"; else fail "$1" "$2
$out"; fi
}
exit_is() { if [ "$code" = "$2" ]; then pass "$1 (exit $2)"; else fail "$1: exit $code, want $2" "$out$(cat "$work/err")"; fi; }

jobs "1|lint|failure|infra-429.txt"
run flakes-empty.yaml
is "429 from auth.docker.io is INFRA with that line" '.jobs[0].class == "INFRA" and (.jobs[0].evidence | test("429 Too Many Requests")) and .jobs[0].id == 1 and .overall == "INFRA"'
exit_is "INFRA only" 0

jobs "2|test|failure|flake.txt"
run flakes-one.yaml
is "a flakes.yaml signature is KNOWN_FLAKE" '.jobs[0].class == "KNOWN_FLAKE" and .jobs[0].flake == "pty-resize" and (.jobs[0].issue | endswith("/issues/42")) and .overall == "KNOWN_FLAKE"'
exit_is "KNOWN_FLAKE only" 0
run flakes-empty.yaml
is "the same log without the entry is CODE" '.jobs[0].class == "CODE" and (.jobs[0].evidence | test("FAIL \\["))'
exit_is "CODE" 1

jobs "3|test|failure|code-with-infra.txt"
run flakes-empty.yaml
is "FAIL [ wins over an INFRA line" '.jobs[0].class == "CODE" and (.jobs[0].evidence | test("FAIL \\["))'
jobs "4|test|failure|code-compile.txt"
run flakes-empty.yaml
is "a compile error is CODE" '.jobs[0].class == "CODE" and (.jobs[0].evidence | test("error\\[E0425\\]"))'
jobs "5|test|failure|code-panic.txt"
run flakes-empty.yaml
is "panicked at is CODE" '.jobs[0].class == "CODE" and (.jobs[0].evidence | test("panicked at"))'

jobs "6|test|failure|unmatched.txt"
run flakes-empty.yaml
is "a log that matches nothing is CODE" '.jobs[0].class == "CODE"'
jobs "7|test|failure|empty.txt|empty.txt"
run flakes-empty.yaml
is "an empty log after the API fallback is CODE" '.jobs[0].class == "CODE" and .jobs[0].evidence == "empty job log"'
jobs "8|lint|failure|-|infra-429.txt"
run flakes-empty.yaml
is "an empty run log falls back to the API log" '.jobs[0].class == "INFRA"'
grep -q "actions/jobs/8/logs" "$work/log" && pass "the API log was asked for" || fail "the API log was asked for" "$(cat "$work/log")"

jobs "10|ci complete|failure|code-panic.txt" "11|test|cancelled|code-panic.txt" "12|docs|success|-" "13|kube|skipped|-" "14|lint|failure|infra-429.txt"
run flakes-empty.yaml
is "ci complete, cancelled, skipped and green jobs are not classified" '(.jobs | map(.id)) == [14] and .overall == "INFRA"'
exit_is "only INFRA among the rest" 0

jobs "21|lint|failure|infra-429.txt" "22|a|failure|flake.txt" "23|b|timed_out|unmatched.txt"
run flakes-one.yaml
is "overall is the worst class, worst job first" '.overall == "CODE" and (.jobs | map(.class)) == ["CODE","KNOWN_FLAKE","INFRA"]'
exit_is "any CODE job" 1

jobs "30|t|failure|flake.txt"
run flakes-no-issue.yaml
if [ "$code" = 2 ] && grep -q "issue" "$work/err" && [ -z "$out" ]; then pass "an entry without an issue link is rejected (exit 2)"; else fail "an entry without an issue link is rejected" "$code $out $(cat "$work/err")"; fi

printf 'flakes:\n  - id: bad\n    issue: "#5"\n    signature: "a[b"\n' >"$work/bad-regex.yaml"
jobs "32|t|failure|flake.txt"
out="$(REPO=o/r CI_FLAKES="$work/bad-regex.yaml" PATH="$work/bin:$PATH" GH_LOG="$work/log" GH_JOBS="$work/jobs.json" GH_LOGS="$work/logs" "$S" 9 2>"$work/err")"; code=$?
exit_is "a signature that is not a regex is rejected" 2
jobs "31|t|failure|unmatched.txt"
GH_NORUN=1 run flakes-empty.yaml; exit_is "no run for the PR" 2
GH_NOPR=1 run flakes-empty.yaml; exit_is "unreadable PR" 2
out="$("$S" abc 2>/dev/null)"; code=$?; exit_is "a non-numeric PR" 2

# Under 4 KB, however many jobs fail.
specs=(); for i in $(seq 100 140); do specs+=("$i|a job with a rather long name number $i|failure|unmatched.txt"); done
jobs "${specs[@]}"
run flakes-empty.yaml
if [ "${#out}" -lt 4096 ] && is "many failures keep the output small" '.omitted > 0 and .overall == "CODE"' >/dev/null; then pass "many failures stay under 4 KB (${#out} bytes)"; else fail "output size ${#out}" "$out"; fi

# The shipped flakes file is valid and empty.
jobs "40|t|failure|infra-429.txt"
out="$(REPO=o/r PATH="$work/bin:$PATH" GH_LOG="$work/log" GH_JOBS="$work/jobs.json" GH_LOGS="$work/logs" "$S" 9 2>&1)"; code=$?
exit_is "the shipped ci/flakes.yaml is valid" 0

[ "$failures" -eq 0 ] || { echo "$failures failed"; exit 1; }
echo "all passed"
