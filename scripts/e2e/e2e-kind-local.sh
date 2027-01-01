#!/usr/bin/env bash
# Shards `local-a` to `local-d` of CI's `kube-prod-e2e` (#2657 M1, FR-014..FR-017, contracts/e2e-inventory.md): the kind-mode local stack
# (scripts/local-stack/local-stack.sh) on the production chart, the database as CloudNativePG and daemons only as provisioned pods (#2838: no fixed daemons).
# Ported from scripts/local-stack-kind-live.sh. Rows (scripts/e2e/e2e-inventory.txt): S1..S4 the script suites, L01..L30 the live
# run, B3 seeded breakage that must make the state assertion fail. Each prints `check: <ID> ok|skip|FAILED`; the end
# compares them with the registry rows of the part that ran. The run is split in four parts, one CI shard each, so that each
# stays within SC-008's 25 minutes:
#   part a (shard local-a): S1..S4, then on one cluster
#   1. up on a new cluster (L01, SC-004 within 300 s), probe (L02), the provisioner and a coordinator (L16, L17), the desk in a browser (L26), the db dump (L19),
#      the log collection (L13)
#   2. a marker row, the orchestrator, web and database pods deleted, then a probe on the published ports (L07), then the daemon
#      pods' network policy deleted and its check (L27)
#   3. a rerun reuses the cluster (L08), a stopped node (L09)
#   4. a cluster without the data mount (B3), down and reset (L11), the phase durations (L14)
#   part b (shard local-b): its own new cluster with a marker row, a rerun on it with the operator as a stack from before the
#      helmfile had it (L25), one with the daemon link Service as a stack from before #3297 had it (L30), then `down` and a new cluster over the kept data (L10), the
#      secret scan (L15) and, after a reset, the default ephemeral stack with a coordinator (L18; here and not in part a for
#      SC-008's 25 minutes, #3355).
#   part c (shard local-c, BUG-2829): its own new cluster with no static daemon and a coordinator, whose daemon, volume, Claude login,
#      conversation and worker's session record must survive a rerun (L20) and its pod unlinked past relinkSeconds (L21); a mismatched user's daemon on a volume without a certificate is replaced (L29)
#   part d (shard local-d, BUG-2829): the same start on its own cluster, then a stopped node (L22), one stopped for longer than
#      the daemon's certificate lasts (L28, #3064) and `down` then up (L23); last,
#      `down` keeps a claim an older stack made (L24). Apart from part c for SC-008's 25 minutes.
# MICOLD_E2E_PART=a|b|c|d runs one part (what CI does); unset runs a to d, each as its own process on a new cluster.
# Needs docker or podman, kind, kubectl, helm, helmfile, cargo, node and openssl; Linux amd64 only.
#   MICOLD_E2E_KEEP=1  keep the cluster afterwards   MICOLD_E2E_LOG_DIR  failure logs (target/e2e-logs/micold-local)
# Prints each phase's duration (`phase <name> <n>s`, L14) and a table of them at the end.

set -uo pipefail
ROOT="$(cd "$(dirname "$0")/../.." && pwd)"
PART="${MICOLD_E2E_PART:-all}"
case "$PART" in
  a | b | c | d) ;;
  all) rc=0; for PART in a b c d; do MICOLD_E2E_PART="$PART" "$0" || rc=1; done; exit "$rc" ;;
  *) echo "e2e-kind-local: MICOLD_E2E_PART must be a, b, c, d or unset, not '$PART'" >&2; exit 2 ;;
esac
SCRIPT_NAME=e2e-kind-local
CLUSTER=micold-local
NS=micold
CTX="kind-$CLUSTER"
LOG_DIR="${MICOLD_E2E_LOG_DIR:-$ROOT/target/e2e-logs/$CLUSTER}"
# shellcheck source=e2e-kind-common.sh
. "$ROOT/scripts/e2e/e2e-kind-common.sh"
require_environment openssl node

# row <part> <ID> <command...>: run_check when this run is that part; another part's row is not this run's business.
row() { local p="$1"; shift; [ "$PART" = "$p" ] || return 0; run_check "$@"; }

# S1..S4: the script suites that need no cluster.
row a S1 bash "$ROOT/scripts/tests/chart-local.test.sh" || exit 1
row a S2 bash "$ROOT/scripts/tests/local-stack-kind.test.sh" || exit 1
row a S3 bash "$ROOT/scripts/tests/local-stack-probe.test.sh" || exit 1
row a S4 bash "$ROOT/scripts/tests/dockerfile-web.test.sh" || exit 1

stack=""
LOG="$(mktemp)"
export MICOLD_LOCAL_DATA_DIR
export MICOLD_LOCAL_FAKES=1 # the provisioned daemon needs the fake GitHub and the fake claude (#2115)
MICOLD_LOCAL_DATA_DIR="$(mktemp -d)/data"
DATA="$MICOLD_LOCAL_DATA_DIR"
started=$SECONDS
rc=0
note_rc() { [ "$rc" -ne 0 ] || rc="$1"; }
kind delete cluster --name "$CLUSTER" >/dev/null 2>&1 || true

# up [env...]: runs `mise run local-stack`'s script; sets up_s. It returns, with exit 0, once the stack is up (BUG-2925); with
# MICOLD_LOCAL_EPHEMERAL=1 it stays, in its own session (pid in $stack). Stdin is /dev/null: no manual step.
up() {
  : >"$LOG"
  local stays=0
  case " $* " in *" MICOLD_LOCAL_EPHEMERAL=1 "*) stays=1 ;; esac
  env "$@" setsid "$ROOT/scripts/local-stack/local-stack.sh" >"$LOG" 2>&1 </dev/null &
  stack=$!
  local t=$SECONDS cap=900 r
  # A rerun on a kept cluster has less to do than a new cluster: 600 s there, 900 s on a new one.
  ! cluster_there || cap=600
  while kill -0 "$stack" 2>/dev/null; do
    [ "$stays" = 0 ] || ! grep -q "Ctrl+C dumps the database" "$LOG" || break
    [ $((SECONDS - t)) -lt "$cap" ] || { cat "$LOG"; say "the stack did not reach its summary in $cap s" >&2; stop_stack; return 1; }
    sleep 2
  done
  if [ "$stays" = 0 ]; then
    wait "$stack"; r=$?
    stack=""
    [ "$r" = 0 ] || { cat "$LOG"; say "the stack exited $r"; return 1; }
  else
    kill -0 "$stack" 2>/dev/null || { cat "$LOG"; say "the ephemeral stack exited"; return 1; }
  fi
  grep -q "local-stack: orchestrator ws://" "$LOG" || { cat "$LOG"; say "no summary" >&2; return 1; }
  up_s=$((SECONDS - t))
  phase_note up "$up_s"
}
# stop_stack: TERM an ephemeral stack that still runs; one that already returned or exited is fine.
stop_stack() {
  [ -z "$stack" ] || { kill -TERM "-$stack" 2>/dev/null || kill -TERM "$stack" 2>/dev/null || true; wait "$stack" 2>/dev/null || true; }
  stack=""
}
trap 'exit_rc=$?; stop_stack; rm -f "$LOG" "$PHASES"; [ "$exit_rc" -eq 0 ] || exit_rc=1; finish_run "$exit_rc"' EXIT
PHASES="$(mktemp)"
# phase_note <name> <seconds>: the line `e2e-kind-local: phase <name> <n>s`, printed and kept in $PHASES (L14 and the summary read it).
phase_note() { say "phase $1 $2s" | tee -a "$PHASES"; }
phase() { local t=$SECONDS name="$1"; shift; "$@"; local r=$?; phase_note "$name" "$((SECONDS - t))"; return "$r"; }
probe() { phase "probe $1" env MICOLD_PROBE_TIMEOUT=120 "$ROOT/scripts/local-stack/local-stack-probe.sh"; }

# The kind cluster, asked of a list read to its end (#3195). cluster_gone fails too when kind cannot list.
cluster_there() { grep -qx "$CLUSTER" <<<"$(kind get clusters 2>/dev/null)"; }
cluster_gone() { local c; c="$(kind get clusters)" || return 1; ! grep -qx "$CLUSTER" <<<"$c"; }
primary() { k -n "$NS" get pod -l "cnpg.io/cluster=micold-db,cnpg.io/instanceRole=primary" -o name 2>/dev/null | sed -n 1p; }
psql() { k -n "$NS" exec "$(primary)" -c postgres -- psql -d app -tAc "$1"; }
marker_kept() { [ "$(psql "SELECT v FROM local_stack_marker")" = kept ]; }
orchestrator_pods() { k -n "$NS" get pods -l app.kubernetes.io/component=orchestrator -o name | wc -l; }

# Third-party images pulled before the timer (SC-004: the warm cache): the operator's from its pinned chart.
warm_cache() {
  local img
  for img in $(helm template operator "$(manifest cloudnative-pg)" | grep -hE '^\s+image: ' | sed 's/.*image: *//; s/"//g' | sort -u); do
    "$CONTAINER_RT" pull "$img" >/dev/null 2>&1 || true
  done
}
phase warm-cache warm_cache

# published: BUG-2925: the node publishes the API and web ports on the host's loopback only, and no port forward runs.
published() {
  local ports
  ports="$("$CONTAINER_RT" port "$CLUSTER-control-plane" | grep -E '^3073[01]/tcp' | sort)"
  [ "$ports" = "30730/tcp -> 127.0.0.1:${MICOLD_LOCAL_API_PORT:-8730}"$'\n'"30731/tcp -> 127.0.0.1:${MICOLD_LOCAL_WEB_PORT:-8731}" ] \
    || { say "the node publishes '$ports', not both ports on 127.0.0.1 alone" >&2; return 1; }
  ! pgrep -af '[k]ubectl.* port-forward' >&2 || { say "a kubectl port-forward runs" >&2; return 1; }
}

# L01 and SC-004: the first up with default settings reaches the summary within 300 s.
first_up() {
  up || return 1
  [ "$up_s" -le 300 ] || { say "SC-004: up took ${up_s:-?} s, over 300 s" >&2; return 1; }
  published
}
# Part b has no L01 of its own: its new cluster is the baseline below, which is also timed by `phase up`.
row a L01 first_up || { cat "$LOG"; compare_registry "local-$PART" || true; exit 1; }
[ "$PART" != a ] || fresh_s=$up_s

# What L01's start said about the policy, taken before the next `up` overwrites $LOG; L27 reads it.
restricted_said() { grep -qF "local-stack: network       daemon pods are restricted (checked)" "$LOG" || { grep "restricted" "$LOG" >&2; say "the start did not say that daemon pods are restricted" >&2; return 1; }; }
first_said=0
[ "$PART" != a ] || ! restricted_said || first_said=1
row a L02 probe first || note_rc 1
# provision <name>: a daemon added through the owner's client API and started; waits up to 120 s for its DaemonInstance to be
# Ready. Sets PROV_ID and PROV_PHASE and leaves the client port-forward (E2E_PF_PID) up for `unprovision`.
provision() {
  local added
  PROV_ID="" PROV_PHASE=""
  e2e_owner_signin "$NS" || { say "owner sign-in for the provisioner check failed" >&2; return 1; }
  added="$(e2e_client_call '{"id": 1, "type": "add_provisioned_daemon", "name": "'"$1"'", "settings": {"kind": "kubernetes", "image": "micold-daemon:local", "storage_size": "2Gi", "cpu_milli": 500, "memory_bytes": 1073741824}}')"
  PROV_ID="$(jq -r '.row.id // empty' <<<"$added")"
  [ -n "$PROV_ID" ] || { say "add_provisioned_daemon answered: $added" >&2; kill "$E2E_PF_PID" 2>/dev/null; return 1; }
  e2e_client_call "{\"id\": 2, \"type\": \"start_provisioned_daemon\", \"daemon\": \"$PROV_ID\"}" >/dev/null
  prov_ready
}
# prov_ready: waits up to 120 s for the DaemonInstance of PROV_ID to be Ready; sets PROV_PHASE.
prov_ready() {
  local i
  for i in $(seq 1 60); do
    PROV_PHASE="$(k -n "$NS" get daemoninstance "micold-$PROV_ID" -o jsonpath='{.status.phase}' 2>/dev/null)"
    [ "$PROV_PHASE" = Ready ] && break
    sleep 2
  done
  [ "$PROV_PHASE" = Ready ] || k -n "$NS" get daemoninstances -o yaml >&2 || true
}
# user_daemon (#3074): the user's daemon that the orchestrator made and started by itself; nobody adds one here. Sets PROV_ID, PROV_NAME
# and PROV_PHASE and leaves the client port-forward up for `stop_user_daemon`.
user_daemon() {
  local rows i
  PROV_ID="" PROV_NAME="" PROV_PHASE=""
  e2e_owner_signin "$NS" || { say "owner sign-in for the user's daemon failed" >&2; return 1; }
  for i in $(seq 1 15); do
    rows="$(e2e_client_call '{"id": 1, "type": "list_provisioned_daemons"}' | jq -c '[.rows[]? | select(.coordinator == null and .role == null)]')"
    [ "$(jq length <<<"${rows:-[]}")" = 0 ] || break
    sleep 2
  done
  [ "$(jq length <<<"${rows:-[]}")" = 1 ] || { say "the orchestrator made not one user's daemon: ${rows:-none}" >&2; return 1; }
  PROV_ID="$(jq -r '.[0].id' <<<"$rows")" PROV_NAME="$(jq -r '.[0].name' <<<"$rows")"
  prov_ready
}
# stop_user_daemon: that daemon stopped, with its sessions; its pod is gone. It takes the template's `coordinator` entry, 8Gi here, and
# the CI runner holds one such pod at a time. Stopped, not removed: a removed one is made again, a stopped one stays stopped.
stop_user_daemon() {
  local reply sessions rc=0
  reply="$(e2e_client_call "{\"id\": 4, \"type\": \"stop_provisioned_daemon\", \"daemon\": \"$PROV_ID\"}")"
  sessions="$(jq -c '.sessions // empty' <<<"$reply")"
  [ -z "$sessions" ] || reply="$(e2e_client_call "{\"id\": 5, \"type\": \"stop_provisioned_daemon\", \"daemon\": \"$PROV_ID\", \"confirm_sessions\": $sessions}")"
  kill "$E2E_PF_PID" 2>/dev/null || true
  [ "$(jq -r .type <<<"$reply")" = ok ] || { say "the stop of the user's daemon answered: $reply" >&2; return 1; }
  e2e_wait_gone "$NS" pod "micold.dev/daemon=$PROV_ID" || rc=1
  [ "$rc" = 0 ] || say "the user's daemon $PROV_ID still has a pod 120 s after its stop" >&2
  return "$rc"
}
# rest_user_daemon: makes room for a coordinator's pod on a new stack.
rest_user_daemon() { user_daemon && stop_user_daemon; }
# prov_pod: the provisioned daemon's pod (the instance micold-<id> is a Deployment's name, so the pod's name carries a suffix): the DaemonInstance's status.
prov_pod() { k -n "$NS" get daemoninstance "micold-$PROV_ID" -o jsonpath='{.status.podName}' 2>/dev/null; }
unprovision() {
  e2e_client_call "{\"id\": 3, \"type\": \"remove_provisioned_daemon\", \"daemon\": \"$PROV_ID\", \"confirm\": true}" >/dev/null || true
  kill "$E2E_PF_PID" 2>/dev/null || true
}

# L16 (#2689, FR-020, SC-007; #2722; #3074): the listener is Ready, and the daemon that the orchestrator made by itself gets its
# DaemonInstance Ready, enrols and runs a structured session in its pod, with no request that adds or starts a daemon. Then it is stopped.
provisioned_ready() {
  [ "$(k -n "$NS" get deployment micold-listener -o jsonpath='{.status.readyReplicas}')" = 1 ] || { say "the daemon listener is not Ready" >&2; return 1; }
  user_daemon || return 1
  # #2722: Ready is only a Running pod. The daemon in it must enrol and run a session: a project from
  # the fake GitHub cloned in the pod (the template's env carries local-fakes' git rewrite) and a
  # structured Claude session there that answers.
  local session=1
  if [ "$PROV_PHASE" = Ready ]; then
    node "$ROOT/scripts/e2e/e2e-provisioned-session.mjs" "$ROOT/scripts/local-stack/local-stack-signin.mjs" "${MICOLD_LOCAL_API_PORT:-8730}" 180 "$PROV_NAME" || session=0
    [ "$session" = 1 ] || k -n "$NS" logs "pod/$(prov_pod)" -c daemon --tail 60 >&2 || true
  fi
  stop_user_daemon || return 1
  [ "$PROV_PHASE" = Ready ] || { say "the provisioned daemon's instance is $PROV_PHASE, not Ready in 120 s" >&2; return 1; }
  [ "$session" = 1 ] || { say "the provisioned daemon did not enrol and run a session" >&2; return 1; }
}
row a L16 provisioned_ready || note_rc 1

# L06 (#2115, #2120, #2199, #2205, #2247, #2255, BUG-2222; #2838): the black-box session probe on a provisioned daemon: the real
# claude and the image's tools, the worktree-session-change-push flow against the fake GitHub, the client API's requests,
# the permission modes of structured sessions, and a daemon restart that restores the session (scripts/local-stack/local-stack-session-probe.sh).
session_probe() {
  provision local-probe || return 1
  local rc=0
  if [ "$PROV_PHASE" = Ready ]; then
    MICOLD_PROBE_POD="$(prov_pod)" MICOLD_PROBE_DAEMON=local-probe MICOLD_PROBE_TIMEOUT=180 \
      MICOLD_LOCAL_CONTEXT="$CTX" MICOLD_LOCAL_NAMESPACE="$NS" \
      "$ROOT/scripts/local-stack/local-stack-session-probe.sh" || rc=1
    [ "$rc" = 0 ] || k -n "$NS" logs "pod/$(prov_pod)" -c daemon --tail 60 >&2 || true
  else
    rc=1
  fi
  unprovision
  return "$rc"
}
row a L06 phase session-probe session_probe || note_rc 1
# L17 (#2460, #2722): a coordinator created through the owner's client API gets its own daemon pod
# (DaemonInstance role coordinator), which enrols, and the coordinator is `running` with a session
# within 240 s; then it is removed and its instance released (#2460 M3).
coordinator_runs() {
  local reply c d="" state="" i inst
  e2e_owner_signin "$NS" || { say "owner sign-in for the coordinator check failed" >&2; return 1; }
  reply="$(e2e_client_call '{"id": 1, "type": "create_coordinator", "name": "local-c1", "projects": []}')"
  c="$(jq -r '.coordinator.id // empty' <<<"$reply")"
  [ -n "$c" ] || { say "create_coordinator answered: $reply" >&2; kill "$E2E_PF_PID" 2>/dev/null; return 1; }
  for i in $(seq 1 48); do
    state="$(e2e_client_call "{\"id\": 2, \"type\": \"get_coordinator_runtime\", \"coordinator\": \"$c\"}" | jq -r '.runtime.state // empty')"
    [ "$state" = running ] && break
    sleep 2
  done
  d="$(e2e_client_call '{"id": 3, "type": "list_provisioned_daemons"}' | jq -r --arg c "$c" '[.rows[]? | select(.coordinator.id == $c) | .id][0] // empty')"
  inst="micold-$d"
  local role session
  role="$(k -n "$NS" get daemoninstance "$inst" -o jsonpath='{.spec.role}' 2>/dev/null)"
  session="$(e2e_client_call "{\"id\": 4, \"type\": \"get_coordinator_runtime\", \"coordinator\": \"$c\"}" | jq -r '.runtime.session // empty')"
  [ "$state" = running ] || { k -n "$NS" get daemoninstances -o yaml >&2 || true; [ -z "$d" ] || k -n "$NS" logs "pod/$(k -n "$NS" get daemoninstance "$inst" -o jsonpath='{.status.podName}')" -c daemon --tail 60 >&2 || true; }
  local removal
  removal="$(e2e_client_call "{\"id\": 5, \"type\": \"remove_coordinator\", \"coordinator\": \"$c\"}")" || removal=""
  kill "$E2E_PF_PID" 2>/dev/null || true
  # #2460 M3: removing the coordinator releases its pod.
  local released=0
  if [ -n "$d" ]; then
    for i in $(seq 1 60); do
      k -n "$NS" get daemoninstance "$inst" >/dev/null 2>&1 || { released=1; break; }
      sleep 2
    done
    [ "$released" = 1 ] || { say "coordinator local-c1's instance $inst is still there 120 s after remove_coordinator, which answered: ${removal:-nothing}" >&2; return 1; }
  fi
  [ "$state" = running ] || { say "coordinator local-c1 is '$state', not running within 240 s" >&2; return 1; }
  [ -n "$d" ] && [ "$role" = coordinator ] || { say "coordinator local-c1 has no own pod (daemon '$d', instance role '$role')" >&2; return 1; }
  [ -n "$session" ] || { say "coordinator local-c1 runs no session" >&2; return 1; }
}
row a L17 coordinator_runs || note_rc 1

# L26 (#2989): the coordinator desk in Chromium against this stack (scripts/e2e/e2e-desk-browser.mjs). The project it ticks is
# the one L16 left in the registry. The one-time link goes through the environment, so no argument list or log holds it.
desk_browser() {
  local url
  url="$(MICOLD_LOCAL_CONTEXT="$CTX" MICOLD_LOCAL_NAMESPACE="$NS" "$ROOT/scripts/local-stack/local-stack-link.sh" --url)" || return 1
  MICOLD_DESK_URL="$url" node "$ROOT/scripts/e2e/e2e-desk-browser.mjs" 240 || { k -n "$NS" get daemoninstances -o yaml >&2 || true; return 1; }
}
row a L26 phase desk-browser desk_browser || note_rc 1

# L19 (#2824): the db-dump CronJob really dumps. One Job from the CronJob completes (pg_dump refuses a server of another
# major, which is how the stack broke when the operator's default image moved to Postgres 19 under an 18.7 client), the dump
# file is there, and its header names the same major for the server it came from and for the pg_dump that wrote it. The
# CronJob's image is the Cluster's pinned image, and the running primary is that image.
db_dump_job() {
  local job=e2e-db-dump want img run f hdr from by
  want="$(k -n "$NS" get cluster.postgresql.cnpg.io micold-db -o jsonpath='{.spec.imageName}')"
  img="$(k -n "$NS" get cronjob micold-db-dump -o jsonpath='{.spec.jobTemplate.spec.template.spec.containers[0].image}')"
  [ -n "$want" ] && [ "$want" = "$img" ] || { say "the dump image '$img' is not the database image '$want'" >&2; return 1; }
  run="$(k -n "$NS" get "$(primary)" -o jsonpath='{.spec.containers[?(@.name=="postgres")].image}')"
  [ "$run" = "$want" ] || { say "the primary runs '$run', not the pinned '$want'" >&2; return 1; }
  k -n "$NS" delete job "$job" --ignore-not-found >/dev/null
  k -n "$NS" create job "$job" --from=cronjob/micold-db-dump >/dev/null || return 1
  k -n "$NS" wait "job/$job" --for=condition=complete --timeout=240s >/dev/null || {
    say "the dump Job did not complete:" >&2; k -n "$NS" logs "job/$job" --tail 20 >&2 || true; return 1; }
  f="$(ls -1t "$DATA"/dumps/app-2*.dump 2>/dev/null | grep -v -e '-host\.dump$' | sed -n 1p)"
  [ -s "$f" ] || { say "the dump Job wrote no dump under $DATA/dumps" >&2; return 1; }
  hdr="$(k -n "$NS" exec -i "$(primary)" -c postgres -- pg_restore --list <"$f" 2>&1)" || { say "pg_restore cannot read $f: $hdr" >&2; return 1; }
  from="$(sed -n 's/^; *Dumped from database version: *\([0-9]*\)\..*/\1/p' <<<"$hdr" | sed -n 1p)"
  by="$(sed -n 's/^; *Dumped by pg_dump version: *\([0-9]*\)\..*/\1/p' <<<"$hdr" | sed -n 1p)"
  [ -n "$from" ] && [ "$from" = "$by" ] || { say "the dump is from server major '$from' written by pg_dump major '$by'" >&2; return 1; }
  k -n "$NS" delete job "$job" >/dev/null || true
}
row a L19 db_dump_job || note_rc 1

# L13: on failure the pods, `describe` and every container log are collected (here: collected now and found non-empty).
logs_collected() { collect_logs && [ -s "$LOG_DIR/pods.txt" ] && [ -s "$LOG_DIR/describe.txt" ] && [ -s "$LOG_DIR/logs.txt" ]; }
row a L13 logs_collected || note_rc 1

# L07: state survives the pod deletes (the marker row in the database), and the published ports answer after them with no
# process of the stack left to restart (BUG-2925).
if [ "$PART" = a ]; then
  psql "CREATE TABLE IF NOT EXISTS local_stack_marker (v text); INSERT INTO local_stack_marker VALUES ('kept')" >/dev/null
fi
survive() {
  k -n "$NS" delete pod -l app.kubernetes.io/component=orchestrator --wait=true || return 1
  k -n "$NS" delete pod -l app.kubernetes.io/component=web --wait=true || return 1
  k -n "$NS" delete pod "$(primary | sed 's|pod/||')" --wait=true || return 1
  k -n "$NS" wait "cluster.postgresql.cnpg.io/micold-db" --for=condition=Ready --timeout=10m || return 1
  k -n "$NS" rollout status deployment/micold-orchestrator --timeout=5m || return 1
  k -n "$NS" rollout status deployment/micold-web --timeout=5m || return 1
  marker_kept || { say "the marker row did not survive" >&2; return 1; }
  published && probe "after restart"
}
row a L07 survive || note_rc 1

# L27 (#3015, FR-015): the start checked that daemon pods are restricted and said so; with the policy deleted the check warns and
# fails. The rerun of L08 puts the policy back, and says so again. Just before L08, so the rows above run with the policy (FR-017).
policy_checked() {
  [ "$first_said" = 1 ] || { say "the first start did not say that daemon pods are restricted" >&2; return 1; }
  k -n "$NS" delete networkpolicy micold-daemons >/dev/null || return 1
  local out
  out="$("$ROOT/scripts/local-stack/local-stack-policy.sh" 2>&1)" && { say "the check passed with no policy: $out" >&2; return 1; }
  grep -qF "local-stack: WARNING: daemon pods are not restricted:" <<<"$out" || { say "the check did not warn with no policy: $out" >&2; return 1; }
}
row a L27 phase policy-check policy_checked || note_rc 1

# L08: a rerun reuses the cluster, at most 70 percent of L01's time (SC-006); the data is in the layout directories.
# Before that rerun the owner edits the default daemon template (#3161), as `kubectl edit` does; the upgrade keeps it.
TEMPLATE_EDIT='{"spec":{"maxInstances":7,"roles":{"coordinator":{"memory":{"requests":"7Gi"}},"worker":{"cpu":{"requests":"900m","limits":"900m"},"memory":{"requests":"1Gi"}}}}}'
template_values() {
  k -n "$NS" get daemontemplate default \
    -o jsonpath='{.spec.maxInstances} {.spec.roles.coordinator.memory.requests} {.spec.roles.worker.cpu.requests} {.spec.roles.worker.cpu.limits} {.spec.roles.worker.memory.requests}'
}
reuse() {
  k -n "$NS" patch daemontemplate default --field-manager=kubectl-edit --type merge -p "$TEMPLATE_EDIT" >/dev/null || return 1
  up || return 1
  grep -q "reusing cluster $CLUSTER" "$LOG" || { say "the rerun did not reuse the cluster" >&2; return 1; }
  [ "$(template_values)" = "7 7Gi 900m 900m 1Gi" ] || { say "the upgrade did not keep the edited daemon template: $(template_values)" >&2; return 1; }
  [ $((up_s * 100)) -le $((fresh_s * 70)) ] || { say "SC-006: reuse up $up_s s, more than 70 percent of the fresh $fresh_s s" >&2; return 1; }
  say "SC-006: reuse up $up_s s, fresh up $fresh_s s"
  restricted_said || return 1
  probe reuse && marker_kept || return 1
  local sub
  for sub in orchestrator-pvc; do
    [ -n "$(ls -A "$DATA/$sub" 2>/dev/null)" ] || { say "nothing was written to $DATA/$sub" >&2; return 1; }
  done
}
row a L08 reuse || note_rc 1
stop_stack

# L09: a stopped node (a host reboot).
stopped_node() {
  "$CONTAINER_RT" stop "$CLUSTER-control-plane" >/dev/null || return 1
  up || return 1
  # A second upgrade, now that Helm holds the edited fields too (#3161).
  [ "$(template_values)" = "7 7Gi 900m 900m 1Gi" ] || { say "a later upgrade did not keep the edited daemon template: $(template_values)" >&2; return 1; }
  grep -q "is stopped; starting it" "$LOG" || { say "the rerun did not start the stopped node" >&2; return 1; }
  probe restarted && marker_kept
}
row a L09 stopped_node || note_rc 1
stop_stack

# L10: `down` dumps the database and deletes the cluster; a new cluster over the kept data brings the database back (the marker row).
# b_baseline (part b only): a new cluster up with the marker row, the stack stopped.
b_baseline() {
  up || return 1
  psql "CREATE TABLE IF NOT EXISTS local_stack_marker (v text); INSERT INTO local_stack_marker VALUES ('kept')" >/dev/null || return 1
  stop_stack
}
if [ "$PART" = b ]; then
  b_baseline || { cat "$LOG"; compare_registry "local-$PART" || true; exit 1; }
fi
# L25 (#2913): a stack started before the helmfile has the CloudNativePG operator from its plain manifest, which Helm does not
# own. `up` hands it to the chart: the same database (object and rows), one operator, no refusal.
# before_helmfile: this cluster as such a stack left it. The chart keeps its CRDs, so the database stays while the operator is swapped.
before_helmfile() {
  helm uninstall cloudnative-pg -n cnpg-system --kube-context "$CTX" --wait >/dev/null || return 1
  local crds
  crds="$(k get crd -o name | grep '\.postgresql\.cnpg\.io$')" || return 1
  # shellcheck disable=SC2086 # one name per word
  k annotate $crds meta.helm.sh/release-name- meta.helm.sh/release-namespace- helm.sh/resource-policy- >/dev/null &&
    k label $crds app.kubernetes.io/managed-by- >/dev/null || return 1
  k apply --server-side --force-conflicts -f "$(manifest cloudnative-pg-manifest)" >/dev/null || return 1
  k -n cnpg-system wait deployment/cnpg-controller-manager --for=condition=Available --timeout=300s
}
operator_adopted() {
  local before after operators
  before_helmfile || { say "could not put the operator back as it was before the helmfile" >&2; return 1; }
  before="$(k -n "$NS" get cluster.postgresql.cnpg.io micold-db -o jsonpath='{.metadata.uid}')"
  up || return 1
  grep -q "the chart takes it over" "$LOG" || { say "the operator of the plain manifest was not recognised" >&2; return 1; }
  helm status cloudnative-pg -n cnpg-system --kube-context "$CTX" >/dev/null || { say "the operator is not a Helm release" >&2; return 1; }
  operators="$(k -n cnpg-system get deployments -o name)"
  [ "$(wc -l <<<"$operators")" = 1 ] || { say "more than one operator:" $operators >&2; return 1; }
  after="$(k -n "$NS" get cluster.postgresql.cnpg.io micold-db -o jsonpath='{.metadata.uid}')"
  [ -n "$before" ] && [ "$before" = "$after" ] || { say "the database was made anew: $before became ${after:-none}" >&2; return 1; }
  probe adopted && marker_kept || { say "the marker row did not survive the new operator" >&2; return 1; }
}
row b L25 operator_adopted || note_rc 1
stop_stack

# L30 (#3304): a stack from before #3297 has the daemon link Service as a node port. The release is put back to that through the
# helmfile, so Helm owns the field as it did there; the rerun makes it cluster-internal at the same address, and the daemon links again.
link_service() {
  k -n "$NS" get service micold-orchestrator-link -o jsonpath='{.spec.type} {.spec.clusterIP} {.spec.ports[0].nodePort}'
}
# daemon_online: waits up to 120 s for the daemon PROV_NAME to be online in the client API.
daemon_online() {
  local i status=""
  e2e_owner_signin "$NS" || { say "owner sign-in for the daemon's status failed" >&2; return 1; }
  for i in $(seq 1 60); do
    status="$(e2e_client_call '{"id": 1, "type": "list_daemons"}' | jq -r --arg n "$PROV_NAME" '[.rows[]? | select(.name == $n) | .status][0] // empty')"
    [ "$status" = online ] && break
    sleep 2
  done
  kill "$E2E_PF_PID" 2>/dev/null || true
  [ "$status" = online ] || { say "the daemon $PROV_NAME is '${status:-not listed}', not online within 120 s" >&2; return 1; }
}
link_upgraded() {
  user_daemon || return 1
  kill "$E2E_PF_PID" 2>/dev/null || true
  daemon_online || return 1
  helmfile_sync local "$CTX" "$NS" -l tier=app --state-values-set wait=false --state-values-set fakes=true \
    --set link.service.type=NodePort >/dev/null || return 1
  local before after type ip node_port
  before="$(link_service)"
  read -r type ip node_port <<<"$before"
  [ "$type" = NodePort ] && [ -n "$node_port" ] || { say "could not make the link Service a node port: $before" >&2; return 1; }
  up || return 1
  grep -q "reusing cluster $CLUSTER" "$LOG" || { say "the rerun did not reuse the cluster" >&2; return 1; }
  after="$(link_service)"
  [ "${after% }" = "ClusterIP $ip" ] || { say "the link Service is '$after' after the rerun, not ClusterIP at $ip with no node port" >&2; return 1; }
  daemon_online && probe upgraded && marker_kept
}
row b L30 link_upgraded || note_rc 1
stop_stack

recreate() {
  "$ROOT/scripts/local-stack/local-stack.sh" down || return 1
  cluster_gone || { say "down left the cluster" >&2; return 1; }
  ls "$DATA"/dumps/app-*.dump >/dev/null 2>&1 || { say "down wrote no dump under $DATA/dumps" >&2; return 1; }
  up || return 1
  grep -q "reusing cluster" "$LOG" && { say "the rerun reused a deleted cluster" >&2; return 1; }
  probe recreated && marker_kept || { say "the database did not come back from the dump" >&2; return 1; }
}
row b L10 recreate || note_rc 1

# L15: the secret scan of P4 against the local release: what the layout's secrets/ files hold appears in no `helm get values`,
# pod spec or container log (Secrets hold it, and only Secrets).
local_secret_scan() {
  local values specs logs f line corpus found=0
  values="$(helm get values micold -n "$NS" --kube-context "$CTX" --all 2>&1)"
  specs="$(k -n "$NS" get pods -o json 2>&1)"
  logs="$(k -n "$NS" logs --all-containers -l app.kubernetes.io/instance=micold --tail=-1 2>&1 || true)"
  for f in "$DATA"/secrets/*; do
    [ -f "$f" ] || continue
    case "$f" in *.crt|*.pub) continue ;; esac
    line="$(grep -v -e '^-----' -e '^$' "$f" | sed -n 1p | tr -d '[:space:]')"
    [ "${#line}" -ge 16 ] || continue
    for corpus in values specs logs; do
      if grep -qF -- "$line" <<<"${!corpus}"; then say "secret scan: $(basename "$f") found in $corpus" >&2; found=1; fi
    done
  done
  [ "$found" -eq 0 ]
}
row b L15 local_secret_scan || note_rc 1
stop_stack

# B3: seeded breakage (#2838 removed B1 and B2: they broke a fixed daemon's volume and the CA under fixed daemons).
# B3: a cluster created without the data mount: up must refuse naming local-stack-down.
b3() {
  "$ROOT/scripts/local-stack/local-stack.sh" down || return 1
  kind create cluster --name "$CLUSTER" --wait 120s >/dev/null || return 1
  up
  local r=$?
  if [ "$r" -eq 0 ]; then say "B3: up accepted a cluster without the data mount" >&2; return 1; fi
  grep -q "local-stack-down" "$LOG"
}
row a B3 b3 || note_rc 1
stop_stack

# L11: down keeps the data directory; reset (no sudo) removes it; reset with nothing there exits 0.
down_reset() {
  cluster_there && { "$ROOT/scripts/local-stack/local-stack.sh" down || return 1; }
  [ -d "$DATA/dumps" ] || { say "down removed the data directory" >&2; return 1; }
  "$ROOT/scripts/local-stack/local-stack.sh" reset || return 1
  [ ! -e "$DATA" ] || { say "reset left $DATA" >&2; return 1; }
  "$ROOT/scripts/local-stack/local-stack.sh" reset
}
row a L11 down_reset || note_rc 1

# L18: the stack has no fixed daemons: no daemon pod or StatefulSet, no sign-in line, the web client answers, a coordinator gets its own
# pod and runs a session (the listener), and TERM of an ephemeral stack deletes the cluster (the part of the old L12 that is left).
no_static_daemons() {
  # From no cluster and no data: what part b's rows above left is not what a new ephemeral stack starts from.
  "$ROOT/scripts/local-stack/local-stack.sh" reset || return 1
  up MICOLD_LOCAL_EPHEMERAL=1 || return 1
  [ "$(k -n "$NS" get pods -l app.kubernetes.io/component=daemon -o name | wc -l)" = 0 ] || { say "the stack runs fixed daemon pods" >&2; return 1; }
  ! k -n "$NS" get statefulset micold-daemon >/dev/null 2>&1 || { say "the default stack has a daemon StatefulSet" >&2; return 1; }
  ! grep -q "local-stack: sign in.*micold-daemon-" "$LOG" || { say "the default stack prints a daemon sign-in line" >&2; return 1; }
  [ "$(k -n "$NS" get deployment micold-listener -o jsonpath='{.status.readyReplicas}')" = 1 ] || { say "no listener" >&2; return 1; }
  curl -fsS --retry 10 --retry-delay 2 --retry-all-errors -o /dev/null "http://127.0.0.1:${MICOLD_LOCAL_WEB_PORT:-8731}/" || { say "the web client does not answer" >&2; return 1; }
  rest_user_daemon && coordinator_runs || return 1
  stop_stack
  cluster_gone || { say "TERM with MICOLD_LOCAL_EPHEMERAL=1 left the cluster" >&2; return 1; }
}
row b L18 no_static_daemons || note_rc 1

# Parts c and d (BUG-2829, #2829): what a coordinator's pod holds is kept over everything the owner may do to the stack, although each
# step leaves the pod unlinked for longer than relinkSeconds (30 here; on the stack onUnlinked is `keep`).
# Not shown here: a worker that goes on after the restart. A session comes back only from a conversation, which only a signed-in CLI
# makes, and CI has no account: this worker never ran a turn, so its restored session is `stopped` and the exit watch rightly ends its
# unit (the rule of crates/micold-e2e/tests/coordinator/lost.rs). What is asserted is what a resume needs: the login, the conversation
# and the worker's session record on the volume, and the same daemon. The resume itself is covered by in-process tests alone:
# ws_stateless_restart::a_daemon_that_lists_only_a_state_area_gets_its_placed_projects_and_sessions_back and
# ws_coordinator_runtime::starting_an_interrupted_workers_session_resumes_it (#2823).
co_id="" co_users="" co_daemon="" co_claim="" co_worker="" co_talk=""
CO_WORKER_DIR=/var/lib/micold-daemon/e2e-worker
CO_TALK_DIR=/var/lib/micold-daemon/e2e-talk
# The daemon's `<data_dir>/sessions` (session_records.rs; data_dir: provisioning/pod.rs).
CO_RECORDS=/var/lib/micold-daemon/daemon/sessions
CO_HOME=/var/lib/micold-daemon/home
CO_TALK=00000000-0000-4000-8000-0000002829c1
CO_TALK_FILE="$CO_HOME/.claude/projects/$(sed 's/[^A-Za-z0-9]/-/g' <<<"$CO_TALK_DIR")/$CO_TALK.jsonl"
up_c() { up MICOLD_LOCAL_FAKES= MICOLD_LOCAL_RELINK_SECS=30; }
co_runtime() { e2e_client_call "{\"id\": 1, \"type\": \"get_coordinator_runtime\", \"coordinator\": \"$co_id\"}" | jq -r ".runtime.$1 // empty"; }
co_daemon_now() { e2e_client_call '{"id": 2, "type": "list_provisioned_daemons"}' | jq -r --arg c "$co_id" '[.rows[]? | select(.coordinator.id == $c) | .id] | join(" ")'; }
# co_exec <shell>: in the daemon container of the coordinator's live pod.
co_exec() {
  local pod
  pod="$(k -n "$NS" get pods -l "micold.dev/daemon=$co_daemon" -o json | jq -r '[.items[] | select(.metadata.deletionTimestamp == null) | .metadata.name][0] // empty')"
  [ -n "$pod" ] && k -n "$NS" exec "$pod" -c daemon -- sh -c "$1"
}
co_daemon_status() { e2e_client_call '{"id": 9, "type": "list_daemons"}' | jq -r --arg d "$co_daemon" '.rows[]? | select(.id == $d) | .status'; }
co_claim_uid() { k -n "$NS" get pvc "$co_claim" -o jsonpath='{.metadata.uid}'; }
co_diagnose() {
  say "runtime: $(e2e_client_call "{\"id\": 3, \"type\": \"get_coordinator_runtime\", \"coordinator\": \"$co_id\"}" | jq -c .runtime)" >&2
  k -n "$NS" get pods,pvc,pv,daemoninstances -o wide >&2 || true
  k -n "$NS" logs deployment/micold-orchestrator --tail=80 >&2 || true
  k -n "$NS" logs -l "micold.dev/daemon=$co_daemon" -c daemon --tail=60 >&2 || true
}
# co_baseline: a coordinator `running` in its own pod, whose claim is in the data directory, and on it a signed-in Claude Code (its
# login file), a recorded conversation (as the CLI writes one; the pod's own CLI is signed out) and a worker's session.
co_baseline() {
  local i snap project location
  up_c && rest_user_daemon && e2e_owner_signin "$NS" || return 1
  co_users="$PROV_ID"
  co_id="$(e2e_client_call '{"id": 1, "type": "create_coordinator", "name": "kept", "projects": []}' | jq -r '.coordinator.id // empty')"
  [ -n "$co_id" ] || { say "create_coordinator gave no coordinator" >&2; return 1; }
  for i in $(seq 1 48); do [ "$(co_runtime state)" = running ] && break; sleep 2; done
  co_daemon="$(co_daemon_now)"
  [ "$(co_runtime state)" = running ] && [ -n "$co_daemon" ] || { say "the coordinator is '$(co_runtime state)' on '$co_daemon', not running" >&2; co_diagnose; return 1; }
  co_claim="$(k -n "$NS" get pvc -l "micold.dev/daemon=$co_daemon" -o jsonpath='{.items[0].metadata.name}')"
  [ -d "$DATA/instance-pvc/$co_claim/volume/home" ] || { say "the claim '$co_claim' is not in $DATA/instance-pvc: $(ls -R "$DATA/instance-pvc" 2>&1 | head -20)" >&2; co_diagnose; return 1; }
  co_exec "set -e
    for r in $CO_WORKER_DIR $CO_TALK_DIR; do git init -q \$r; git -C \$r -c user.name=e2e -c user.email=e2e@example.invalid commit -q --allow-empty -m init; done
    mkdir -p ${CO_TALK_FILE%/*}
    echo '{\"sentinel\":true}' >$CO_HOME/.claude/.credentials.json
    printf '%s\\n' '{\"type\":\"ai-title\",\"aiTitle\":\"Kept\"}' '{\"type\":\"user\",\"message\":{\"role\":\"user\",\"content\":\"a question to keep\"}}' \\
      '{\"type\":\"assistant\",\"message\":{\"role\":\"assistant\",\"content\":[{\"type\":\"text\",\"text\":\"an answer to keep\"}]}}' >$CO_TALK_FILE" || { say "could not write the state to keep" >&2; return 1; }
  for i in "$CO_WORKER_DIR" "$CO_TALK_DIR"; do e2e_client_call "{\"id\": 4, \"type\": \"add_project\", \"daemon\": \"$co_daemon\", \"path\": \"$i\"}" >/dev/null || return 1; done
  snap="$(e2e_client_call '{"id": 5, "type": "subscribe"}')"
  project="$(jq -r '[.snapshot.projects[] | select(tostring | contains("e2e-worker"))][0].id // empty' <<<"$snap")"
  co_talk="$(jq -r '[.snapshot.projects[] | select(tostring | contains("e2e-talk"))][0].id // empty' <<<"$snap")"
  location="$(jq -r --arg p "$project" '[.snapshot.locations[] | select(.project_id == $p and .is_default)][0].id // empty' <<<"$snap")"
  co_worker="$(e2e_client_call "{\"id\": 6, \"type\": \"create_session\", \"daemon\": \"$co_daemon\", \"project\": \"$project\", \"location\": \"$location\", \"kind\": {\"provider\": \"claude_code\"}, \"structured\": true}" | jq -r '.session // empty')"
  [ -n "$co_worker" ] || { say "no worker session on $co_daemon" >&2; co_diagnose; return 1; }
  state_kept baseline
}
# kept_miss: MISS names the first thing that is not as the baseline left it; it is empty when all of it is. Call it in the main shell,
# never in $(...): it signs in, and the token and the port-forward's pid must reach the next call, which ends that forward.
kept_miss() {
  local rows texts
  MISS=""
  e2e_owner_signin "$NS" >/dev/null 2>&1 || { MISS="the owner cannot sign in"; return; }
  [ "$(co_runtime state)" = running ] || { MISS="the coordinator is '$(co_runtime state)'"; return; }
  [ "$(co_daemon_now)" = "$co_daemon" ] || { MISS="the coordinator's daemon is '$(co_daemon_now)', not $co_daemon"; return; }
  # The state above is a row: right after a restart it is the one stored before it. A daemon that is back cannot be lost as unlinked.
  [ "$(co_daemon_status)" = online ] || { MISS="the coordinator's daemon is '$(co_daemon_status)', not online"; return; }
  # Beside the one of the user's daemon (#3074), which is stopped.
  [ "$(k -n "$NS" get daemoninstances -o name | grep -cv "/micold-$co_users\$")" = 1 ] || { MISS="not one DaemonInstance"; return; }
  [ "$(co_exec "cat $CO_HOME/.claude/.credentials.json" 2>/dev/null)" = '{"sentinel":true}' ] || { MISS="the Claude login file is not the one written"; return; }
  co_exec "cat $CO_RECORDS/$co_worker.json" 2>/dev/null | jq -e --arg s "$co_worker" --arg p "$CO_WORKER_DIR" '.session.id == $s and .project == $p' >/dev/null \
    || { MISS="the worker's session record $co_worker is not on the volume"; return; }
  grep -q 'an answer to keep' <<<"$(co_exec "cat $CO_TALK_FILE" 2>/dev/null)" || { MISS="the conversation is not on the volume"; return; }
  rows="$(e2e_client_call '{"id": 7, "type": "list_sessions"}' | jq -r --arg s "$CO_TALK" '[.rows[]? | select(.id | endswith($s)) | .id][0] // empty')"
  [ -n "$rows" ] || { MISS="the recorded conversation is not listed"; return; }
  texts="$(e2e_client_call "{\"id\": 8, \"type\": \"open_transcript\", \"daemon\": \"$co_daemon\", \"project\": \"$co_talk\", \"session\": \"$rows\"}" | jq -r '[.entries[]?.text // empty] | join(" ")')"
  grep -q 'an answer to keep' <<<"$texts" || MISS="the conversation reads '$texts'"
}
# state_kept <step>: everything is back within three minutes, on two looks in a row: a look is several client calls of 3 s, so the
# second is some looks of the pod watch (2 s) after the first, and a replacement begun meanwhile shows.
state_kept() {
  local t=$SECONDS clean=0
  while :; do
    kept_miss
    if [ -z "$MISS" ]; then clean=$((clean + 1)); else clean=0; fi
    [ "$clean" -lt 2 ] || break
    [ -z "$MISS" ] || [ $((SECONDS - t)) -lt 180 ] || { say "$1: $MISS" >&2; co_diagnose; return 1; }
    [ -z "$MISS" ] || sleep 1
  done
  phase_note "kept $1" "$((SECONDS - t))"
  # Under `keep` a session ended by a restart is no failed attempt (three would retire the instance and its volume).
  say "kept $1: failed attempts counted: $(co_runtime attempts)"
}
# L20: `mise run local-stack` again on the running cluster.
c_rerun() {
  local uid
  uid="$(co_claim_uid)"
  stop_stack
  up_c && grep -q "reusing cluster $CLUSTER" "$LOG" && state_kept rerun && [ "$(co_claim_uid)" = "$uid" ]
}
# L21: the pod stopped, with the listener so that it stays stopped, for three times relinkSeconds while the orchestrator runs.
c_unlinked() {
  local uid i
  uid="$(co_claim_uid)"
  # The token lives 15 minutes and may be the baseline's.
  e2e_owner_signin "$NS" || return 1
  k -n "$NS" scale deployment/micold-listener --replicas=0 >/dev/null && e2e_wait_gone "$NS" pod app.kubernetes.io/component=listener || return 1
  k -n "$NS" scale "deployment/micold-$co_daemon" --replicas=0 >/dev/null && e2e_wait_gone "$NS" pod "micold.dev/daemon=$co_daemon" || return 1
  for i in $(seq 1 30); do
    [ "$(co_daemon_status)" = offline ] && break
    sleep 2
  done
  [ "$i" -lt 30 ] || { say "the stopped pod's daemon is not offline" >&2; return 1; }
  sleep 90
  [ "$(co_daemon_now)" = "$co_daemon" ] || { say "the unlinked coordinator is on '$(co_daemon_now)'" >&2; co_diagnose; return 1; }
  k -n "$NS" scale deployment/micold-listener --replicas=1 >/dev/null || return 1
  state_kept unlinked && [ "$(co_claim_uid)" = "$uid" ]
}
# L29 (#3156): the user's daemon as an upgrade found it: recorded as running an unsupported version, its instance made again on a
# volume without its certificate. The orchestrator that starts over that volume makes another and stops the broken one, keeping its
# claim. The coordinator is removed first: the runner holds one pod of the template's size, and its daemon takes no stop of its own.
c_lost_mismatched() {
  local old="$co_users" claim i rows reply new=""
  e2e_owner_signin "$NS" || return 1
  reply="$(e2e_client_call "{\"id\": 1, \"type\": \"remove_coordinator\", \"coordinator\": \"$co_id\"}")"
  jq -e '.runtime.state == "removed"' >/dev/null <<<"$reply" || { say "remove_coordinator answered: $reply" >&2; return 1; }
  e2e_wait_gone "$NS" pod "micold.dev/daemon=$co_daemon" || { say "the removed coordinator's daemon still has a pod" >&2; co_diagnose; return 1; }
  reply="$(e2e_client_call "{\"id\": 1, \"type\": \"start_provisioned_daemon\", \"daemon\": \"$old\"}")"
  [ "$(jq -r .type <<<"$reply")" = ok ] || { say "the start of the user's daemon answered: $reply" >&2; return 1; }
  co_daemon="$old"
  for i in $(seq 1 60); do [ "$(co_daemon_status)" = online ] && break; sleep 2; done
  [ "$(co_daemon_status)" = online ] || { say "the user's daemon $old did not come back" >&2; co_diagnose; return 1; }
  co_exec "rm -r $CO_ENROLLMENT/*" || { say "could not empty the enrollment of $old" >&2; return 1; }
  k -n "$NS" scale deployment/micold-orchestrator --replicas=0 >/dev/null && e2e_wait_gone "$NS" pod app.kubernetes.io/component=orchestrator || return 1
  grep -qx 'UPDATE 1' <<<"$(psql "UPDATE provisioned_daemons SET state = '{\"state\":\"version_mismatch\",\"daemon_version\":\"0.0.0\",\"supported\":[]}' WHERE id = '$old'")" || return 1
  k -n "$NS" delete daemoninstance "micold-$old" --timeout=120s >/dev/null || return 1
  k -n "$NS" scale deployment/micold-orchestrator --replicas=1 >/dev/null && k -n "$NS" rollout status deployment/micold-orchestrator --timeout=180s >/dev/null || return 1
  e2e_owner_signin "$NS" || return 1
  for i in $(seq 1 60); do
    rows="$(e2e_client_call '{"id": 2, "type": "list_provisioned_daemons"}' | jq -c '[.rows[]? | select(.coordinator == null and .role == null)]')"
    new="$(jq -r --arg o "$old" '[.[] | select(.id != $o and .state == "running") | .id][0] // empty' <<<"${rows:-[]}")"
    [ -z "$new" ] || break
    sleep 2
  done
  [ -n "$new" ] || { say "no new user's daemon runs: ${rows:-none}" >&2; co_diagnose; return 1; }
  jq -e --arg o "$old" 'any(.[]; .id == $o and .state == "failed")' <<<"$rows" >/dev/null || { say "the broken daemon is not failed: $rows" >&2; return 1; }
  e2e_wait_gone "$NS" pod "micold.dev/daemon=$old" || { say "the broken daemon still has a pod" >&2; co_diagnose; return 1; }
  claim="$(k -n "$NS" get pvc -l "micold.dev/daemon=$old" -o name)"
  [ -n "$claim" ] || { say "the broken daemon's claim is gone" >&2; co_diagnose; return 1; }
}
# L22: the node stopped (a host reboot), then `up`.
c_node() {
  local uid
  uid="$(co_claim_uid)"
  stop_stack
  "$CONTAINER_RT" stop "$CLUSTER-control-plane" >/dev/null || return 1
  up_c && grep -q "is stopped; starting it" "$LOG" && state_kept node && [ "$(co_claim_uid)" = "$uid" ]
}
# L28 (#3064): the stack off for longer than the daemon's certificate lasts, then `up`. A day cannot be waited for, so the certificate
# is exchanged for one of the same key, names and serial that the stack's CA signed for the day before yesterday, and the orchestrator's row
# says so too. The daemon must come back by itself on the same volume, and the audit trail must say how.
CO_ENROLLMENT=/var/lib/micold-daemon/enrollment
co_expire() {
  local dir names rc=1
  dir="$(mktemp -d)"
  if co_exec "cat $CO_ENROLLMENT/daemon.crt" >"$dir/old.crt" && (umask 077 && co_exec "cat $CO_ENROLLMENT/daemon.key" >"$dir/daemon.key") \
    && names="$(openssl x509 -in "$dir/old.crt" -noout -ext subjectAltName | tail -n +2 | tr -d ' ')" && [ -n "$names" ]; then
    printf '%s\n' '[ca]' 'default_ca = d' '[d]' "database = $dir/index" "new_certs_dir = $dir" "serial = $dir/serial" 'default_md = sha256' 'policy = p' \
      'x509_extensions = x' '[p]' 'commonName = supplied' '[x]' 'basicConstraints = critical,CA:FALSE' 'keyUsage = critical,digitalSignature' \
      'extendedKeyUsage = clientAuth' 'authorityKeyIdentifier = keyid' "subjectAltName = $names" >"$dir/ca.cnf"
    : >"$dir/index"
    # Its own serial: another would be one the orchestrator never gave this daemon.
    openssl x509 -in "$dir/old.crt" -noout -serial | cut -d= -f2 >"$dir/serial"
    openssl req -new -key "$dir/daemon.key" -subj "/CN=$co_daemon" -out "$dir/daemon.csr" \
      && openssl ca -batch -notext -config "$dir/ca.cnf" -cert "$DATA/secrets/ca.crt" -keyfile "$DATA/secrets/ca.key" -in "$dir/daemon.csr" \
        -startdate "$(date -u -d '-3 days' +%Y%m%d%H%M%SZ)" -enddate "$(date -u -d '-2 days' +%Y%m%d%H%M%SZ)" -out "$dir/daemon.crt" 2>"$dir/log" \
      && co_exec "echo $(base64 -w0 <"$dir/daemon.crt") | base64 -d >$CO_ENROLLMENT/daemon.crt" \
      && grep -qx 'UPDATE 1' <<<"$(psql "UPDATE enrolled_daemons SET current_expires_at = $(date -u -d '-2 days' +%s) WHERE daemon_id = '$co_daemon'")" && rc=0
    [ "$rc" = 0 ] || { say "could not expire the certificate of $co_daemon" >&2; cat "$dir/log" >&2; }
  fi
  rm -rf "$dir"
  return "$rc"
}
co_returns() { psql "SELECT count(*) FROM audit_log WHERE action = 'daemon.reenrolled' AND target = '$co_daemon'"; }
c_expired() {
  local uid
  uid="$(co_claim_uid)"
  stop_stack
  co_expire && [ "$(co_returns)" = 0 ] || return 1
  "$CONTAINER_RT" stop "$CLUSTER-control-plane" >/dev/null || return 1
  up_c && state_kept expired && [ "$(co_claim_uid)" = "$uid" ] || return 1
  [ "$(co_returns)" = 1 ] || { say "the audit trail has $(co_returns) returns of $co_daemon, not 1" >&2; co_diagnose; return 1; }
}
# L23: local-stack-down, then local-stack: another cluster, the same coordinator, daemon and volume.
c_recreate() {
  stop_stack
  "$ROOT/scripts/local-stack/local-stack.sh" down || return 1
  cluster_gone || { say "down left the cluster" >&2; return 1; }
  up_c && ! grep -q "reusing cluster" "$LOG" && state_kept recreated
}
# L24: a claim made as an older stack made them (kind's own class, inside the node) is in the data directory after `down`.
c_older_claim() {
  local made=0
  stop_stack
  k -n "$NS" apply -f - >/dev/null <<YAML || return 1
apiVersion: v1
kind: PersistentVolumeClaim
metadata: {name: e2e-older-data, labels: {micold.dev/instance: e2e-older}}
spec: {accessModes: [ReadWriteOnce], storageClassName: standard, resources: {requests: {storage: 10Mi}}}
---
apiVersion: v1
kind: Pod
metadata: {name: e2e-older, labels: {micold.dev/instance: e2e-older}}
spec:
  terminationGracePeriodSeconds: 1
  containers:
    - {name: w, image: "micold-daemon:local", imagePullPolicy: Never, command: [sh, -c, "echo kept >/v/marker; exec sleep 3600"], volumeMounts: [{name: v, mountPath: /v}]}
  volumes: [{name: v, persistentVolumeClaim: {claimName: e2e-older-data}}]
YAML
  for _ in $(seq 1 60); do
    [ "$(k -n "$NS" exec e2e-older -- cat /v/marker 2>/dev/null)" = kept ] && { made=1; break; }
    sleep 2
  done
  [ "$made" = 1 ] || { say "the older claim's pod did not write" >&2; k -n "$NS" describe pod e2e-older >&2 || true; return 1; }
  "$ROOT/scripts/local-stack/local-stack.sh" down || return 1
  [ "$(cat "$DATA/instance-pvc/e2e-older-data/volume/marker" 2>&1)" = kept ] || { say "down did not keep the older claim: $(ls -lR "$DATA/instance-pvc/e2e-older-data" 2>&1 | head)" >&2; return 1; }
  [ -d "$DATA/instance-pvc/$co_claim/volume/home" ] || { say "down lost the coordinator's volume" >&2; return 1; }
}
# #3154: every look of these parts signs in; the sign-in's fixed wait would be most of their time. Their rows retry on their own.
case "$PART" in c | d) E2E_SIGNIN_NOW=1 ;; esac
case "$PART" in c | d) phase coordinator co_baseline || { cat "$LOG"; compare_registry "local-$PART" || true; exit 1; } ;; esac
row c L20 phase L20 c_rerun || note_rc 1
row c L21 phase L21 c_unlinked || note_rc 1
row c L29 phase L29 c_lost_mismatched || note_rc 1
row d L22 phase L22 c_node || note_rc 1
row d L28 phase L28 c_expired || note_rc 1
row d L23 phase L23 c_recreate || note_rc 1
row d L24 phase L24 c_older_claim || note_rc 1
case "$PART" in c | d) stop_stack; kill "${E2E_PF_PID:-}" 2>/dev/null || true ;; esac

# L14: each phase printed its duration: the `phase <name> <n>s` lines above, at least eight, among them the ones the budget is read from.
phases_timed() {
  local n name
  n="$(grep -cE '^e2e-kind-local: phase [a-z0-9 -]+ [0-9]+s$' "$PHASES")"
  [ "$n" -ge 8 ] || { say "only $n phase lines with a duration" >&2; return 1; }
  for name in warm-cache up "probe first" session-probe; do
    grep -qE "^e2e-kind-local: phase $name [0-9]+s$" "$PHASES" || { say "no duration line for phase $name" >&2; return 1; }
  done
}
row a L14 phases_timed || note_rc 1

compare_registry "local-$PART" || note_rc 1
say "phase seconds (SC-008: the shard under 25 min):"; sed 's/^e2e-kind-local: /  /' "$PHASES"
say "ok in $((SECONDS - started)) s"
exit "$rc"
