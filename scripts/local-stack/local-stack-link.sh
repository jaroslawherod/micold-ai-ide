#!/usr/bin/env bash
# One-time local access link (#1733, FR-015) for the local stack. A link is single use and lives ten
# minutes, so make one per sign-in. Prints the token alone on stdout (the probes call this), or with
# --url the web client's full sign-in URL (`http://127.0.0.1:<web port>/?link=<token>`; `mise run
# local-stack-link`). scripts/local-stack/local-stack.sh prints a URL that carries one when it starts (#2270).
#
# Runs `micold-daemon orchestrator auth local-link` inside the orchestrator pod,
# against the pod's own store (Postgres, named by --config).
#   MICOLD_LOCAL_CONTEXT (kind-micold-local)  MICOLD_LOCAL_NAMESPACE (micold)  MICOLD_LOCAL_RELEASE (micold)
#   MICOLD_LOCAL_WEB_PORT (8731), for --url; MICOLD_LOCAL_PUBLIC_URL (#3530), when set, is the address instead.

set -euo pipefail
want_url=0
[ "${1:-}" = "--url" ] && want_url=1
web_port="${MICOLD_LOCAL_WEB_PORT:-8731}"

ctx="${MICOLD_LOCAL_CONTEXT:-kind-micold-local}"
ns="${MICOLD_LOCAL_NAMESPACE:-micold}"
release="${MICOLD_LOCAL_RELEASE:-micold}"
token="$(kubectl --context "$ctx" -n "$ns" exec "deployment/$release-orchestrator" -c orchestrator -- \
  /micold-daemon orchestrator auth local-link --data-dir /var/lib/micold --config /etc/micold/daemon.toml)"
token="$(printf '%s' "$token" | tr -d '[:space:]')"
[ -n "$token" ] || { echo "local-stack-link: auth local-link printed no token" >&2; exit 1; }
url="${MICOLD_LOCAL_PUBLIC_URL:-http://127.0.0.1:$web_port}"
if [ "$want_url" = 1 ]; then printf '%s/?link=%s\n' "${url%/}" "$token"; else printf '%s\n' "$token"; fi
