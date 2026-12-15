#!/usr/bin/env bash
# The micold chart's Edge controller wiring (#2051 T007, T018; contracts/edge-crd.md): off by
# default, and when on a ServiceAccount with a namespaced Role on micold.dev edges (and
# edges/status), no ClusterRole, the --edge-controller flag and the pod-namespace env. Skips
# without helm.

set -uo pipefail

ROOT="$(git -C "$(dirname "$0")" rev-parse --show-toplevel)"
# shellcheck source=lib/chart-render.sh
. "$ROOT/scripts/tests/lib/chart-render.sh"

render default
d="$work/default.yaml"
refute "off by default: no --edge-controller" "$d" '--edge-controller'
refute "off by default: no Role" "$d" '^kind: Role$'
check "off by default: no service account token" "$d" '^ +automountServiceAccountToken: false$'

if render on --set orchestrator.edgeController.enabled=true; then
  e="$work/on.yaml"
  check "--edge-controller is an orchestrator argument" "$e" '^ +- --edge-controller$'
  check "MICOLD_EDGE_NAMESPACE comes from the pod namespace" "$e" 'fieldPath: metadata\.namespace'
  check "MICOLD_EDGE_NAMESPACE is set" "$e" 'name: MICOLD_EDGE_NAMESPACE'
  check "the pod uses the orchestrator ServiceAccount" "$e" 'serviceAccountName: micold-orchestrator$'
  check "the token is mounted" "$e" '^ +automountServiceAccountToken: true$'
  check "a ServiceAccount renders" "$e" '^kind: ServiceAccount$'
  check "a namespaced Role renders" "$e" '^kind: Role$'
  check "a RoleBinding renders" "$e" '^kind: RoleBinding$'
  refute "no ClusterRole or ClusterRoleBinding" "$e" '^kind: ClusterRole'
  check "group micold.dev" "$e" 'apiGroups: \["micold\.dev"\]'
  check "edges: get, list, watch" "$e" 'resources: \["edges"\]'
  check "edges read verbs" "$e" 'verbs: \["get", "list", "watch"\]'
  check "edges/status: get, patch, update" "$e" 'verbs: \["get", "patch", "update"\]'
  refute "no delete, create or wildcard verb" "$e" '"(delete|create|deletecollection|\*)"'
  refute "no wildcard resource" "$e" 'resources: \["\*"\]'
  refute "no subject other than the ServiceAccount (no User or Group)" "$e" '^ +- kind: (User|Group)$'
fi

finish chart-edge-crd-rbac
