#!/usr/bin/env bash
# Deletes the superseded entries of the repository's Actions cache (#3207). `ci complete` runs it on a
# push to `main`, after every job has saved what it saves.
#
#   REPO=owner/name ci-cache-prune.sh
#
# A rust-cache, Playwright or pnpm key ends in a hash of the lockfile, so a new lockfile adds an entry
# and leaves the old one, and two sets do not fit under GitHub's 10 GB: it then evicts by last use,
# entries in use too. Of `main`'s entries that differ only in that hash (and in the hash of the files a
# job keys on, `e2e-images`), the newest stays. Other refs' entries are left alone.
# Needs `gh` with GH_TOKEN and `actions: write`. Tested by scripts/tests/ci-cache-prune.test.sh.

set -euo pipefail

: "${REPO:?}"

# `--paginate` prints one document per page; `-s` puts them together.
# The trailing hash goes, and any 64-digit one (hashFiles in a job's `key`). rust-cache's 8-digit hash
# of the toolchain and the environment stays: two jobs of one name differ in it.
superseded="$(gh api --paginate "repos/$REPO/actions/caches?per_page=100&ref=refs/heads/main" |
  jq -rs '
    [.[].actions_caches[]]
    | group_by(.key | sub("-[0-9a-f]{8,}$"; "") | gsub("-[0-9a-f]{64}"; ""))
    | map(sort_by(.created_at) | .[:-1]) | add // []
    | .[] | "\(.id) \(.size_in_bytes) \(.key)"')"

[ -n "$superseded" ] || { echo "ci-cache-prune: nothing superseded"; exit 0; }
while read -r id size key; do
  if gh api -X DELETE "repos/$REPO/actions/caches/$id" >/dev/null; then
    echo "ci-cache-prune: deleted $key ($((size / 1048576)) MiB)"
  else
    echo "ci-cache-prune: could not delete $key" >&2
  fi
done <<<"$superseded"
