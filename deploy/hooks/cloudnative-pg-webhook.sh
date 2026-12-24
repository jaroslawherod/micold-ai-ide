#!/usr/bin/env bash
# Wait until the CloudNativePG webhook answers (#2738, a helmfile hook): after a node restart the operator's
# Deployment still reads Available, from before the stop, while its webhook refuses and fails the next release.
#   cloudnative-pg-webhook.sh <kube context> <ok|failed>    failed: the release failed, nothing to wait for
# A server-side dry run of a Cluster goes through the webhook and creates nothing. Any answer but a failed call
# is left for the next release to report.
set -euo pipefail
context="$1"
[ "${2:-ok}" = ok ] || exit 0
probe='{"apiVersion":"postgresql.cnpg.io/v1","kind":"Cluster","metadata":{"name":"webhook-probe"},"spec":{"instances":1,"storage":{"size":"1Gi"}}}'
for _ in $(seq 1 150); do
  err="$(printf '%s' "$probe" | kubectl --context "$context" -n default create --dry-run=server -f - 2>&1 >/dev/null)" && exit 0
  case "$err" in *"failed calling webhook"*) sleep 2 ;; *) exit 0 ;; esac
done
echo "cloudnative-pg: the webhook still does not answer: $err" >&2
