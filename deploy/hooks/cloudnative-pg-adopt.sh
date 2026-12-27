#!/usr/bin/env bash
# Clear the way for the CloudNativePG chart on a cluster that has the operator from its plain manifest (#2913,
# a helmfile hook): the local stack installed it so before. Helm takes over the objects both have; this removes
# the Deployment only the manifest has, as two operators would share one lease, and the account it ran as.
#   cloudnative-pg-adopt.sh <kube context>
# NEVER a CustomResourceDefinition: deleting one deletes every database of that kind. The database pods keep
# running while there is no operator. Does nothing on a new cluster or one the chart already owns.
set -euo pipefail
context="$1"
k() { kubectl --context "$context" "$@"; }
old="$(k -n cnpg-system get deployment cnpg-controller-manager --ignore-not-found \
  -o 'jsonpath={.metadata.name} {.metadata.annotations.meta\.helm\.sh/release-name}')"
[ "$old" = "cnpg-controller-manager " ] || exit 0
echo "cloudnative-pg: this cluster has the operator from its plain manifest; the chart takes it over"
k -n cnpg-system delete deployment cnpg-controller-manager --wait=true
k -n cnpg-system wait --for=delete pod -l app.kubernetes.io/name=cloudnative-pg --timeout=120s
k -n cnpg-system delete serviceaccount cnpg-manager --ignore-not-found
k delete clusterrolebinding cnpg-manager-rolebinding --ignore-not-found
k delete clusterrole cnpg-manager --ignore-not-found
