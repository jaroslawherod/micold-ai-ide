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
#
# It also asks the daemon image's Claude Code, offline and with a fake key, what "sonnet" means (#2981):
# the run fails unless it is $SONNET below with every effort level, so a pin that goes back to an older
# Claude Code is caught before it ships. Needs jq on the host.

set -euo pipefail
ROOT="$(cd "$(dirname "$0")/../.." && pwd)"
LIST="${MICOLD_IMAGE_BINARIES_LIST:-$ROOT/scripts/checks/image-binaries.list}"

SONNET=claude-sonnet-5-6
EFFORTS='["low","medium","high","xhigh","max"]'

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
claude_ref=
while read -r binary image _; do
  case "$binary" in ''|'#'*) continue ;; esac
  [ "$image" != host ] || continue
  image_ref="${ref[$image]:-}"
  [ -n "$image_ref" ] || { say "$binary: no image named '$image' (known: ${!ref[*]})" >&2; exit 2; }
  checked=$((checked + 1))
  if err="$("$CONTAINER_RT" run --rm --entrypoint "$binary" "$image_ref" --version 2>&1 >/dev/null)"; then
    say "ok: $binary in $image_ref"
    [ "$binary $image" != "claude daemon" ] || claude_ref="$image_ref"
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

[ -n "$claude_ref" ] || exit 0
# The `initialize` control request of the stream-json protocol lists the models the picker shows. The
# answer is judged by the image's own jq, so the host (local-stack runs this too) needs none.
probe="$(cat <<'PROBE'
claude -p --model sonnet --input-format stream-json --output-format stream-json --verbose |
  jq -ces --arg model "$1" --argjson efforts "$2" '
    [.[] | select(.type == "control_response") | .response.response.models[]? | select(.value == "sonnet")]
    | (.[0] // empty),
      (if length == 1 and .[0].resolvedModel == $model and ($efforts - (.[0].supportedEffortLevels // [])) == []
       then empty else "" | halt_error(1) end)'
PROBE
)"
if ! got="$(printf '%s\n' '{"type":"control_request","request_id":"a","request":{"subtype":"initialize"}}' |
  "$CONTAINER_RT" run --rm -i --network none -e ANTHROPIC_API_KEY=sk-ant-fake -e HOME=/tmp --entrypoint sh \
    "$claude_ref" -c "$probe" sh "$SONNET" "$EFFORTS")"; then
  say "FAILED: claude in $claude_ref must resolve sonnet to $SONNET with effort levels $EFFORTS; got: ${got:-no answer}" >&2
  exit 1
fi
say "ok: sonnet is $SONNET in $claude_ref"
