#!/usr/bin/env bash
# Shards `local-a` to `local-d` of CI's `kube-prod-e2e` (#2657 M1, FR-014..FR-017, contracts/e2e-inventory.md): the kind-mode local stack
# (scripts/local-stack.sh) on the production chart, the daemons as pods micold-daemon-<i> and the database as CloudNativePG.
# Ported from scripts/local-stack-kind-live.sh. Rows (scripts/e2e-inventory.txt): S1..S4 the script suites, L01..L24 the live
# run, B1..B3 seeded breakage that must make the state assertions fail. Each prints `check: <ID> ok|skip|FAILED`; the end
# compares them with the registry rows of the part that ran. The run is split in four parts, one CI shard each, so that each
# stays within SC-008's 25 minutes (T037; part a ~15 min, part b ~17 min on the runners of recent main runs):
#   part a (shard local-a): S1..S4, then on one cluster
#   1. up on a new cluster (L01, SC-004 within 300 s), probe, daemons, sign-in lines, resources, session probe (L02..L06),
#      the provisioner and a coordinator (L16, L17), the log collection (L13)
#   2. a marker row, the orchestrator pod and the stack stopped, the database pod and a daemon pod deleted (L07)
#   3. a rerun reuses the cluster (L08), a stopped node (L09)
#   4. a cluster without the data mount (B3), down and reset (L11), an ephemeral run with three daemons (L12), the
#      phase durations (L14)
#   part b (shard local-b): its own new cluster up to the state part a's L07 leaves (no row), then `down` and a new cluster
#   over the kept data (L10), the secret scan (L15) and the seeded breakage of that recreation (B1, B2). B1 and B2 need
#   L10's positive control, which is why they travel with it; they take ~11 of part b's minutes.
#   part c (shard local-c, BUG-2829): its own new cluster with no static daemon and a coordinator, whose daemon, volume, Claude login,
#      conversation and worker's session record must survive a rerun (L20) and its pod unlinked past relinkSeconds (L21)
#   part d (shard local-d, BUG-2829): the same start on its own cluster, then a stopped node (L22) and `down` then up (L23); last,
#      `down` keeps a claim an older stack made (L24). Apart from part c for SC-008's 25 minutes.
# MICOLD_E2E_PART=a|b|c|d runs one part (what CI does); unset runs a to d, each as its own process on a new cluster.
# Needs docker or podman, kind, kubectl, helm, cargo, node and openssl; Linux amd64 only.
#   MICOLD_E2E_KEEP=1  keep the cluster afterwards   MICOLD_E2E_LOG_DIR  failure logs (target/e2e-logs/micold-local)
# Prints each phase's duration (`phase <name> <n>s`, L14) and a table of them at the end.

set -uo pipefail
ROOT="$(cd "$(dirname "$0")/.." && pwd)"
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
export MICOLD_LOCAL_DEMO=1 # the probe needs the seeded session (BUG-2093)
export MICOLD_LOCAL_DAEMONS=2 # L02..L17 cover static daemons explicitly; the default (zero) is L18
export MICOLD_LOCAL_FAKES=1 # the session probe needs the fake GitHub and the fake claude (#2115)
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
# online <port> [names...]: the daemons are listed online by the client API within 120 s.
online() { local port="$1"; shift; node "$ROOT/scripts/e2e-daemons-online.mjs" "$ROOT/scripts/local-stack-signin.mjs" "$port" 120 "$@"; }
registered() { # every given daemon is registered in the database
  local t=$SECONDS n
  for n in "$@"; do
    until [ "$(psql "SELECT count(*) FROM daemons WHERE name = '$n'" 2>/dev/null)" -ge 1 ] 2>/dev/null; do
      [ $((SECONDS - t)) -lt 120 ] || { say "$n is not registered in 120 s" >&2; return 1; }
      sleep 2
    done
  done
}
both_daemons() { registered local-0 local-1 && online "${MICOLD_LOCAL_API_PORT:-8730}" local-0 local-1; }
# tokens_hash: the token Secret's data only (its uid and resourceVersion change with a new cluster), one key=value per line.
tokens_hash() { k -n "$NS" get secret micold-daemon-tokens -o go-template='{{range $k, $v := .data}}{{$k}}={{$v}}{{"\n"}}{{end}}' 2>/dev/null; }
# no_new_tokens: every token is as before the check, or the "enrolled" marker local-stack-enroll.mjs writes for a daemon the
# orchestrator already knows (base64 of "enrolled"); anything else is a token minted since.
no_new_tokens() {
  local line
  while IFS= read -r line; do
    [ -n "$line" ] || continue
    grep -qxF -- "$line" <<<"$tokens_before" || [ "${line#*=}" = ZW5yb2xsZWQ= ] || return 1
  done < <(tokens_hash)
}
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
# L03: both daemons registered and online; each went through the enrollment init container once.
init_ran() { local i; for i in 0 1; do [ "$(k -n "$NS" get pod "micold-daemon-$i" -o jsonpath='{.status.initContainerStatuses[0].state.terminated.exitCode}')" = 0 ] || return 1; done; }
l03() { both_daemons && init_ran; }
row a L03 l03 || note_rc 1
sign_in_lines() { local i; for i in 0 1; do grep -q "local-stack: sign in .*pod/micold-daemon-$i -c daemon -- claude auth login" "$LOG" || { say "no sign-in line for pod/micold-daemon-$i" >&2; return 1; }; done; }
row a L04 sign_in_lines || note_rc 1
resources() {
  local i res
  for i in 0 1; do
    res="$(k -n "$NS" get pod "micold-daemon-$i" -o jsonpath='{range .spec.containers[?(@.name=="daemon")]}{.resources.limits.cpu} {.resources.limits.memory} {.resources.requests.cpu} {.resources.requests.memory}{end}')"
    [ "$res" = "4 8Gi 500m 512Mi" ] || { say "daemon $i resources: '$res'" >&2; return 1; }
  done
  res="$(k -n "$NS" get pod -l app.kubernetes.io/component=orchestrator -o jsonpath='{range .items[0].spec.containers[*]}{.resources.limits.cpu}{.resources.requests.cpu}{end}')"
  [ -z "$res" ] || { say "the orchestrator has resources: '$res'" >&2; return 1; }
}
row a L05 resources || note_rc 1
row a L06 phase session-probe env MICOLD_PROBE_TIMEOUT=120 "$ROOT/scripts/local-stack-session-probe.sh" || note_rc 1
# L16 (#2689, FR-020, SC-007; #2722): the listener is Ready, and a daemon added through the owner's client
# API gets its DaemonInstance Ready, enrols and runs a structured session in its pod; then it is removed.
provisioned_ready() {
  local added pid i phase=""
  [ "$(k -n "$NS" get deployment micold-listener -o jsonpath='{.status.readyReplicas}')" = 1 ] || { say "the daemon listener is not Ready" >&2; return 1; }
  e2e_owner_signin "$NS" || { say "owner sign-in for the provisioner check failed" >&2; return 1; }
  added="$(e2e_client_call '{"id": 1, "type": "add_provisioned_daemon", "name": "local-prov", "settings": {"kind": "kubernetes", "image": "micold-daemon:local", "storage_size": "2Gi", "cpu_milli": 500, "memory_bytes": 1073741824}}')"
  pid="$(jq -r '.row.id // empty' <<<"$added")"
  [ -n "$pid" ] || { say "add_provisioned_daemon answered: $added" >&2; kill "$E2E_PF_PID" 2>/dev/null; return 1; }
  e2e_client_call "{\"id\": 2, \"type\": \"start_provisioned_daemon\", \"daemon\": \"$pid\"}" >/dev/null
  for i in $(seq 1 60); do
    phase="$(k -n "$NS" get daemoninstance "micold-$pid" -o jsonpath='{.status.phase}' 2>/dev/null)"
    [ "$phase" = Ready ] && break
    sleep 2
  done
  [ "$phase" = Ready ] || k -n "$NS" get daemoninstances -o yaml >&2 || true
  # #2722: Ready is only a Running pod. The daemon in it must enrol and run a session: a project from
  # the fake GitHub cloned in the pod (the template's env carries local-fakes' git rewrite) and a
  # structured Claude session there that answers.
  local session=1
  if [ "$phase" = Ready ]; then
    node "$ROOT/scripts/e2e-provisioned-session.mjs" "$ROOT/scripts/local-stack-signin.mjs" "${MICOLD_LOCAL_API_PORT:-8730}" 180 local-prov || session=0
    [ "$session" = 1 ] || k -n "$NS" logs "pod/micold-$pid" -c daemon --tail 60 >&2 || true
  fi
  e2e_client_call "{\"id\": 3, \"type\": \"remove_provisioned_daemon\", \"daemon\": \"$pid\", \"confirm\": true}" >/dev/null || true
  kill "$E2E_PF_PID" 2>/dev/null || true
  [ "$phase" = Ready ] || { say "the provisioned daemon's instance is $phase, not Ready in 120 s" >&2; return 1; }
  [ "$session" = 1 ] || { say "the provisioned daemon did not enrol and run a session" >&2; return 1; }
}
row a L16 provisioned_ready || note_rc 1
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
  [ "$state" = running ] || { k -n "$NS" get daemoninstances -o yaml >&2 || true; [ -z "$d" ] || k -n "$NS" logs "pod/$inst" -c daemon --tail 60 >&2 || true; }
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

# L07: state survives the pod deletes and a stopped stack; a deleted daemon pod returns with its volume and no new token.
if [ "$PART" = a ]; then
  psql "CREATE TABLE IF NOT EXISTS local_stack_marker (v text); INSERT INTO local_stack_marker VALUES ('kept')" >/dev/null
  daemons_before="$(psql "SELECT count(*) FROM daemons")"
  tokens_before="$(tokens_hash)"
fi
survive() {
  k -n "$NS" delete pod -l app.kubernetes.io/component=orchestrator --wait=true || return 1
  stop_stack
  kind get clusters | grep -qx "$CLUSTER" || { say "TERM did not keep the cluster" >&2; return 1; }
  k -n "$NS" delete pod "$(primary | sed 's|pod/||')" --wait=true || return 1
  k -n "$NS" wait "cluster.postgresql.cnpg.io/micold-db" --for=condition=Ready --timeout=10m || return 1
  k -n "$NS" rollout status deployment/micold-orchestrator --timeout=5m || return 1
  marker_kept || { say "the marker row did not survive" >&2; return 1; }
  [ "$(psql "SELECT count(*) FROM daemons")" -ge "$daemons_before" ] || { say "registered daemons were lost" >&2; return 1; }
  k_bg -n "$NS" port-forward deployment/micold-orchestrator 18730:8730 >/dev/null 2>&1 &
  local fa=$!
  k_bg -n "$NS" port-forward service/micold-web 18731:8731 >/dev/null 2>&1 &
  local fw=$!
  MICOLD_LOCAL_API_PORT=18730 MICOLD_LOCAL_WEB_PORT=18731 probe "after restart" && online 18730 local-0 local-1
  local r=$?
  kill "$fa" "$fw" 2>/dev/null || true
  [ "$r" -eq 0 ] || return 1
  # FR-015: a daemon pod deleted returns under its name, online, with its volume content and without a new token.
  k -n "$NS" exec micold-daemon-1 -c daemon -- sh -c 'echo kept >"$HOME/.e2e-volume-marker"' || return 1
  k -n "$NS" delete pod micold-daemon-1 --wait=true || return 1
  k -n "$NS" rollout status statefulset/micold-daemon --timeout=5m || return 1
  [ "$(k -n "$NS" exec micold-daemon-1 -c daemon -- sh -c 'cat "$HOME/.e2e-volume-marker"')" = kept ] || { say "the deleted daemon pod lost its volume content" >&2; return 1; }
  [ "$(tokens_hash)" = "$tokens_before" ] || { say "the daemon tokens changed" >&2; return 1; }
}
row a L07 survive || note_rc 1

# L08: a rerun reuses the cluster, at most 70 percent of L01's time (SC-006); the data is in the layout directories.
reuse() {
  up || return 1
  grep -q "reusing cluster $CLUSTER" "$LOG" || { say "the rerun did not reuse the cluster" >&2; return 1; }
  [ $((up_s * 100)) -le $((fresh_s * 70)) ] || { say "SC-006: reuse up $up_s s, more than 70 percent of the fresh $fresh_s s" >&2; return 1; }
  say "SC-006: reuse up $up_s s, fresh up $fresh_s s"
  probe reuse && both_daemons && marker_kept || return 1
  local sub
  for sub in orchestrator-pvc daemon-pvc-0 daemon-pvc-1; do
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
  probe restarted && both_daemons && marker_kept
}
row a L09 stopped_node || note_rc 1
stop_stack

# L10: `down` dumps the database and deletes the cluster; a new cluster over the kept data brings everything back, with no
# new enrollment token (SC-005). B1 and B2 below break one thing each and the same assertions must fail.
# enrollment_stamps: for every daemon, the checksums of the certificate files its enrollment init container wrote
# (`micold-daemon enroll --out-dir <dir>/enrollment`). Enrolling again would write new ones; a daemon that kept its volume keeps them.
# Fails (and prints nothing) when a daemon cannot be asked or has no certificate, so a kubectl error is never read as "unchanged".
enrollment_stamps() {
  local i out
  for i in 0 1; do
    out="$(k -n "$NS" exec "micold-daemon-$i" -c daemon -- sh -c 'sha256sum /var/lib/micold-daemon/enrollment/*' 2>&1)" || { say "daemon $i: no enrollment files: $out" >&2; return 1; }
    [ -n "$out" ] || return 1
    printf 'daemon-%s\n%s\n' "$i" "$out"
  done
}
# daemon_state_back: both daemons online, no new enrollment (the certificate files are the ones recorded before), the marker row
# and the daemon volume content still there.
daemon_state_back() {
  local now
  both_daemons && marker_kept && [ -n "$(ls -A "$DATA/daemon-pvc-0" 2>/dev/null)" ] \
    && [ "$(k -n "$NS" exec micold-daemon-0 -c daemon -- sh -c 'ls -A "$HOME" | head -c 1')" != "" ] \
    && now="$(enrollment_stamps)" && [ -n "$stamps_before" ] && [ "$now" = "$stamps_before" ]
}
# b_baseline (part b only): the state part a's L01..L09 leave before L10: a new cluster up, both daemons online, the marker row
# and a marker in daemon-0's volume, the daemons and tokens recorded, the enrollment stamps taken, the stack stopped.
b_baseline() {
  up || return 1
  both_daemons || return 1
  psql "CREATE TABLE IF NOT EXISTS local_stack_marker (v text); INSERT INTO local_stack_marker VALUES ('kept')" >/dev/null || return 1
  k -n "$NS" exec micold-daemon-0 -c daemon -- sh -c 'echo kept >"$HOME/.e2e-volume-marker"' || return 1
  daemons_before="$(psql "SELECT count(*) FROM daemons")"
  tokens_before="$(tokens_hash)"
  stamps_before="$(enrollment_stamps)" || { say "L10: the daemons have no enrollment files before the recreation" >&2; return 1; }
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
  probe recreated && daemon_state_back || return 1
  [ "$(psql "SELECT count(*) FROM daemons")" -ge "$daemons_before" ] || { say "registered daemons were lost by recreation" >&2; return 1; }
  no_new_tokens || { say "SC-005: a new enrollment token was minted" >&2; return 1; }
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

# B1..B3: seeded breakage. Each breaks one thing and the matching assertion must fail; `ok` means the control failed as required.
# A control means something only when the same assertion passed on the healthy stack (L10, the positive control) and when the
# broken `up` failed for the seeded reason alone: the cluster exists, the orchestrator runs, and `up` either reached its summary or
# ran into helm's own wait timeout (the daemon pods that cannot come back). Any other failure of `up` (an image that did not load,
# a kubectl error, the deadline) fails the control instead of passing it.
control_ready() {
  grep -q '^check: L10 ok' "$CHECKS_LOG" || { say "$1: no positive control: L10 did not pass" >&2; return 1; }
}
broken_up_reached() {
  kind get clusters | grep -qx "$CLUSTER" || { say "$1: the broken up left no cluster" >&2; return 1; }
  grep -q "local-stack: orchestrator ws://" "$LOG" || grep -Eqi 'context deadline exceeded|timed out waiting' "$LOG" \
    || { say "$1: up failed for another reason than the seeded breakage: $(tail -n 3 "$LOG")" >&2; return 1; }
  [ "$(k -n "$NS" get deployment micold-orchestrator -o jsonpath='{.status.readyReplicas}' 2>/dev/null)" = 1 ] \
    || { say "$1: the orchestrator is not running after the broken up" >&2; return 1; }
}
# B1: daemon-pvc-0 emptied before a recreation: the daemon-state assertion must fail.
b1() {
  control_ready B1 || return 1
  "$ROOT/scripts/local-stack.sh" down || return 1
  # The daemon wrote its files as its own user: empty the directory through the runtime when the host cannot.
  find "$DATA/daemon-pvc-0" -mindepth 1 -delete 2>/dev/null \
    || "$CONTAINER_RT" run --rm -v "$DATA/daemon-pvc-0:/d:z" --entrypoint sh "$(sed -n 's/^ *image: *//p' "$ROOT/deploy/kind/local.yaml" | head -1)" -c 'find /d -mindepth 1 -delete' >/dev/null \
    || { say "could not empty daemon-pvc-0" >&2; return 1; }
  # The daemon cannot come back without its state, so the install fails: bound its wait (MICOLD_LOCAL_HELM_TIMEOUT).
  up MICOLD_LOCAL_HELM_TIMEOUT=2m >/dev/null 2>&1 || true
  broken_up_reached B1 || return 1
  if daemon_state_back; then say "B1: the daemon-state assertion passed on an emptied daemon-pvc-0" >&2; return 1; fi
  return 0
}
row b B1 b1 || note_rc 1
stop_stack
# B2: the CA regenerated: the daemons must not come back online without a new enrollment.
b2() {
  control_ready B2 || return 1
  "$ROOT/scripts/local-stack.sh" down || return 1
  rm -f "$DATA"/secrets/ca.* || return 1
  up MICOLD_LOCAL_HELM_TIMEOUT=2m >/dev/null 2>&1 || true
  broken_up_reached B2 || return 1
  if online "${MICOLD_LOCAL_API_PORT:-8730}" local-0 local-1 && no_new_tokens; then
    say "B2: the daemons are online with no new enrollment after the CA was regenerated" >&2; return 1
  fi
  return 0
}
row b B2 b2 || note_rc 1
stop_stack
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

# L12: ephemeral with three daemons: exactly the orchestrator, three daemon pods, the database and the web pod run; TERM deletes the cluster.
ephemeral() {
  up MICOLD_LOCAL_EPHEMERAL=1 MICOLD_LOCAL_DAEMONS=3 || return 1
  probe last || return 1
  local pods
  pods="$(k -n "$NS" get pods -o jsonpath='{range .items[*]}{.metadata.name}{"\n"}{end}' | sed 's/-[0-9a-z]\{5,10\}-[0-9a-z]\{5\}$//; s/-db-[0-9]*$/-db/' | sort | tr '\n' ' ')"
  say "pods: $pods"
  [ "$(k -n "$NS" get pods -l app.kubernetes.io/component=daemon -o name | wc -l)" = 3 ] || { say "not three daemon pods" >&2; return 1; }
  [ -d "$DATA/daemon-pvc-2" ] || { say "no $DATA/daemon-pvc-2" >&2; return 1; }
  stop_stack
  ! kind get clusters | grep -qx "$CLUSTER" || { say "TERM with MICOLD_LOCAL_EPHEMERAL=1 left the cluster" >&2; return 1; }
}
row a L12 ephemeral || note_rc 1

# L18: the default stack has no static daemons: no daemon pod or StatefulSet, no sign-in line, the web client answers,
# and a coordinator still gets its own pod and runs a session (the listener, not daemon-0/1).
no_static_daemons() {
  up MICOLD_LOCAL_EPHEMERAL=1 MICOLD_LOCAL_DAEMONS= MICOLD_LOCAL_DEMO= || return 1
  [ "$(k -n "$NS" get pods -l app.kubernetes.io/component=daemon -o name | wc -l)" = 0 ] || { say "the default stack runs static daemon pods" >&2; return 1; }
  ! k -n "$NS" get statefulset micold-daemon >/dev/null 2>&1 || { say "the default stack has a daemon StatefulSet" >&2; return 1; }
  ! grep -q "local-stack: sign in.*micold-daemon-" "$LOG" || { say "the default stack prints a daemon sign-in line" >&2; return 1; }
  [ "$(k -n "$NS" get deployment micold-listener -o jsonpath='{.status.readyReplicas}')" = 1 ] || { say "no listener" >&2; return 1; }
  curl -fsS -o /dev/null "http://127.0.0.1:${MICOLD_LOCAL_WEB_PORT:-8731}/" || { say "the web client does not answer" >&2; return 1; }
  coordinator_runs || return 1
  stop_stack
}
row a L18 no_static_daemons || note_rc 1

# Parts c and d (BUG-2829, #2829): what a coordinator's pod holds is kept over everything the owner may do to the stack, although each
# step leaves the pod unlinked for longer than relinkSeconds (30 here; on the stack onUnlinked is `keep`).
# Not shown here: a worker that goes on after the restart. A session comes back only from a conversation, which only a signed-in CLI
# makes, and CI has no account: this worker never ran a turn, so its restored session is `stopped` and the exit watch rightly ends its
# unit (the rule of crates/micold-e2e/tests/coordinator/lost.rs). What is asserted is what a resume needs: the login, the conversation
# and the worker's session record on the volume, and the same daemon. The resume itself is covered by in-process tests alone:
# ws_stateless_restart::a_daemon_that_lists_only_a_state_area_gets_its_placed_projects_and_sessions_back and
# ws_coordinator_runtime::starting_an_interrupted_workers_session_resumes_it (#2823).
co_id="" co_daemon="" co_claim="" co_worker="" co_talk=""
CO_WORKER_DIR=/var/lib/micold-daemon/e2e-worker
CO_TALK_DIR=/var/lib/micold-daemon/e2e-talk
# The daemon's `<data_dir>/sessions` (session_records.rs; data_dir: provisioning/pod.rs).
CO_RECORDS=/var/lib/micold-daemon/daemon/sessions
CO_HOME=/var/lib/micold-daemon/home
CO_TALK=00000000-0000-4000-8000-0000002829c1
CO_TALK_FILE="$CO_HOME/.claude/projects/$(sed 's/[^A-Za-z0-9]/-/g' <<<"$CO_TALK_DIR")/$CO_TALK.jsonl"
up_c() { up MICOLD_LOCAL_DAEMONS=0 MICOLD_LOCAL_DEMO= MICOLD_LOCAL_FAKES= MICOLD_LOCAL_RELINK_SECS=30; }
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
  up_c && e2e_owner_signin "$NS" || return 1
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
  [ "$(k -n "$NS" get daemoninstances -o name | wc -l)" = 1 ] || { MISS="not one DaemonInstance"; return; }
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
# L22: the node stopped (a host reboot), then `up`.
c_node() {
  local uid
  uid="$(co_claim_uid)"
  stop_stack
  "$CONTAINER_RT" stop "$CLUSTER-control-plane" >/dev/null || return 1
  up_c && grep -q "is stopped; starting it" "$LOG" && state_kept node && [ "$(co_claim_uid)" = "$uid" ]
}
# L23: local-stack-down, then local-stack: another cluster, the same coordinator, daemon and volume.
c_recreate() {
  stop_stack
  "$ROOT/scripts/local-stack.sh" down || return 1
  ! kind get clusters | grep -qx "$CLUSTER" || { say "down left the cluster" >&2; return 1; }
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
  "$ROOT/scripts/local-stack.sh" down || return 1
  [ "$(cat "$DATA/instance-pvc/e2e-older-data/volume/marker" 2>&1)" = kept ] || { say "down did not keep the older claim: $(ls -lR "$DATA/instance-pvc/e2e-older-data" 2>&1 | head)" >&2; return 1; }
  [ -d "$DATA/instance-pvc/$co_claim/volume/home" ] || { say "down lost the coordinator's volume" >&2; return 1; }
}
case "$PART" in c | d) phase coordinator co_baseline || { cat "$LOG"; compare_registry "local-$PART" || true; exit 1; } ;; esac
row c L20 phase L20 c_rerun || note_rc 1
row c L21 phase L21 c_unlinked || note_rc 1
row d L22 phase L22 c_node || note_rc 1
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
