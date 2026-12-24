#!/usr/bin/env bash
# Refresh the schemas scripts/chart-check.sh validates the chart against (#2944).
#
#   refresh-chart-schemas.sh     render the chart with every ci/*.yaml, then fetch one JSON schema per
#                                kind it renders into deploy/helm/micold/ci/schemas/ (needs helm, curl, jq)
#
# kubeconform used to fetch these at check time from raw.githubusercontent.com, so a network blip turned
# CI red. They are vendored now: run this, and commit the result, when the chart gains a kind, the
# Kubernetes version (KUBECONFORM_K8S_VERSION, default 1.37.0) moves, or a CRD version changes.
# Layout: <group>/<kind lowercase>_<version>.json (core kinds under an empty group), from
# yannh/kubernetes-json-schema (standalone-strict) for built-in kinds, else datreeio/CRDs-catalog.

set -euo pipefail

ROOT="$(git -C "$(dirname "$0")" rev-parse --show-toplevel)"
CHART="${CHART:-$ROOT/deploy/helm/micold}"
K8S_VERSION="${KUBECONFORM_K8S_VERSION:-1.37.0}"
OUT="${SCHEMAS_OUT:-$CHART/ci/schemas}"
K8S_BASE="https://raw.githubusercontent.com/yannh/kubernetes-json-schema/master/v${K8S_VERSION}-standalone-strict"
CRD_BASE="https://raw.githubusercontent.com/datreeio/CRDs-catalog/main"

for tool in helm curl jq; do
  command -v "$tool" >/dev/null 2>&1 || { echo "refresh-chart-schemas: $tool is not on PATH" >&2; exit 1; }
done

work="$(mktemp -d)"
trap 'rm -rf "$work"' EXIT
for f in "$CHART"/ci/*.yaml; do
  helm template micold "$CHART" --namespace micold -f "$f" >>"$work/all.yaml"
  echo --- >>"$work/all.yaml"
done
for f in "$CHART"/ci/overlays/*.yaml; do
  [ -e "$f" ] || continue
  helm template micold "$CHART" --namespace micold -f "$CHART/ci/prod.yaml" -f "$f" >>"$work/all.yaml"
  echo --- >>"$work/all.yaml"
done

for f in "$ROOT"/deploy/environments/*/*.yaml; do
  [ "$(basename "$f")" = calico.yaml ] && continue
  case "$f" in
    */local/micold.yaml) helm template micold "$CHART" --namespace micold -f "$ROOT/deploy/environments/prod/micold.yaml" -f "$f" >>"$work/all.yaml" ;;
    *) helm template micold "$CHART" --namespace micold -f "$f" >>"$work/all.yaml" ;;
  esac
  echo --- >>"$work/all.yaml"
done

# "<apiVersion> <kind>" per rendered document, unique. The chart's own micold.dev kinds are validated
# from its crds/ (chart-check.sh), not from here.
awk '/^apiVersion:/ {a=$2} /^kind:/ {print a, $2}' "$work/all.yaml" | sort -u | grep -v '^micold.dev/' >"$work/kinds"

rm -rf "$OUT"
mkdir -p "$OUT"
while read -r api kind; do
  lower="$(tr '[:upper:]' '[:lower:]' <<<"$kind")"
  case "$api" in
    */*) group="${api%/*}"; version="${api#*/}" ;;
    *) group=""; version="$api" ;;
  esac
  # Built-in kinds come from the Kubernetes catalogue (core has no group; k8s.io groups lose the
  # suffix), the rest from the CRD catalogue. Both are stored as <group>/<kind>_<version>.json.
  mkdir -p "$OUT/$group"
  dest="$OUT/$group/${lower}_$version.json"
  if [ -z "$group" ]; then
    name="$lower-$version.json"
  else
    name="$lower-${group%%.*}-$version.json"
  fi
  if curl -fsSL --retry 3 "$K8S_BASE/$name" -o "$dest" 2>/dev/null; then
    echo "k8s  $group/${lower}_$version.json"
    continue
  fi
  curl -fsSL --retry 3 "$CRD_BASE/$group/${lower}_$version.json" -o "$dest" ||
    { echo "refresh-chart-schemas: no schema for $api $kind" >&2; exit 1; }
  echo "crd  $group/${lower}_$version.json"
done <"$work/kinds"
# Pretty and stable, so a refresh diffs small.
find "$OUT" -name '*.json' -exec sh -c 'jq -S . "$1" >"$1.tmp" && mv "$1.tmp" "$1"' _ {} \;
