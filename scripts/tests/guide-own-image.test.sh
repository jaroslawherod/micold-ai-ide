#!/usr/bin/env bash
# #1439 (FR-012), #2492: the Kubernetes page's own-image example starts `FROM` the published daemon image
# at a release tag; and `scripts/checks/check-guide-own-image.sh` finds the example, and refuses a page
# without one. CI's chart job builds the example (quickstart B3).

set -euo pipefail

cd "$(git rev-parse --show-toplevel)"

failures=0
fail() { printf 'FAIL  %s\n' "$1"; failures=$((failures + 1)); }
pass() { printf 'ok    %s\n' "$1"; }

from="$(scripts/checks/check-guide-own-image.sh --print | sed -n 's/^FROM //p' | head -n1)"
if [[ "$from" =~ ^ghcr\.io/jaroslawherod/micold-daemon:[0-9]+\.[0-9]+\.[0-9]+$ ]]; then
  pass "the own-image example starts FROM the published daemon image $from"
else
  fail "the own-image example starts FROM '$from', not a release of the published daemon image"
fi

if scripts/checks/check-guide-own-image.sh --print | grep 'apt-get install.*libpq-dev' >/dev/null; then
  pass "the own-image example installs libpq-dev"
else
  fail "the own-image example does not install libpq-dev"
fi

# The orchestrator's pod runs /micold-daemon from the image it is given.
if scripts/checks/check-guide-own-image.sh --print |
  grep '^RUN ln -s /usr/local/bin/micold-daemon /micold-daemon$' >/dev/null; then
  pass "the own-image example links the published daemon to /micold-daemon"
else
  fail "the own-image example does not put the daemon at /micold-daemon"
fi

tmp="$(mktemp -d)"
trap 'rm -rf "$tmp"' EXIT
sed '/^```dockerfile$/,/^```$/d' docs/user-guide/kubernetes-daemons.md >"$tmp/page.md"
if MICOLD_GUIDE="$tmp/page.md" scripts/checks/check-guide-own-image.sh --print >/dev/null 2>&1; then
  fail "a page without the example is not refused"
else
  pass "a page without the example is refused"
fi

# A Dockerfile comment inside the example is part of it, not the section's next heading.
awk '{ print } /^```dockerfile$/ && !done { print "# a comment inside the example"; done = 1 }' \
  docs/user-guide/kubernetes-daemons.md >"$tmp/commented.md"
if MICOLD_GUIDE="$tmp/commented.md" scripts/checks/check-guide-own-image.sh --print 2>/dev/null | grep '^FROM ' >/dev/null; then
  pass "a comment inside the example does not end it"
else
  fail "a comment inside the example ends it before its FROM line"
fi

[ "$failures" -eq 0 ]
