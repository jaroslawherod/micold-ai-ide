#!/usr/bin/env bash
# Drives scripts/ci/ci-triage.sh (#2716): INFRA, KNOWN_FLAKE and CODE for a red PR's failed jobs. A
# stand-in `gh` serves the PR, its run, the run's jobs and each job's log from fixtures under
# scripts/tests/fixtures/ci-triage/, so what is checked is the classification, not GitHub.
set -uo pipefail
ROOT="$(git rev-parse --show-toplevel)"
S="$ROOT/scripts/ci/ci-triage.sh"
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

jobs "10|ci complete|failure|code-panic.txt" "11|test|cancelled|code-panic.txt" "12|docs|success|-" "13|kube|skipped|-" "14|lint|failure|infra-429.txt" "15|draft checks|failure|code-panic.txt"
run flakes-empty.yaml
is "ci complete, draft checks, cancelled, skipped and green jobs are not classified" '(.jobs | map(.id)) == [14] and .overall == "INFRA"'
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

# The shipped flakes file is valid.
jobs "40|t|failure|infra-429.txt"
out="$(REPO=o/r PATH="$work/bin:$PATH" GH_LOG="$work/log" GH_JOBS="$work/jobs.json" GH_LOGS="$work/logs" "$S" 9 2>&1)"; code=$?
exit_is "the shipped ci/flakes.yaml is valid" 0

jobs "41|webkit|failure|infra-apt-403.txt"
run flakes-empty.yaml
is "an apt mirror refusing a fetch is INFRA" '.jobs[0].class == "INFRA" and (.jobs[0].evidence | test("Failed to fetch"))'

# --accuracy (#2717): the hand-labeled runs, offline. The stand-in gh fails and logs any call.
acc() { # <fixture> [flakes]: sets $out, $code
  : >"$work/log"
  out="$(CI_FLAKES="${2:-$ROOT/ci/flakes.yaml}" PATH="$work/nogh:$PATH" GH_LOG="$work/log" "$S" --accuracy "$1" 2>"$work/err")"
  code=$?
}
mkdir -p "$work/nogh"; printf '#!/usr/bin/env bash\necho "gh $*" >>"$GH_LOG"; exit 1\n' >"$work/nogh/gh"; chmod +x "$work/nogh/gh"
acc "$FX/labeled-runs.yaml"; first="$out"
exit_is "the committed labeled runs reach 90% with no CODE miss" 0
pct="$(sed -n 's/^accuracy: \([0-9]*\)\..*/\1/p' <<<"$out")"
if grep -qx 'runs: 20' <<<"$out" && grep -q '^total: ' <<<"$out" && grep -q '^correct: ' <<<"$out" && [ "${pct:-0}" -ge 90 ] \
  && grep -q '^  CODE  *CODE [0-9]*, KNOWN_FLAKE 0, INFRA 0$' <<<"$out"; then pass "20 runs, total, correct, accuracy ${pct}% and the confusion are printed"
else fail "the accuracy report" "$out$(cat "$work/err")"; fi
[ ! -s "$work/log" ] && pass "the accuracy check calls no gh" || fail "the accuracy check called gh" "$(cat "$work/log")"
acc "$FX/labeled-runs.yaml"
[ "$out" = "$first" ] && pass "a second run prints the same numbers" || fail "the accuracy report changed between runs" "$out"

ex() { printf '        excerpt: |\n'; printf '          %s\n' "$@"; }
labeled() { # <file> <label> <excerpt line>... : one run with one job
  { printf 'runs:\n  - run: 1\n    date: "2026-12-18"\n    event: push\n    jobs:\n      - job: 2\n        name: test\n        label: %s\n        reason: planted\n' "$2"
    ex "${@:3}"; } >"$1"
}
labeled "$work/miss.yaml" CODE "error pulling image: 429 Too Many Requests"
acc "$work/miss.yaml" "$FX/flakes-empty.yaml"
exit_is "a CODE job classified INFRA fails the check" 1
grep -q '^miss: run 1 job 2 "test": label CODE, classified INFRA' <<<"$out" && grep -q 'FAIL: 1 CODE job' <<<"$out" \
  && pass "the CODE miss is named" || fail "the CODE miss is named" "$out"

{ printf 'runs:\n'; for i in 1 2; do printf '  - run: %s\n    date: "2026-12-18"\n    event: push\n    jobs:\n' "$i"
  for j in 1 2 3 4 5; do printf '      - job: %s%s\n        name: lint\n        label: INFRA\n        reason: planted\n' "$i" "$j"
    if [ "$i$j" = 25 ] || [ "$i$j" = 24 ]; then ex "nothing to see"; else ex "429 Too Many Requests"; fi; done; done; } >"$work/low.yaml"
acc "$work/low.yaml" "$FX/flakes-empty.yaml"
exit_is "80% with no CODE miss fails the check" 1
grep -qx 'accuracy: 80.0%' <<<"$out" && grep -q 'FAIL: accuracy below 90%' <<<"$out" && pass "80.0% is reported below 90%" || fail "80% report" "$out"

labeled "$work/flake.yaml" KNOWN_FLAKE "FAIL [ 0.5s] micold-daemon::pty resize_is_applied"
acc "$work/flake.yaml" "$FX/flakes-one.yaml"
exit_is "a KNOWN_FLAKE label without its flake id is rejected" 2
sed -i 's/^        label: KNOWN_FLAKE$/&\n        flake: ""/' "$work/flake.yaml"
acc "$work/flake.yaml" "$FX/flakes-one.yaml"
exit_is "a KNOWN_FLAKE label with an empty flake id is rejected" 2
sed -i 's/^        flake: ""$/        flake: no-such-entry/' "$work/flake.yaml"
acc "$work/flake.yaml" "$FX/flakes-one.yaml"
exit_is "a KNOWN_FLAKE label naming no ci/flakes.yaml entry is rejected" 2
sed -i 's/no-such-entry/pty-resize/' "$work/flake.yaml"
acc "$work/flake.yaml" "$FX/flakes-one.yaml"
exit_is "a KNOWN_FLAKE label matched by its entry is correct" 0

labeled "$work/noname.yaml" INFRA "429 Too Many Requests"
sed -i 's/^        name: test$/        name: ""/' "$work/noname.yaml"
acc "$work/noname.yaml" "$FX/flakes-empty.yaml"
exit_is "a job with an empty name is rejected" 2

labeled "$work/long.yaml" CODE $(seq 1 41)
acc "$work/long.yaml" "$FX/flakes-empty.yaml"
exit_is "an excerpt over 40 lines is rejected" 2

[ "$failures" -eq 0 ] || { echo "$failures failed"; exit 1; }
echo "all passed"
