#!/usr/bin/env bash
# Drives scripts/ci/ci-shell-suites.sh (#2845) over stand-in suites: every suite runs and is reported once,
# side by side, and a red, killed or missing one fails the run.
set -uo pipefail
ROOT="$(git rev-parse --show-toplevel)"
S="$ROOT/scripts/ci/ci-shell-suites.sh"
failures=0
work="$(mktemp -d)"
trap 'rm -rf "$work"' EXIT
check() { # <name> <condition>
  if eval "$2"; then printf 'ok    %s\n' "$1"; else printf 'FAIL  %s (rc %s)\n%s\n' "$1" "$rc" "$out"; failures=$((failures + 1)); fi
}
suite() { printf '#!/usr/bin/env bash\n%s\n' "$2" >"$work/$1.test.sh"; chmod +x "$work/$1.test.sh"; }
run() { out="$(CI_SHELL_JOBS="$jobs" "$S" "$@" 2>&1)"; rc=$?; }

# Two suites that each wait for the other to start: they only pass side by side.
for p in a:b b:a; do
  suite "${p%:*}" "touch '$work/${p%:*}.up'; echo ${p%:*} one; for _ in \$(seq 100); do [ -e '$work/${p#*:}.up' ] && { echo ${p%:*} two; exit 0; }; sleep 0.1; done; exit 1"
done
suite red 'echo broken; exit 3'
suite killed 'kill -9 $$'

jobs=2
run "$work/a.test.sh" "$work/b.test.sh"
check "two suites run at the same time" '[ "$rc" -eq 0 ] && grep -q "all 2 suites passed" <<<"$out"'
check "each suite's output is printed whole under its name" 'grep -q "|a one|a two|" < <(grep -A2 -x "== $work/a.test.sh" <<<"$out" | tr "\n" "|") && grep -q "|b one|b two|" < <(grep -A2 -x "== $work/b.test.sh" <<<"$out" | tr "\n" "|")'

run "$work/red.test.sh" "$work/a.test.sh" "$work/b.test.sh"
check "a red suite fails the run, named with its status; the others still run" '[ "$rc" -eq 1 ] && grep -qF "red.test.sh (3)" <<<"$out" && grep -qx "a two" <<<"$out" && grep -qx "b two" <<<"$out"'
run "$work/killed.test.sh"
check "a killed suite fails the run" '[ "$rc" -eq 1 ] && grep -qF "killed.test.sh (137)" <<<"$out"'
run "$work/nosuch.test.sh"
check "a suite that is not there fails the run" '[ "$rc" -eq 1 ] && grep -qF "nosuch.test.sh (127)" <<<"$out"'
jobs=junk
run "$work/a.test.sh" "$work/b.test.sh"
check "a malformed CI_SHELL_JOBS still runs them all" '[ "$rc" -eq 0 ]'

# With no argument, the plan's list.
jobs=2
out="$(PLAN='{"full":false,"rust":{"crates":[]},"client":{"jest":[],"e2e":[]},"shell":["ci-peak-memory.test.sh"]}' "$S" 2>&1)"; rc=$?
check "without arguments it runs the suites the plan lists" '[ "$rc" -eq 0 ] && grep -qx "== scripts/tests/ci-peak-memory.test.sh" <<<"$out" && grep -q "all 1 suites passed" <<<"$out"'

echo
if [ "$failures" -eq 0 ]; then echo "ci-shell-suites: all passed"; else echo "ci-shell-suites: $failures failed"; exit 1; fi
