#!/usr/bin/env bash
# #1439 quickstart B3 (FR-012, SC-005): the own-image example of the Kubernetes page's "Building your
# own daemon image" section builds, `/micold-daemon` is there and executable, and `pkg-config
# --libs libpq` prints `-lpq` there. CI's chart job runs it (.github/workflows/ci.yml).
#
#   scripts/checks/check-guide-own-image.sh --print            print the example's Containerfile
#   scripts/checks/check-guide-own-image.sh <runtime> [<base>] build it with <runtime> (docker or podman),
#                                                       on <base> (a daemon image you built;
#                                                       default PUBLISHED_BASE), and check
#                                                       pkg-config in the image
#
# The page writes the tag as `<version>`, so the FROM image is always replaced.
#
# MICOLD_GUIDE overrides the page (the test uses it).

set -euo pipefail

ROOT="$(cd "$(dirname "${BASH_SOURCE[0]}")/../.." && pwd)"
GUIDE="${MICOLD_GUIDE:-$ROOT/docs/admin-guide/kubernetes-daemons.md}"

# A daemon image that is published. 0.18.0 is enough for the build, though the page asks for a later release
# to run (it cannot enrol). Raise it to a later release once there is one.
PUBLISHED_BASE="ghcr.io/jaroslawherod/micold-daemon:0.18.0"

# The first ```dockerfile block after the section's heading, up to the next heading. Inside the
# block a `#` line is a Dockerfile comment, not a heading.
example() {
  awk '
    /^### Building your own daemon image$/ { in_section = 1; next }
    in_block && /^```$/ { exit }
    in_block { print; next }
    in_section && /^#+ / { exit }
    in_section && /^```dockerfile$/ { in_block = 1; next }
  ' "$GUIDE"
}

text="$(example)"
if [ -z "$text" ] || ! grep -q '^FROM ' <<<"$text"; then
  echo "check-guide-own-image: no dockerfile block with a FROM line in the section of $GUIDE" >&2
  exit 1
fi

if [ "${1:-}" = "--print" ]; then
  printf '%s\n' "$text"
  exit 0
fi

runtime="${1:?usage: check-guide-own-image.sh --print | <runtime> [<base image>]}"
base="${2:-$PUBLISHED_BASE}"
dir="$(mktemp -d)"
trap 'rm -rf "$dir"' EXIT
# Only the first FROM, also when it is the first line (portable; GNU sed's `0,/re/` is not).
printf '%s\n' "$text" | awk -v base="$base" '!done && /^FROM / { print "FROM " base; done = 1; next } { print }' >"$dir/Containerfile"

tag="micold-guide-own-image:check"
(cd "$dir" && "$runtime" build -t "$tag" -f Containerfile .)
# pkgconf ends its output with a space: compare the flags, not the raw text.
"$runtime" run --rm --entrypoint sh "$tag" -c 'test -x /micold-daemon' \
  || { echo "check-guide-own-image: the image has no executable /micold-daemon" >&2; exit 1; }
libs="$("$runtime" run --rm --entrypoint pkg-config "$tag" --libs libpq | awk '{$1 = $1; print}')"
"$runtime" rmi "$tag" >/dev/null 2>&1 || true
if [ "$libs" != "-lpq" ]; then
  echo "check-guide-own-image: pkg-config --libs libpq printed '$libs', not -lpq" >&2
  exit 1
fi
echo "the guide's own-image example builds with $runtime; pkg-config --libs libpq: $libs"
