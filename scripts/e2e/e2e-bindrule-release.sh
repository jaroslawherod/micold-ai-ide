#!/usr/bin/env bash
# (Re)install the bind-rule release of the `auth` suite (#1733 M4, T036, FR-016, SC-008): its own
# namespace, the client API bound to every pod address (`bindAll`) and no sign-in provider. The
# orchestrator must refuse to start: its log names `auth.providers` and the pod never becomes
# Ready, so the release is installed without waiting. The suite reads the pod's state and log.
#
#   MICOLD_E2E_CONTEXT            kubectl/helm context (kind-micold-e2e)
#   MICOLD_E2E_BINDRULE_NAMESPACE the release's namespace
#   MICOLD_E2E_IMAGE_TAG          the orchestrator image tag, loaded into the cluster (e2e)
set -euo pipefail

ROOT="$(cd "$(dirname "$0")/../.." && pwd)"
CHART="$ROOT/deploy/helm/micold"
ctx="${MICOLD_E2E_CONTEXT:?MICOLD_E2E_CONTEXT is not set}"
ns="${MICOLD_E2E_BINDRULE_NAMESPACE:?MICOLD_E2E_BINDRULE_NAMESPACE is not set}"
tag="${MICOLD_E2E_IMAGE_TAG:-e2e}"

helm uninstall micold -n "$ns" --kube-context "$ctx" --wait >/dev/null 2>&1 || true
kubectl --context "$ctx" -n "$ns" delete pvc --all --wait=true >/dev/null 2>&1 || true
helm upgrade --install micold "$CHART" -n "$ns" --create-namespace --kube-context "$ctx" \
  -f "$CHART/ci/e2e.yaml" -f "$CHART/ci/auth.yaml" \
  --set orchestrator.api.bindAll=true --set image.tag="$tag" --timeout 60s
