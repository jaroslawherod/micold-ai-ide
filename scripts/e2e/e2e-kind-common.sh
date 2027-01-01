#!/usr/bin/env bash
# Shared by scripts/e2e/e2e-kind-prod.sh and scripts/e2e/e2e-kind-policy.sh (#1740 M5): checks, the pinned
# charts and manifests of scripts/dev/install-kube-tools.sh, waits and the failure logs. Sourced, never run.
# The caller sets ROOT, CLUSTER and NS first.

say() { echo "${SCRIPT_NAME:-e2e-kind}: $*"; }

# shellcheck source=../lib/helmfile.sh
. "$ROOT/scripts/lib/helmfile.sh"
# shellcheck source=../lib/e2e-prebuilt.sh
. "$ROOT/scripts/lib/e2e-prebuilt.sh"

# require_environment: Linux amd64, a container runtime and the tools; exits 0 with a skip line elsewhere.
require_environment() {
  if [ "$(uname -s)-$(uname -m)" != Linux-x86_64 ]; then
    say "skip: the kind e2e runs on Linux amd64 only, this is $(uname -s)-$(uname -m)"
    exit 0
  fi
  # shellcheck source=../lib/container-runtime.sh
  . "$ROOT/scripts/lib/container-runtime.sh"
  detect_container_runtime || { say "needed: docker or podman, kind, kubectl, helm, helmfile, cargo" >&2; exit 1; }
  local tool
  for tool in kind kubectl helm helmfile cargo "$@"; do
    command -v "$tool" >/dev/null 2>&1 || { say "$tool is not installed (needed: docker or podman, kind, kubectl, helm, helmfile, cargo $*)" >&2; exit 1; }
  done
}

# manifest <name>: the path of a pinned chart or manifest, which scripts/dev/install-kube-tools.sh <name> installs.
manifest() {
  local path
  path="$("$ROOT/scripts/dev/install-kube-tools.sh" --path "$1")" || exit 1
  [ -s "$path" ] || { say "$path is missing: run scripts/dev/install-kube-tools.sh $1" >&2; exit 1; }
  echo "$path"
}

# k <kubectl args>: kubectl against this run's cluster.
k() { kubectl --context "kind-$CLUSTER" "$@"; }

# k_bg <kubectl args> &: k for a background job. `exec` makes `$!` kubectl itself; `k ... &` would
# make it a subshell, and killing that leaves kubectl running (a port-forward then keeps its port
# on a deleted pod, #2689 L07).
k_bg() { exec kubectl --context "kind-$CLUSTER" "$@"; }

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
  e2e_image "$key" "$image" "$ROOT/scripts/dev/build-lock.sh" "$CONTAINER_RT" build -f "$ROOT/packaging/orchestrator/Dockerfile" \
    ${args[@]+"${args[@]}"} -t "$image" "$ROOT"
  kind_load_image "$CLUSTER" "$image"
}
# build_orchestrator_image <image>: the release image (no test hook), loaded into the cluster.
build_orchestrator_image() { build_image orchestrator "$1"; }

# #2689: the client-API helpers of scripts/e2e/e2e-kind.sh's provisioner and listener shards.
# E2E_ORIGIN is deploy/environments/e2e/auth.yaml's allowOrigins.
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
# E2E_SIGNIN_NOW=1 (#3154): no fixed wait; the exchange itself is tried until the forward answers. A try that reaches nothing
# does not use up the link.
e2e_owner_signin() {
  local n="$1" pod link i
  pod="$(k -n "$n" get pods -l app.kubernetes.io/instance=micold,app.kubernetes.io/component=orchestrator -o name | sed -n 1p)"
  link="$(k -n "$n" exec "$pod" -c orchestrator -- /micold-daemon orchestrator auth local-link \
    --data-dir /var/lib/micold --config /etc/micold/daemon.toml)" || return 1
  # Waited for: the next forward needs its port.
  [ -z "${E2E_PF_PID:-}" ] || { kill "$E2E_PF_PID" && wait "$E2E_PF_PID"; } 2>/dev/null || true
  k_bg -n "$n" port-forward "$pod" 18730:8730 >/dev/null 2>&1 &
  E2E_PF_PID=$!
  local tries=1 reply=""
  if [ "${E2E_SIGNIN_NOW:-}" = 1 ]; then
    tries=30
  else
    # Not a readiness check: `/` gets no reply from the listener, so this is a wait of about 30 s. The shards rely on that pause after
    # an install (the old pods of a rollout are gone by then, A9), so it stays as it was.
    for i in $(seq 1 30); do curl -s -o /dev/null "http://127.0.0.1:18730/" && break; sleep 1; done
  fi
  for i in $(seq 1 "$tries"); do
    reply="$(curl -sf -X POST "http://127.0.0.1:18730/auth/local" -H "Origin: $E2E_ORIGIN" \
      -H 'Content-Type: application/json' -d "$(jq -nc --arg t "$link" '{token: $t}')")" && break
    [ "$i" = "$tries" ] || sleep 1
  done
  MICOLD_E2E_OWNER_TOKEN="$(jq -r .access_token <<<"$reply")" || return 1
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

# e2e_wait_state <daemon> <state> [tries]: the provisioned daemon's row is in that state within
# tries*2 seconds plus the calls (default 60). A pod gone is not yet a daemon stopped (#3279).
e2e_wait_state() {
  local i st=""
  for i in $(seq 1 "${3:-60}"); do
    st="$(e2e_client_call '{"id": 3, "type": "list_provisioned_daemons"}' | jq -r --arg d "$1" '.rows[]? | select(.id == $d) | .state')"
    [ "$st" = "$2" ] && return 0
    sleep "${E2E_POLL:-2}"
  done
  echo "the daemon $1 is ${st:-unlisted}, not $2, after the wait" >&2
  return 1
}

# e2e_remove_daemon <daemon>: a confirmed remove; non-zero, printing the reply, unless it was done. A refusal
# is a reply like any other, so e2e_client_call's status says nothing of it (#3279). The orchestrator drains
# the daemon before it answers, so the reply is waited for longer than other requests (#3300).
e2e_remove_daemon() {
  local reply
  reply="$(PROV_CALL_WAIT="${PROV_CALL_WAIT:-10}" e2e_client_call "$(jq -nc --arg d "$1" '{id: 11, type: "remove_provisioned_daemon", daemon: $d, confirm: true}')")" || reply=""
  [ "$(jq -r '.type // empty' <<<"$reply")" = removed ] && return 0
  echo "remove of $1 answered: ${reply:-nothing}" >&2
  return 1
}

# Check reporting (#2657, contracts/e2e-inventory.md): one `check: <ID> ok|skip <why>|FAILED <why>` line per inventory row,
# recorded in $CHECKS_LOG, compared at the end with the rows of scripts/e2e/e2e-inventory.txt for the shard.
CHECKS_LOG="${CHECKS_LOG:-$(mktemp "${TMPDIR:-/tmp}/micold-checks-XXXXXX")}"
: >"$CHECKS_LOG" # a run starts with no line: a CHECKS_LOG left by an earlier run must not vouch for this one
# The rows that may print `skip` (a row waiting on another issue); any other row's skip fails the comparison.
CHECK_SKIP_ALLOWED="${CHECK_SKIP_ALLOWED:-P3}"
check_ok() { echo "check: $1 ok" | tee -a "$CHECKS_LOG"; }
check_skip() { echo "check: $1 skip $2" | tee -a "$CHECKS_LOG"; }
check_fail() { echo "check: $1 FAILED $2" | tee -a "$CHECKS_LOG" >&2; }
# image_pull_failed <log>: the log shows a registry pull that failed (Docker Hub rate limit or outage, a reset connection), not a fault of
# the code under test; a step that pulls on a fresh cluster is run once more when it does (#2657 upgrade M8, run 50575294132).
image_pull_failed() { grep -qE 'ErrImagePull|ImagePullBackOff|failing to pull image|Back-off pulling image|toomanyrequests' "$1" 2>/dev/null; }
# run_check <ID> <command...>: runs the command; its status is the row's verdict. Returns the status, never exits.
run_check() {
  local id="$1" rc=0
  shift
  "$@" || rc=$?
  if [ "$rc" -eq 0 ]; then check_ok "$id"; else check_fail "$id" "exit $rc of $*"; fi
  return "$rc"
}
# compare_registry <shard> [registry]: non-zero, naming each row of the shard without a check line, with a FAILED one, or
# with a skip that is not in CHECK_SKIP_ALLOWED (default P3).
compare_registry() {
  local shard="$1" reg="${2:-$ROOT/scripts/e2e/e2e-inventory.txt}" id sh _ bad=0
  while IFS='|' read -r id sh _; do
    [ "$sh" = "$shard" ] || continue
    if grep -q "^check: $id FAILED" "$CHECKS_LOG"; then echo "failed check: $id" >&2; bad=1
    elif grep -q "^check: $id skip" "$CHECKS_LOG"; then
      case " $CHECK_SKIP_ALLOWED " in *" $id "*) ;; *) echo "skipped check not allowed to skip: $id" >&2; bad=1 ;; esac
    elif ! grep -qE "^check: $id ok" "$CHECKS_LOG"; then echo "missing check: $id" >&2; bad=1; fi
  done < <(grep -v '^#' "$reg")
  return "$bad"
}

# e2e_add_start <name>: add a provisioned daemon (image $DAEMON_IMAGE) and start it; prints its id.
e2e_add_start() {
  local added id
  added="$(e2e_client_call "{\"id\": 1, \"type\": \"add_provisioned_daemon\", \"name\": \"$1\", \"settings\": {\"kind\": \"kubernetes\", \"image\": \"$DAEMON_IMAGE\", \"storage_size\": \"1Gi\", \"cpu_milli\": 250, \"memory_bytes\": 268435456}}")" || return 1
  id="$(jq -r '.row.id // empty' <<<"$added")"
  [ -n "$id" ] || { say "add answered: $added" >&2; return 1; }
  e2e_client_call "{\"id\": 2, \"type\": \"start_provisioned_daemon\", \"daemon\": \"$id\"}" >/dev/null || return 1
  echo "$id"
}
