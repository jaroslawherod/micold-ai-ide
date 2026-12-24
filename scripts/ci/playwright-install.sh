#!/usr/bin/env bash
# Installs the Playwright browser(s) with their system packages, retrying a transient apt failure
# (a third-party repository answering 403 made `install --with-deps` exit 100 on 2026-12-18).
# Usage: scripts/ci/playwright-install.sh <browser>...    Env: PLAYWRIGHT_INSTALL_CMD (tests), PLAYWRIGHT_INSTALL_TRIES (4), PLAYWRIGHT_INSTALL_PAUSE (15 s).
set -uo pipefail
cd "$(git rev-parse --show-toplevel)"
tries="${PLAYWRIGHT_INSTALL_TRIES:-4}"
pause="${PLAYWRIGHT_INSTALL_PAUSE:-15}"
cmd="${PLAYWRIGHT_INSTALL_CMD:-pnpm --filter @micold/client exec playwright install --with-deps}"
for ((attempt = 1; attempt <= tries; attempt++)); do
  # shellcheck disable=SC2086
  if $cmd "$@"; then exit 0; fi
  echo "playwright install failed (attempt $attempt of $tries)" >&2
  ((attempt < tries)) && sleep "$((pause * attempt))"
done
exit 1
