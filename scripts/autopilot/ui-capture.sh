#!/usr/bin/env bash
# Capture the client's screens (wide and narrow, light and dark) from the mock build into <out-dir>,
# which must be outside the worktree: screenshots are never committed (#2381, M2).
# Usage: ui-capture.sh <out-dir>. No baseline compare. M4 repoints the screen list to
# apps/client/e2e/visual/screens.ts.
set -euo pipefail
out="${1:?usage: ui-capture.sh <out-dir>}"
root="$(git rev-parse --show-toplevel)"
mkdir -p "$out"
out="$(cd "$out" && pwd)"
case "$out/" in "$root"/*) echo "ui-capture: <out-dir> must be outside the worktree ($root)" >&2; exit 2 ;; esac
cd "$root"
pnpm --filter @micold/client web:export:mock
OUT_DIR="$out" node specs/2381-ui-design-rules/audit/capture.mjs
echo "ui-capture: wrote $(ls "$out"/*.png 2>/dev/null | wc -l) screenshots to $out"
