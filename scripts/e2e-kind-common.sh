#!/usr/bin/env bash
# Shared by scripts/e2e-kind-prod.sh and scripts/e2e-kind-policy.sh (#1740 M5): checks, the pinned
# cluster manifests of scripts/install-kube-tools.sh, waits and the failure logs. Sourced, never run.
# The caller sets ROOT, CLUSTER and NS first.

say() { echo "${SCRIPT_NAME:-e2e-kind}: $*"; }

# shellcheck source=lib/e2e-prebuilt.sh
. "$ROOT/scripts/lib/e2e-prebuilt.sh"

# require_environment: Linux amd64, a container runtime and the tools; exits 0 with a skip line elsewhere.
require_environment() {
  if [ "$(uname -s)-$(uname -m)" != Linux-x86_64 ]; then
    say "skip: the kind e2e runs on Linux amd64 only, this is $(uname -s)-$(uname -m)"
    exit 0
  fi
  # shellcheck source=container-runtime.sh
  . "$ROOT/scripts/container-runtime.sh"
  detect_container_runtime || { say "needed: docker or podman, kind, kubectl, helm, cargo" >&2; exit 1; }
  local tool
  for tool in kind kubectl helm cargo "$@"; do
    command -v "$tool" >/dev/null 2>&1 || { say "$tool is not installed (needed: docker or podman, kind, kubectl, helm, cargo $*)" >&2; exit 1; }
  done
}

# manifest <name>: the path of a pinned manifest, which scripts/install-kube-tools.sh <name> installs.
manifest() {
  local path="${KUBE_MANIFESTS_DEST:-$HOME/.local/share/micold-kube}/$1.yaml"
  [ -s "$path" ] || { say "$path is missing: run scripts/install-kube-tools.sh $1" >&2; exit 1; }
  echo "$path"
}

# k <kubectl args>: kubectl against this run's cluster.
k() { kubectl --context "kind-$CLUSTER" "$@"; }

# apply_server_side <file>: the big operator manifests exceed the client-side annotation limit.
apply_server_side() { k apply --server-side --force-conflicts -f "$1" >/dev/null; }

# without_gateway_api_crds <file>: the manifest without Gateway API's own CRDs (group
# gateway.networking.k8s.io) and its safe-upgrades policy. Envoy Gateway's install.yaml bundles an
# older experimental channel of them, which the pinned standard channel's policy refuses (#2486).
without_gateway_api_crds() {
  awk '
    function flush() {
      if (doc !~ /\n  group: gateway\.networking\.k8s\.io\n/ && doc !~ /\n  name: "?safe-upgrades\.gateway\.networking\.k8s\.io"?\n/) printf "%s", doc
      doc = ""
    }
    /^---$/ { flush() }
    { doc = doc $0 "\n" }
    END { flush() }
  ' "$1"
}

# wait_deployment <namespace> <name> [timeout]
wait_deployment() { k -n "$1" wait "deployment/$2" --for=condition=Available --timeout="${3:-300s}"; }

# collect_logs: pods, events and logs of every namespace this run touched, for the CI artifact.
collect_logs() {
  mkdir -p "$LOG_DIR"
  k get pods -A -o wide >"$LOG_DIR/pods.txt" 2>&1 || true
  k get events -A --sort-by=.lastTimestamp >"$LOG_DIR/events.txt" 2>&1 || true
  k -n "$NS" describe pods >"$LOG_DIR/describe.txt" 2>&1 || true
  k -n "$NS" logs --all-containers --prefix --tail=500 -l app.kubernetes.io/instance=micold >"$LOG_DIR/logs.txt" 2>&1 || true
  # The Gateway path, where the cluster has one: route and policy status, endpoints, Envoy's logs.
  if k get crd httproutes.gateway.networking.k8s.io >/dev/null 2>&1; then
    k get gateway,httproute,backendtrafficpolicy -A -o yaml >"$LOG_DIR/gateway.txt" 2>&1 || true
    k -n "$NS" get endpointslices -o wide >>"$LOG_DIR/gateway.txt" 2>&1 || true
    k -n envoy-gateway-system logs --all-containers --prefix --tail=300 -l 'app.kubernetes.io/name in (envoy,gateway-helm)' \
      >"$LOG_DIR/envoy.txt" 2>&1 || true
  fi
  say "failure logs in $LOG_DIR"
}

# finish_run: the EXIT trap body: logs on failure, then the cluster unless MICOLD_E2E_KEEP=1.
finish_run() {
  local rc=$1
  [ "$rc" -eq 0 ] || collect_logs
  if [ "${MICOLD_E2E_KEEP:-}" = 1 ]; then
    say "cluster $CLUSTER kept (MICOLD_E2E_KEEP=1); delete it with: kind delete cluster --name $CLUSTER"
  else
    kind delete cluster --name "$CLUSTER" >/dev/null 2>&1 || true
  fi
}

# build_image <key> <image> [target]: any image of the Dockerfile, or its prebuilt one (#2473,
# MICOLD_E2E_PREBUILT=1), loaded into the cluster. <key>: scripts/lib/e2e-prebuilt.sh.
build_image() {
  local key="$1" image="$2" target="${3:-}" args=()
  [ -z "$target" ] || args=(--target "$target")
  e2e_image "$key" "$image" "$ROOT/scripts/build-lock.sh" "$CONTAINER_RT" build -f "$ROOT/Dockerfile.orchestrator" \
    ${args[@]+"${args[@]}"} -t "$image" "$ROOT"
  kind_load_image "$CLUSTER" "$image"
}
# build_orchestrator_image <image>: the release image (no test hook), loaded into the cluster.
build_orchestrator_image() { build_image orchestrator "$1"; }

# #2689: the client-API helpers of scripts/e2e-kind.sh's provisioner and listener shards.
# E2E_ORIGIN is ci/auth.yaml's allowOrigins.
E2E_ORIGIN="${E2E_ORIGIN:-http://127.0.0.1:8081}"

# e2e_ns_kubectl <namespace> <kubectl args...>: kubectl on the cluster in that namespace.
e2e_ns_kubectl() {
  local n="$1"
  shift
  k -n "$n" "$@"
}

# e2e_client_call <json>: one client API request: the socket signs in with the first frame
# (MICOLD_E2E_OWNER_TOKEN), then the request; the reply with the request's id is printed (jq). The
# sleep keeps stdin open until the reply arrived: websocat closes the socket at the end of stdin.
e2e_client_call() {
  local id
  id="$(jq -r .id <<<"$1")"
  { printf '%s\n' "$(jq -nc --arg t "$MICOLD_E2E_OWNER_TOKEN" '{type: "auth", token: $t}')" "$1"; sleep "${PROV_CALL_WAIT:-3}"; } |
    websocat --origin "$E2E_ORIGIN" "$MICOLD_E2E_CLIENT_URL" | jq -c --argjson id "$id" 'select(.id == $id)'
}

# e2e_owner_signin <namespace>: a local access link minted in the orchestrator pod, exchanged for
# the owner's access token over a port-forward on 18730. Exports MICOLD_E2E_OWNER_TOKEN and
# MICOLD_E2E_CLIENT_URL and sets E2E_PF_PID (the port-forward, the caller kills it).
e2e_owner_signin() {
  local n="$1" pod link i
  pod="$(k -n "$n" get pods -l app.kubernetes.io/instance=micold,app.kubernetes.io/component=orchestrator -o name | head -n1)"
  link="$(k -n "$n" exec "$pod" -c orchestrator -- /micold-daemon orchestrator auth local-link \
    --data-dir /var/lib/micold --config /etc/micold/daemon.toml)" || return 1
  [ -z "${E2E_PF_PID:-}" ] || kill "$E2E_PF_PID" 2>/dev/null || true
  k -n "$n" port-forward "$pod" 18730:8730 >/dev/null 2>&1 &
  E2E_PF_PID=$!
  for i in $(seq 1 30); do curl -s -o /dev/null "http://127.0.0.1:18730/" && break; sleep 1; done
  MICOLD_E2E_OWNER_TOKEN="$(curl -sf -X POST "http://127.0.0.1:18730/auth/local" -H "Origin: $E2E_ORIGIN" \
    -H 'Content-Type: application/json' -d "$(jq -nc --arg t "$link" '{token: $t}')" | jq -r .access_token)" || return 1
  [ -n "$MICOLD_E2E_OWNER_TOKEN" ] && [ "$MICOLD_E2E_OWNER_TOKEN" != null ] || return 1
  MICOLD_E2E_CLIENT_URL="ws://127.0.0.1:18730/api/ws"
  export MICOLD_E2E_OWNER_TOKEN MICOLD_E2E_CLIENT_URL
}

# e2e_wait_gone <namespace> <kind> <selector> [tries]: no object of the kind carries the label
# within tries*2 seconds (default 60).
e2e_wait_gone() {
  local i
  for i in $(seq 1 "${4:-60}"); do
    [ -z "$(k -n "$1" get "$2" -l "$3" -o name 2>/dev/null)" ] && return 0
    sleep "${E2E_POLL:-2}"
  done
  return 1
}
