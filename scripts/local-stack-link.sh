#!/usr/bin/env bash
# One-time local access link (#1733, FR-015) for the kind-mode local stack: runs
# `micold-daemon orchestrator auth local-link` inside the orchestrator pod, against the pod's own
# store (Postgres, named by --config), and prints the token alone on stdout. A link is single use and
# lives ten minutes, so make one per sign-in. The probes call this; scripts/local-stack.sh prints the
# web URL that carries one (`?link=<token>`).
#
#   MICOLD_LOCAL_CONTEXT (kind-micold-local)  MICOLD_LOCAL_NAMESPACE (micold)  MICOLD_LOCAL_RELEASE (micold)

set -euo pipefail
ctx="${MICOLD_LOCAL_CONTEXT:-kind-micold-local}"
ns="${MICOLD_LOCAL_NAMESPACE:-micold}"
release="${MICOLD_LOCAL_RELEASE:-micold}"
token="$(kubectl --context "$ctx" -n "$ns" exec "deployment/$release-orchestrator" -c orchestrator -- \
  /micold-daemon orchestrator auth local-link --data-dir /var/lib/micold --config /etc/micold/daemon.toml)"
token="$(printf '%s' "$token" | tr -d '[:space:]')"
[ -n "$token" ] || { echo "local-stack-link: auth local-link printed no token" >&2; exit 1; }
printf '%s\n' "$token"
