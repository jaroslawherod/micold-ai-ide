#!/usr/bin/env bash
# The verdict of the `ci complete` merge gate (#2382), extracted from ci.yml so a test can drive it.
#
#   <JOB>=<result> ... CLASSIFY_* ... scripts/ci-complete-verdict.sh
#
# Reads each covered job's result from the environment (names in ci.yml's `ci-complete` step),
# prints one line per job, appends a markdown table to $GITHUB_STEP_SUMMARY when set, and exits 1
# when anything blocks. A skipped job satisfies the gate, except a Rust job (lint, linux-daemons,
# test): it may only be skipped when this run really has nothing for it, i.e. the change is
# documentation-only, or (lint) a proven main push, or a pull request not forced by `full-ci` whose
# `rust` output is false or whose build plan selects no crate (#2463). A Rust job skipped while `rust` is true (or unset, as when
# classify failed) is BLOCKED: the gate checks its own skipping.
#
# The build plan (#2382, $PLAN, scripts/ci-plan.sh) is compared with what ran as well: a Rust job or
# a client job that the plan needs (scripts/ci-plan-select.sh rust-needed, client-needed) and that
# was skipped is BLOCKED, and so is every such job when the plan is missing or unparsable (that plan
# selects everything). A documentation-only change needs neither. A job the plan selected that did
# not run at all (no result, cancelled) is already BLOCKED by `check`.
#
# Sharding and fail fast (#2382 M4b): `test-build` (the nextest archive) is a Rust job when $SHARDS > 1
# and may only be skipped otherwise; `test-extra` (core alone, doctests, budgets) is a Rust job.
# `fail-fast` (it cancels the run after a red cheap check) is shown for information and never blocks:
# the red check itself does.
set -uo pipefail
here="$(cd "$(dirname "${BASH_SOURCE[0]}")" && pwd)"

status=0
check() { # <name> <result>
  case "$2" in
    success | skipped) printf 'ok       %-18s %s\n' "$1" "$2" ;;
    *) printf 'BLOCKED  %-18s %s\n' "$1" "$2"; status=1 ;;
  esac
}
guardrail() { # <name> <result> <blocking?>
  if [ "$3" = "true" ]; then check "$1" "$2"; else printf 'advisory %-18s %s\n' "$1" "$2"; fi
}

# Why a skip of a Rust job is legitimate, or empty when it is not.
rust_skip_reason=""
if [ "${DOCS_ONLY:-}" = "true" ]; then
  rust_skip_reason="documentation-only change"
elif [ "${EVENT:-}" = "pull_request" ] && [ "${RUST:-}" = "false" ] && [ "${FULL_CI:-}" != "true" ]; then
  rust_skip_reason="no path declared micold-rust changed"
elif [ "${EVENT:-}" = "pull_request" ] && [ "${FULL_CI:-}" != "true" ] \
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

check classify "${CLASSIFY:-}"
rust_check lint "${LINT:-}" proven
shell_check "shell suites" "${SHELLSUITES:-}"
client_check client "${CLIENT:-}"
client_check client-e2e "${CLIENTE2E:-}"
client_check client-e2e-stack "${CLIENTE2ESTACK:-}"
rust_check test "${TEST:-}"
if [ "${SHARDS:-1}" -gt 1 ] 2>/dev/null; then rust_check test-build "${TESTBUILD:-}"; else check test-build "${TESTBUILD:-}"; fi
rust_check test-extra "${TESTEXTRA:-}"
printf 'info     %-18s %s\n' fail-fast "${FAILFAST:-}"
rust_check linux-daemons "${LINUXDAEMONS:-}"
check sandbox "${SANDBOX:-}"
check ssh-remote "${SSHREMOTE:-}"
check kube-chart "${KUBECHART:-}"
check kube-e2e "${KUBEE2E:-}"
check local-stack-kind "${LOCALSTACKKIND:-}"
check docs "${DOCS:-}"
check assertions "${ASSERTIONS:-}"
guardrail diff-coverage "${DIFFCOVERAGE:-}" "${GUARDRAIL_COVERAGE_BLOCK:-false}"
guardrail mutants "${MUTANTS:-}" "${GUARDRAIL_MUTANTS_BLOCK:-false}"

if [ -n "${GITHUB_STEP_SUMMARY:-}" ]; then
  {
    echo "### ci complete"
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
      "client-e2e-stack:${CLIENTE2ESTACK:-}" "test:${TEST:-}" "test-build:${TESTBUILD:-}" "test-extra:${TESTEXTRA:-}" "linux-daemons:${LINUXDAEMONS:-}" \
      "sandbox-runtime:${SANDBOX:-}" "ssh-remote:${SSHREMOTE:-}" "kube-chart:${KUBECHART:-}" \
      "kube-e2e:${KUBEE2E:-}" "local-stack-kind:${LOCALSTACKKIND:-}" "docs:${DOCS:-}" \
      "assertions:${ASSERTIONS:-}"; do
      echo "| ${row%%:*} | \`${row#*:}\` | yes |"
    done
    echo "| fail-fast | \`${FAILFAST:-}\` | no |"
    echo "| diff-coverage | \`${DIFFCOVERAGE:-}\` | ${GUARDRAIL_COVERAGE_BLOCK:-false} |"
    echo "| mutants | \`${MUTANTS:-}\` | ${GUARDRAIL_MUTANTS_BLOCK:-false} |"
  } >> "$GITHUB_STEP_SUMMARY"
fi
exit "$status"
