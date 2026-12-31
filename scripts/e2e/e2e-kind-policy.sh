#!/usr/bin/env bash
# The NetworkPolicy end-to-end on kind with Calico (#1740 M5, T045, FR-006, US4-1, US4-2): CI's
# `kube-policy` job runs this. The cluster of deploy/kind/policy.yaml has no CNI of kind's own, so that Calico
# (scripts/dev/install-kube-tools.sh tigera-operator calico-crds), which many clusters run, enforces the policies here; the suite
# `workers` tests the daemon pods' policy (#3015) on kind's own network. Calico comes first, by the helmfile's `policy` environment. Then the chart with deploy/environments/policy/micold.yaml, and `cargo test -p micold-e2e --test policy`
# (crates/micold-e2e/tests/policy) probes the database, DNS, an external 443 stand-in and the
# gateway and monitoring namespaces from pods, and what a pod with the daemon label reaches (#3015), with the stand-ins of
# scripts/e2e/e2e-kind-outside.sh as addresses outside the cluster. Needs docker or podman, kind, kubectl, helm,
# helmfile, openssl and cargo; Linux amd64 only (a skip line elsewhere).
#
#   MICOLD_E2E_CLUSTER   kind cluster name (micold-policy)     MICOLD_E2E_NAMESPACE  release namespace (micold-e2e)
#   MICOLD_E2E_KEEP=1    keep the cluster afterwards            MICOLD_E2E_LOG_DIR    failure logs (target/e2e-logs/<cluster>)
# Exit status is the suite's.

set -euo pipefail

ROOT="$(cd "$(dirname "$0")/../.." && pwd)"
SCRIPT_NAME=e2e-kind-policy
CLUSTER="${MICOLD_E2E_CLUSTER:-micold-policy}"
NS="${MICOLD_E2E_NAMESPACE:-micold-e2e}"
LOG_DIR="${MICOLD_E2E_LOG_DIR:-$ROOT/target/e2e-logs/$CLUSTER}"
IMAGE_TAG=e2e
# shellcheck source=e2e-kind-common.sh
. "$ROOT/scripts/e2e/e2e-kind-common.sh"
# shellcheck source=e2e-kind-outside.sh
. "$ROOT/scripts/e2e/e2e-kind-outside.sh"
require_environment openssl

kind delete cluster --name "$CLUSTER" >/dev/null 2>&1 || true
secrets="$(mktemp -d "${TMPDIR:-/tmp}/micold-policy-XXXXXX")"
trap 'exit_rc=$?; rm -rf "$secrets"; outside_down "$CLUSTER"; finish_run "$exit_rc"' EXIT

say "creating kind cluster $CLUSTER without a CNI (deploy/kind/policy.yaml)"
kind create cluster --name "$CLUSTER" --config "$ROOT/deploy/kind/policy.yaml"
kind_mirror_docker_hub "$CLUSTER" || exit 1

say "installing Calico with the pod range of the cluster"
helmfile_sync policy "kind-$CLUSTER" "$NS" -l tier=cluster

say "building and loading the orchestrator image, and the daemon's for a pod with git"
build_orchestrator_image "ghcr.io/jaroslawherod/micold-orchestrator:$IMAGE_TAG"
build_image daemon "micold-daemon:$IMAGE_TAG" daemon

# The fake GitHub runs beside the cluster, not in it.
e2e_image fake-github "micold-fake-github:$IMAGE_TAG" "$ROOT/scripts/dev/build-lock.sh" "$CONTAINER_RT" build \
  -f "$ROOT/packaging/orchestrator/Dockerfile" --target fake-github -t "micold-fake-github:$IMAGE_TAG" "$ROOT"
outside_up "$CLUSTER" "micold-fake-github:$IMAGE_TAG"

# The file of the OAuth client secret, for the helmfile's hook. The suite creates the namespaces the policy names.
mkdir -p "$secrets/auth"
openssl rand -hex 16 | tr -d '\n' >"$secrets/auth/github-secret"

say "installing the chart with deploy/environments/policy/micold.yaml"
helmfile_sync policy "kind-$CLUSTER" "$NS" -l tier=app --state-values-set "imageTag=$IMAGE_TAG" --state-values-set "secretsDir=$secrets"

say "running the policy suite"
MICOLD_E2E=1 MICOLD_E2E_REQUIRED=1 MICOLD_E2E_NAMESPACE="$NS" MICOLD_E2E_CONTEXT="kind-$CLUSTER" \
  e2e_suite policy --test-threads=1
