#!/usr/bin/env bash
# The nightly plan-miss check (#2382 M5): did the full nightly run on main fail a job that the build
# plan would have skipped, had the same changes come as one pull request?
#
#   REPO=<owner/name> RUN_ID=<id> SHA=<commit> RUN_URL=<url> scripts/ci-plan-miss.sh
#   scripts/ci-plan-miss.sh need "<job name>"    what a job needs from the plan (the test's check)
#
# The range is the previous nightly's commit to this one (the workflow's last completed `schedule` run). Its plan is
# scripts/ci-plan.sh as for a pull request, or $PLAN when set (the test's fixture). A failed or timed-out
# job the plan does not need is a miss: the script opens an issue labeled `ci-plan-miss` (or comments
# on the open one) with the jobs and the plan's reason. A miss is a lead, not a proof: the failure can
# also be flaky or come from the runner, not the range.
#
# Job level only: a failing test in a crate the plan left out, inside a job the plan needed, is not
# seen. Jobs that always run (classify, docs, assertions, ci complete) are never a miss. Nothing to
# compare (no previous nightly, no new commit, a full plan) prints why and exits 0. Never fails the job.
# Needs `gh` with GH_TOKEN, `actions: read` and `issues: write`, and the history (`fetch-depth: 0`).
# Tested by scripts/tests/ci-plan-miss.test.sh.
set -uo pipefail
here="$(cd "$(dirname "${BASH_SOURCE[0]}")" && pwd)"
LABEL=ci-plan-miss
TITLE="CI plan skipped a job that failed on the nightly run"

# need <job name>: rust | client | real_stack | kube | sandbox | sshd | always | unknown.
need() {
  case "$1" in
    "fmt + clippy" | "static Linux daemons (musl)" | "build the test archive" | "build + test ("* \
      | "core alone, doctests and release budgets" | "core, build, timed and doc tests, release checks" | "diff coverage" | "mutants on the diff"*) echo rust ;;
    "web client" | "web client e2e ("*) echo client ;;
    "shell suites") echo shell ;;
    "web client e2e on the real stack" | "web client e2e on the real stack ("*) echo real_stack ;;
    "helm chart and orchestrator image (linux)" | "orchestrator end to end on kind (linux)" | "orchestrator end to end on kind ("*  | "local stack on kind (linux)" | "production path end to end on kind (linux)" | "production path end to end on kind (linux) ("* | "network policy end to end on kind with Calico (linux)" | "compose example end to end (linux)" | "e2e images, built once (linux)") echo kube ;;
    "sandbox against a real runtime (linux)") echo sandbox ;;
    "remote daemon over a real sshd (linux)" | "build the real-runtime test archive") echo sshd ;;
    "classify change" | "assertion freeze" | "docs check" | "ci complete" | "cancel the run on a red cheap check" | "mutants tracking issue") echo always ;;
    *) echo unknown ;;
  esac
}
# plan_needs <need>: exit 0 when $PLAN needs a job of that kind (a doubt is a yes).
plan_needs() {
  case "$1" in
    rust) "$here/ci-plan-select.sh" rust-needed ;;
    client) "$here/ci-plan-select.sh" client-needed ;;
    shell) "$here/ci-plan-select.sh" shell-needed ;;
    real_stack | kube | sandbox | sshd)
      local f=".$1"; [ "$1" = real_stack ] && f=".client.run_real_stack"
      jq -e ".full or ($f != false)" <<<"$PLAN" >/dev/null 2>&1; [ "$?" -ne 1 ] ;;
    *) return 0 ;;
  esac
}

if [ "${1:-}" = need ]; then need "${2:?job name}"; exit 0; fi
: "${REPO:?}" "${RUN_ID:?}" "${SHA:?}" "${RUN_URL:?}"

base="$(gh api "repos/$REPO/actions/workflows/ci.yml/runs?event=schedule&status=completed&per_page=5" \
  --jq "[.workflow_runs[] | select(.id != $RUN_ID)][0].head_sha // empty" 2>/dev/null)"
if [ -z "$base" ]; then echo "No previous nightly run: nothing to compare."; exit 0; fi
if [ "$base" = "$SHA" ]; then echo "No change since the last nightly run ($base): nothing to compare."; exit 0; fi

if [ -z "${PLAN:-}" ]; then
  PLAN="$(EVENT=pull_request FORCE_FULL_CI= "$here/ci-plan.sh" "$base" "$SHA" 2>/dev/null)" || PLAN=""
fi
export PLAN
if ! jq -e '.full == false' <<<"$PLAN" >/dev/null 2>&1; then
  echo "The plan for $base..$SHA is full (or unusable): it skips nothing, so nothing can be missed."
  exit 0
fi

misses=""
while IFS=$'\t' read -r name conclusion; do
  kind="$(need "$name")"
  case "$kind" in always | unknown) continue ;; esac
  plan_needs "$kind" && continue
  misses="$misses- \`$name\` ($conclusion): the plan selected no $kind job"$'\n'
done < <(gh api --paginate "repos/$REPO/actions/runs/$RUN_ID/jobs" --jq '.jobs[]' 2>/dev/null \
  | jq -r 'select(.conclusion == "failure" or .conclusion == "timed_out") | [.name, .conclusion] | @tsv')

if [ -z "$misses" ]; then echo "No plan miss: every failed job (if any) is one the plan for $base..$SHA selects."; exit 0; fi

reason="$(jq -r '.reason // "unknown"' <<<"$PLAN")"
body="The nightly run $RUN_URL failed jobs that the build plan for \`$base..$SHA\` (scripts/ci-plan.sh, as for a pull request; reason \`$reason\`) would have skipped:

$misses
If a change in that range caused the failure, a path is missing from \`.gitattributes\` or \`scripts/ci-plan.sh\`: a pull request with that change would have merged green. If not (a flaky test, the runner), close this. See docs/development/ci-pipeline.md, *The nightly plan-miss check*."
printf '%s\n' "$body"

gh label create "$LABEL" --repo "$REPO" --color d93f0b --description "The CI build plan skipped a job that failed (#2382)" --force >/dev/null 2>&1 || true
existing="$(gh issue list --repo "$REPO" --state open --label "$LABEL" --json number --jq '.[0].number // empty' 2>/dev/null || true)"
if [ -n "$existing" ]; then
  gh issue comment "$existing" --repo "$REPO" --body "$body" || true
else
  gh issue create --repo "$REPO" --title "$TITLE" --label "$LABEL" --body "$body" || true
fi
exit 0
