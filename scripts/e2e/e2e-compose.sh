#!/usr/bin/env bash
# The compose example end to end (#1740 M6, T049, FR-013, US6-2): copies deploy/examples/compose to a
# scratch directory, writes random secrets into its ./secrets, renders it with `docker compose config`,
# builds the orchestrator image from packaging/orchestrator/Dockerfile, brings the stack up, polls /readyz on the
# published ops port until it answers 200, and tears everything down. CI's `compose-example` job runs it.
#
#   MICOLD_COMPOSE_OPS_PORT   host port of /readyz (19090)       MICOLD_COMPOSE_TIMEOUT   seconds to wait (180)
#   MICOLD_COMPOSE_CONFIG_ONLY=1   stop after `compose config` (no build, no containers)
#   MICOLD_COMPOSE_REQUIRED=1      a missing docker or compose plugin fails instead of skipping
#   MICOLD_E2E_LOG_DIR             failure logs (target/e2e-logs/compose)
# Exit status is the check's.

set -euo pipefail

ROOT="$(cd "$(dirname "$0")/../.." && pwd)"
SRC="$ROOT/deploy/examples/compose"
PORT="${MICOLD_COMPOSE_OPS_PORT:-19090}"
TIMEOUT="${MICOLD_COMPOSE_TIMEOUT:-180}"
LOG_DIR="${MICOLD_E2E_LOG_DIR:-$ROOT/target/e2e-logs/compose}"
IMAGE="micold-orchestrator:compose-e2e"
# shellcheck source=../lib/e2e-prebuilt.sh
. "$ROOT/scripts/lib/e2e-prebuilt.sh"
CONTAINER_RT=docker

say() { printf 'e2e-compose: %s\n' "$*"; }
absent() {
  if [ "${MICOLD_COMPOSE_REQUIRED:-}" = 1 ]; then say "FAIL: $1" >&2; exit 1; fi
  say "skip: $1"
  exit 0
}

[ -f "$SRC/compose.yaml" ] || { say "FAIL: $SRC/compose.yaml is missing" >&2; exit 1; }
command -v docker >/dev/null 2>&1 || absent "docker is not installed"
docker compose version >/dev/null 2>&1 || absent "the docker compose plugin is not installed"

work="$(mktemp -d "${TMPDIR:-/tmp}/micold-compose-XXXXXX")"
finish() {
  local rc=$1
  if [ "$rc" -ne 0 ]; then
    mkdir -p "$LOG_DIR"
    compose ps >"$LOG_DIR/ps.txt" 2>&1 || true
    compose logs --no-color >"$LOG_DIR/compose.log" 2>&1 || true
    say "FAIL (logs in $LOG_DIR)" >&2
  fi
  compose down -v --remove-orphans >/dev/null 2>&1 || true
  rm -rf "$work"
  exit "$rc"
}
trap 'finish $?' EXIT
cp -R "$SRC"/. "$work"/
mkdir -p "$work/secrets" "$work/data"
chmod 0700 "$work/secrets"
password="$(head -c 24 /dev/urandom | base64 | tr -dc 'A-Za-z0-9')"
printf '%s' "$password" >"$work/secrets/postgres-password"
printf 'postgres://micold:%s@postgres:5432/micold' "$password" >"$work/secrets/database-url"
chmod 0600 "$work/secrets/"*

export MICOLD_IMAGE="$IMAGE" MICOLD_UID MICOLD_GID MICOLD_OPS_PORT="$PORT"
MICOLD_UID="$(id -u)" MICOLD_GID="$(id -g)"
compose() { docker compose --project-name micold-compose-e2e -f "$work/compose.yaml" --project-directory "$work" "$@"; }


say "docker compose config"
compose config -q
if [ "${MICOLD_COMPOSE_CONFIG_ONLY:-}" = 1 ]; then say "config only: done"; exit 0; fi

say "building $IMAGE (MICOLD_E2E_PREBUILT=1 tags the image CI's e2e-images job built instead, #2473)"
e2e_image orchestrator "$IMAGE" "$ROOT/scripts/dev/build-lock.sh" docker build -f "$ROOT/packaging/orchestrator/Dockerfile" -t "$IMAGE" "$ROOT"

say "docker compose up"
compose up -d

say "waiting for /readyz on 127.0.0.1:$PORT (up to ${TIMEOUT}s)"
deadline=$((SECONDS + TIMEOUT))
until [ "$(curl -s -o /dev/null -w '%{http_code}' "http://127.0.0.1:$PORT/readyz" || true)" = 200 ]; do
  if [ "$SECONDS" -ge "$deadline" ]; then say "/readyz did not answer 200 in ${TIMEOUT}s" >&2; exit 1; fi
  sleep 3
done
say "ok: /readyz is ready, the orchestrator and Postgres are up"
