#!/usr/bin/env bash
# Regression checks for scripts/ci/mutants-diff.sh.
#
# The baseline: cargo-mutants' scratch copy must keep .git, or micold-core's tests that run
# `git check-attr` fail the unmutated baseline (exit 4).
#
# The dependencies: cargo-mutants builds and tests with them optimised, or a shard with the
# orchestrator's tests has no budget left for its mutants.
#
# The time budget: a run cut off by CI's job limit reports nothing, so MUTANTS_BUDGET ends it first
# and the script reports what was tested. cargo is stubbed.
set -uo pipefail
ROOT="$(git rev-parse --show-toplevel)"
SCRIPT="$ROOT/scripts/ci/mutants-diff.sh"
tmp="$(mktemp -d)"
trap 'rm -rf "$tmp"' EXIT
fails=0
check() { # <what> <command...>
  local what="$1"
  shift
  if "$@"; then echo "ok: $what"; else echo "FAIL: $what" >&2; fails=1; fi
}

check "passes --copy-vcs true" grep -q -- '--copy-vcs true' "$SCRIPT"
# Unoptimised dependencies made the orchestrator's tests use most of the budget (#3424).
check "optimises dependencies" grep -qF -- "--cargo-arg='--config=profile.dev.package.\"*\".opt-level=2'" "$SCRIPT"

mkdir "$tmp/bin"
cat >"$tmp/bin/cargo" <<'STUB'
#!/usr/bin/env bash
# Stands in for `cargo mutants`: 5 mutants, 3 tested (none with STUB_NONE), STUB_MISSED of them
# survivors, then either is killed outright (STUB_KILL), runs on (STUB_SLEEP) or exits STUB_EXIT.
while [ "$#" -gt 0 ]; do [ "$1" = --output ] && out="$2/mutants.out"; shift; done
mkdir -p "$out"
echo '[1,2,3,4,5]' >"$out/mutants.json"
[ -z "${STUB_KILL:-}" ] || kill -9 $$
if [ -n "${STUB_NONE:-}" ]; then sleep "${STUB_SLEEP:-0}"; exit "${STUB_EXIT:-0}"; fi
printf 'caught one\ncaught two\n' >"$out/caught.txt"
if [ "${STUB_MISSED:-0}" = 1 ]; then echo "src/a.rs:1:1: survivor" >"$out/missed.txt"; else echo "caught three" >>"$out/caught.txt"; fi
sleep "${STUB_SLEEP:-0}"
exit "${STUB_EXIT:-0}"
STUB
chmod +x "$tmp/bin/cargo"

run() { # <name> <env...>: sets rc, summary and log
  local name="$1"
  shift
  log="$(cd "$ROOT" && env PATH="$tmp/bin:$PATH" GITHUB_STEP_SUMMARY=/dev/null MUTANTS_SHARD= "$@" \
    bash "$SCRIPT" HEAD "$tmp/$name" 2>&1)"
  rc=$?
  summary="$(cat "$tmp/$name/summary.md" 2>/dev/null)"
}
has() { grep -qF -- "$2" <<<"$1"; }

run survivor MUTANTS_BUDGET=1 STUB_SLEEP=30 STUB_MISSED=1
check "over budget with a survivor exits 2 (was $rc)" [ "$rc" = 2 ]
check "over budget says how many were tested" has "$summary" "3 of 5 mutants tested"
check "over budget lists the survivor" has "$summary" "src/a.rs:1:1: survivor"
check "over budget raises a warning" has "$log" "::warning"

run clean MUTANTS_BUDGET=1 STUB_SLEEP=30
check "over budget with no survivor exits 0 (was $rc)" [ "$rc" = 0 ]
check "over budget does not claim every mutant was caught" has "$summary" "No missed mutants among those tested."

# The baseline alone used the budget up: a shard that tested nothing has not passed.
run nothing MUTANTS_BUDGET=1 STUB_SLEEP=30 STUB_NONE=1
check "over budget with nothing tested fails (was $rc)" [ "$rc" != 0 ]
check "over budget with nothing tested says so" has "$summary" "0 of 5 mutants tested"
check "over budget with nothing tested claims no result" eval '! has "$summary" "No missed mutants"'

# 137 is also what a kill from elsewhere gives (the OOM killer): that is not the budget.
run killed MUTANTS_BUDGET=30 STUB_KILL=1
check "a kill within the budget fails (was $rc)" [ "$rc" = 137 ]
check "a kill within the budget is not reported as the budget" eval '! has "$summary" "time budget"'

run finished MUTANTS_BUDGET=30 STUB_EXIT=4
check "within budget keeps cargo-mutants' exit code (was $rc)" [ "$rc" = 4 ]
check "within budget is not reported as partial" eval '! has "$summary" "time budget"'

# The nightly: survivors go to the tracking issue, so they must not turn the run red (#3052).
run advisory MUTANTS_ADVISORY=true STUB_MISSED=1 STUB_EXIT=2
check "advisory with a survivor exits 0 (was $rc)" [ "$rc" = 0 ]
check "advisory still lists the survivor" has "$summary" "src/a.rs:1:1: survivor"
run advisory-timeout MUTANTS_ADVISORY=true STUB_EXIT=3
check "advisory with a timeout exits 0 (was $rc)" [ "$rc" = 0 ]
run advisory-broken MUTANTS_ADVISORY=true STUB_EXIT=4
check "advisory keeps a failed baseline red (was $rc)" [ "$rc" = 4 ]

exit "$fails"
