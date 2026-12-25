#!/usr/bin/env bash
# #2381 M4: screenshots and other images are never committed. `scripts/ci/no-new-images.sh <base>` fails
# when the diff against <base> adds an image file under apps/, specs/, docs/ or crates/. This suite builds
# a throwaway repository and checks the pass and fail cases.
set -uo pipefail
ROOT="$(git -C "$(dirname "$0")" rev-parse --show-toplevel)"
SCRIPT="$ROOT/scripts/ci/no-new-images.sh"
pass=0 failn=0
ok() { echo "ok   $1"; pass=$((pass + 1)); }
fail() { echo "FAIL $1"; failn=$((failn + 1)); }

work="$(mktemp -d)"
trap 'rm -rf "$work"' EXIT
cd "$work" || exit 1
git init -q -b main . && git config user.email t@t && git config user.name t
mkdir -p apps/client specs docs crates other
echo a >apps/client/a.ts && git add -A && git commit -qm base
base="$(git rev-parse HEAD)"

run() { bash "$SCRIPT" "$base" >/dev/null 2>&1; }

echo b >apps/client/b.ts && git add -A && git commit -qm code
run && ok "a code-only diff passes" || fail "a code-only diff passes"

for f in apps/client/s.png specs/m.jpg docs/d.gif crates/c.webp apps/client/x.PNG; do
  git reset -q --hard "$(git rev-parse HEAD~0)"
  : >"$f" && git add -A && git commit -qm img
  run && fail "$f is refused" || ok "$f is refused"
  git reset -q --hard HEAD~1
done

: >other/logo.png && git add -A && git commit -qm other
run && ok "an image outside the guarded trees passes" || fail "an image outside the guarded trees passes"
git reset -q --hard HEAD~1

# An image that already exists at the base is not "new".
git checkout -q "$base" && mkdir -p docs && : >docs/old.png && git add -A && git commit -qm old && base="$(git rev-parse HEAD)"
echo c >apps/client/c.ts && git add -A && git commit -qm more
run && ok "an image already at the base passes" || fail "an image already at the base passes"

echo "$pass passed, $failn failed"
[ "$failn" -eq 0 ]
