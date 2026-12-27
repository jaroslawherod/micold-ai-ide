#!/usr/bin/env bash
# (Re)install the provider sign-in release of the `auth` suite (#1733 M2, T048b): its own namespace,
# an empty data dir, the client API on every pod address with GitHub and Google configured against
# the fake identity provider (deploy/environments/e2e/signin.yaml, deploy/e2e/fake-idp). It is uninstalled first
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
# shellcheck source=../lib/helmfile.sh
. "$ROOT/scripts/lib/helmfile.sh"
ctx="${MICOLD_E2E_CONTEXT:?MICOLD_E2E_CONTEXT is not set}"
ns="${MICOLD_E2E_SIGNIN_NAMESPACE:?MICOLD_E2E_SIGNIN_NAMESPACE is not set}"
tag="${MICOLD_E2E_IMAGE_TAG:-e2e}"
mode="${1:-generated}"
case "$mode" in generated | secret) ;; *) echo "usage: $0 [generated|secret]" >&2; exit 2 ;; esac

random() { head -c 24 /dev/urandom | base64 | tr -d '/+=\n'; }

helm uninstall micold -n "$ns" --kube-context "$ctx" --wait >/dev/null 2>&1 || true
kubectl --context "$ctx" -n "$ns" delete pvc --all --wait=true >/dev/null 2>&1 || true
secrets="$(mktemp -d "${TMPDIR:-/tmp}/micold-signin-XXXXXX")"
trap 'rm -rf "$secrets"' EXIT
mkdir -p "$secrets/auth"
printf 'gh-%s' "$(random)" >"$secrets/auth/github-secret"
printf 'go-%s' "$(random)" >"$secrets/auth/google-secret"
printf 'BC%s' "$(random)" >"$secrets/auth/bootstrap-code"
extra=()
[ "$mode" = secret ] && extra=(--state-values-set bootstrapCodeFile=/etc/micold/auth/bootstrap-code)
helmfile_sync e2e-signin "$ctx" "$ns" --state-values-set "imageTag=$tag" --state-values-set "secretsDir=$secrets" ${extra[@]+"${extra[@]}"}
