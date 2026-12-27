#!/usr/bin/env bash
# Drives scripts/flake-hunt.sh (#2718) against a stand-in test binary: it lists one test, counts its
# own runs in a file and fails on a chosen run, so what is checked is the loop, not cargo.

set -euo pipefail

cd "$(git rev-parse --show-toplevel)"
SCRIPT="$PWD/scripts/flake-hunt.sh"
failures=0
pass() { printf 'ok    %s\n' "$1"; }
fail() {
  printf 'FAIL  %s\n' "$1"
  [ $# -gt 1 ] && printf '      %s\n' "$2"
  failures=$((failures + 1))
}

work="$(mktemp -d)"
trap 'rm -rf "$work"' EXIT
cat >"$work/bin" <<'STANDIN'
#!/usr/bin/env bash
# --list prints the test; a run counts itself in $COUNT and fails on run $FAIL_ON (never when unset).
if [ "${1:-}" = "--list" ]; then
  echo "tests::wanted: test"
  echo "tests::other: test"
  exit 0
fi
n=$(($(cat "$COUNT" 2>/dev/null || echo 0) + 1))
echo "$n" >"$COUNT"
echo "args: $*"
echo "env: seed=${FLAKE_HUNT_SEED:-} tokio=${TOKIO_WORKER_THREADS:-}"
if [ "$n" = "${FAIL_ON:-0}" ]; then
  echo "assertion failed on run $n"
  exit 101
fi
STANDIN
chmod +x "$work/bin"

hunt() { # hunt <args...>; FAIL_ON and the profile come from the case
  rm -f "$work/count"
  rm -rf "$work/out"
  FLAKE_HUNT_TEST_BIN="$work/bin" COUNT="$work/count" "$SCRIPT" "$@" --out "$work/out" >"$work/stdout" 2>"$work/stderr"
}

# A test that fails on iteration 3 stops the loop at 3 with that iteration's output saved.
rc=0
FAIL_ON=3 hunt demo wanted --profile order --iterations 10 --seed 100 || rc=$?
[ "$rc" = 1 ] && pass "failure exits 1" || fail "failure exits 1" "rc=$rc"
[ "$(cat "$work/count")" = 3 ] && pass "loop stops at the failing iteration" || fail "loop stops at the failing iteration" "runs=$(cat "$work/count")"
grep -q 'profile=order seed=100 iteration=3 of 10' "$work/stdout" && pass "profile, seed and iteration are printed" \
  || fail "profile, seed and iteration are printed" "$(cat "$work/stdout")"
log="$(ls "$work/out"/*iter3.log 2>/dev/null || true)"
[ -n "$log" ] && grep -q 'assertion failed on run 3' "$log" && pass "failing iteration's output is saved" \
  || fail "failing iteration's output is saved" "log=$log"
[ -n "$log" ] && grep -q 'seed=103' "$log" && grep -q -- '--shuffle-seed 103' "$log" && pass "order profile logs and passes seed + iteration" \
  || fail "order profile logs and passes seed + iteration"
[ -n "$log" ] && grep -q -- '--exact tests::wanted' "$log" && ! grep -q 'tests::other' "$log" && pass "only the named test runs" \
  || fail "only the named test runs"

# All green: exit 0 after N iterations.
rc=0
hunt demo wanted --profile order --iterations 4 || rc=$?
[ "$rc" = 0 ] && [ "$(cat "$work/count")" = 4 ] && pass "green loop runs every iteration and exits 0" || fail "green loop runs every iteration and exits 0" "rc=$rc"

# single profile: taskset stand-in pins, one test thread and one tokio worker.
printf '#!/usr/bin/env bash\necho "taskset $*" >>"$COUNT.ts"\nshift 2\nexec "$@"\n' >"$work/taskset"
chmod +x "$work/taskset"
rc=0
FLAKE_HUNT_TASKSET="$work/taskset" FAIL_ON=2 hunt demo wanted --profile single --iterations 3 || rc=$?
log="$(ls "$work/out"/*iter2.log 2>/dev/null || true)"
[ "$rc" = 1 ] && [ -n "$log" ] && grep -q -- '--test-threads=1' "$log" && grep -q 'tokio=1' "$log" && grep -q 'taskset -c 0' "$work/count.ts" \
  && pass "single profile pins one core, one test thread, one tokio worker" || fail "single profile pins one core, one test thread, one tokio worker" "rc=$rc"

# io profile: the load is a dd loop; a missing dd exits non-zero.
rc=0
FLAKE_HUNT_DD="$work/no-such-dd" hunt demo wanted --profile io --iterations 2 || rc=$?
[ "$rc" != 0 ] && grep -q 'needs .*no-such-dd' "$work/stderr" && pass "io without its load tool exits non-zero and says so" \
  || fail "io without its load tool exits non-zero and says so" "rc=$rc $(cat "$work/stderr")"
rc=0
hunt demo wanted --profile io --iterations 2 || rc=$?
[ "$rc" = 0 ] && pass "io profile runs under its load" || fail "io profile runs under its load" "rc=$rc $(cat "$work/stderr")"

# A missing load tool never runs the test unloaded.
rc=0
FLAKE_HUNT_TASKSET="$work/no-such-taskset" hunt demo wanted --profile single --iterations 2 || rc=$?
[ "$rc" = 2 ] && pass "missing taskset exits 2" || fail "missing taskset exits 2" "rc=$rc"
grep -q 'needs .*no-such-taskset' "$work/stderr" && pass "missing tool is reported" || fail "missing tool is reported" "$(cat "$work/stderr")"
[ ! -e "$work/count" ] && pass "missing tool never runs the test" || fail "missing tool never runs the test"

# cpu profile without stress-ng falls back to busy loops and still runs.
rc=0
FLAKE_HUNT_STRESS_NG="$work/no-such-stress-ng" hunt demo wanted --profile cpu --iterations 2 || rc=$?
[ "$rc" = 0 ] && pass "cpu profile falls back to busy loops" || fail "cpu profile falls back to busy loops" "rc=$rc"

# Usage and unknown test.
rc=0
hunt demo wanted --profile nope || rc=$?
[ "$rc" = 2 ] && pass "unknown profile exits 2" || fail "unknown profile exits 2" "rc=$rc"
rc=0
hunt demo missing_test --profile order --iterations 1 || rc=$?
[ "$rc" = 2 ] && grep -q 'no test named missing_test' "$work/stderr" && pass "test absent from the binaries exits 2" \
  || fail "test absent from the binaries exits 2" "rc=$rc"

[ "$failures" -eq 0 ] || { echo "$failures failure(s)"; exit 1; }
echo "all passed"
