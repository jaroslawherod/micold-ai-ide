#!/usr/bin/env bash
# Drives scripts/ci/ci-complete-verdict.sh (#2382): the `ci complete` verdict, in particular that a
# skipped Rust job is success only when this run has nothing for it, and a failure otherwise.
set -uo pipefail
ROOT="$(git rev-parse --show-toplevel)"
V="$ROOT/scripts/ci/ci-complete-verdict.sh"
failures=0
cases=0

# The build plans (#2382): a Rust change with no client change, and a change that selects nothing.
plan_rust='{"rust":{"crates":["micold-core"]},"client":{"jest":[],"e2e":[]},"shell":[],"full":false,"e2e":{"full":false,"images":false,"kube":[],"prod":false,"policy":false,"compose":false,"local":false,"browsers":["chromium"]}}'
plan_none='{"rust":{"crates":[]},"client":{"jest":[],"e2e":[]},"shell":[],"full":false,"e2e":{"full":false,"images":false,"kube":[],"prod":false,"policy":false,"compose":false,"local":false,"browsers":["chromium"]}}'
plan_client='{"rust":{"crates":[]},"client":{"jest":["apps/client/src/a.ts"],"e2e":[]},"shell":[],"full":false,"e2e":{"full":false,"images":false,"kube":[],"prod":false,"policy":false,"compose":false,"local":false,"browsers":["chromium"]}}'
plan_full='{"rust":{"crates":["*"]},"client":{"jest":["*"],"e2e":["*"]},"shell":[],"full":true,"e2e":{"full":true,"images":true,"kube":["base"],"prod":true,"policy":true,"compose":true,"local":true,"browsers":["chromium","firefox","webkit"]}}'
all_ran=(CLIENT=success CLIENTE2E=success CLIENTE2EREAL=success E2EIMAGES=success KUBEE2E=success KUBEPRODE2E=success KUBEPOLICY=success COMPOSEEXAMPLE=success)

# run <name> <want-exit> <KEY=VAL>... : every job succeeded unless overridden.
run() {
  local name="$1" want="$2"; shift 2
  local out got
  out="$(env CLASSIFY=success LINT=success SHELLSUITES=success CLIENT=skipped CLIENTE2E=skipped CLIENTE2EREAL=success \
    TEST=success TESTEXTRAS=success FAILFAST=skipped KUBECHART=skipped \
    E2EIMAGES=skipped KUBEE2E=skipped KUBEPRODE2E=skipped KUBEPOLICY=skipped COMPOSEEXAMPLE=skipped DOCS=success ASSERTIONS=success DIFFCOVERAGE=success \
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
run "a failed test-extras blocks" 1 TESTEXTRAS=failure
run "test-extras skipped while the plan needs Rust blocks" 1 TESTEXTRAS=skipped DOCS_ONLY=false RUST=false
run "a cancelled job blocks" 1 CLIENT=cancelled

# rust=false on a pull request: the Rust jobs are legitimately skipped.
rust_off=(PLAN="$plan_none" EVENT=pull_request RUST=false LINT=skipped TEST=skipped MUTANTS=skipped DIFFCOVERAGE=skipped)
run "rust=false, Rust jobs skipped" 0 "${rust_off[@]}"
run "rust=false, a Rust job still failing" 1 "${rust_off[@]}" LINT=failure

# rust=true: a skip of any Rust job is a failure.
run "rust=true, lint skipped" 1 LINT=skipped
run "rust=true, test skipped" 1 TEST=skipped
run "rust unset (classify failed), lint skipped" 1 RUST= LINT=skipped CLASSIFY=failure

# ci:full / full-ci forces the whole pipeline: the skip is wrong even if rust were false.
run "full_ci, rust=false, lint skipped" 1 "${rust_off[@]}" FULL_CI=true
run "full_ci, rust=true, all ran" 0 FULL_CI=true RUST=true

# A push runs the planned scope like a pull request (#2578); the nightly runs everything.
run "push, rust=false, lint skipped (planned scope, #2578)" 0 PLAN="$plan_none" EVENT=push RUST=false LINT=skipped TEST=skipped E2EIMAGES=success KUBEE2E=success KUBEPRODE2E=success KUBEPOLICY=success COMPOSEEXAMPLE=success
run "push, the plan needs Rust, lint skipped" 1 EVENT=push RUST=false LINT=skipped
run "push, full ci forced, lint skipped" 1 EVENT=push RUST=false FULL_CI=true LINT=skipped
run "schedule, test skipped" 1 EVENT=schedule TEST=skipped

# #3131: a merge group is planned like a pull request, and has no diff coverage of its own (it ran on the pull request).
run "merge_group, rust=false, lint skipped" 0 PLAN="$plan_none" EVENT=merge_group RUST=false LINT=skipped TEST=skipped MUTANTS=skipped DIFFCOVERAGE=skipped
run "merge_group, the plan needs Rust, lint skipped" 1 EVENT=merge_group RUST=false LINT=skipped
run "merge_group, a failed job blocks" 1 EVENT=merge_group TEST=failure
run "merge_group, diff coverage skipped" 0 EVENT=merge_group DIFFCOVERAGE=skipped GUARDRAIL_COVERAGE_BLOCK=true

# Documentation-only and proven pushes.
run "docs only, Rust jobs skipped" 0 DOCS_ONLY=true RUST=false EVENT=push LINT=skipped TEST=skipped
run "proven push, lint skipped" 0 EVENT=push PR_PROVEN=true LINT=skipped E2EIMAGES=success KUBEE2E=success KUBEPRODE2E=success KUBEPOLICY=success COMPOSEEXAMPLE=success
run "proven push, test skipped" 1 EVENT=push PR_PROVEN=true TEST=skipped

# Diff coverage (#2845): a step of `test`, read as its own result.
run "blocking diff coverage red" 1 TEST=failure DIFFCOVERAGE=failure GUARDRAIL_COVERAGE_BLOCK=true
run "advisory diff coverage red (its step does not fail the job)" 0 DIFFCOVERAGE=failure GUARDRAIL_COVERAGE_BLOCK=false
run "blocking diff coverage skipped though the tests ran" 1 DIFFCOVERAGE=skipped GUARDRAIL_COVERAGE_BLOCK=true
run "diff coverage skipped on a push" 0 EVENT=push DIFFCOVERAGE=skipped GUARDRAIL_COVERAGE_BLOCK=true E2EIMAGES=success KUBEE2E=success KUBEPRODE2E=success KUBEPOLICY=success COMPOSEEXAMPLE=success
run "diff coverage skipped with the tests" 0 "${rust_off[@]}" GUARDRAIL_COVERAGE_BLOCK=true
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
run "plan needs the client, client skipped" 1 PLAN="$plan_client" RUST=false LINT=skipped TEST=skipped
run "plan needs the client, client ran" 0 PLAN="$plan_client" RUST=false LINT=skipped TEST=skipped "${all_ran[@]}"
run "plan needs the client, e2e stack skipped (on demand)" 0 PLAN="$plan_client" RUST=false LINT=skipped TEST=skipped CLIENT=success CLIENTE2E=success
run "plan needs the client, e2e cancelled" 1 PLAN="$plan_client" RUST=false LINT=skipped TEST=skipped CLIENT=success CLIENTE2E=cancelled
run "full plan, everything ran" 0 PLAN="$plan_full" "${all_ran[@]}"
run "compose example red" 1 PLAN="$plan_full" "${all_ran[@]}" COMPOSEEXAMPLE=failure
run "compose example skipped on main" 1 EVENT=push PLAN="$plan_full" "${all_ran[@]}" COMPOSEEXAMPLE=skipped
run "full plan, client skipped" 1 PLAN="$plan_full" CLIENT=skipped CLIENTE2E=success
run "no plan, client skipped (selects everything)" 1 PLAN=
run "garbage plan, client skipped" 1 PLAN="not json"
run "no plan, rust=false, lint skipped" 1 "${rust_off[@]}" PLAN=
run "no plan, everything ran" 0 PLAN= "${all_ran[@]}"
run "docs only, no plan, everything skipped" 0 DOCS_ONLY=true RUST=false EVENT=push PLAN= LINT=skipped TEST=skipped
run "proven push, full plan, lint skipped" 0 EVENT=push PR_PROVEN=true PLAN="$plan_full" LINT=skipped "${all_ran[@]}"

# #2463: the plan, not the `rust` attribute, decides. A path only the shell suites read (rust=true)
# skips the Rust jobs when the plan selects no crate; the `shell suites` job is checked like a Rust job.
plan_shell='{"rust":{"crates":[]},"client":{"jest":[],"e2e":[]},"shell":["a.test.sh"],"full":false,"e2e":{"full":false,"images":false,"kube":[],"prod":false,"policy":false,"compose":false,"local":false,"browsers":["chromium"]}}'
shell_only=(PLAN="$plan_shell" RUST=true LINT=skipped TEST=skipped)
run "plan selects no crate, rust=true, Rust jobs skipped" 0 "${shell_only[@]}"
run "plan selects no crate, ci:full, lint skipped" 1 "${shell_only[@]}" FULL_CI=true
run "plan needs suites, suites skipped" 1 "${shell_only[@]}" SHELLSUITES=skipped
run "plan needs suites, suites failed" 1 "${shell_only[@]}" SHELLSUITES=failure
run "plan needs no suite, suites skipped" 0 SHELLSUITES=skipped
run "no plan, suites skipped" 1 PLAN= "${all_ran[@]}" SHELLSUITES=skipped
run "docs only, suites skipped" 0 DOCS_ONLY=true RUST=false PLAN= LINT=skipped TEST=skipped SHELLSUITES=skipped
run "proven push, suites skipped" 0 EVENT=push PR_PROVEN=true PLAN="$plan_full" LINT=skipped SHELLSUITES=skipped "${all_ran[@]}"
run "push, suites skipped" 1 EVENT=push PLAN="$plan_full" SHELLSUITES=skipped "${all_ran[@]}"

# #2826: the e2e jobs run when the plan selects them. A pull request's plan selects the ones its paths map to;
# a skip of a selected job blocks, and a skip of one the plan does not select is fine.
plan_kube='{"rust":{"crates":[]},"client":{"jest":[],"e2e":[]},"shell":[],"full":false,"e2e":{"full":false,"images":true,"kube":["auth","auth2"],"prod":false,"policy":false,"compose":false,"local":false,"browsers":["chromium"]}}'
kube_pr=(PLAN="$plan_kube" RUST=false LINT=skipped TEST=skipped MUTANTS=skipped DIFFCOVERAGE=skipped)
run "pr, no e2e selected, e2e skipped" 0
run "pr, kube selected, the selected jobs ran" 0 "${kube_pr[@]}" E2EIMAGES=success KUBEE2E=success
run "pr, kube selected, the others skipped" 0 "${kube_pr[@]}" E2EIMAGES=success KUBEE2E=success KUBEPRODE2E=skipped KUBEPOLICY=skipped COMPOSEEXAMPLE=skipped
run "pr, kube selected, e2e-images skipped" 1 "${kube_pr[@]}" E2EIMAGES=skipped KUBEE2E=success
run "pr, kube selected, kube-e2e skipped" 1 "${kube_pr[@]}" E2EIMAGES=success KUBEE2E=skipped
run "pr, kube selected, kube-e2e failed" 1 "${kube_pr[@]}" E2EIMAGES=success KUBEE2E=failure
run "pr, kube selected, e2e-images failed (the jobs that load it are skipped)" 1 "${kube_pr[@]}" E2EIMAGES=failure KUBEE2E=skipped
run "pr, kube selected, kube-prod-e2e ran though not selected" 0 "${kube_pr[@]}" E2EIMAGES=success KUBEE2E=success KUBEPRODE2E=success
run "pr, the full plan (run-e2e label), everything ran" 0 PLAN="$plan_full" "${all_ran[@]}"
run "main, e2e-images skipped" 1 EVENT=push PLAN="$plan_full" "${all_ran[@]}" E2EIMAGES=skipped
run "main, e2e skipped" 1 EVENT=push PLAN="$plan_full" CLIENT=success CLIENTE2E=success
run "main, docs only, e2e skipped" 0 EVENT=push DOCS_ONLY=true RUST=false PLAN= LINT=skipped TEST=skipped
run "nightly, e2e ran" 0 EVENT=schedule PLAN="$plan_full" "${all_ran[@]}"
# #2849: a draft's fast lane skips the heavy jobs; the cheap checks still block. Its gate is named `draft checks`
# (ci.yml), so it never satisfies the required `ci complete`; the same results on the ready pull request are blocked.
draft_lane=(PLAN="$plan_full" FAST_LANE=true)
run "draft, the cheap checks ran, the heavy jobs skipped" 0 "${draft_lane[@]}" CLIENT=success
run "draft, a red cheap check blocks" 1 "${draft_lane[@]}" CLIENT=success LINT=failure
run "draft, the tests skipped blocks" 1 "${draft_lane[@]}" CLIENT=success TEST=skipped
run "draft, the web unit tests skipped blocks" 1 "${draft_lane[@]}" CLIENT=skipped
run "draft, the shell suites skipped blocks" 1 "${draft_lane[@]}" CLIENT=success SHELLSUITES=skipped
run "draft then ready on the same commit: the draft's results do not pass" 1 PLAN="$plan_full" FAST_LANE=false CLIENT=success
run "draft then ready on the same commit: the full run passes" 0 PLAN="$plan_full" FAST_LANE=false "${all_ran[@]}"
run "ready: skipped browsers block" 1 PLAN="$plan_full" FAST_LANE=false "${all_ran[@]}" CLIENTE2E=skipped
tmp="$(mktemp)"
GITHUB_STEP_SUMMARY="$tmp" CLASSIFY=success CLIENT=success EVENT=pull_request PLAN="$plan_full" FAST_LANE=true "$V" >/dev/null 2>&1
cases=$((cases + 1))
if grep -q 'mark the pull request ready' "$tmp" && ! grep -q 'Label the pull request `run-e2e`' "$tmp"; then
  echo "ok   draft summary says how to get the full run"
else
  failures=$((failures + 1)); echo "FAIL draft summary says how to get the full run"; cat "$tmp"
fi
rm -f "$tmp"

tmp="$(mktemp)"
GITHUB_STEP_SUMMARY="$tmp" CLASSIFY=success LINT=skipped TEST=skipped EVENT=pull_request PLAN="$plan_none" \
  RUST=false DOCS_ONLY=false FULL_CI=false KUBEE2E=skipped "$V" >/dev/null 2>&1
cases=$((cases + 1))
if grep -q 'e2e jobs the plan did not select' "$tmp" && grep -q 'kube-e2e' "$tmp"; then
  echo "ok   summary lists the e2e jobs the plan did not select"
else
  failures=$((failures + 1)); echo "FAIL summary lists the e2e jobs the plan did not select"; cat "$tmp"
fi
rm -f "$tmp"

# #3062: the browser against a real orchestrator runs for a change of the client, a crate or the framework.
run "real browser tests failed" 1 CLIENTE2EREAL=failure
run "real browser tests skipped while the plan needs Rust" 1 CLIENTE2EREAL=skipped
run "real browser tests skipped while the plan needs the client" 1 PLAN="$plan_client" RUST=false LINT=skipped TEST=skipped CLIENT=success CLIENTE2E=success CLIENTE2EREAL=skipped
run "real browser tests skipped, the plan needs neither" 0 PLAN="$plan_none" RUST=false LINT=skipped TEST=skipped MUTANTS=skipped DIFFCOVERAGE=skipped CLIENTE2EREAL=skipped
run "real browser tests skipped on a documentation-only change" 0 DOCS_ONLY=true LINT=skipped TEST=skipped CLIENTE2EREAL=skipped
run "draft, the real browser tests skipped" 0 "${draft_lane[@]}" CLIENT=success CLIENTE2EREAL=skipped

# The summary names what was selected.
tmp="$(mktemp)"
GITHUB_STEP_SUMMARY="$tmp" CLASSIFY=success LINT=skipped TEST=skipped EVENT=pull_request PLAN="$plan_none" \
  RUST=false DOCS_ONLY=false FULL_CI=false "$V" >/dev/null 2>&1
cases=$((cases + 1))
if grep -q 'rust=false' "$tmp" && grep -q 'no path declared micold-rust changed' "$tmp"; then
  echo "ok   summary says why"
else
  failures=$((failures + 1)); echo "FAIL summary says why"; cat "$tmp"
fi
rm -f "$tmp"

# #3206: a job skipped because its inputs passed in an earlier run (scripts/ci/ci-reuse.sh) passes, on a pull request or a
# merge group or a push to main without a full-CI label, and only the job it names.
reused_rust=(LINT=skipped TEST=skipped TESTEXTRAS=skipped SHELLSUITES=skipped DIFFCOVERAGE=skipped GUARDRAIL_COVERAGE_BLOCK=true REUSED=" lint test test-extras shell ")
run "reused Rust jobs and shell suites pass" 0 "${reused_rust[@]}"
run "reused: a merge group too" 0 "${reused_rust[@]}" EVENT=merge_group
run "reused: a push to main too" 0 "${reused_rust[@]}" EVENT=push
run "reused: not on a dispatch" 1 "${reused_rust[@]}" EVENT=workflow_dispatch
run "reused: not on the nightly" 1 "${reused_rust[@]}" EVENT=schedule
run "reused: not under full-ci" 1 "${reused_rust[@]}" FULL_CI=true
run "reused: only the named job" 1 TEST=skipped REUSED=" test-extras "
run "reused: a failure still blocks" 1 TEST=failure REUSED=" test "
e2e_reused=(PLAN="$plan_full" CLIENT=skipped CLIENTE2E=skipped RUST=true REUSED=" client client-e2e e2e-images kube-e2e kube-prod-e2e kube-policy compose-example ")
run "reused client and e2e jobs pass" 0 "${e2e_reused[@]}"
run "reused: an e2e job the list leaves out still blocks" 1 "${e2e_reused[@]}" REUSED=" client client-e2e e2e-images kube-e2e kube-prod-e2e kube-policy "

echo
if [ "$failures" -ne 0 ]; then
  echo "ci-complete-verdict: $failures of $cases case(s) failed"
  exit 1
fi
echo "ci-complete-verdict: all $cases cases passed"
