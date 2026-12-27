#!/usr/bin/env bash
# Wait until Calico carries the cluster's network (#2913, a helmfile hook): the operator has rolled it out, the
# node is Ready with it and the cluster DNS, which waited for a network, runs.
#   calico-ready.sh <kube context> <ok|failed>    failed: the release failed, nothing to wait for
set -euo pipefail
context="$1"
[ "${2:-ok}" = ok ] || exit 0
k() { kubectl --context "$context" "$@"; }
diagnose() {
  k get tigerastatus -o yaml >&2 || true
  k get pods -A -o wide >&2 || true
  k -n tigera-operator logs deployment/tigera-operator --tail=40 >&2 || true
}
trap '[ "$?" = 0 ] || diagnose' EXIT
# The operator makes this object once it has read the Installation.
for _ in $(seq 1 150); do
  k get tigerastatus calico >/dev/null 2>&1 && break
  sleep 2
done
k wait tigerastatus/calico --for=condition=Available --timeout=300s
k wait node --all --for=condition=Ready --timeout=300s
k -n kube-system rollout status deployment/coredns --timeout=300s
