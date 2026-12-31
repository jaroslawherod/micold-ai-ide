#!/usr/bin/env bash
# Finds an earlier run that compiled the e2e binaries from the same inputs (#3207). CI's `e2e-images`
# job runs it before it compiles; scripts/e2e/e2e-images.sh writes what it finds (`compile`, `save-bin`).
#
#   REPO=owner/name REPO_ID=<id> BRANCH=<branch> EVENT=<event> e2e-bin-reuse.sh
#
# Writes `key=<hash of the inputs>` and `run_id=<run whose artifact e2e-bin-<key> to take, or empty>` in
# GITHUB_OUTPUT form. Only a run of this repository (not of a fork) on `main` or on BRANCH is taken: a
# branch can upload any binary under any name. A nightly or dispatched run takes none and compiles.
# Every doubt leaves run_id empty, and the job compiles. Needs `gh` with GH_TOKEN.
# Tested by scripts/tests/e2e-bin-reuse.test.sh.

set -euo pipefail

: "${REPO:?}" "${REPO_ID:?}" "${BRANCH:?}" "${EVENT:?}"
ROOT="$(git -C "$(dirname "$0")" rev-parse --show-toplevel)"

# Everything the compile reads: the crates, what they `include_str!` from outside them (the test checks
# that this list covers it), the manifests, the builder image (Dockerfile) and the commands (scripts/e2e).
INPUTS=(crates packages Cargo.toml Cargo.lock .cargo packaging/orchestrator/Dockerfile scripts/e2e)

key="$(git -C "$ROOT" ls-files -s -- "${INPUTS[@]}" | sha256sum | cut -c1-32)"
echo "key=$key"

run_id=""
case "$EVENT" in
  pull_request | push | merge_group)
    # `gh` hands the listing to jq here, not to its own --jq, which takes no --arg.
    run_id="$(gh api "repos/$REPO/actions/artifacts?name=e2e-bin-$key&per_page=100" |
      jq -r --argjson repo "$REPO_ID" --arg branch "$BRANCH" '
        [.artifacts[]
          | select(.expired == false)
          | .workflow_run
          | select(.repository_id == $repo and .head_repository_id == $repo)
          | select(.head_branch == "main" or .head_branch == $branch)
          | .id] | first // empty')" || run_id=""
    ;;
esac
echo "run_id=$run_id"
