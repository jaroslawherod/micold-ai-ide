#!/usr/bin/env bash
# Drives scripts/ci-complete-verdict.sh (#2382): the `ci complete` verdict, in particular that a
# skipped Rust job is success only when this run has nothing for it, and a failure otherwise.
set -uo pipefail
ROOT="$(git rev-parse --show-toplevel)"
V="$ROOT/scripts/ci-complete-verdict.sh"
failures=0
cases=0

# run <name> <want-exit> <KEY=VAL>... : every job succeeded unless overridden.
run() {
  local name="$1" want="$2"; shift 2
  local out got
  out="$(env CLASSIFY=success LINT=success CLIENT=skipped CLIENTE2E=skipped CLIENTE2ESTACK=skipped \
    TEST=success LINUXDAEMONS=success SANDBOX=skipped SSHREMOTE=skipped KUBECHART=skipped \
    KUBEE2E=skipped LOCALSTACKKIND=skipped DOCS=success ASSERTIONS=success DIFFCOVERAGE=success \
    MUTANTS=success EVENT=pull_request RUST=true DOCS_ONLY=false FULL_CI=false PR_PROVEN=false \
    GITHUB_STEP_SUMMARY=/dev/null "$@" "$V" 2>&1)"
  got=$?
  cases=$((cases + 1))
  if [ "$got" -ne "$want" ]; then
    failures=$((failures + 1))
    printf 'FAIL %s: want exit %s, got %s\n%s\n' "$name" "$want" "$got" "$out"
  else
    printf 'ok   %s\n' "$name"
  fi
}

run "everything succeeded" 0
run "a failed job blocks" 1 TEST=failure
run "a cancelled job blocks" 1 CLIENT=cancelled

# rust=false on a pull request: the Rust jobs are legitimately skipped.
rust_off=(EVENT=pull_request RUST=false LINT=skipped TEST=skipped LINUXDAEMONS=skipped MUTANTS=skipped DIFFCOVERAGE=skipped)
run "rust=false, Rust jobs skipped" 0 "${rust_off[@]}"
run "rust=false, a Rust job still failing" 1 "${rust_off[@]}" LINT=failure

# rust=true: a skip of any Rust job is a failure.
run "rust=true, lint skipped" 1 LINT=skipped
run "rust=true, test skipped" 1 TEST=skipped
run "rust=true, linux-daemons skipped" 1 LINUXDAEMONS=skipped
run "rust unset (classify failed), lint skipped" 1 RUST= LINT=skipped CLASSIFY=failure

# ci:full / full-ci forces the whole pipeline: the skip is wrong even if rust were false.
run "full_ci, rust=false, lint skipped" 1 "${rust_off[@]}" FULL_CI=true
run "full_ci, rust=true, all ran" 0 FULL_CI=true RUST=true

# Pushes and the nightly always run everything.
run "push, rust=false, lint skipped" 1 EVENT=push RUST=false LINT=skipped
run "schedule, test skipped" 1 EVENT=schedule TEST=skipped

# Documentation-only and proven pushes.
run "docs only, Rust jobs skipped" 0 DOCS_ONLY=true RUST=false EVENT=push LINT=skipped TEST=skipped LINUXDAEMONS=skipped
run "proven push, lint skipped" 0 EVENT=push PR_PROVEN=true LINT=skipped
run "proven push, test skipped" 1 EVENT=push PR_PROVEN=true TEST=skipped

# Guardrails stay advisory unless their switch is true.
run "advisory mutants red" 0 MUTANTS=failure
run "blocking mutants red" 1 MUTANTS=failure GUARDRAIL_MUTANTS_BLOCK=true

# The summary names what was selected.
tmp="$(mktemp)"
GITHUB_STEP_SUMMARY="$tmp" CLASSIFY=success LINT=skipped TEST=skipped LINUXDAEMONS=skipped EVENT=pull_request \
  RUST=false DOCS_ONLY=false FULL_CI=false "$V" >/dev/null 2>&1
cases=$((cases + 1))
if grep -q 'rust=false' "$tmp" && grep -q 'no path declared micold-rust changed' "$tmp"; then
  echo "ok   summary says why"
else
  failures=$((failures + 1)); echo "FAIL summary says why"; cat "$tmp"
fi
rm -f "$tmp"

echo
if [ "$failures" -ne 0 ]; then
  echo "ci-complete-verdict: $failures of $cases case(s) failed"
  exit 1
fi
echo "ci-complete-verdict: all $cases cases passed"
