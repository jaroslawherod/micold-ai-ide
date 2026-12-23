#!/usr/bin/env bash
# (Re)install the loopback fresh-install release of the `auth` suite (#1733 T048a): its own
# namespace, an empty data dir. It is uninstalled first and its volume claims deleted, so the
# release starts with no owner and no identity; the suite calls this before each case that needs an
# empty install, and scripts/e2e/e2e-kind.sh calls it once to create it. No provider is configured and
# the client API is bound to 127.0.0.1 (ci/auth.yaml), so the orchestrator starts under the bind
# rule (FR-016); the first local access link redeemed against it creates the local owner.
#
#   MICOLD_E2E_CONTEXT          kubectl/helm context (kind-micold-e2e)
#   MICOLD_E2E_FRESH_NAMESPACE  the release's namespace
#   MICOLD_E2E_IMAGE_TAG        the orchestrator image tag, loaded into the cluster (e2e)
set -euo pipefail

ROOT="$(cd "$(dirname "$0")/../.." && pwd)"
CHART="$ROOT/deploy/helm/micold"
ctx="${MICOLD_E2E_CONTEXT:?MICOLD_E2E_CONTEXT is not set}"
ns="${MICOLD_E2E_FRESH_NAMESPACE:?MICOLD_E2E_FRESH_NAMESPACE is not set}"
tag="${MICOLD_E2E_IMAGE_TAG:-e2e}"

helm uninstall micold -n "$ns" --kube-context "$ctx" --wait >/dev/null 2>&1 || true
kubectl --context "$ctx" -n "$ns" delete pvc --all --wait=true >/dev/null 2>&1 || true
helm upgrade --install micold "$CHART" -n "$ns" --create-namespace --kube-context "$ctx" \
  -f "$CHART/ci/e2e.yaml" -f "$CHART/ci/auth.yaml" --set image.tag="$tag" --wait --timeout 180s
