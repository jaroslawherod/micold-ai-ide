#!/usr/bin/env bash
# Apply CustomResourceDefinitions outside a Helm release (#2913, a helmfile hook): Helm never upgrades the
# crds/ of a chart, and an operator's CRD chart does not fit in the 1 MiB Secret of a release.
#   crds.sh <kube context> <file, directory or packaged chart (.tgz)> [helm template arguments...]
# Server-side: these objects are over the size limit of kubectl's client-side annotation.
set -euo pipefail
context="$1" source="$2"
shift 2
apply() { kubectl --context "$context" apply --server-side --force-conflicts -f "$1" >/dev/null; }
case "$source" in
  *.tgz) helm template crds "$source" "$@" | apply - ;;
  *) apply "$source" ;;
esac
