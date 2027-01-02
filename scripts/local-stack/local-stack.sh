#!/usr/bin/env bash
# Run the whole stack locally (#1732, #2657): `mise run local-stack` runs this. The stack is the production chart in a kind
# cluster (scripts/local-stack/local-stack-kind.sh); #2826 removed the `MICOLD_LOCAL_MODE=process` mode that ran the orchestrator and a
# daemon as plain processes, so there is one supported setup. `down` and `reset` (#2071) are its subcommands.
#
#   MICOLD_LOCAL_API_PORT   the orchestrator's /api/ws port (8730)
#   MICOLD_LOCAL_WEB_PORT   the web client's port (8731)
#   MICOLD_LOCAL_PUBLIC_URL an https address that a proxy on this computer forwards to the web port (#3530, unset)
#
# The cluster publishes both on the host's loopback only; nothing is reachable from another machine unless the owner puts a
# proxy in front of the web port. A port in use
# before the cluster needs it is refused, naming the port and its holder (local-stack-kind.sh).

set -euo pipefail

ROOT="$(cd "$(dirname "$0")/../.." && pwd)"

say() { echo "local-stack: $*"; }

case "${1:-}" in
  down | reset) exec "$ROOT/scripts/local-stack/local-stack-kind.sh" "$1" ;;
esac
if [ -n "${MICOLD_LOCAL_MODE:-}" ] && [ "${MICOLD_LOCAL_MODE}" != kind ]; then
  say "MICOLD_LOCAL_MODE=${MICOLD_LOCAL_MODE} is not supported: the stack runs in kind only (the process mode was removed, #2826)" >&2
  exit 2
fi
exec "$ROOT/scripts/local-stack/local-stack-kind.sh" "$@"
