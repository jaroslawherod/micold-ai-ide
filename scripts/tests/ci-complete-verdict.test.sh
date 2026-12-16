#!/usr/bin/env bash
# Drives scripts/ci-complete-verdict.sh (#2382): the `ci complete` verdict, in particular that a
# skipped Rust job is success only when this run has nothing for it, and a failure otherwise.
set -uo pipefail
ROOT="$(git rev-parse --show-toplevel)"
V="$ROOT/scripts/ci-complete-verdict.sh"
failures=0
cases=0

# The build plans (#2382): a Rust change with no client change, and a change that selects nothing.
plan_rust='{"rust":{"crates":["micold-core"]},"client":{"jest":[],"e2e":[]},"shell":[],"full":false}'
plan_none='{"rust":{"crates":[]},"client":{"jest":[],"e2e":[]},"shell":[],"full":false}'
plan_client='{"rust":{"crates":[]},"client":{"jest":["apps/client/src/a.ts"],"e2e":[]},"shell":[],"full":false}'
plan_full='{"rust":{"crates":["*"]},"client":{"jest":["*"],"e2e":["*"]},"shell":[],"full":true}'
all_ran=(CLIENT=success CLIENTE2E=success CLIENTE2ESTACK=success E2EIMAGES=success KUBEE2E=success KUBEPRODE2E=success KUBEPOLICY=success COMPOSEEXAMPLE=success LOCALSTACKKIND=success)

# run <name> <want-exit> <KEY=VAL>... : every job succeeded unless overridden.
run() {
  local name="$1" want="$2"; shift 2
  local out got
  out="$(env CLASSIFY=success LINT=success SHELLSUITES=success CLIENT=skipped CLIENTE2E=skipped CLIENTE2ESTACK=skipped \
    TEST=success TESTBUILD=skipped TESTEXTRA=success FAILFAST=skipped SHARDS=1 LINUXDAEMONS=success REALRUNTIMEBUILD=skipped SANDBOX=skipped SSHREMOTE=skipped KUBECHART=skipped \
    E2EIMAGES=skipped KUBEE2E=skipped KUBEPRODE2E=skipped KUBEPOLICY=skipped COMPOSEEXAMPLE=skipped LOCALSTACKKIND=skipped DOCS=success ASSERTIONS=success DIFFCOVERAGE=success \
    MUTANTS=success EVENT=pull_request RUST=true DOCS_ONLY=false FULL_CI=false PR_PROVEN=false \
    PLAN="$plan_rust" GITHUB_STEP_SUMMARY=/dev/null "$@" "$V" 2>&1)"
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
run "a failed real-runtime archive blocks (the jobs it feeds are skipped)" 1 REALRUNTIMEBUILD=failure SANDBOX=skipped SSHREMOTE=skipped
run "the real-runtime archive and its jobs ran" 0 REALRUNTIMEBUILD=success SANDBOX=success SSHREMOTE=success

# rust=false on a pull request: the Rust jobs are legitimately skipped.
rust_off=(PLAN="$plan_none" EVENT=pull_request RUST=false LINT=skipped TEST=skipped LINUXDAEMONS=skipped MUTANTS=skipped DIFFCOVERAGE=skipped)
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

# A push runs the planned scope like a pull request (#2578); the nightly runs everything.
run "push, rust=false, lint skipped (planned scope, #2578)" 0 PLAN="$plan_none" EVENT=push RUST=false LINT=skipped TEST=skipped LINUXDAEMONS=skipped TESTEXTRA=skipped CLIENTE2ESTACK=success E2EIMAGES=success KUBEE2E=success KUBEPRODE2E=success KUBEPOLICY=success COMPOSEEXAMPLE=success LOCALSTACKKIND=success
run "push, the plan needs Rust, lint skipped" 1 EVENT=push RUST=false LINT=skipped
run "push, full ci forced, lint skipped" 1 EVENT=push RUST=false FULL_CI=true LINT=skipped
run "schedule, test skipped" 1 EVENT=schedule TEST=skipped

# Documentation-only and proven pushes.
run "docs only, Rust jobs skipped" 0 DOCS_ONLY=true RUST=false EVENT=push LINT=skipped TEST=skipped LINUXDAEMONS=skipped
run "proven push, lint skipped" 0 EVENT=push PR_PROVEN=true LINT=skipped CLIENTE2ESTACK=success E2EIMAGES=success KUBEE2E=success KUBEPRODE2E=success KUBEPOLICY=success COMPOSEEXAMPLE=success LOCALSTACKKIND=success
run "proven push, test skipped" 1 EVENT=push PR_PROVEN=true TEST=skipped

# Sharding (#2382 M4b): the archive job runs exactly when the plan shards the tests.
run "sharded, archive built" 0 SHARDS=4 TESTBUILD=success
run "sharded, archive skipped while rust=true" 1 SHARDS=4 TESTBUILD=skipped
run "sharded, archive failed" 1 SHARDS=4 TESTBUILD=failure TEST=skipped
run "unsharded, archive skipped" 0 SHARDS=1 TESTBUILD=skipped
run "no shard count, archive skipped" 0 SHARDS= TESTBUILD=skipped
run "rust=true, core/doctests/budgets skipped" 1 TESTEXTRA=skipped
run "core/doctests/budgets failed" 1 TESTEXTRA=failure
run "rust=false, core/doctests/budgets skipped" 0 "${rust_off[@]}" TESTEXTRA=skipped
# Fail fast (#2382 M4b): the cancel job is information only; the red cheap check blocks.
run "fail-fast cancelled the run, lint red" 1 FAILFAST=success LINT=failure TEST=cancelled
run "fail-fast cancelled itself" 0 FAILFAST=cancelled
run "fail-fast could not cancel" 0 FAILFAST=failure

# Guardrails stay advisory unless their switch is true.
run "advisory mutants red" 0 MUTANTS=failure
run "blocking mutants red" 1 MUTANTS=failure GUARDRAIL_MUTANTS_BLOCK=true

# The build plan is compared with what ran (#2382).
run "plan needs Rust, rust=false, Rust jobs skipped" 1 "${rust_off[@]}" PLAN="$plan_rust"
run "plan selects nothing, rust=false, skipped" 0 "${rust_off[@]}" PLAN="$plan_none"
run "plan needs the client, client skipped" 1 PLAN="$plan_client" RUST=false LINT=skipped TEST=skipped LINUXDAEMONS=skipped
run "plan needs the client, client ran" 0 PLAN="$plan_client" RUST=false LINT=skipped TEST=skipped LINUXDAEMONS=skipped "${all_ran[@]}"
run "plan needs the client, e2e stack skipped (on demand)" 0 PLAN="$plan_client" RUST=false LINT=skipped TEST=skipped LINUXDAEMONS=skipped CLIENT=success CLIENTE2E=success
run "plan needs the client, e2e cancelled" 1 PLAN="$plan_client" RUST=false LINT=skipped TEST=skipped LINUXDAEMONS=skipped CLIENT=success CLIENTE2E=cancelled CLIENTE2ESTACK=success
run "full plan, everything ran" 0 PLAN="$plan_full" "${all_ran[@]}"
run "compose example red" 1 PLAN="$plan_full" "${all_ran[@]}" COMPOSEEXAMPLE=failure
run "compose example skipped on main" 1 EVENT=push PLAN="$plan_full" "${all_ran[@]}" COMPOSEEXAMPLE=skipped
run "full plan, client skipped" 1 PLAN="$plan_full" CLIENT=skipped CLIENTE2E=success CLIENTE2ESTACK=success
run "no plan, client skipped (selects everything)" 1 PLAN=
run "garbage plan, client skipped" 1 PLAN="not json"
run "no plan, rust=false, lint skipped" 1 "${rust_off[@]}" PLAN=
run "no plan, everything ran" 0 PLAN= "${all_ran[@]}"
run "docs only, no plan, everything skipped" 0 DOCS_ONLY=true RUST=false EVENT=push PLAN= LINT=skipped TEST=skipped LINUXDAEMONS=skipped
run "proven push, full plan, lint skipped" 0 EVENT=push PR_PROVEN=true PLAN="$plan_full" LINT=skipped "${all_ran[@]}"

# #2463: the plan, not the `rust` attribute, decides. A path only the shell suites read (rust=true)
# skips the Rust jobs when the plan selects no crate; the `shell suites` job is checked like a Rust job.
plan_shell='{"rust":{"crates":[]},"client":{"jest":[],"e2e":[]},"shell":["a.test.sh"],"full":false}'
shell_only=(PLAN="$plan_shell" RUST=true LINT=skipped TEST=skipped TESTEXTRA=skipped LINUXDAEMONS=skipped)
run "plan selects no crate, rust=true, Rust jobs skipped" 0 "${shell_only[@]}"
run "plan selects no crate, ci:full, lint skipped" 1 "${shell_only[@]}" FULL_CI=true
run "plan needs suites, suites skipped" 1 "${shell_only[@]}" SHELLSUITES=skipped
run "plan needs suites, suites failed" 1 "${shell_only[@]}" SHELLSUITES=failure
run "plan needs no suite, suites skipped" 0 SHELLSUITES=skipped
run "no plan, suites skipped" 1 PLAN= "${all_ran[@]}" SHELLSUITES=skipped
run "docs only, suites skipped" 0 DOCS_ONLY=true RUST=false PLAN= LINT=skipped TEST=skipped LINUXDAEMONS=skipped SHELLSUITES=skipped
run "proven push, suites skipped" 0 EVENT=push PR_PROVEN=true PLAN="$plan_full" LINT=skipped SHELLSUITES=skipped "${all_ran[@]}"
run "push, suites skipped" 1 EVENT=push PLAN="$plan_full" SHELLSUITES=skipped "${all_ran[@]}"

# #2475: e2e on demand. client-e2e-stack, kube-e2e and local-stack-kind are skipped on a pull request
# unless labeled, and must run on main, the nightly and a dispatch.
run "pr without the label, e2e skipped" 0 RUN_E2E=false
run "pr with the label, e2e ran" 0 RUN_E2E=true E2EIMAGES=success KUBEE2E=success KUBEPRODE2E=success KUBEPOLICY=success COMPOSEEXAMPLE=success LOCALSTACKKIND=success CLIENTE2ESTACK=success
run "pr with the label, e2e-images failed (the jobs that load it are skipped)" 1 RUN_E2E=true E2EIMAGES=failure KUBEE2E=skipped KUBEPRODE2E=skipped KUBEPOLICY=skipped COMPOSEEXAMPLE=skipped LOCALSTACKKIND=skipped CLIENTE2ESTACK=success
run "pr with the label, e2e-images skipped" 1 RUN_E2E=true E2EIMAGES=skipped KUBEE2E=success KUBEPRODE2E=success KUBEPOLICY=success COMPOSEEXAMPLE=success LOCALSTACKKIND=success CLIENTE2ESTACK=success
run "main, e2e-images skipped" 1 EVENT=push RUN_E2E=true PLAN="$plan_full" CLIENT=success CLIENTE2E=success E2EIMAGES=skipped
run "pr with the label, kube-e2e skipped" 1 RUN_E2E=true KUBEE2E=skipped LOCALSTACKKIND=success CLIENTE2ESTACK=success
run "pr with the label, kube-e2e failed" 1 RUN_E2E=true KUBEE2E=failure LOCALSTACKKIND=success CLIENTE2ESTACK=success
run "main, e2e skipped" 1 EVENT=push RUN_E2E=true PLAN="$plan_full" CLIENT=success CLIENTE2E=success
run "main, docs only, e2e skipped" 0 EVENT=push DOCS_ONLY=true RUST=false PLAN= LINT=skipped TEST=skipped LINUXDAEMONS=skipped
run "nightly, e2e ran" 0 EVENT=schedule RUN_E2E=true PLAN="$plan_full" CLIENT=success CLIENTE2E=success CLIENTE2ESTACK=success E2EIMAGES=success KUBEE2E=success KUBEPRODE2E=success KUBEPOLICY=success COMPOSEEXAMPLE=success LOCALSTACKKIND=success
tmp="$(mktemp)"
GITHUB_STEP_SUMMARY="$tmp" CLASSIFY=success LINT=skipped TEST=skipped LINUXDAEMONS=skipped EVENT=pull_request RUN_E2E=false \
  RUST=false DOCS_ONLY=false FULL_CI=false KUBEE2E=skipped "$V" >/dev/null 2>&1
cases=$((cases + 1))
if grep -q 'e2e jobs skipped' "$tmp" && grep -q 'kube-e2e' "$tmp"; then
  echo "ok   summary lists the skipped e2e jobs"
else
  failures=$((failures + 1)); echo "FAIL summary lists the skipped e2e jobs"; cat "$tmp"
fi
rm -f "$tmp"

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
