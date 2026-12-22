#!/usr/bin/env bash
# Shards `local-a` and `local-b` of CI's `kube-prod-e2e` (#2657 M1, FR-014..FR-017, contracts/e2e-inventory.md): the kind-mode local stack
# (scripts/local-stack.sh) on the production chart, the database as CloudNativePG and daemons only as provisioned pods (#2838: no fixed daemons).
# Ported from scripts/local-stack-kind-live.sh. Rows (scripts/e2e-inventory.txt): S1..S4 the script suites, L01..L19 the live
# run, B3 seeded breakage that must make the state assertion fail. Each prints `check: <ID> ok|skip|FAILED`; the end
# compares them with the registry rows of the part that ran. The run is split in two parts, one CI shard each, so that each
# stays within SC-008's 25 minutes:
#   part a (shard local-a): S1..S4, then on one cluster
#   1. up on a new cluster (L01, SC-004 within 300 s), probe (L02), the provisioner and a coordinator (L16, L17), the db dump (L19),
#      the log collection (L13)
#   2. a marker row, the orchestrator pod and the stack stopped, the database pod deleted (L07)
#   3. a rerun reuses the cluster (L08), a stopped node (L09)
#   4. a cluster without the data mount (B3), down and reset (L11), the default ephemeral stack with a coordinator (L18), the
#      phase durations (L14)
#   part b (shard local-b): its own new cluster with a marker row, then `down` and a new cluster over the kept data (L10) and the
#      secret scan (L15).
# MICOLD_E2E_PART=a|b runs one part (what CI does); unset runs a, then b, each as its own process on a new cluster.
# Needs docker or podman, kind, kubectl, helm, cargo, node and openssl; Linux amd64 only.
#   MICOLD_E2E_KEEP=1  keep the cluster afterwards   MICOLD_E2E_LOG_DIR  failure logs (target/e2e-logs/micold-local)
# Prints each phase's duration (`phase <name> <n>s`, L14) and a table of them at the end.

set -uo pipefail
ROOT="$(cd "$(dirname "$0")/.." && pwd)"
PART="${MICOLD_E2E_PART:-all}"
case "$PART" in
  a | b) ;;
  all) rc=0; for PART in a b; do MICOLD_E2E_PART="$PART" "$0" || rc=1; done; exit "$rc" ;;
  *) echo "e2e-kind-local: MICOLD_E2E_PART must be a, b or unset, not '$PART'" >&2; exit 2 ;;
esac
SCRIPT_NAME=e2e-kind-local
CLUSTER=micold-local
NS=micold
CTX="kind-$CLUSTER"
LOG_DIR="${MICOLD_E2E_LOG_DIR:-$ROOT/target/e2e-logs/$CLUSTER}"
# shellcheck source=e2e-kind-common.sh
. "$ROOT/scripts/e2e-kind-common.sh"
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

# up [env...]: the stack in its own session until the summary line; sets up_s. Stdin is /dev/null: no manual step.
up() {
  : >"$LOG"
  env "$@" setsid "$ROOT/scripts/local-stack.sh" >"$LOG" 2>&1 </dev/null &
  stack=$!
  local t=$SECONDS cap=900
  # A rerun on a kept cluster has less to do than a new cluster: 600 s there, 900 s on a new one.
  ! kind get clusters 2>/dev/null | grep -qx "$CLUSTER" || cap=600
  until grep -q "local-stack: orchestrator ws://" "$LOG"; do
    kill -0 "$stack" 2>/dev/null || { cat "$LOG"; say "the stack exited"; return 1; }
    [ $((SECONDS - t)) -lt "$cap" ] || { cat "$LOG"; say "the stack did not reach its summary in $cap s" >&2; stop_stack; return 1; }
    sleep 2
  done
  up_s=$((SECONDS - t))
  phase_note up "$up_s"
}
# stop_stack: TERM the stack if it still runs; a stack that already exited is fine.
stop_stack() {
  [ -z "$stack" ] || { kill -TERM "-$stack" 2>/dev/null || kill -TERM "$stack" 2>/dev/null || true; wait "$stack" 2>/dev/null || true; }
}
trap 'exit_rc=$?; stop_stack; rm -f "$LOG" "$PHASES"; [ "$exit_rc" -eq 0 ] || exit_rc=1; finish_run "$exit_rc"' EXIT
PHASES="$(mktemp)"
# phase_note <name> <seconds>: the line `e2e-kind-local: phase <name> <n>s`, printed and kept in $PHASES (L14 and the summary read it).
phase_note() { say "phase $1 $2s" | tee -a "$PHASES"; }
phase() { local t=$SECONDS name="$1"; shift; "$@"; local r=$?; phase_note "$name" "$((SECONDS - t))"; return "$r"; }
probe() { phase "probe $1" env MICOLD_PROBE_TIMEOUT=120 "$ROOT/scripts/local-stack-probe.sh"; }

primary() { k -n "$NS" get pod -l "cnpg.io/cluster=micold-db,cnpg.io/instanceRole=primary" -o name 2>/dev/null | head -1; }
psql() { k -n "$NS" exec "$(primary)" -c postgres -- psql -d app -tAc "$1"; }
marker_kept() { [ "$(psql "SELECT v FROM local_stack_marker")" = kept ]; }
orchestrator_pods() { k -n "$NS" get pods -l app.kubernetes.io/component=orchestrator -o name | wc -l; }

# Third-party images pulled before the timer (SC-004: the warm cache): the operator's from its pinned manifest.
warm_cache() {
  local img
  for img in $(grep -hE '^\s+image: ' "$(manifest cloudnative-pg)" | sed 's/.*image: *//; s/"//g' | sort -u); do
    "$CONTAINER_RT" pull "$img" >/dev/null 2>&1 || true
  done
}
phase warm-cache warm_cache

# L01 and SC-004: the first up with default settings reaches the summary within 300 s.
first_up() { up && [ "$up_s" -le 300 ] || { say "SC-004: up took ${up_s:-?} s, over 300 s" >&2; return 1; }; }
# Part b has no L01 of its own: its new cluster is the baseline below, which is also timed by `phase up`.
row a L01 first_up || { cat "$LOG"; compare_registry "local-$PART" || true; exit 1; }
[ "$PART" != a ] || fresh_s=$up_s

row a L02 probe first || note_rc 1
# provision <name>: a daemon added through the owner's client API and started; waits up to 120 s for its DaemonInstance to be
# Ready. Sets PROV_ID and PROV_PHASE and leaves the client port-forward (E2E_PF_PID) up for `unprovision`.
provision() {
  local added i
  PROV_ID="" PROV_PHASE=""
  e2e_owner_signin "$NS" || { say "owner sign-in for the provisioner check failed" >&2; return 1; }
  added="$(e2e_client_call '{"id": 1, "type": "add_provisioned_daemon", "name": "'"$1"'", "settings": {"kind": "kubernetes", "image": "micold-daemon:local", "storage_size": "2Gi", "cpu_milli": 500, "memory_bytes": 1073741824}}')"
  PROV_ID="$(jq -r '.row.id // empty' <<<"$added")"
  [ -n "$PROV_ID" ] || { say "add_provisioned_daemon answered: $added" >&2; kill "$E2E_PF_PID" 2>/dev/null; return 1; }
  e2e_client_call "{\"id\": 2, \"type\": \"start_provisioned_daemon\", \"daemon\": \"$PROV_ID\"}" >/dev/null
  for i in $(seq 1 60); do
    PROV_PHASE="$(k -n "$NS" get daemoninstance "micold-$PROV_ID" -o jsonpath='{.status.phase}' 2>/dev/null)"
    [ "$PROV_PHASE" = Ready ] && break
    sleep 2
  done
  [ "$PROV_PHASE" = Ready ] || k -n "$NS" get daemoninstances -o yaml >&2 || true
}
# prov_pod: the provisioned daemon's pod (the instance micold-<id> is a Deployment's name, so the pod's name carries a suffix): the DaemonInstance's status.
prov_pod() { k -n "$NS" get daemoninstance "micold-$PROV_ID" -o jsonpath='{.status.podName}' 2>/dev/null; }
unprovision() {
  e2e_client_call "{\"id\": 3, \"type\": \"remove_provisioned_daemon\", \"daemon\": \"$PROV_ID\", \"confirm\": true}" >/dev/null || true
  kill "$E2E_PF_PID" 2>/dev/null || true
}

# L16 (#2689, FR-020, SC-007; #2722): the listener is Ready, and a daemon added through the owner's client
# API gets its DaemonInstance Ready, enrols and runs a structured session in its pod; then it is removed.
provisioned_ready() {
  [ "$(k -n "$NS" get deployment micold-listener -o jsonpath='{.status.readyReplicas}')" = 1 ] || { say "the daemon listener is not Ready" >&2; return 1; }
  provision local-prov || return 1
  # #2722: Ready is only a Running pod. The daemon in it must enrol and run a session: a project from
  # the fake GitHub cloned in the pod (the template's env carries local-fakes' git rewrite) and a
  # structured Claude session there that answers.
  local session=1
  if [ "$PROV_PHASE" = Ready ]; then
    node "$ROOT/scripts/e2e-provisioned-session.mjs" "$ROOT/scripts/local-stack-signin.mjs" "${MICOLD_LOCAL_API_PORT:-8730}" 180 local-prov || session=0
    [ "$session" = 1 ] || k -n "$NS" logs "pod/$(prov_pod)" -c daemon --tail 60 >&2 || true
  fi
  unprovision
  [ "$PROV_PHASE" = Ready ] || { say "the provisioned daemon's instance is $PROV_PHASE, not Ready in 120 s" >&2; return 1; }
  [ "$session" = 1 ] || { say "the provisioned daemon did not enrol and run a session" >&2; return 1; }
}
row a L16 provisioned_ready || note_rc 1

# L06 (#2115, #2120, #2199, #2205, #2247, #2255, BUG-2222; #2838): the black-box session probe on a provisioned daemon: the real
# claude and the image's tools, the worktree-session-change-push flow against the fake GitHub, the client API's requests,
# the permission modes of structured sessions, and a daemon restart that restores the session (scripts/local-stack-session-probe.sh).
session_probe() {
  provision local-probe || return 1
  local rc=0
  if [ "$PROV_PHASE" = Ready ]; then
    MICOLD_PROBE_POD="$(prov_pod)" MICOLD_PROBE_DAEMON=local-probe MICOLD_PROBE_TIMEOUT=180 \
      MICOLD_LOCAL_CONTEXT="$CTX" MICOLD_LOCAL_NAMESPACE="$NS" \
      "$ROOT/scripts/local-stack-session-probe.sh" || rc=1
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
  e2e_client_call "{\"id\": 5, \"type\": \"remove_coordinator\", \"coordinator\": \"$c\"}" >/dev/null || true
  kill "$E2E_PF_PID" 2>/dev/null || true
  # #2460 M3: removing the coordinator releases its pod.
  local released=0
  if [ -n "$d" ]; then
    for i in $(seq 1 60); do
      k -n "$NS" get daemoninstance "$inst" >/dev/null 2>&1 || { released=1; break; }
      sleep 2
    done
    [ "$released" = 1 ] || { say "coordinator local-c1's instance $inst is still there 120 s after remove_coordinator" >&2; return 1; }
  fi
  [ "$state" = running ] || { say "coordinator local-c1 is '$state', not running within 240 s" >&2; return 1; }
  [ -n "$d" ] && [ "$role" = coordinator ] || { say "coordinator local-c1 has no own pod (daemon '$d', instance role '$role')" >&2; return 1; }
  [ -n "$session" ] || { say "coordinator local-c1 runs no session" >&2; return 1; }
}
row a L17 coordinator_runs || note_rc 1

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
  f="$(ls -1t "$DATA"/dumps/app-2*.dump 2>/dev/null | grep -v -e '-host\.dump$' | head -1)"
  [ -s "$f" ] || { say "the dump Job wrote no dump under $DATA/dumps" >&2; return 1; }
  hdr="$(k -n "$NS" exec -i "$(primary)" -c postgres -- pg_restore --list <"$f" 2>&1)" || { say "pg_restore cannot read $f: $hdr" >&2; return 1; }
  from="$(sed -n 's/^; *Dumped from database version: *\([0-9]*\)\..*/\1/p' <<<"$hdr" | head -1)"
  by="$(sed -n 's/^; *Dumped by pg_dump version: *\([0-9]*\)\..*/\1/p' <<<"$hdr" | head -1)"
  [ -n "$from" ] && [ "$from" = "$by" ] || { say "the dump is from server major '$from' written by pg_dump major '$by'" >&2; return 1; }
  k -n "$NS" delete job "$job" >/dev/null || true
}
row a L19 db_dump_job || note_rc 1

# L13: on failure the pods, `describe` and every container log are collected (here: collected now and found non-empty).
logs_collected() { collect_logs && [ -s "$LOG_DIR/pods.txt" ] && [ -s "$LOG_DIR/describe.txt" ] && [ -s "$LOG_DIR/logs.txt" ]; }
row a L13 logs_collected || note_rc 1

# L07: state survives the pod deletes and a stopped stack (the marker row in the database).
if [ "$PART" = a ]; then
  psql "CREATE TABLE IF NOT EXISTS local_stack_marker (v text); INSERT INTO local_stack_marker VALUES ('kept')" >/dev/null
fi
survive() {
  k -n "$NS" delete pod -l app.kubernetes.io/component=orchestrator --wait=true || return 1
  stop_stack
  kind get clusters | grep -qx "$CLUSTER" || { say "TERM did not keep the cluster" >&2; return 1; }
  k -n "$NS" delete pod "$(primary | sed 's|pod/||')" --wait=true || return 1
  k -n "$NS" wait "cluster.postgresql.cnpg.io/micold-db" --for=condition=Ready --timeout=10m || return 1
  k -n "$NS" rollout status deployment/micold-orchestrator --timeout=5m || return 1
  marker_kept || { say "the marker row did not survive" >&2; return 1; }
  k_bg -n "$NS" port-forward deployment/micold-orchestrator 18730:8730 >/dev/null 2>&1 &
  local fa=$!
  k_bg -n "$NS" port-forward service/micold-web 18731:8731 >/dev/null 2>&1 &
  local fw=$!
  MICOLD_LOCAL_API_PORT=18730 MICOLD_LOCAL_WEB_PORT=18731 probe "after restart"
  local r=$?
  kill "$fa" "$fw" 2>/dev/null || true
  [ "$r" -eq 0 ] || return 1
}
row a L07 survive || note_rc 1

# L08: a rerun reuses the cluster, at most 70 percent of L01's time (SC-006); the data is in the layout directories.
reuse() {
  up || return 1
  grep -q "reusing cluster $CLUSTER" "$LOG" || { say "the rerun did not reuse the cluster" >&2; return 1; }
  [ $((up_s * 100)) -le $((fresh_s * 70)) ] || { say "SC-006: reuse up $up_s s, more than 70 percent of the fresh $fresh_s s" >&2; return 1; }
  say "SC-006: reuse up $up_s s, fresh up $fresh_s s"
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
recreate() {
  "$ROOT/scripts/local-stack.sh" down || return 1
  kind get clusters | grep -qx "$CLUSTER" && { say "down left the cluster" >&2; return 1; }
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
    line="$(grep -v -e '^-----' -e '^$' "$f" | head -n 1 | tr -d '[:space:]')"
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
  "$ROOT/scripts/local-stack.sh" down || return 1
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
  kind get clusters | grep -qx "$CLUSTER" && { "$ROOT/scripts/local-stack.sh" down || return 1; }
  [ -d "$DATA/dumps" ] || { say "down removed the data directory" >&2; return 1; }
  "$ROOT/scripts/local-stack.sh" reset || return 1
  [ ! -e "$DATA" ] || { say "reset left $DATA" >&2; return 1; }
  "$ROOT/scripts/local-stack.sh" reset
}
row a L11 down_reset || note_rc 1

# L18: the stack has no fixed daemons: no daemon pod or StatefulSet, no sign-in line, the web client answers, a coordinator gets its own
# pod and runs a session (the listener), and TERM of an ephemeral stack deletes the cluster (the part of the old L12 that is left).
no_static_daemons() {
  up MICOLD_LOCAL_EPHEMERAL=1 || return 1
  [ "$(k -n "$NS" get pods -l app.kubernetes.io/component=daemon -o name | wc -l)" = 0 ] || { say "the stack runs fixed daemon pods" >&2; return 1; }
  ! k -n "$NS" get statefulset micold-daemon >/dev/null 2>&1 || { say "the default stack has a daemon StatefulSet" >&2; return 1; }
  ! grep -q "local-stack: sign in.*micold-daemon-" "$LOG" || { say "the default stack prints a daemon sign-in line" >&2; return 1; }
  [ "$(k -n "$NS" get deployment micold-listener -o jsonpath='{.status.readyReplicas}')" = 1 ] || { say "no listener" >&2; return 1; }
  curl -fsS -o /dev/null "http://127.0.0.1:${MICOLD_LOCAL_WEB_PORT:-8731}/" || { say "the web client does not answer" >&2; return 1; }
  coordinator_runs || return 1
  stop_stack
  ! kind get clusters | grep -qx "$CLUSTER" || { say "TERM with MICOLD_LOCAL_EPHEMERAL=1 left the cluster" >&2; return 1; }
}
row a L18 no_static_daemons || note_rc 1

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
