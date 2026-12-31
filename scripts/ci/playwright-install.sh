#!/usr/bin/env bash
# Installs the Playwright browser(s) with their system packages, retrying a transient apt failure
# (a third-party repository answering 403 made `install --with-deps` exit 100 on 2026-12-18).
# With PLAYWRIGHT_DEB_CACHE=<dir> (#3202: the Ubuntu mirror can deliver the 140 MB of system packages at
# under 200 kB/s), the .debs in <dir> are put into apt's archive first, so apt downloads only what is
# missing or changed (it checks each file against the index), and <dir> gets the .debs of this install.
# The cache never fails the install.
# Usage: scripts/ci/playwright-install.sh <browser>...    Env: PLAYWRIGHT_DEB_CACHE (unset: no cache),
# PLAYWRIGHT_INSTALL_TRIES (4), PLAYWRIGHT_INSTALL_PAUSE (15 s); tests only: PLAYWRIGHT_INSTALL_CMD,
# PLAYWRIGHT_APT_ARCHIVES, PLAYWRIGHT_APT_CONF_DIR, PLAYWRIGHT_APT_GET, PLAYWRIGHT_SUDO.
set -uo pipefail
cd "$(git rev-parse --show-toplevel)"
tries="${PLAYWRIGHT_INSTALL_TRIES:-4}"
pause="${PLAYWRIGHT_INSTALL_PAUSE:-15}"
cmd="${PLAYWRIGHT_INSTALL_CMD:-pnpm --filter @micold/client exec playwright install --with-deps}"
debs="${PLAYWRIGHT_DEB_CACHE:-}"
archives="${PLAYWRIGHT_APT_ARCHIVES:-/var/cache/apt/archives}"
conf="${PLAYWRIGHT_APT_CONF_DIR:-/etc/apt/apt.conf.d}"
apt_get="${PLAYWRIGHT_APT_GET:-apt-get}"
sudo="${PLAYWRIGHT_SUDO-sudo}"
has_debs() { compgen -G "$1/*.deb" >/dev/null; }

seed_apt() {
  # apt must keep what it downloads, or there is nothing to save.
  printf '%s\n' 'APT::Keep-Downloaded-Packages "true";' 'Binary::apt::APT::Keep-Downloaded-Packages "true";' |
    $sudo tee "$conf/99-micold-keep-debs" >/dev/null || return
  has_debs "$debs" || return 0
  $sudo cp "$debs"/*.deb "$archives"/
}

save_debs() {
  # Drops the versions the mirror no longer offers, so the cache does not grow with every update.
  $sudo $apt_get autoclean || echo "apt autoclean failed; the cache keeps old packages" >&2
  has_debs "$archives" || return 0
  mkdir -p "$debs" && rm -f "$debs"/*.deb && cp "$archives"/*.deb "$debs"/
}

[ -z "$debs" ] || seed_apt || echo "could not use the package cache; downloading" >&2
for ((attempt = 1; attempt <= tries; attempt++)); do
  # shellcheck disable=SC2086
  if $cmd "$@"; then
    [ -z "$debs" ] || save_debs || echo "could not save the package cache" >&2
    exit 0
  fi
  echo "playwright install failed (attempt $attempt of $tries)" >&2
  ((attempt < tries)) && sleep "$((pause * attempt))"
done
exit 1
