#!/usr/bin/env bash
# One-time local access link (#1733, FR-015) for the local stack. A link is single use and lives ten
# minutes, so make one per sign-in. Prints the token alone on stdout (the probes call this), or with
# --url the web client's full sign-in URL (`http://127.0.0.1:<web port>/?link=<token>`; `mise run
# local-stack-link`). scripts/local-stack.sh prints a URL that carries one when it starts (#2270).
#
# Kind mode (default): runs `micold-daemon orchestrator auth local-link` inside the orchestrator pod,
# against the pod's own store (Postgres, named by --config).
#   MICOLD_LOCAL_CONTEXT (kind-micold-local)  MICOLD_LOCAL_NAMESPACE (micold)  MICOLD_LOCAL_RELEASE (micold)
# Process mode (MICOLD_LOCAL_MODE=process): runs the daemon binary against the running stack's store.
#   MICOLD_LOCAL_DIR (the stack's data directory; default: the one the running stack recorded in
#   $TMPDIR/micold-local.current)  MICOLD_LOCAL_DAEMON_BIN (default: the shared target dir's debug build)
#   MICOLD_LOCAL_WEB_PORT (8731), for --url

set -euo pipefail
ROOT="$(cd "$(dirname "$0")/.." && pwd)"
want_url=0
[ "${1:-}" = "--url" ] && want_url=1
web_port="${MICOLD_LOCAL_WEB_PORT:-8731}"

if [ "${MICOLD_LOCAL_MODE:-kind}" = process ]; then
  dir="${MICOLD_LOCAL_DIR:-}"
  [ -n "$dir" ] || dir="$(cat "${TMPDIR:-/tmp}/micold-local.current" 2>/dev/null || true)"
  [ -n "$dir" ] && [ -d "$dir/orchestrator" ] || { echo "local-stack-link: no running process-mode stack found; set MICOLD_LOCAL_DIR to its data directory" >&2; exit 1; }
  daemon="${MICOLD_LOCAL_DAEMON_BIN:-$("$ROOT/scripts/build-lock.sh" --print-target-dir)/debug/micold-daemon}"
  token="$("$daemon" orchestrator auth local-link --data-dir "$dir/orchestrator")"
else
  ctx="${MICOLD_LOCAL_CONTEXT:-kind-micold-local}"
  ns="${MICOLD_LOCAL_NAMESPACE:-micold}"
  release="${MICOLD_LOCAL_RELEASE:-micold}"
  token="$(kubectl --context "$ctx" -n "$ns" exec "deployment/$release-orchestrator" -c orchestrator -- \
    /micold-daemon orchestrator auth local-link --data-dir /var/lib/micold --config /etc/micold/daemon.toml)"
fi
token="$(printf '%s' "$token" | tr -d '[:space:]')"
[ -n "$token" ] || { echo "local-stack-link: auth local-link printed no token" >&2; exit 1; }
if [ "$want_url" = 1 ]; then printf 'http://127.0.0.1:%s/?link=%s\n' "$web_port" "$token"; else printf '%s\n' "$token"; fi
