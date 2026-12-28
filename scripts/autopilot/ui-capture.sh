#!/usr/bin/env bash
# Capture the client's screens (wide and narrow, light and dark) from the mock build into <out-dir>,
# which must be outside the worktree: screenshots are never committed (#2381, M2).
# Usage: ui-capture.sh <out-dir>. No baseline compare: the screens of apps/client/e2e/visual/screens.ts
# are written there as <screen>.<variant>.png.
set -euo pipefail
out="${1:?usage: ui-capture.sh <out-dir>}"
root="$(git rev-parse --show-toplevel)"
mkdir -p "$out"
out="$(cd "$out" && pwd)"
case "$out/" in "$root"/*) echo "ui-capture: <out-dir> must be outside the worktree ($root)" >&2; exit 2 ;; esac
cd "$root"
pnpm --filter @micold/client web:export:mock
# CI=1 makes a port held by another server an error, never a capture of that server.
CI=1 VISUAL_OUT="$out" pnpm --filter @micold/client exec playwright test -c playwright.visual.config.ts --update-snapshots=all
echo "ui-capture: wrote $(ls "$out"/*.png 2>/dev/null | wc -l) screenshots to $out"
