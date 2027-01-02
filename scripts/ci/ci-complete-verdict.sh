#!/usr/bin/env bash
# The verdict of the `ci complete` merge gate (#2382), extracted from ci.yml so a test can drive it.
#
#   <JOB>=<result> ... CLASSIFY_* ... scripts/ci/ci-complete-verdict.sh
#
# Reads each covered job's result from the environment (names in ci.yml's `ci-complete` step),
# prints one line per job, appends a markdown table to $GITHUB_STEP_SUMMARY when set, and exits 1
# when anything blocks. A skipped job satisfies the gate, except a Rust job (lint,
# test): it may only be skipped when this run really has nothing for it, i.e. the change is
# documentation-only, or (lint) a proven main push, or a pull request or main push not forced by `full-ci` whose
# `rust` output is false or whose build plan selects no crate (#2463). A Rust job skipped while `rust` is true (or unset, as when
# classify failed) is BLOCKED: the gate checks its own skipping.
#
# The build plan (#2382, $PLAN, scripts/ci/ci-plan.sh) is compared with what ran as well: a Rust job or
# a client job that the plan needs (scripts/ci/ci-plan-select.sh rust-needed, client-needed) and that
# was skipped is BLOCKED, and so is every such job when the plan is missing or unparsable (that plan
# selects everything). A documentation-only change needs neither. A job the plan selected that did
# not run at all (no result, cancelled) is already BLOCKED by `check`.
#
# Diff coverage (#2845) is a step of the `test` job and comes here as that step's own result; on a pull request
# whose tests ran green it may not be skipped.
# E2E jobs (#2826): `e2e-images` (the images the kind jobs load), `kube-e2e`, `kube-prod-e2e`, `kube-policy` and
# `compose-example` run when the plan selects them (scripts/ci/ci-plan.sh, scripts/ci/ci-e2e-map.txt):
# a pull request and a push to main (#3369) run the ones their changed paths map to, the nightly, a dispatch and the
# `run-e2e` label run all of them. A skip of a job the plan selects is BLOCKED, and so is any skip when the plan
# is missing or unusable (a doubt selects everything). A skip of a job the plan does not select is fine, and the
# verdict names those; so is a documentation-only change.
# The draft fast lane (#2849, $FAST_LANE): a draft pull request with no full-ci or run-e2e label skips the e2e jobs and the
# web client browsers, and those skips pass. ci.yml names a draft's gate `draft checks`, never `ci complete`, so this verdict
# cannot let a draft merge; marking the pull request ready starts a full run, whose verdict is the one the merge needs.
# `fail-fast` (it cancels the run after a red cheap check) is shown for information and never blocks:
# the red check itself does.
set -uo pipefail
here="$(cd "$(dirname "${BASH_SOURCE[0]}")" && pwd)"

status=0
# #3206: a job skipped because the same inputs passed in an earlier run (scripts/ci/ci-reuse.sh, $REUSED). Only a pull request,
# a merge group or a push to main without a full-CI label reuses; elsewhere such a skip is judged like any other.
is_reused() { # <job id> <result>
  [ "$2" = skipped ] && [ "${FULL_CI:-}" != true ] || return 1
  case "${EVENT:-}" in pull_request | merge_group | push) ;; *) return 1 ;; esac
  case "${REUSED:-}" in *" $1 "*) return 0 ;; esac
  return 1
}
reused_ok() { printf 'ok       %-18s skipped (its inputs passed in an earlier run)\n' "$1"; }

check() { # <name> <result>
  case "$2" in
    success | skipped) printf 'ok       %-18s %s\n' "$1" "$2" ;;
    *) printf 'BLOCKED  %-18s %s\n' "$1" "$2"; status=1 ;;
  esac
}
guardrail() { # <name> <result> <blocking?>
  if [ "$3" = "true" ]; then check "$1" "$2"; else printf 'advisory %-18s %s\n' "$1" "$2"; fi
}

# #2578: a pull request, a merge group (#3131) and a push to main run the planned scope; the nightly, a
# dispatch and a release run everything (their plan is full, so no skip of a job the plan needs passes).
planned_event() { case "${EVENT:-}" in pull_request | merge_group | push) return 0 ;; *) return 1 ;; esac; }

# Why a skip of a Rust job is legitimate, or empty when it is not.
rust_skip_reason=""
if [ "${DOCS_ONLY:-}" = "true" ]; then
  rust_skip_reason="documentation-only change"
elif planned_event && [ "${RUST:-}" = "false" ] && [ "${FULL_CI:-}" != "true" ]; then
  rust_skip_reason="no path declared micold-rust changed"
elif planned_event && [ "${FULL_CI:-}" != "true" ] \
  && ! "$here/ci-plan-select.sh" rust-needed; then
  # #2463: a path only the shell suites read is micold-rust, yet the plan selects no crate for it.
  rust_skip_reason="the build plan selects no crate"
fi

# plan_needs <rust|client>: the plan needs these jobs (also when there is no usable plan).
plan_needs() {
  [ "${DOCS_ONLY:-}" = "true" ] && return 1
  "$here/ci-plan-select.sh" "$1-needed"
}

client_check() { # <name> <result>
  if is_reused "$1" "$2"; then reused_ok "$1"; return; fi
  if [ "$2" = "skipped" ] && plan_needs client; then
    printf 'BLOCKED  %-18s skipped, but the build plan needs it\n' "$1"
    status=1
    return
  fi
  check "$1" "$2"
}

# #2463: the shell suites run in their own job, from the plan's list. Skipped is fine for a
# documentation-only change, a proven main push, or a plan that lists no suite.
shell_check() { # <name> <result>
  if is_reused shell "$2"; then reused_ok "$1"; return; fi
  if [ "$2" = "skipped" ] && [ "${DOCS_ONLY:-}" != "true" ] \
    && ! { [ "${EVENT:-}" != "pull_request" ] && [ "${PR_PROVEN:-}" = "true" ]; } \
    && "$here/ci-plan-select.sh" shell-needed; then
    printf 'BLOCKED  %-18s skipped, but the build plan needs it\n' "$1"
    status=1
    return
  fi
  check "$1" "$2"
}

rust_check() { # <name> <result> [allow-proven]
  if is_reused "$1" "$2"; then reused_ok "$1"; return; fi
  if [ "$2" = "skipped" ]; then
    local why="$rust_skip_reason"
    if [ -n "$why" ] && [ "$why" != "documentation-only change" ] && plan_needs rust; then
      printf 'BLOCKED  %-18s skipped, but the build plan needs it (%s)\n' "$1" "$why"
      status=1
      return
    fi
    if [ -z "$why" ] && [ "${3:-}" = "proven" ] && [ "${PR_PROVEN:-}" = "true" ]; then
      why="push proven by its pull request"
    fi
    if [ -z "$why" ]; then
      printf 'BLOCKED  %-18s skipped while rust=%s (docs_only=%s, event=%s)\n' \
        "$1" "${RUST:-unset}" "${DOCS_ONLY:-unset}" "${EVENT:-unset}"
      status=1
      return
    fi
    printf 'ok       %-18s skipped (%s)\n' "$1" "$why"
    return
  fi
  check "$1" "$2"
}

# #2826: an e2e job. Skipped is fine when the plan does not select it (documentation-only changes select none).
# Collects the skipped ones for the summary.
e2e_skipped=()
e2e_check() { # <name> <result> [<plan job name>]
  if is_reused "$1" "$2"; then reused_ok "$1"; return; fi
  if [ "$2" = "skipped" ]; then
    if [ "${DOCS_ONLY:-}" = "true" ]; then
      printf 'ok       %-18s skipped (documentation-only change)\n' "$1"
    elif [ "${FAST_LANE:-}" = true ]; then
      printf 'ok       %-18s skipped (draft fast lane)\n' "$1"
    elif ! "$here/ci-plan-select.sh" e2e-job "${3:-$1}"; then
      printf 'ok       %-18s skipped (the build plan does not select it)\n' "$1"
      e2e_skipped+=("$1")
    else
      printf 'BLOCKED  %-18s skipped, but the build plan needs it (event=%s)\n' "$1" "${EVENT:-unset}"
      status=1
    fi
    return
  fi
  check "$1" "$2"
}

check classify "${CLASSIFY:-}"
rust_check lint "${LINT:-}" proven
shell_check "shell suites" "${SHELLSUITES:-}"
client_check client "${CLIENT:-}"
# #2849: the browsers are the one client job a draft's fast lane leaves out.
if [ "${FAST_LANE:-}" = true ] && [ "${CLIENTE2E:-}" = skipped ]; then
  printf 'ok       %-18s skipped (draft fast lane)\n' client-e2e
else
  client_check client-e2e "${CLIENTE2E:-}"
fi
# #3062: the browser against a real orchestrator: a change of the client, of a crate or of the framework runs it, and a
# draft's fast lane leaves it out. Skipped while the plan needs either is blocked.
real="${CLIENTE2EREAL:-}"
if [ "$real" = skipped ] && [ "${FAST_LANE:-}" != true ] && { plan_needs client || plan_needs rust; }; then
  printf 'BLOCKED  %-18s skipped, but the build plan needs it\n' client-e2e-real
  status=1
elif [ "$real" = skipped ]; then
  printf 'ok       %-18s skipped\n' client-e2e-real
else
  check client-e2e-real "$real"
fi
rust_check test "${TEST:-}"
# #2633: the uninstrumented extras (build, timed and doc tests, release checks), a job of their own.
rust_check test-extras "${TESTEXTRAS:-}"
printf 'info     %-18s %s\n' fail-fast "${FAILFAST:-}"
check kube-chart "${KUBECHART:-}"
e2e_check e2e-images "${E2EIMAGES:-}" images
e2e_check kube-e2e "${KUBEE2E:-}"
e2e_check kube-prod-e2e "${KUBEPRODE2E:-}"
e2e_check kube-policy "${KUBEPOLICY:-}"
e2e_check compose-example "${COMPOSEEXAMPLE:-}"
check docs "${DOCS:-}"
check assertions "${ASSERTIONS:-}"
if [ "${GUARDRAIL_COVERAGE_BLOCK:-false}" = true ] && [ "${EVENT:-}" = pull_request ] && [ "${TEST:-}" = success ] \
  && [ "${DIFFCOVERAGE:-}" = skipped ]; then
  printf 'BLOCKED  %-18s skipped, though the tests ran\n' diff-coverage
  status=1
else
  guardrail diff-coverage "${DIFFCOVERAGE:-}" "${GUARDRAIL_COVERAGE_BLOCK:-false}"
fi
guardrail mutants "${MUTANTS:-}" "${GUARDRAIL_MUTANTS_BLOCK:-false}"

if [ -n "${GITHUB_STEP_SUMMARY:-}" ]; then
  {
    if [ "${FAST_LANE:-}" = true ]; then
      echo "### draft checks"
      echo
      echo "A draft's fast lane: no kind, image or browser job. This is not \`ci complete\`: mark the pull request ready for the full run."
    else
      echo "### ci complete"
    fi
    echo
    echo "Rust jobs selected: \`rust=${RUST:-unset}\`, \`docs_only=${DOCS_ONLY:-unset}\`, \`full_ci=${FULL_CI:-unset}\`, event \`${EVENT:-unset}\`."
    if [ -n "$rust_skip_reason" ]; then
      echo "A skipped Rust job is expected here: ${rust_skip_reason}."
    else
      echo "A skipped Rust job would be a failure here."
    fi
    echo
    echo "| job | result | gated |"
    echo "| --- | --- | --- |"
    for row in "classify:${CLASSIFY:-}" "lint:${LINT:-}" "shell suites:${SHELLSUITES:-}" "client:${CLIENT:-}" "client-e2e:${CLIENTE2E:-}" \
      "client-e2e-real:${CLIENTE2EREAL:-}" "test:${TEST:-}" "test-extras:${TESTEXTRAS:-}" \
      "kube-chart:${KUBECHART:-}" \
      "e2e-images:${E2EIMAGES:-}" "kube-e2e:${KUBEE2E:-}" "kube-prod-e2e:${KUBEPRODE2E:-}" "kube-policy:${KUBEPOLICY:-}" "compose-example:${COMPOSEEXAMPLE:-}" "docs:${DOCS:-}" \
      "assertions:${ASSERTIONS:-}"; do
      echo "| ${row%%:*} | \`${row#*:}\` | yes |"
    done
    echo "| fail-fast | \`${FAILFAST:-}\` | no |"
    echo "| diff-coverage | \`${DIFFCOVERAGE:-}\` | ${GUARDRAIL_COVERAGE_BLOCK:-false} |"
    echo "| mutants | \`${MUTANTS:-}\` | ${GUARDRAIL_MUTANTS_BLOCK:-false} |"
    if [ -n "${REUSED_RUNS:-}" ] && [ "${REUSED_RUNS:-}" != '{}' ]; then
      echo
      echo "**Not run, because the same inputs passed in an earlier run** (label the pull request \`full-ci\` to run everything):"
      echo
      jq -r 'to_entries[] | "- `\(.key)`: \(.value)"' <<<"$REUSED_RUNS"
    fi
    if [ "${#e2e_skipped[@]}" -gt 0 ]; then
      echo
      echo "**e2e jobs the plan did not select (counted as passing):** ${e2e_skipped[*]}. Label the pull request \`run-e2e\` (or run ci.yml on the branch) to run them all; main, the nightly and a release always do."
    fi
  } >> "$GITHUB_STEP_SUMMARY"
fi
exit "$status"
