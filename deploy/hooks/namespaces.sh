#!/usr/bin/env bash
# Make each namespace that is not there yet (#2913, a helmfile hook).
#   namespaces.sh <kube context> <namespace>...
set -euo pipefail
context="$1"
shift
for ns in "$@"; do
  kubectl --context "$context" get namespace "$ns" >/dev/null 2>&1 ||
    kubectl --context "$context" create namespace "$ns"
done
