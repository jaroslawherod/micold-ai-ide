#!/usr/bin/env bash
# Check the Helm chart deploy/helm/micold with no cluster (#1981, FR-005, SC-004).
#
#   chart-check.sh            helm lint and kubeconform with every ci/*.yaml (ci/default.yaml is
#                             the defaults) and every deploy/environments/*/*.yaml of this chart, then the render tests: scripts/tests/chart-{conformance,secrets,exposure,defaults,provisioner,listener}.test.sh
#   chart-check.sh --image    build packaging/orchestrator/Dockerfile and smoke-run it as UID 65532 on a
#                             read-only root (FR-001); needs docker. MICOLD_E2E_PREBUILT=1 takes the image
#                             scripts/e2e/e2e-images.sh built instead of building it (#2845, the e2e-images job)
#
# Needs `helm` and `kubeconform` on PATH (scripts/dev/install-kube-tools.sh pins both). The schemas are
# vendored in deploy/chart-schemas (#2944; scripts/dev/refresh-chart-schemas.sh): nothing is downloaded. CHART overrides the chart directory,
# KUBECONFORM_K8S_VERSION the Kubernetes version validated against (default the kubectl pin's
# 1.37.0), CHART_CHECK_CONFORMANCE=0 skips the conformance test (the script's own shell test does,
# on fixture charts). `mise run chart-check` runs this; scripts/dev/gate.sh runs it when both tools
# exist; CI runs it in the `kube-chart` job.

set -euo pipefail

ROOT="$(git -C "$(dirname "$0")" rev-parse --show-toplevel)"

# The smoke container, removed on exit whichever way the script ends.
smoke_id=""
remove_smoke() { [ -z "$smoke_id" ] || docker rm -f "$smoke_id" >/dev/null 2>&1 || true; }

image_smoke() {
  local tag="${MICOLD_ORCHESTRATOR_IMAGE:-ghcr.io/jaroslawherod/micold-orchestrator:dev}"
  command -v docker >/dev/null 2>&1 || { echo "chart-check: --image needs docker" >&2; exit 1; }
  [ -f "$ROOT/packaging/orchestrator/Dockerfile" ] || { echo "chart-check: no $ROOT/packaging/orchestrator/Dockerfile" >&2; exit 1; }
  # shellcheck source=../lib/e2e-prebuilt.sh
  . "$ROOT/scripts/lib/e2e-prebuilt.sh"
  local CONTAINER_RT=docker
  echo "== docker build -f packaging/orchestrator/Dockerfile -t $tag${MICOLD_E2E_PREBUILT:+ (prebuilt)}"
  e2e_image orchestrator "$tag" docker build -f "$ROOT/packaging/orchestrator/Dockerfile" -t "$tag" "$ROOT"

  local user
  user="$(docker image inspect -f '{{.Config.User}}' "$tag")"
  [ "$user" = 65532 ] || [ "$user" = 65532:65532 ] || { echo "chart-check: image user is '$user', want 65532" >&2; exit 1; }
  echo "ok    image user is $user"

  # The entrypoint is `micold-daemon orchestrator`: an unknown flag is refused by name.
  local out rc=0
  out="$(docker run --rm --read-only --user 65532:65532 "$tag" --no-such-flag 2>&1)" || rc=$?
  if [ "$rc" -eq 0 ] || ! grep -q 'unknown orchestrator argument "--no-such-flag"' <<<"$out"; then
    echo "chart-check: the entrypoint did not refuse an unknown orchestrator flag (exit $rc): $out" >&2
    exit 1
  fi
  echo "ok    entrypoint is micold-daemon orchestrator"

  # As the chart runs it: read-only root, the data and socket paths on writable mounts only.
  trap remove_smoke EXIT
  smoke_id="$(docker run -d --read-only --user 65532:65532 --cap-drop ALL --security-opt no-new-privileges \
    --tmpfs /var/lib/micold:uid=65532,gid=65532 --tmpfs /run/micold:uid=65532,gid=65532 --tmpfs /tmp \
    "$tag" --data-dir=/var/lib/micold --socket=/run/micold/orchestrator.sock)"
  sleep 3
  local running
  running="$(docker inspect -f '{{.State.Running}}' "$smoke_id" || echo unknown)"
  if [ "$running" != true ]; then
    docker logs "$smoke_id" >&2 || true
    echo "chart-check: the orchestrator exited instead of serving as UID 65532 on a read-only root" >&2
    exit 1
  fi
  echo "ok    orchestrator runs as 65532 on a read-only root with --data-dir and --socket"
}

if [ "${1:-}" = --image ]; then
  [ "$#" -eq 1 ] || { echo "usage: $0 [--image]" >&2; exit 2; }
  image_smoke
  exit 0
fi
[ "$#" -eq 0 ] || { echo "usage: $0 [--image]" >&2; exit 2; }

CHART="${CHART:-$ROOT/deploy/helm/micold}"
K8S_VERSION="${KUBECONFORM_K8S_VERSION:-1.37.0}"
for tool in helm kubeconform; do
  command -v "$tool" >/dev/null 2>&1 || {
    echo "chart-check: $tool is not on PATH (scripts/dev/install-kube-tools.sh $tool)" >&2
    exit 1
  }
done

work="$(mktemp -d)"
trap 'rm -rf "$work"' EXIT

# The volumes a render may back with an emptyDir (#2309, FR-011): scratch only. Everything else
# (data, the daemons' state, postgres) is on a volume, so a dropped pod comes back with it. The
# no-persistence render is the documented exception: it asks for no volume.
emptydir_exception="ci/no-persistence.yaml"

# emptydir_volumes <rendered.yaml>: the name of every volume that is an emptyDir, one per line.
# A volume is `- name: <n>` followed on the next line by its type.
emptydir_volumes() {
  awk '
    /^[[:space:]]*- name:[[:space:]]/ { name = $0; sub(/^[[:space:]]*- name:[[:space:]]*/, "", name); gsub(/"/, "", name); next }
    /^[[:space:]]*emptyDir:/ && name != "" { print name }
    { name = "" }
  ' "$1"
}

# #2944: every schema is vendored in the chart's deploy/chart-schemas (scripts/dev/refresh-chart-schemas.sh), so the
# check needs no network: a fetch from raw.githubusercontent.com that failed turned main red. The
# kinds are <group>/<kind>_<version>.json (core kinds under an empty group).
# A kind with no vendored schema fails (no -ignore-missing-schemas). SCHEMAS overrides the directory;
# CRD_CATALOGUE adds a further location (a mirror), looked at last.
SCHEMAS="${SCHEMAS:-$ROOT/deploy/chart-schemas}"
# The core group is empty, so kubeconform gets a second location for the kinds at the top.
crd_schemas=(
  -schema-location "$SCHEMAS/{{.Group}}/{{.ResourceKind}}_{{.ResourceAPIVersion}}.json"
  -schema-location "$SCHEMAS/{{.ResourceKind}}_{{.ResourceAPIVersion}}.json"
)
[ -z "${CRD_CATALOGUE:-}" ] || crd_schemas+=(-schema-location "$CRD_CATALOGUE")
# #2689: the chart's own CRDs (crds/*.yaml in JSON, the micold.dev kinds) are in no catalogue: their
# openAPIV3Schema, written where kubeconform looks first, validates the DaemonTemplates it renders.
mkdir -p "$work/crd-schemas/micold.dev"
for crd in "$CHART"/crds/*.yaml; do
  jq -e . "$crd" >/dev/null 2>&1 || continue
  jq -c '.spec.versions[] | {name, schema: .schema.openAPIV3Schema}' "$crd" | while read -r v; do
    kind="$(jq -r .spec.names.kind "$crd" | tr '[:upper:]' '[:lower:]')"
    jq '.schema | .properties += {apiVersion: {type: "string"}, kind: {type: "string"}, metadata: {type: "object"}}' <<<"$v" >"$work/crd-schemas/micold.dev/${kind}_$(jq -r .name <<<"$v").json"
  done
done
crd_schemas=(-schema-location "$work/crd-schemas/{{.Group}}/{{.ResourceKind}}_{{.ResourceAPIVersion}}.json" "${crd_schemas[@]}")

# One run per values file under ci/ and deploy/environments/; ci/default.yaml (`{}`) is the chart's defaults, and required.
[ -f "$CHART/ci/default.yaml" ] || {
  echo "chart-check: $CHART/ci/default.yaml is missing (the defaults' values set, '{}')" >&2
  exit 1
}
if [ "$(grep -v '^[[:space:]]*#' "$CHART/ci/default.yaml" | tr -d '[:space:]')" != '{}' ]; then
  echo "chart-check: $CHART/ci/default.yaml must be '{}' (it stands for the chart's defaults)" >&2
  exit 1
fi
sets=()
for f in "$CHART"/ci/*.yaml; do
  sets+=("ci/$(basename "$f")")
done
# The values clusters are installed with (#2913); a fixture chart has none.
if [ "$CHART" = "$ROOT/deploy/helm/micold" ]; then
  for f in "$ROOT"/deploy/environments/*/*.yaml; do
    # Another chart's values: the helmfile gives them to Calico's operator.
    [ "$(basename "$f")" = calico.yaml ] || sets+=("${f#"$ROOT/deploy/"}")
  done
fi

# conform <kubeconform args>: run it, and again when a schema download failed (#2943). A manifest it
# rejects fails at once.
conform() {
  local out rc try
  for try in 1 2 3; do
    rc=0
    out="$(kubeconform "$@" 2>&1)" || rc=$?
    { [ "$rc" -ne 0 ] && [ "$try" -lt 3 ] && grep -q 'failed downloading schema' <<<"$out"; } || break
    echo "chart-check: a schema download failed, trying again" >&2
    sleep "${CHART_CHECK_RETRY_SECONDS:-15}"
  done
  printf '%s\n' "$out"
  return "$rc"
}

failed=0
for set in "${sets[@]}"; do
  args=(-f "$CHART/$set")
  case "$set" in
    environments/local/micold.yaml) args=(-f "$ROOT/deploy/environments/prod/micold.yaml" -f "$ROOT/deploy/$set") ;; # over the production values, as deploy/helmfile.yaml.gotmpl does
    environments/*) args=(-f "$ROOT/deploy/$set") ;;
  esac
  echo "== $set"
  if ! helm lint --strict "$CHART" "${args[@]}"; then
    echo "chart-check: helm lint failed with $set" >&2
    failed=1
    continue
  fi
  if ! helm template micold "$CHART" --namespace micold "${args[@]}" >"$work/rendered.yaml"; then
    echo "chart-check: helm template failed with $set" >&2
    failed=1
    continue
  fi
  if ! conform -strict -summary -kubernetes-version "$K8S_VERSION" "${crd_schemas[@]}" "$work/rendered.yaml"; then
    echo "chart-check: kubeconform rejected the manifests rendered with $set" >&2
    echo "chart-check: schemas are read from $SCHEMAS; a kind or version the chart gained needs scripts/dev/refresh-chart-schemas.sh" >&2
    failed=1
    continue
  fi
  [ "$set" = "$emptydir_exception" ] && continue
  while IFS= read -r volume; do
    case "$volume" in
      run | tmp) ;;
      *)
        echo "chart-check: the volume '$volume' is an emptyDir with $set: state must be on a volume (emptyDir is for run and tmp)" >&2
        failed=1
        ;;
    esac
  done < <(emptydir_volumes "$work/rendered.yaml")
done
[ "$failed" = 0 ] || exit 1

if [ "${CHART_CHECK_CONFORMANCE:-1}" != 0 ]; then
  echo "== conformance"
  # The render tests (#1740): secrets as files, the Services, the default-values invariant.
  for t in conformance secrets exposure defaults provisioner listener; do
    MICOLD_CHART_REQUIRED=1 CHART="$CHART" "$ROOT/scripts/tests/chart-$t.test.sh" || exit 1
  done
fi
echo "chart-check: ok (${#sets[@]} values set(s))"
