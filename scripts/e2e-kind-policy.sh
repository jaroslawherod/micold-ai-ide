#!/usr/bin/env bash
# The NetworkPolicy end-to-end on kind with Calico (#1740 M5, T045, FR-006, US4-1, US4-2): CI's
# `kube-policy` job runs this. kind's own CNI does not enforce policy, so the cluster of
# deploy/kind/policy.yaml has none and Calico (scripts/install-kube-tools.sh calico) is installed
# first. Then the chart with ci/policy-e2e.yaml, and `cargo test -p micold-e2e --test policy`
# (crates/micold-e2e/tests/policy) probes the database, DNS, an external 443 stand-in and the
# gateway and monitoring namespaces from pods. Needs docker or podman, kind, kubectl, helm and
# cargo; Linux amd64 only (a skip line elsewhere).
#
#   MICOLD_E2E_CLUSTER   kind cluster name (micold-policy)     MICOLD_E2E_NAMESPACE  release namespace (micold-e2e)
#   MICOLD_E2E_KEEP=1    keep the cluster afterwards            MICOLD_E2E_LOG_DIR    failure logs (target/e2e-logs/<cluster>)
# Exit status is the suite's.

set -euo pipefail

ROOT="$(cd "$(dirname "$0")/.." && pwd)"
SCRIPT_NAME=e2e-kind-policy
CLUSTER="${MICOLD_E2E_CLUSTER:-micold-policy}"
NS="${MICOLD_E2E_NAMESPACE:-micold-e2e}"
LOG_DIR="${MICOLD_E2E_LOG_DIR:-$ROOT/target/e2e-logs/$CLUSTER}"
IMAGE_TAG=e2e
# shellcheck source=e2e-kind-common.sh
. "$ROOT/scripts/e2e-kind-common.sh"
require_environment

kind delete cluster --name "$CLUSTER" >/dev/null 2>&1 || true
trap 'finish_run $?' EXIT

say "creating kind cluster $CLUSTER without a CNI (deploy/kind/policy.yaml)"
kind create cluster --name "$CLUSTER" --config "$ROOT/deploy/kind/policy.yaml"

say "installing Calico with the pod range of the cluster"
# The manifest ships the pool CIDR commented out: set it to the cluster's podSubnet.
sed -e 's|^\( *\)# - name: CALICO_IPV4POOL_CIDR|\1- name: CALICO_IPV4POOL_CIDR|' \
  -e 's|^\( *\)#   value: "192.168.0.0/16"|\1  value: "10.244.0.0/16"|' "$(manifest calico)" >"${TMPDIR:-/tmp}/micold-calico-$$.yaml"
apply_server_side "${TMPDIR:-/tmp}/micold-calico-$$.yaml"
rm -f "${TMPDIR:-/tmp}/micold-calico-$$.yaml"
wait_deployment kube-system calico-kube-controllers 300s
k -n kube-system rollout status daemonset/calico-node --timeout=300s
k wait node --all --for=condition=Ready --timeout=300s
k -n kube-system rollout status deployment/coredns --timeout=300s

say "building and loading the orchestrator image"
build_orchestrator_image "ghcr.io/jaroslawherod/micold-orchestrator:$IMAGE_TAG"

# The namespaces the policy names exist before the pods do; the suite creates its own probes.
k create namespace "$NS"
secret="$(openssl rand -hex 16)"
k -n "$NS" create secret generic micold-auth --from-literal=github-secret="$secret"

say "installing the chart with ci/policy-e2e.yaml"
helm upgrade --install micold "$ROOT/deploy/helm/micold" -n "$NS" --kube-context "kind-$CLUSTER" \
  -f "$ROOT/deploy/helm/micold/ci/policy-e2e.yaml" --set image.tag="$IMAGE_TAG" --wait --timeout 300s

say "running the policy suite"
MICOLD_E2E=1 MICOLD_E2E_REQUIRED=1 MICOLD_E2E_NAMESPACE="$NS" MICOLD_E2E_CONTEXT="kind-$CLUSTER" \
  "$ROOT/scripts/build-lock.sh" cargo test -p micold-e2e --test policy -- --test-threads=1
