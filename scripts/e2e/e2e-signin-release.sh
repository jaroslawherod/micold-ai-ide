#!/usr/bin/env bash
# (Re)install the provider sign-in release of the `auth` suite (#1733 M2, T048b): its own namespace,
# an empty data dir, the client API on every pod address with GitHub and Google configured against
# the fake identity provider (ci/signin.yaml, deploy/e2e/fake-idp.yaml). It is uninstalled first
# and its volume claims deleted, so the release starts with no owner. The Secret `micold-auth` holds
# random client secrets and a random bootstrap code, new on every call.
#
#   e2e-signin-release.sh [generated|secret]
#     generated (default): no bootstrap_code_file; the orchestrator logs one BOOTSTRAP-CODE-ONCE line
#     secret: bootstrap_code_file names the Secret's `bootstrap-code`, which is never logged
#
#   MICOLD_E2E_CONTEXT          kubectl/helm context (kind-micold-e2e)
#   MICOLD_E2E_SIGNIN_NAMESPACE the release's namespace
#   MICOLD_E2E_IMAGE_TAG        the orchestrator and fake-idp image tag, loaded into the cluster (e2e)
set -euo pipefail

ROOT="$(cd "$(dirname "$0")/../.." && pwd)"
CHART="$ROOT/deploy/helm/micold"
ctx="${MICOLD_E2E_CONTEXT:?MICOLD_E2E_CONTEXT is not set}"
ns="${MICOLD_E2E_SIGNIN_NAMESPACE:?MICOLD_E2E_SIGNIN_NAMESPACE is not set}"
tag="${MICOLD_E2E_IMAGE_TAG:-e2e}"
mode="${1:-generated}"
case "$mode" in generated | secret) ;; *) echo "usage: $0 [generated|secret]" >&2; exit 2 ;; esac

random() { head -c 24 /dev/urandom | base64 | tr -d '/+=\n'; }

helm uninstall micold -n "$ns" --kube-context "$ctx" --wait >/dev/null 2>&1 || true
kubectl --context "$ctx" -n "$ns" delete pvc --all --wait=true >/dev/null 2>&1 || true
kubectl --context "$ctx" create namespace "$ns" >/dev/null 2>&1 || true
sed "s|micold-fake-idp:local|micold-fake-idp:$tag|" "$ROOT/deploy/e2e/fake-idp.yaml" |
  kubectl --context "$ctx" -n "$ns" apply -f - >/dev/null
kubectl --context "$ctx" -n "$ns" wait pod/fake-idp --for=condition=Ready --timeout=120s >/dev/null
kubectl --context "$ctx" -n "$ns" delete secret micold-auth --ignore-not-found >/dev/null
kubectl --context "$ctx" -n "$ns" create secret generic micold-auth \
  --from-literal=github-secret="gh-$(random)" \
  --from-literal=google-secret="go-$(random)" \
  --from-literal=bootstrap-code="BC$(random)" >/dev/null
extra=()
[ "$mode" = secret ] && extra=(--set orchestrator.auth.bootstrapCodeFile=/etc/micold/auth/bootstrap-code)
helm upgrade --install micold "$CHART" -n "$ns" --kube-context "$ctx" \
  -f "$CHART/ci/e2e.yaml" -f "$CHART/ci/auth.yaml" -f "$CHART/ci/signin.yaml" \
  --set image.tag="$tag" ${extra[@]+"${extra[@]}"} --wait --timeout 180s
