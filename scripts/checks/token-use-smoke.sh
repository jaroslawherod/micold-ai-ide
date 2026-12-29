#!/usr/bin/env bash
# Token use read from the files of the real CLI (#3141; specs/3141-token-usage-dashboard/plan.md, M1, Smoke). Needs
# docker or podman.
#
#   scripts/checks/token-use-smoke.sh <daemon image>
#
# The image's `claude` works against a stand-in for the model whose answers report chosen usage figures, with a
# CLAUDE.md, a loaded tool and a subagent; the image's `micold-daemon token-use-check` must give their sums and find
# them. scripts/checks/token-use-smoke.py has the session and the checks.
#
# Environment: MICOLD_FAKE_MODEL, the stand-in (e2e-bin/plain/micold-fake-model, which `scripts/e2e/e2e-images.sh compile`
# builds); without it at that place, it is built from packaging/orchestrator/Dockerfile. MICOLD_E2E_BIN_DIR, where that
# script puts the binaries (e2e-bin/plain).

set -euo pipefail

ROOT="$(cd "$(dirname "$0")/../.." && pwd)"
PROGRAM="$ROOT/scripts/checks/token-use-smoke.py"
BINARIES="${MICOLD_E2E_BIN_DIR:-$ROOT/e2e-bin/plain}"
MODEL="${MICOLD_FAKE_MODEL:-$BINARIES/micold-fake-model}"

say() { echo "token-use-smoke: $*"; }
[ "$#" -eq 1 ] && [ "${1#-}" = "$1" ] && [ -n "$1" ] || { echo "usage: token-use-smoke.sh <daemon image>" >&2; exit 2; }
image="$1"

# shellcheck source=../lib/container-runtime.sh
. "$ROOT/scripts/lib/container-runtime.sh"
detect_container_runtime || exit 1

work="$(mktemp -d)"
trap 'chmod -R u+w "$work" 2>/dev/null || true; rm -rf "$work" || true' EXIT

"$CONTAINER_RT" image inspect "$image" >/dev/null 2>&1 || { say "no image $image" >&2; exit 1; }
if [ ! -x "$MODEL" ]; then
  "$CONTAINER_RT" build -f "$ROOT/packaging/orchestrator/Dockerfile" --target fake-model --output "type=local,dest=$work/bin" "$ROOT"
  MODEL="$work/bin/micold-fake-model"
  [ -x "$MODEL" ] || { say "no model server at $MODEL" >&2; exit 1; }
fi

# The user of the pods writes here.
mkdir "$work/out"
chmod 0777 "$work/out"
# As the pods run it. The program and the stand-in are mounted, never part of an image.
"$CONTAINER_RT" run --rm --network none --read-only --tmpfs /tmp:exec,mode=1777 --user 65532:65532 \
  -v "$PROGRAM:/smoke.py:ro" -v "$MODEL:/usr/local/bin/micold-fake-model:ro" -v "$work/out:/out" \
  --entrypoint python3 "$image" -I /smoke.py run /out
if ! python3 -I "$PROGRAM" judge "$work/out"; then
  # What the CLI said, for the log of a red run.
  tail -c 2000 "$work/out/claude.log" 2>/dev/null || true
  exit 1
fi
