#!/usr/bin/env bash
# Image smoke test (#2126, FR-020, SC-009): every executable scripts/checks/image-binaries.list names for
# an image answers `--version` inside that image. A missing one fails the run naming it, so an image
# that lacks `gh` is caught here and not by the first user who lists issues. Needs docker or podman
# (scripts/lib/container-runtime.sh; MICOLD_CONTAINER_RUNTIME picks).
#
#   scripts/checks/image-smoke.sh [<image>=<ref>...]   image names: daemon. Default for daemon:
#   MICOLD_SMOKE_DAEMON_IMAGE (micold-daemon:e2e)
#
# Entries whose image is `host` are documented exceptions and are not run.

set -euo pipefail
ROOT="$(cd "$(dirname "$0")/../.." && pwd)"
LIST="${MICOLD_IMAGE_BINARIES_LIST:-$ROOT/scripts/checks/image-binaries.list}"

say() { echo "image-smoke: $*"; }

declare -A ref=([daemon]="${MICOLD_SMOKE_DAEMON_IMAGE:-micold-daemon:e2e}")
for arg in "$@"; do
  case "$arg" in
    *=*) ref["${arg%%=*}"]="${arg#*=}" ;;
    *) say "unknown argument '$arg' (expected <image>=<ref>)" >&2; exit 2 ;;
  esac
done

# shellcheck source=../lib/container-runtime.sh
. "$ROOT/scripts/lib/container-runtime.sh"
detect_container_runtime || exit 1

[ -f "$LIST" ] || { say "no list at $LIST" >&2; exit 1; }
missing=()
checked=0
while read -r binary image _; do
  case "$binary" in ''|'#'*) continue ;; esac
  [ "$image" != host ] || continue
  image_ref="${ref[$image]:-}"
  [ -n "$image_ref" ] || { say "$binary: no image named '$image' (known: ${!ref[*]})" >&2; exit 2; }
  checked=$((checked + 1))
  if err="$("$CONTAINER_RT" run --rm --entrypoint "$binary" "$image_ref" --version 2>&1 >/dev/null)"; then
    say "ok: $binary in $image_ref"
  else
    say "MISSING: $binary is not in the $image image ($image_ref): $(printf '%s' "$err" | tail -n 1)" >&2
    missing+=("$binary")
  fi
done <"$LIST"

[ "$checked" -gt 0 ] || { say "$LIST names no executable to check" >&2; exit 1; }
if [ "${#missing[@]}" -gt 0 ]; then
  say "FAILED: the image lacks: ${missing[*]}" >&2
  exit 1
fi
say "all $checked executables answer --version"
