#!/usr/bin/env bash
# The live check of the kind-mode local stack (#1732 M5, T052, SC-008, US5 scenarios 1, 2, 5), run
# by CI's `local-stack-kind` job on a docker host (kind cannot run in a cloud session):
#   1. `local-stack.sh` (the cluster is kept by default, #2071) in the background, with a fresh
#      MICOLD_LOCAL_DATA_DIR; probe (120 s after helm returns); then the session probe (#2115): a
#      project from a fake GitHub URL is cloned and a fake claude session runs in it
#   2. write a marker row in Postgres; delete the orchestrator pod and TERM the stack (its forward
#      points at the deleted pod and kubectl may not exit by itself); the cluster must be kept; delete
#      the Postgres pod; the marker and the registered daemons must survive; probe through fresh
#      forwards on 18730/18731
#   3. rerun in the background to exercise reuse; the marker and the daemons must still be there
#      (SC-001: state survives stop and rerun), and Postgres' files must be in the data directory; TERM
#   4. stop the node container, rerun (a host reboot); the marker must survive
#   5. delete the cluster, rerun (a new cluster, #2071 US2); the marker and the daemons must survive
#   6. `local-stack.sh down` on the kept cluster: the cluster is gone, the data directory stays; then
#      `local-stack.sh reset` (no sudo): the data directory is gone; reset again with nothing there
#   7. a last run with MICOLD_LOCAL_EPHEMERAL=1; probe; TERM; the cluster must be gone
# Step 3 also checks SC-003: the reuse `up` takes at most 70 percent of the fresh one.
# Prints each phase's duration, for the ledger.

set -euo pipefail
ROOT="$(cd "$(dirname "$0")/.." && pwd)"
CTX=kind-micold-local
say() { echo "local-stack-kind-live: $*"; }
stack=""
LOG="$(mktemp)"
export MICOLD_LOCAL_DATA_DIR
export MICOLD_LOCAL_DEMO=1 # the probe needs the seeded session (BUG-2093)
export MICOLD_LOCAL_FAKES=1 # the session probe needs the fake GitHub and the fake claude (#2115)
MICOLD_LOCAL_DATA_DIR="$(mktemp -d)/data"
started=$SECONDS
# shellcheck source=container-runtime.sh
. "$ROOT/scripts/container-runtime.sh"
detect_container_runtime || { say "no container runtime"; exit 1; }

# up [env...]: start the stack in its own session and wait for helm to return (the forwards start).
up() {
  : >"$LOG"
  env "$@" setsid "$ROOT/scripts/local-stack.sh" >"$LOG" 2>&1 &
  stack=$!
  local t=$SECONDS
  until grep -q "local-stack: orchestrator ws://" "$LOG"; do
    kill -0 "$stack" 2>/dev/null || { cat "$LOG"; say "the stack exited"; exit 1; }
    sleep 2
  done
  up_s=$((SECONDS - t))
  say "up in $up_s s"
}
# down: TERM the stack if it still runs; a stack that already exited is fine.
down() {
  kill -TERM "-$stack" 2>/dev/null || kill -TERM "$stack" 2>/dev/null || true
  wait "$stack" 2>/dev/null || true
}
probe() { local t=$SECONDS; env MICOLD_PROBE_TIMEOUT=120 "$ROOT/scripts/local-stack-probe.sh"; say "$1 probe in $((SECONDS - t)) s"; }
trap 'down 2>/dev/null; kind delete cluster --name micold-local >/dev/null 2>&1 || true; rm -f "$LOG"' EXIT

psql() { kubectl --context "$CTX" -n micold exec micold-postgres-0 -- psql -U micold -d micold -tAc "$1"; }
# both_daemons: wait (120 s, as the probes do) until local-0 and local-1 are both registered in
# Postgres and both listed online by the client API's list_daemons (#2317 FR-001, FR-005).
both_daemons() {
  local t=$SECONDS
  until [ "$(psql "SELECT DISTINCT name FROM daemons WHERE name IN ('local-0', 'local-1') ORDER BY name" 2>/dev/null | tr '\n' ' ')" = "local-0 local-1 " ]; do
    [ $((SECONDS - t)) -lt 120 ] || { say "local-0 and local-1 were not both registered in 120 s (registered: $(psql "SELECT name FROM daemons" | tr '\n' ' '))"; exit 1; }
    sleep 2
  done
  node - "$ROOT/scripts/local-stack-signin.mjs" "${MICOLD_LOCAL_API_PORT:-8730}" 120 <<'JS'
const [signin, api, timeout] = process.argv.slice(2);
const { signIn, authFrame } = await import(signin);
const want = ["local-0", "local-1"];
/** The names of the daemons list_daemons reports online, read as local-stack-session-probe.sh reads it. */
async function online() {
  const token = await signIn(api);
  return new Promise((resolve, reject) => {
    const ws = new WebSocket(`ws://127.0.0.1:${api}/api/ws`);
    const timer = setTimeout(() => { ws.close(); reject(new Error("no answer to list_daemons")); }, 5000);
    ws.onopen = () => { ws.send(authFrame(token)); ws.send(JSON.stringify({ id: 1, type: "list_daemons" })); };
    ws.onerror = () => { clearTimeout(timer); reject(new Error(`cannot connect to ws://127.0.0.1:${api}/api/ws`)); };
    ws.onmessage = (m) => {
      const msg = JSON.parse(m.data);
      if (msg.id !== 1) return;
      clearTimeout(timer);
      ws.close();
      if (msg.type === "error") return reject(new Error(`list_daemons refused: ${msg.code}: ${msg.message}`));
      resolve(msg.rows.filter((d) => d.status === "online").map((d) => d.name ?? d.id));
    };
  });
}
const end = Date.now() + Number(timeout) * 1000;
let last = "";
while (Date.now() < end) {
  try {
    const names = await online();
    last = `online: ${names.join(", ") || "none"}`;
    if (want.every((n) => names.includes(n))) { console.log(`local-stack-kind-live: local-0 and local-1 are online`); process.exit(0); }
  } catch (e) { last = e.message; }
  await new Promise((r) => setTimeout(r, 2000));
}
console.error(`local-stack-kind-live: local-0 and local-1 were not both online in ${timeout} s (${last})`);
process.exit(1);
JS
}

up
fresh_s=$up_s
probe first
both_daemons
# #2317 FR-011: the first up's log holds one sign-in line per daemon (printed just after the orchestrator line).
for d in daemon-0 daemon-1; do
  for _ in 1 2 3 4 5; do grep -q "local-stack: sign in .* -c $d -- claude auth login" "$LOG" && break; sleep 1; done
  grep -q "local-stack: sign in .* -c $d -- claude auth login" "$LOG" || { cat "$LOG"; say "no sign-in line for $d in the first up"; exit 1; }
done
say "the start-up summary has a sign-in line for daemon-0 and daemon-1"
# #2317 US3-3, SC-003: each running daemon container carries daemons.resources' defaults, and the
# orchestrator container has no resources.
res="$(kubectl --context "$CTX" -n micold get pod -l app.kubernetes.io/component=orchestrator -o jsonpath='{range .items[0].spec.containers[*]}{.name} {.resources.limits.cpu} {.resources.limits.memory} {.resources.requests.cpu} {.resources.requests.memory}{"\n"}{end}' 2>&1 || true)"
awk '$1 ~ /^daemon-[0-9]+$/ { n++; if ($2 != "4" || $3 != "8Gi" || $4 != "500m" || $5 != "512Mi") bad = 1 }
     $1 == "orchestrator" { o = 1; if (NF != 1) bad = 1 }
     END { exit !(n >= 2 && o && !bad) }' <<<"$res" || { say "daemon resources are not limits 4/8Gi, requests 500m/512Mi on every daemon with none on the orchestrator: $res"; exit 1; }
say "every daemon container is bounded (limits 4/8Gi, requests 500m/512Mi), the orchestrator is not"
# Black box (#2115): a project created from a fake GitHub repository by URL is cloned by the daemon,
# and a fake Claude CLI session runs in it, all over /api/ws.
t=$SECONDS
env MICOLD_PROBE_TIMEOUT=120 "$ROOT/scripts/local-stack-session-probe.sh"
say "session probe in $((SECONDS - t)) s"

# #2689 (FR-020, SC-007): the provisioner is on: the listener is Ready, and a daemon added through
# the owner's client API gets its DaemonInstance Ready and runs (scripts/e2e-kind-common.sh helpers).
CLUSTER=micold-local SCRIPT_NAME=local-stack-kind-live . "$ROOT/scripts/e2e-kind-common.sh"
CLUSTER=micold-local
[ "$(kubectl --context "$CTX" -n micold get deployment micold-listener -o jsonpath='{.status.readyReplicas}')" = 1 ] ||
  { say "the daemon listener is not Ready"; exit 1; }
e2e_owner_signin micold || { say "owner sign-in for the provisioner check failed"; exit 1; }
added="$(e2e_client_call '{"id": 1, "type": "add_provisioned_daemon", "name": "local-prov", "settings": {"kind": "kubernetes", "image": "micold-daemon:local", "storage_size": "2Gi", "cpu_milli": 500, "memory_bytes": 1073741824}}')"
pid="$(jq -r '.row.id // empty' <<<"$added")"
[ -n "$pid" ] || { say "add_provisioned_daemon answered: $added"; exit 1; }
e2e_client_call "{\"id\": 2, \"type\": \"start_provisioned_daemon\", \"daemon\": \"$pid\"}" >/dev/null
for _ in $(seq 1 60); do
  [ "$(kubectl --context "$CTX" -n micold get daemoninstance "micold-$pid" -o jsonpath='{.status.phase}' 2>/dev/null)" = Ready ] && break
  sleep 2
done
[ "$(kubectl --context "$CTX" -n micold get daemoninstance "micold-$pid" -o jsonpath='{.status.phase}' 2>/dev/null)" = Ready ] ||
  { kubectl --context "$CTX" -n micold get daemoninstances -o yaml || true; say "the provisioned daemon's instance is not Ready in 120 s"; exit 1; }
e2e_client_call "{\"id\": 3, \"type\": \"remove_provisioned_daemon\", \"daemon\": \"$pid\", \"confirm\": true}" >/dev/null || true
kill "$E2E_PF_PID" 2>/dev/null || true
say "the daemon listener is Ready and a provisioned daemon's instance reached Ready"

# State in Postgres (SC-008, US5.5). The client API is read-only (no rename), so the probe of state
# is SQL: a marker row, and the daemons the orchestrator registered, both read again after the
# orchestrator and Postgres pods are deleted (the seed re-runs, so the API listing alone proves
# nothing here).
psql "CREATE TABLE IF NOT EXISTS local_stack_marker (v text); INSERT INTO local_stack_marker VALUES ('kept')"
# both_daemons found local-0 and local-1: every later check requires at least as many again (SC-005).
daemons_before="$(psql "SELECT count(*) FROM daemons")"
[ "$daemons_before" -ge 2 ] || { say "local-0 and local-1 are not both registered in Postgres"; exit 1; }
kubectl --context "$CTX" -n micold delete pod -l app.kubernetes.io/component=orchestrator --wait=true
# The stack's API forward points at the deleted pod. kubectl only notices on the next connection
# (and may then log and carry on), so stop the stack here rather than wait for it to end itself.
down
kind get clusters | grep -qx micold-local || { say "TERM did not keep the cluster"; exit 1; }
kubectl --context "$CTX" -n micold delete pod micold-postgres-0 --wait=true
kubectl --context "$CTX" -n micold rollout status statefulset/micold-postgres --timeout 5m
kubectl --context "$CTX" -n micold rollout status deployment/micold-orchestrator --timeout 5m
[ "$(psql "SELECT v FROM local_stack_marker")" = kept ] || { say "the marker row did not survive"; exit 1; }
[ "$(psql "SELECT count(*) FROM daemons")" -ge "$daemons_before" ] || { say "registered daemons were lost"; exit 1; }
say "state survived the orchestrator and Postgres restarts"
# Fresh forwards on their own ports for both, so nothing from the stopped stack is reused.
kubectl --context "$CTX" -n micold port-forward deployment/micold-orchestrator 18730:8730 >/dev/null 2>&1 &
fwd_api=$!
kubectl --context "$CTX" -n micold port-forward service/micold-web 18731:8731 >/dev/null 2>&1 &
fwd_web=$!
MICOLD_LOCAL_API_PORT=18730 MICOLD_LOCAL_WEB_PORT=18731 probe "after restart"
MICOLD_LOCAL_API_PORT=18730 both_daemons
kill "$fwd_api" "$fwd_web" 2>/dev/null || true

up
grep -q "reusing cluster micold-local" "$LOG" || { say "the rerun did not reuse the cluster"; exit 1; }
# SC-003: a rerun on a kept cluster is at least 30 percent faster than a fresh one.
[ $((up_s * 100)) -le $((fresh_s * 70)) ] || { say "SC-003: reuse up took $up_s s, more than 70 percent of the fresh $fresh_s s"; exit 1; }
say "SC-003: reuse up $up_s s, fresh up $fresh_s s"
probe reuse
both_daemons
[ "$(psql "SELECT v FROM local_stack_marker")" = kept ] || { say "the marker row did not survive stop and rerun"; exit 1; }
[ "$(psql "SELECT count(*) FROM daemons")" -ge "$daemons_before" ] || { say "registered daemons were lost by the rerun"; exit 1; }
# Postgres and the daemons write their state there, each daemon in its own directory (#2317 FR-004). The orchestrator keeps its state in Postgres
# (state.mode=postgres) and writes nothing to orchestrator/, so for it the live pod's data volume
# must be that directory on the node.
ls -lA "$MICOLD_LOCAL_DATA_DIR"/* || true
for sub in postgres daemon-0 daemon-1; do
  [ -n "$(ls -A "$MICOLD_LOCAL_DATA_DIR/$sub" 2>/dev/null)" ] || { say "nothing was written to $MICOLD_LOCAL_DATA_DIR/$sub"; exit 1; }
done
orch_vol="$(kubectl --context "$CTX" -n micold get deployment micold-orchestrator -o jsonpath='{.spec.template.spec.volumes[?(@.name=="data")].hostPath.path}')"
[ "$orch_vol" = /var/micold-local/orchestrator ] || { say "the orchestrator's data volume is '$orch_vol', not /var/micold-local/orchestrator"; exit 1; }
say "postgres, daemon-0 and daemon-1 hold files in the data directory; the orchestrator's data volume is its subdirectory"
say "state survived stop and rerun"
down

# A stopped node (US2.2, a host reboot): the container is stopped, and a rerun starts it again.
"$CONTAINER_RT" stop micold-local-control-plane
up
grep -q "is stopped; starting it" "$LOG" || { say "the rerun did not start the stopped node"; exit 1; }
probe restarted
both_daemons
[ "$(psql "SELECT v FROM local_stack_marker")" = kept ] || { say "the marker row did not survive a node restart"; exit 1; }
say "state survived a stopped node"
down

# Recreation (US2, SC-002, FR-008): the cluster is deleted, the data directory stays, and a rerun
# creates a new cluster that finds the marker and the daemons again.
kind delete cluster --name micold-local
kind get clusters | grep -qx micold-local && { say "kind delete cluster left the cluster"; exit 1; }
up
grep -q "reusing cluster" "$LOG" && { say "the rerun reused a deleted cluster"; exit 1; }
probe recreated
both_daemons
[ "$(psql "SELECT v FROM local_stack_marker")" = kept ] || { say "the marker row did not survive cluster recreation"; exit 1; }
[ "$(psql "SELECT count(*) FROM daemons")" -ge "$daemons_before" ] || { say "registered daemons were lost by recreation"; exit 1; }
say "state survived cluster recreation"
down

# down and reset (#2071 US3, FR-006, FR-010): down deletes the kept cluster and keeps the data;
# reset, as this user (no sudo), deletes the data directory; reset with nothing there exits 0.
kind get clusters | grep -qx micold-local || { say "no kept cluster before down"; exit 1; }
"$ROOT/scripts/local-stack.sh" down
kind get clusters | grep -qx micold-local && { say "local-stack.sh down left the cluster"; exit 1; }
[ -d "$MICOLD_LOCAL_DATA_DIR/postgres" ] || { say "local-stack.sh down removed the data directory"; exit 1; }
say "down deleted the cluster and kept the data"
"$ROOT/scripts/local-stack.sh" reset
[ -e "$MICOLD_LOCAL_DATA_DIR" ] && { say "local-stack.sh reset left $MICOLD_LOCAL_DATA_DIR"; exit 1; }
say "reset removed the data directory without sudo"
"$ROOT/scripts/local-stack.sh" reset || { say "reset with nothing there failed"; exit 1; }
say "reset with nothing there exits 0"

up MICOLD_LOCAL_EPHEMERAL=1 MICOLD_LOCAL_DAEMONS=3
probe last
# #2317 US2-1, SC-002: MICOLD_LOCAL_DAEMONS=3 runs three daemon containers, each with its own directory.
names="$(kubectl --context "$CTX" -n micold get deployment micold-orchestrator -o jsonpath='{.spec.template.spec.containers[*].name}')"
[ "$names" = "orchestrator daemon-0 daemon-1 daemon-2" ] || { say "MICOLD_LOCAL_DAEMONS=3: containers are '$names', not 'orchestrator daemon-0 daemon-1 daemon-2'"; exit 1; }
[ -d "$MICOLD_LOCAL_DATA_DIR/daemon-2" ] || { say "MICOLD_LOCAL_DAEMONS=3 left no $MICOLD_LOCAL_DATA_DIR/daemon-2"; exit 1; }
say "MICOLD_LOCAL_DAEMONS=3 runs orchestrator daemon-0 daemon-1 daemon-2"
down
if kind get clusters | grep -qx micold-local; then say "TERM with MICOLD_LOCAL_EPHEMERAL=1 left the cluster"; exit 1; fi
say "ok in $((SECONDS - started)) s"
