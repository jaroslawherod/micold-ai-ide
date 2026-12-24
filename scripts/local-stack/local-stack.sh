#!/usr/bin/env bash
# Run the whole stack locally (#1732, #2657): `mise run local-stack` runs this. The stack is the production chart in a kind
# cluster (scripts/local-stack/local-stack-kind.sh); #2826 removed the `MICOLD_LOCAL_MODE=process` mode that ran the orchestrator and a
# daemon as plain processes, so there is one supported setup. `down` and `reset` (#2071) go to scripts/local-stack/local-stack-kind.sh
# without the port check: they touch no port, so a running stack's ports do not stop them.
#
#   MICOLD_LOCAL_API_PORT   the orchestrator's /api/ws port (8730)
#   MICOLD_LOCAL_WEB_PORT   the web client's port (8731)
#
# The two ports are checked first; if one is in use the script exits, naming the port and its holder. Only the host's
# loopback is used; nothing is reachable from another machine.

set -euo pipefail

ROOT="$(cd "$(dirname "$0")/../.." && pwd)"
API_PORT="${MICOLD_LOCAL_API_PORT:-8730}"
WEB_PORT="${MICOLD_LOCAL_WEB_PORT:-8731}"

say() { echo "local-stack: $*"; }

# in_use <port>: whether something already listens on 127.0.0.1:<port>.
in_use() { (exec 3<>"/dev/tcp/127.0.0.1/$1") 2>/dev/null; }

check_ports() {
  local port holder bad=0
  for port in "$API_PORT" "$WEB_PORT"; do
    if in_use "$port"; then
      holder="$(ss -ltnp "sport = :$port" 2>/dev/null | awk 'NR>1 {print $NF}' | head -1 || true)"
      say "port $port is already in use${holder:+ by $holder}: is another local stack running? Stop it, or set MICOLD_LOCAL_API_PORT and MICOLD_LOCAL_WEB_PORT."
      bad=1
    fi
  done
  return "$bad"
}

if [ "${BASH_SOURCE[0]}" = "$0" ]; then
  case "${1:-}" in
    down | reset) exec "$ROOT/scripts/local-stack/local-stack-kind.sh" "$1" ;;
  esac
  if [ -n "${MICOLD_LOCAL_MODE:-}" ] && [ "${MICOLD_LOCAL_MODE}" != kind ]; then
    say "MICOLD_LOCAL_MODE=${MICOLD_LOCAL_MODE} is not supported: the stack runs in kind only (the process mode was removed, #2826)" >&2
    exit 2
  fi
  check_ports || exit 1
  exec "$ROOT/scripts/local-stack/local-stack-kind.sh" "$@"
fi
