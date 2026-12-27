#!/usr/bin/env bash
# Blocks a release until every e2e job is green on the release commit (#2475).
#
#   REPO=owner/name SHA=<release commit> REF=<tag> scripts/ci/release-e2e-gate.sh
#   scripts/ci/release-e2e-gate.sh jobs     print the names of the jobs it requires
#
# The e2e jobs (every shard of scripts/ci/ci-kube-shards.json, network policy, compose, the web client in each browser)
# all run on main, the nightly and on demand, not on every pull request. This reuses a green run of the same SHA
# (the push to main, the nightly or an earlier dispatch). When no run of the SHA has all of them
# green and none is red, it dispatches ci.yml on $REF and waits for it (E2E_WAIT_MINUTES, default
# 90). A red e2e job on the SHA blocks the release and is not retried: fix it and release again.
# Needs `gh` with GH_TOKEN and `actions: write`. Tested by scripts/tests/release-e2e-gate.test.sh.
set -euo pipefail

WAIT_MINUTES="${E2E_WAIT_MINUTES:-90}"
POLL_SECONDS="${E2E_POLL_SECONDS:-60}"

# The job names in ci.yml, as the API reports them: the shards from the file the matrices are made of (#2850), so a new shard is
# required without an edit here. The test compares the names with ci.yml.
shard_jobs="$(jq -er '
  (.["kube-e2e"] | if length > 0 then .[] else error("no kube-e2e shard") end | "orchestrator end to end on kind (linux, \(.shard))"),
  (.["kube-prod-e2e"] | if length > 0 then .[] else error("no kube-prod-e2e shard") end | "production path end to end on kind (linux) (\(.shard))")
' "$(dirname "${BASH_SOURCE[0]}")/ci-kube-shards.json")" ||
  { echo "scripts/ci/ci-kube-shards.json does not give the e2e shards: the release is blocked" >&2; exit 1; }
mapfile -t REQUIRED <<<"$shard_jobs"
REQUIRED+=(
  "network policy end to end on kind with Calico (linux)"
  "compose example end to end (linux)"
  "web client e2e (chromium)"
  "web client e2e (firefox)"
  "web client e2e (webkit)"
)
if [ "${1:-}" = jobs ]; then printf '%s\n' "${REQUIRED[@]}"; exit 0; fi
: "${REPO:?}" "${SHA:?}" "${REF:?}"

# Prints "<name>\t<conclusion>" for every e2e job of every CI run of the SHA, newest run first.
e2e_jobs() {
  local run
  for run in $(gh api "repos/$REPO/actions/workflows/ci.yml/runs?head_sha=$SHA&per_page=50" \
    --jq '.workflow_runs | sort_by(.created_at) | reverse | .[].id'); do
    gh api --paginate "repos/$REPO/actions/runs/$run/jobs?per_page=100" \
      --jq '.jobs[] | [.name, (.conclusion // "pending")] | @tsv'
  done
}

# verdict: green | red | missing | pending, from the jobs of all runs.
verdict() {
  local jobs name concl missing=0 pending=0 line
  jobs="$(e2e_jobs)"
  for name in "${REQUIRED[@]}"; do
    # The newest run that has the job decides, except that any success counts as green.
    line="$(printf '%s\n' "$jobs" | awk -F'\t' -v n="$name" '$1==n {print $2}')"
    if [ -z "$line" ]; then missing=1; continue; fi
    if printf '%s\n' "$line" | grep -qx success; then continue; fi
    case "$(printf '%s\n' "$line" | head -1)" in
      pending) pending=1 ;;
      skipped) missing=1 ;;
      *) echo "red: '$name' is $(printf '%s\n' "$line" | head -1) on $SHA" >&2; echo red; return ;;
    esac
  done
  if [ "$pending" = 1 ]; then echo pending; elif [ "$missing" = 1 ]; then echo missing; else echo green; fi
}

v="$(verdict)"
if [ "$v" = missing ]; then
  echo "no green e2e run of $SHA: dispatching ci.yml on $REF" >&2
  gh workflow run ci.yml --repo "$REPO" --ref "$REF"
  v=pending
fi
deadline=$((SECONDS + WAIT_MINUTES * 60))
while [ "$v" = pending ]; do
  if [ "$SECONDS" -ge "$deadline" ]; then echo "timed out waiting for the e2e jobs on $SHA" >&2; exit 1; fi
  sleep "$POLL_SECONDS"
  v="$(verdict)" || v=pending # a transient API failure while waiting is not a verdict
  # A dispatched run that has not created its jobs yet reads as missing: keep waiting.
  [ "$v" = missing ] && v=pending
done
if [ "$v" = green ]; then echo "e2e green on $SHA"; exit 0; fi
echo "e2e is $v on $SHA: the release is blocked" >&2
exit 1
