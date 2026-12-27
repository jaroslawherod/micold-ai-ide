#!/usr/bin/env bash
# #2381 M4: fail when the diff against <base> (default: the merge base with origin/main) adds an image
# file under apps/, specs/, docs/ or crates/. Screenshots live in PR bodies and CI artifacts, never in
# the repository (specs/2381-ui-design-rules/contracts/visual-regression.md).
set -euo pipefail
base="${1:-$(git merge-base origin/main HEAD)}"
added="$(git diff --diff-filter=A --name-only "$base" HEAD -- apps specs docs crates \
  | grep -iE '\.(png|jpe?g|gif|webp|bmp|avif|tiff?|ico)$' || true)"
if [ -n "$added" ]; then
  echo "no-new-images: the diff adds image files (screenshots go in the PR body, not the repository):" >&2
  echo "$added" >&2
  exit 1
fi
