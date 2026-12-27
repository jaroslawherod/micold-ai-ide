#!/usr/bin/env bash
# The flow framework in the images (#3060; specs/3060-project-flows/research.md R2 and R13). Needs docker or podman.
#
#   scripts/checks/flow-plugin-smoke.sh <daemon image>
#   scripts/checks/flow-plugin-smoke.sh --orchestrator <orchestrator image>
#   scripts/checks/flow-plugin-smoke.sh --images     builds the orchestrator's image and both daemon images, and checks
#                                                    each; what ci.yml runs. MICOLD_E2E_PREBUILT=1 takes the first
#                                                    two, and the binaries, from scripts/e2e/e2e-images.sh
#
# For both: the image holds the flow/ of this checkout, in the seed layout, owned by root and read-only, with a Python
# that runs it.
#
# A daemon image also starts its real `claude`, against a stand-in for the model that records each request, with
# the launch arguments of a worker that has a flow, on a branch with an agent, a skill and settings of its own. What
# must hold, in a fresh and in a resumed session: the framework's skill is there, and the reviewer runs with the frozen
# text, model, effort, tools and skill, not the branch's; a command longer than the shell tool allows by default
# ends by itself; a control run without the frozen agent shows the branch's. scripts/checks/flow-plugin-smoke.py has
# the sessions and the checks. It takes a little more than the length of that command.
#
# An orchestrator image also starts its binary: its base brings Python and must still bring what the binary links.
#
# Environment: MICOLD_FAKE_MODEL, the stand-in (e2e-bin/plain/micold-fake-model, which `scripts/e2e/e2e-images.sh compile`
# builds); MICOLD_E2E_BIN_DIR, where that script puts the binaries (e2e-bin/plain); MICOLD_FLOW_SMOKE_SECONDS, the length of the command (180: longer than the default limit of 2 minutes).

set -euo pipefail

ROOT="$(cd "$(dirname "$0")/../.." && pwd)"
PROGRAM="$ROOT/scripts/checks/flow-plugin-smoke.py"
SEED=/opt/micold-flow/seed
BINARIES="${MICOLD_E2E_BIN_DIR:-$ROOT/e2e-bin/plain}"
MODEL="${MICOLD_FAKE_MODEL:-$BINARIES/micold-fake-model}"
SECONDS_LONG="${MICOLD_FLOW_SMOKE_SECONDS:-180}"

say() { echo "flow-plugin-smoke: $*"; }
usage() { echo "usage: flow-plugin-smoke.sh [--orchestrator] <image> | --images" >&2; exit 2; }

kind=daemon
if [ "${1:-}" = --orchestrator ]; then kind=orchestrator; shift; fi
case "$#:${1:-}" in 1:--images) [ "$kind" = daemon ] || usage; kind=images ;; 1:-* | 1:) usage ;; 1:*) image="$1" ;; *) usage ;; esac

# shellcheck source=../lib/container-runtime.sh
. "$ROOT/scripts/lib/container-runtime.sh"
detect_container_runtime || exit 1

work="$(mktemp -d)"
# The image's files belong to the pods' user: chmod on them is refused to anyone but root, and is not needed there.
trap 'chmod -R u+w "$work" 2>/dev/null || true; rm -rf "$work" || true' EXIT

# Build or take the three images and check each with this script.
check_images() {
  # shellcheck source=../lib/e2e-prebuilt.sh
  . "$ROOT/scripts/lib/e2e-prebuilt.sh"
  local dockerfile="$ROOT/packaging/orchestrator/Dockerfile" name=micold-flow-smoke bin="$BINARIES" context="$work/context" id rc=0
  e2e_image orchestrator "$name/orchestrator" "$CONTAINER_RT" build -f "$dockerfile" -t "$name/orchestrator" "$ROOT"
  e2e_image daemon "$name/daemon" "$CONTAINER_RT" build -f "$dockerfile" --target daemon -t "$name/daemon" "$ROOT"
  if [ "${MICOLD_E2E_PREBUILT:-}" != 1 ]; then
    bin="$work/bin"
    mkdir "$bin"
    "$CONTAINER_RT" build -f "$dockerfile" --target fake-model --output "type=local,dest=$bin" "$ROOT"
    id="$("$CONTAINER_RT" create "$name/daemon")"
    "$CONTAINER_RT" cp "$id:/micold-daemon" "$bin/micold-daemon"
    "$CONTAINER_RT" rm "$id" >/dev/null
  fi
  export MICOLD_FAKE_MODEL="$bin/micold-fake-model"
  "$0" --orchestrator "$name/orchestrator"
  # The check of the first image is mostly waiting: the published image is built meanwhile.
  "$0" "$name/daemon" >"$work/daemon.log" 2>&1 &
  local checking=$!
  # Its context as release.yml makes it, in a directory of its own.
  mkdir "$context"
  cp "$bin/micold-daemon" "$context/"
  cp -R "$ROOT/flow" "$context/flow"
  "$CONTAINER_RT" build -f "$ROOT/packaging/sandbox/Containerfile" -t "$name/published" "$context" || rc=1
  wait "$checking" || rc=1
  cat "$work/daemon.log"
  "$0" "$name/published" || rc=1
  return "$rc"
}
if [ "$kind" = images ]; then check_images; exit; fi

"$CONTAINER_RT" image inspect "$image" >/dev/null 2>&1 || { say "no image $image" >&2; exit 1; }
if [ "$kind" = daemon ] && [ ! -x "$MODEL" ]; then
  say "no model server at $MODEL: scripts/e2e/e2e-images.sh compile builds it" >&2
  exit 1
fi

# As the pods run it. The program is mounted, never part of an image.
in_image() {
  "$CONTAINER_RT" run --rm --network none --read-only --tmpfs /tmp:exec,mode=1777 --user 65532:65532 \
    -v "$PROGRAM:/smoke.py:ro" "$@"
}

"$ROOT/flow/seed.sh" "$work/seed"
want="$(python3 -I "$PROGRAM" digest "$work/seed")"
got="$(in_image --entrypoint python3 "$image" -I /smoke.py seed "$SEED")" || { say "$image: no sound seed folder at $SEED" >&2; exit 1; }
[ "$got" = "$want" ] || { say "$image: what $SEED holds is not the flow/ of this checkout" >&2; exit 1; }
say "ok: $SEED of $image is the flow/ of this checkout"

if [ "$kind" = orchestrator ]; then
  refusal="$("$CONTAINER_RT" run --rm --network none --read-only "$image" --no-such-flag 2>&1)" || true
  grep -q 'unknown orchestrator argument "--no-such-flag"' <<<"$refusal" || { say "$image: the orchestrator does not start: $refusal" >&2; exit 1; }
  say "ok: the orchestrator of $image starts"
  exit 0
fi

version="$(sed -n 's/^ *"version": "\([^"]*\)",*$/\1/p' "$ROOT/flow/.claude-plugin/plugin.json")"
# The user of the pods writes here; flat files, so the one who made the directory can remove them.
mkdir "$work/out"
chmod 0777 "$work/out"
in_image -v "$MODEL:/usr/local/bin/micold-fake-model:ro" -v "$work/out:/out" --entrypoint python3 "$image" \
  -I /smoke.py run "$SEED" "$version" "$SECONDS_LONG" /out
if ! python3 -I "$PROGRAM" judge "$version" "$SECONDS_LONG" "$work/out"; then
  # What the CLI said, for the log of a red run.
  tail -c 2000 "$work"/out/*.log 2>/dev/null || true
  exit 1
fi
