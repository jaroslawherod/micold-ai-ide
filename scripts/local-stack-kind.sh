#!/usr/bin/env bash
# The local stack in a kind cluster (#1732 M5, #2657): `mise run local-stack` runs this
# (scripts/local-stack.sh, MICOLD_LOCAL_MODE=kind, the default). The production chart, installed over
# ci/prod.yaml and ci/overlays/local.yaml: a CloudNativePG database, the orchestrator Deployment and one
# daemon pod (micold-daemon-<i>) per daemon, each enrolled with a token minted here
# (scripts/local-stack-enroll.mjs). Creates or reuses the kind cluster micold-local
# (deploy/kind/local.yaml), builds micold-orchestrator:local, micold-daemon:local and micold-web:local,
# `kind load`s them and port-forwards the API and the web client to loopback. The host data directory
# (mounted into the node at /var/micold-local) holds: dumps/ (the database, dumped at `down` and
# restored at `up` on a new cluster), orchestrator-pvc/, daemon-pvc-<i>/, instance-pvc/ (one directory per
# claim of a coordinator or an added daemon, BUG-2829), secrets/ (CA and link
# certificates, kept so a recreated cluster trusts the same CA) and the `layout` file (pods-v1).
# Ctrl+C stops the forwards but keeps the cluster. A rerun with the cluster present skips `kind create`,
# checks the node mounts this data directory, still builds, loads and upgrades, then restarts the
# workloads so the new images run. A data directory of the old sidecar layout is refused (M2 migrates
# it). One run at a time: a flock on ${XDG_RUNTIME_DIR:-/tmp}/micold-local.lock, taken first.
#
#   MICOLD_LOCAL_API_PORT     the API's loopback port (8730)
#   MICOLD_LOCAL_WEB_PORT     the web client's loopback port (8731)
#   MICOLD_LOCAL_DATA_DIR     the host data directory (${XDG_DATA_HOME:-$HOME/.local/share}/micold/local-stack)
#   MICOLD_LOCAL_DEMO=1       seed a demo project with two sessions (tests only; default: none)
#   MICOLD_LOCAL_FAKES=1      a stand-in `claude` and a fake GitHub on the daemon (tests only, #2115)
#   MICOLD_LOCAL_DAEMONS      how many daemons run, 0 to 8 (daemons.count in ci/overlays/local.yaml, default 0: no static daemon pods, coordinators come from the listener); `up` only, any other value is refused (exit 2)
#   MICOLD_LOCAL_EPHEMERAL=1  dump the database and delete the cluster at exit (the data directory stays)
#   MICOLD_LOCAL_KEEP         ignored: keeping the cluster is the default
#
# Subcommands (FR-006, FR-010, FR-015), under the same lock, idempotent (exit 0 with nothing there):
#   down   dump the database into dumps/ and copy coordinators' volumes of an older cluster into instance-pvc/ (refused, nothing deleted, when either fails), delete the cluster; the data directory stays (`mise run local-stack-down`). Both go to the directory the cluster mounts, also when MICOLD_LOCAL_DATA_DIR names another
#   reset  delete the cluster and the data directory, without sudo (`mise run local-stack-reset`)
#
# Needs a container runtime (docker, else podman; MICOLD_CONTAINER_RUNTIME picks, scripts/container-runtime.sh),
# kind, kubectl, helm, openssl and node (scripts/install-kube-tools.sh pins kind, kubectl and helm).

set -euo pipefail

ROOT="$(cd "$(dirname "$0")/.." && pwd)"
CLUSTER=micold-local
CONTEXT="kind-$CLUSTER"
NS=micold
RELEASE=micold
CHART="$ROOT/deploy/helm/micold"
export MICOLD_LOCAL_CONTEXT="$CONTEXT" MICOLD_LOCAL_NAMESPACE="$NS" MICOLD_LOCAL_RELEASE="$RELEASE"
API_PORT="${MICOLD_LOCAL_API_PORT:-8730}"
WEB_PORT="${MICOLD_LOCAL_WEB_PORT:-8731}"
say() { echo "local-stack: $*"; }

CMD="${1:-up}"
case "$CMD" in
  up | down | reset | remove-old-layout) ;;
  *) say "unknown subcommand $CMD (down, reset or remove-old-layout, or none to start the stack)" >&2; exit 2 ;;
esac

# The daemons the stack runs (#2317 FR-001, FR-002), each a pod micold-daemon-<i> with its own data
# directory. A string match, so no arithmetic runs on a long value; refused before any change.
# The default is `daemons.count` in the chart's local values file; the variable overrides it.
LOCAL_VALUES="$ROOT/deploy/helm/micold/ci/overlays/local.yaml"
DAEMONS="${MICOLD_LOCAL_DAEMONS:-$(awk '/^daemons:/{d=1;next} /^[^ #]/{d=0} d&&$1=="count:"{print $2;exit}' "$LOCAL_VALUES")}"
if [ "$CMD" = up ] && ! [[ "$DAEMONS" =~ ^[0-8]$ ]]; then
  say "MICOLD_LOCAL_DAEMONS=$DAEMONS is not a whole number from 0 to 8" >&2
  exit 2
fi

# One run at a time, before anything else is run or written (FR-014). The kernel drops the lock when
# the script exits or dies. Background children, and kind and the runtime (rootless podman's conmon
# and pause processes outlive the call), run with 9>&- so they never hold it.
exec 9>"${XDG_RUNTIME_DIR:-/tmp}/micold-local.lock"
flock -n 9 || { say "another local-stack is running; stop it first" >&2; exit 1; }

# shellcheck source=container-runtime.sh
. "$ROOT/scripts/container-runtime.sh"
# shellcheck source=lib/local-stack-secrets.sh
. "$ROOT/scripts/lib/local-stack-secrets.sh"
# shellcheck source=lib/e2e-prebuilt.sh
. "$ROOT/scripts/lib/e2e-prebuilt.sh"
# shellcheck source=lib/local-stack-migrate.sh
. "$ROOT/scripts/lib/local-stack-migrate.sh"
detect_container_runtime || {
  say "kind mode needs docker or podman, kind, kubectl, helm, openssl and node. MICOLD_LOCAL_MODE=process runs the stack as local processes instead." >&2
  exit 1
}
tools="kind kubectl helm openssl node"
[ "$CMD" = up ] || tools=kind
for tool in $tools; do
  command -v "$tool" >/dev/null 2>&1 || {
    say "$tool is not installed (kind mode needs docker or podman, kind, kubectl, helm, openssl and node; mise run local-stack fetches kind, kubectl and helm; scripts/install-kube-tools.sh installs them too). MICOLD_LOCAL_MODE=process runs the stack as local processes instead." >&2
    exit 1
  }
done

# The host data directory (FR-005, FR-013): created, resolved (the node mount and the reuse check
# compare this path), one subdirectory per writer, and probed before any cluster is touched. The
# subdirectories are 0777 so the pods' UIDs (70, 65532) can write; the 0700 parent keeps other host
# users out.
DATA_REQ="${MICOLD_LOCAL_DATA_DIR:-${XDG_DATA_HOME:-$HOME/.local/share}/micold/local-stack}"

# reset_data: remove the data directory (Design 7). The pods' files belong to UIDs the host user
# cannot remove (foreign UIDs on rootful docker, subuids on rootless podman), so when the host rm
# fails, a container's root removes them, from the node image a run has already pulled.
reset_data() {
  local last="${DATA_REQ##*/}" data home image
  if [ -z "$DATA_REQ" ] || [ -z "$last" ] || [ "$last" = . ] || [ "$last" = .. ]; then
    say "refusing to remove data directory '$DATA_REQ': it has no last path component" >&2
    exit 1
  fi
  if [ ! -e "$DATA_REQ" ] && [ ! -L "$DATA_REQ" ]; then
    say "nothing to remove at $DATA_REQ"
    return 0
  fi
  data="$(cd "$DATA_REQ" && pwd -P)" || { say "cannot resolve data directory $DATA_REQ" >&2; exit 1; }
  home="$(cd "$HOME" 2>/dev/null && pwd -P || echo "$HOME")"
  case "$home/" in "$data"/*) say "refusing to remove data directory $data: it holds \$HOME" >&2; exit 1 ;; esac
  # Defense in depth: the case above already refuses $HOME, but not / (its pattern is "//"*).
  if [ "$data" = / ] || [ "$data" = "$home" ]; then
    say "refusing to remove data directory $data" >&2
    exit 1
  fi
  if ! rm -rf "$data" 2>/dev/null; then
    image="$(sed -n 's/^ *image: *//p' "$ROOT/deploy/kind/local.yaml" | head -1)"
    "$CONTAINER_RT" run --rm -v "$data:/d:z" --entrypoint sh "$image" -c 'find /d -mindepth 1 -delete' 9>&- >&2 || true
    rm -rf "$data" 2>/dev/null || true
  fi
  if [ -e "$data" ]; then
    say "could not remove all of $data; what is left: $(ls -A "$data" 2>&1 | tr '\n' ' ')" >&2
    exit 1
  fi
  say "removed $data"
}

# dump_db <data dir> [down]: the database of the running cluster into <data>/dumps/app-<UTC>-host.dump (pg_dump -Fc
# from the primary pod; written as .tmp, then renamed, so a failed dump leaves no file). The name has its own
# `-host` suffix: the CronJob writes app-<UTC>.dump(.tmp) there as root (the postgres image run with sh, no entrypoint), and a dump of the same second
# would find its .tmp owned by that user in the sticky dumps/ ("Permission denied", #2657 L10). A missing dumps/ is made. With `down` the
# file's name is also written to dumps/LAST_DOWN, so the next `up` can tell a dump taken at down from a
# periodic snapshot. Returns 0 only with a dump or with truly nothing to dump (the cluster has no
# database release yet); 1 when the cluster holds a database that could not be
# dumped (no kubectl, a stopped node, no primary pod, a failed pg_dump): the caller then deletes nothing.
dump_db() {
  local d="$1" pod ts out why=""
  if ! command -v kubectl >/dev/null 2>&1; then why="kubectl is not installed"
  elif ! kubectl --context "$CONTEXT" -n "$NS" get "cluster.postgresql.cnpg.io/$RELEASE-db" -o name 9>&- >/dev/null 2>&1; then
    # No database object: either the API does not answer (a stopped node) or nothing was ever installed.
    if [ "$("$CONTAINER_RT" inspect -f '{{.State.Running}}' "$CLUSTER-control-plane" 9>&- 2>/dev/null || true)" = true ] \
      && kubectl --context "$CONTEXT" get --raw /readyz 9>&- >/dev/null 2>&1; then return 0; fi
    why="the cluster does not answer (a stopped node? start it with mise run local-stack, then stop it again)"
  fi
  if [ -z "$why" ]; then
    pod="$(kubectl --context "$CONTEXT" -n "$NS" get pod -l "cnpg.io/cluster=$RELEASE-db,cnpg.io/instanceRole=primary" -o name 9>&- 2>/dev/null | head -1)"
    [ -n "$pod" ] || why="the database has no primary pod"
  fi
  if [ -z "$why" ] && [ ! -d "$d/dumps" ]; then
    # Only a directory of this layout, or an empty or absent one, is made one: a cluster of before the data directory was mounted
    # is given $DATA_REQ unchecked, and what is there is not ours to write a layout file into.
    if [ "$(cat "$d/layout" 2>/dev/null)" != pods-v1 ] && [ -n "$(ls -A "$d" 2>/dev/null)" ]; then
      why="$d is not a local-stack data directory"
    else
      { mkdir -p "$d/dumps" && chmod 700 "$d" && chmod 1777 "$d/dumps" && echo pods-v1 >"$d/layout"; } 2>/dev/null || why="$d/dumps cannot be made"
    fi
  fi
  if [ -z "$why" ]; then
    ts="$(date -u +%Y%m%dT%H%M%SZ)"
    out="$d/dumps/app-$ts-host.dump"
    if kubectl --context "$CONTEXT" -n "$NS" exec "$pod" -c postgres -- pg_dump -Fc -d app 9>&- >"$out.tmp" 2>/dev/null && [ -s "$out.tmp" ] && mv "$out.tmp" "$out"; then
      say "dumped the database to $out"
      [ "${2:-}" != down ] || echo "app-$ts-host.dump" >"$d/dumps/LAST_DOWN"
      return 0
    fi
    rm -f "$out.tmp"
    why="pg_dump from $pod failed"
  fi
  say "could not dump the database: $why; nothing was deleted (mise run local-stack-reset discards the cluster and the data)" >&2
  return 1
}

# keep_state <data dir> (BUG-2829, D5): what the next cluster needs of the running one, before it is deleted: the database, and the
# volumes of listener-made pods that are not in the data directory yet (claims made before the class micold-instances, which are
# never moved to another class). With such volumes the orchestrator and the listener stop first, so the dump and the copies agree
# and neither replaces nor starts a stopped pod. Returns 1 when something could not be kept, and on INT or TERM exits, with both
# started again (the listener starts the pods): the caller then deletes nothing.
CONTROL=("deployment/$RELEASE-orchestrator" "deployment/$RELEASE-listener")
keep_state() {
  local d="$1" rows why="" kc=(kubectl --context "$CONTEXT" -n "$NS")
  if ! rows="$("${kc[@]}" get pvc -l micold.dev/instance -o 'jsonpath={range .items[*]}{.metadata.name}|{.spec.storageClassName}|{.spec.volumeName}{"\n"}{end}' 9>&- 2>/dev/null)"; then
    # The dump says why a cluster cannot be asked at all.
    dump_db "$d" down || return 1
    why="could not list them"
  fi
  # A claim without a volume was never used.
  rows="$(printf '%s\n' "$rows" | awk -F'|' '$1 != "" && $3 != "" && $2 != "micold-instances" && $2 != "micold-hostdata"')"
  if [ -z "$why" ]; then
    # An explicit status: in the exit trap a bare `return` gives the one from before the trap.
    if [ -z "$rows" ]; then
      dump_db "$d" down || return 1
      return 0
    fi
    trap 'start_control; say "interrupted; nothing was deleted" >&2; exit 130' INT TERM
    if ! "${kc[@]}" scale "${CONTROL[@]}" --replicas=0 9>&- >/dev/null || ! pods_gone 'app.kubernetes.io/component in (orchestrator,listener)'; then
      why="the orchestrator and the listener did not stop"
    elif ! dump_db "$d" down; then
      start_control; trap - INT TERM
      return 1
    else
      carry_claims "$d" "$rows" || why="$CARRY_WHY"
    fi
    [ -z "$why" ] || start_control
    trap - INT TERM
  fi
  [ -n "$why" ] || return 0
  say "could not keep the volumes of the coordinator pods: $why; nothing was deleted (mise run local-stack-reset discards the cluster and the data)" >&2
  return 1
}
start_control() { kubectl --context "$CONTEXT" -n "$NS" scale "${CONTROL[@]}" --replicas=1 9>&- >/dev/null || true; }
# carry_claims <data dir> <rows>: the instances' pods stop, then each claim's volume is copied to instance-pvc/<claim>/volume, where
# the next cluster's claim of that name finds it. The claim in use is newer than a copy left by an earlier `down` that failed later,
# so it replaces one. Returns 1 with the reason in CARRY_WHY.
carry_claims() {
  local d="$1" rows="$2" deployments claim class volume from kc=(kubectl --context "$CONTEXT" -n "$NS")
  CARRY_WHY=""
  say "copying the volumes of the coordinator pods into $d/instance-pvc"
  if ! deployments="$("${kc[@]}" get deployment -l micold.dev/instance -o name 9>&- 2>/dev/null)" \
    || { [ -n "$deployments" ] && ! "${kc[@]}" scale -l micold.dev/instance deployment --replicas=0 9>&- >/dev/null; } \
    || ! "${kc[@]}" delete pod -l micold.dev/instance --ignore-not-found --wait=false 9>&- >/dev/null || ! pods_gone micold.dev/instance; then
    CARRY_WHY="the pods did not stop"
  fi
  while [ -z "$CARRY_WHY" ] && IFS='|' read -r claim class volume; do
    from="$(kubectl --context "$CONTEXT" get pv "$volume" -o 'jsonpath={.spec.hostPath.path}{.spec.local.path}' 9>&- 2>/dev/null </dev/null)" || from=""
    [ -n "$from" ] || { CARRY_WHY="the volume of $claim (class $class) is not a directory of the node"; break; }
    # shellcheck disable=SC2016 # expanded by the node's shell
    "$CONTAINER_RT" exec "$CLUSTER-control-plane" sh -ec 'grep -q " $1 " /proc/mounts; to="$1/instance-pvc/$2"; mkdir -p "$to"; rm -rf "$to/volume.new"; cp -a "$3" "$to/volume.new"; rm -rf "$to/volume"; mv "$to/volume.new" "$to/volume"' \
      sh "$NODE_DATA" "$claim" "$from" 9>&- >/dev/null </dev/null || CARRY_WHY="could not copy the volume of $claim"
  done <<<"$rows"
  [ -z "$CARRY_WHY" ]
}
# data_mounts: the node's mounts, as `<path in the node>=<directory of the host>` lines.
NODE_DATA=/var/micold-local
data_mounts() { "$CONTAINER_RT" inspect -f '{{range .Mounts}}{{.Destination}}={{.Source}}{{"\n"}}{{end}}' "$CLUSTER-control-plane" 9>&- 2>/dev/null || true; }
# use_mounted_data: DATA_REQ becomes the directory the running cluster mounts, when that is another one: `down` keeps the dump and
# the volumes where the cluster's own are, whatever MICOLD_LOCAL_DATA_DIR says now (BUG-2829).
use_mounted_data() {
  local mounted
  mounted="$(data_mounts | sed -n "s|^$NODE_DATA=||p" | head -1)"
  [ -n "$mounted" ] && [ "$mounted" != "$(cd "$DATA_REQ" 2>/dev/null && pwd -P)" ] || return 0
  if [ ! -d "$mounted" ]; then
    say "cluster $CLUSTER keeps its data in $mounted, which is not there; nothing was deleted (mise run local-stack-reset discards the cluster and the data)" >&2
    return 1
  fi
  say "cluster $CLUSTER keeps its data in $mounted, not in $DATA_REQ: using $mounted"
  DATA_REQ="$mounted"
}
# pods_gone <selector>: no pod carries the labels within two minutes.
pods_gone() {
  local left
  for _ in $(seq 1 60); do
    left="$(kubectl --context "$CONTEXT" -n "$NS" get pod -l "$1" -o name 9>&- 2>/dev/null)" && [ -z "$left" ] && return 0
    sleep 2
  done
  return 1
}

# remove-old-layout [--yes] (FR-027): only the old-layout paths of a verified migration.
if [ "$CMD" = remove-old-layout ]; then
  [ -d "$DATA_REQ" ] || { say "nothing to remove: no data directory $DATA_REQ"; exit 0; }
  DATA="$(cd "$DATA_REQ" && pwd -P)"
  migrate_remove_old "$DATA" "${2:-}"
  exit 0
fi

if [ "$CMD" != up ]; then
  if [ "$CMD" = down ] && kind get clusters 9>&- 2>/dev/null | grep -qx "$CLUSTER"; then
    use_mounted_data || exit 1
    if [ -e "$DATA_REQ/.restore-failed" ]; then
      say "the last restore failed, so the database in cluster $CLUSTER is half restored: not dumping it (the dumps in $DATA_REQ/dumps are untouched)"
      rm -f "$DATA_REQ/.restore-failed"
    else
      keep_state "$DATA_REQ" || exit 1
    fi
  fi
  kind delete cluster --name "$CLUSTER" 9>&- || { say "kind could not delete cluster $CLUSTER" >&2; exit 1; }
  if [ "$CMD" = reset ]; then reset_data; else say "deleted cluster $CLUSTER; its data stays in $DATA_REQ"; fi
  exit 0
fi

# Classify the directory before anything is written (contracts/data-layout-migration.md): the old
# sidecar layout is carried over (M2), after a preflight that changes nothing; a foreign directory, or
# old-looking directories with neither an old database nor a daemon.toml, is refused with no change.
unwritable() { say "data directory $DATA_REQ is not writable: $*" >&2; exit 1; }
MIGRATE=0
if [ -d "$DATA_REQ" ]; then
  have="$(cd "$DATA_REQ" && pwd -P)" || unwritable "cannot resolve it"
  class="$(migrate_classify "$have")"
  if [ "$class" = old ] || { [ "$class" = both ] && [ "$(cat "$have/migration/state" 2>/dev/null)" != verified ]; }; then
    MIGRATE=1
    migrate_preflight "$have"
  elif [ "$class" = foreign ]; then
    entries="$(ls -A "$have" | grep -v '^\.probe\.' || true)"
    say "$have is not a local-stack data directory (found: $(printf '%s\n' "$entries" | head -5 | sed ':a;N;$!ba;s/\n/, /g')); choose another MICOLD_LOCAL_DATA_DIR." >&2
    exit 1
  fi
fi
err="$(mkdir -p "$DATA_REQ" 2>&1 && chmod 700 "$DATA_REQ" 2>&1)" || unwritable "$err"
DATA="$(cd "$DATA_REQ" && pwd -P)" || unwritable "cannot resolve it"
echo pods-v1 >"$DATA/layout" 2>/dev/null || unwritable "cannot write the layout file"
# One directory per writer; an existing one is only made writable again, never emptied. dumps is
# sticky and world-writable (the CronJob's database user and the host both write there).
for sub in dumps orchestrator-pvc instance-pvc $(seq -f 'daemon-pvc-%g' 0 $((DAEMONS - 1))); do
  mode=777; [ "$sub" = dumps ] && mode=1777
  err="$(mkdir -p "$DATA/$sub" 2>&1 && chmod "$mode" "$DATA/$sub" 2>&1)" || unwritable "$err"
done
probe="$(mktemp "$DATA/.probe.XXXXXX" 2>&1)" || unwritable "$probe"
rm -f "$probe"
[ "$MIGRATE" != 1 ] || migrate_begin
# The CA and the link certificate: made once, kept (FR-004), so a recreated cluster trusts the same CA.
SECRETS="$DATA/secrets"
secrets_init "$SECRETS" || unwritable "cannot make the generated secrets (is openssl working?)"
CA_SHA="$(secrets_ca_sha256 "$SECRETS")"

# The CloudNativePG manifest: fetched through the pinned installer if missing, before any change to a
# cluster (FR-019).
CNPG_MANIFEST="${KUBE_MANIFESTS_DEST:-$HOME/.local/share/micold-kube}/cloudnative-pg.yaml"
if [ ! -s "$CNPG_MANIFEST" ]; then
  if ! reason="$("$ROOT/scripts/install-kube-tools.sh" cloudnative-pg 9>&- 2>&1)" || [ ! -s "$CNPG_MANIFEST" ]; then
    url="$("$ROOT/scripts/install-kube-tools.sh" --print-pins 9>&- 2>/dev/null | awk '$1 == "cloudnative-pg" { print $4 }')"
    say "cannot get the CloudNativePG manifest (${url:-unknown url}): $(printf '%s' "$reason" | tail -n 1); check the network and run it again, or run scripts/install-kube-tools.sh cloudnative-pg" >&2
    exit 1
  fi
fi

forwards=()
stop() {
  local rc=$? pid
  trap - INT TERM EXIT
  for pid in "${forwards[@]}"; do kill "$pid" 2>/dev/null || true; done
  for pid in "${forwards[@]}"; do wait "$pid" 2>/dev/null || true; done
  if migrate_on_exit "${1:-$rc}"; then
    :
  elif [ "${MICOLD_LOCAL_EPHEMERAL:-0}" = 1 ]; then
    if keep_state "$DATA"; then kind delete cluster --name "$CLUSTER" || true; fi
  else
    say "kept cluster $CLUSTER (mise run local-stack-down removes it; mise run local-stack-reset also removes $DATA)"
  fi
  say "stopped"
}
trap 'stop 130; exit 130' INT TERM
trap stop EXIT

# The carry-over stops and deletes the old cluster first; from `quiesced` on the cluster is ours.
[ "$MIGRATE" != 1 ] || migrate_quiesce
reuse=0
if kind get clusters | grep -qx "$CLUSTER"; then
  if [ -e "$DATA/.restore-failed" ]; then
    say "the restore into cluster $CLUSTER failed earlier and its database is half restored; run mise run local-stack-down (it deletes the cluster without dumping it), then rerun" >&2
    exit 1
  fi
  reuse=1
  say "reusing cluster $CLUSTER"
  # A cluster from before #2071, or one made for another MICOLD_LOCAL_DATA_DIR, would run without
  # this data (FR-009).
  mounts="$(data_mounts)"
  if ! printf '%s\n' "$mounts" | grep -qxF "$NODE_DATA=$DATA"; then
    say "cluster $CLUSTER has no data mount for $DATA; run mise run local-stack-down, then rerun" >&2
    exit 1
  fi
  # A host reboot, or a runtime restart, leaves the node container stopped (FR-008): start it and
  # wait for the API server; the data stays either way.
  if [ "$("$CONTAINER_RT" inspect -f '{{.State.Running}}' "$CLUSTER-control-plane" 9>&- 2>/dev/null || true)" != true ]; then
    say "the node of cluster $CLUSTER is stopped; starting it"
    # The API server's published port can change with the restart: refresh the kubeconfig, then
    # wait (bounded) until the API answers, since kubectl wait fails at once on a refused connection.
    ready=0
    if "$CONTAINER_RT" start "$CLUSTER-control-plane" 9>&- >/dev/null && kind export kubeconfig --name "$CLUSTER" 9>&-; then
      for _ in $(seq 1 60); do
        kubectl --context "$CONTEXT" get --raw /readyz >/dev/null 2>&1 && { ready=1; break; }
        sleep 2
      done
    fi
    if [ "$ready" != 1 ] || ! kubectl --context "$CONTEXT" wait node --all --for=condition=Ready --timeout=120s 9>&-; then
      say "the node of cluster $CLUSTER did not become Ready; run mise run local-stack-down, then rerun (your data in $DATA is kept)" >&2
      exit 1
    fi
  fi
else
  rm -f "$DATA/.restore-failed"
  kind_config="$(mktemp)"
  sed "s|__MICOLD_LOCAL_DATA_DIR__|$DATA|" "$ROOT/deploy/kind/local.yaml" >"$kind_config"
  # --retain keeps a node that failed to start, so its log can say why; it is deleted after.
  if ! kind create cluster --retain --name "$CLUSTER" --config "$kind_config" 9>&-; then
    node="$CLUSTER-control-plane"
    say "kind could not start the node $node; its last log lines:" >&2
    "$CONTAINER_RT" logs --tail 40 "$node" 9>&- >&2 2>&1 || true
    if [ "$CONTAINER_RT" = podman ] && [ "$(id -u)" != 0 ]; then
      say "rootless podman: kind needs the cpu, memory and pids cgroup controllers delegated to your user." >&2
      say "  delegated now: $(cat "/sys/fs/cgroup/user.slice/user-$(id -u).slice/user@$(id -u).service/cgroup.controllers" 2>/dev/null || echo unknown)" >&2
      say "  fix once: https://kind.sigs.k8s.io/docs/user/rootless/ (Delegate=yes), or run: systemd-run --scope --user -p Delegate=yes mise run local-stack" >&2
    fi
    kind delete cluster --name "$CLUSTER" >/dev/null 2>&1 || true
    rm -f "$kind_config"
    exit 1
  fi
  rm -f "$kind_config"
fi

# BUG-2829: the claims of listener-made pods (class micold-instances) are provisioned by kind's local-path
# provisioner under <its directory>/<namespace>: a link to the data directory, so a new cluster finds them.
instance_link="/var/local-path-provisioner/$NS"
if ! err="$("$CONTAINER_RT" exec "$CLUSTER-control-plane" sh -c "mkdir -p /var/local-path-provisioner && ln -sfnT $NODE_DATA/instance-pvc $instance_link" 9>&- 2>&1)"; then
  say "cannot link $instance_link in the node to $DATA/instance-pvc: $err" >&2
  exit 1
fi

# The carry-over's phases that need only the new cluster (quiesced, copied, dumped); a daemon whose
# count was raised after a verified migration is carried now (FR-024).
[ "$MIGRATE" != 1 ] || migrate_cluster_phases
migrate_late_daemons
# A migration before `restored` installs as on a new cluster, whatever the cluster's age.
if [ "$MIGRATE" = 1 ] && ! mig_done restored; then reuse=0; fi

# #2473: with MICOLD_E2E_PREBUILT=1 (CI's `kube-prod-e2e` shard `local`) the orchestrator, daemon and fake GitHub images
# are the ones its `e2e-images` job built, tagged here; the web image is built here either way.
e2e_image orchestrator micold-orchestrator:local "$CONTAINER_RT" build -f "$ROOT/Dockerfile.orchestrator" -t micold-orchestrator:local "$ROOT" 9>&-
e2e_image daemon micold-daemon:local "$CONTAINER_RT" build -f "$ROOT/Dockerfile.orchestrator" --target daemon -t micold-daemon:local "$ROOT" 9>&-
# #2190: every binary the daemon starts (git, gh, claude) is in the image the sidecars run.
MICOLD_SMOKE_DAEMON_IMAGE=micold-daemon:local "$ROOT/scripts/image-smoke.sh" 9>&-
"$CONTAINER_RT" build -f "$ROOT/Dockerfile.web" --build-arg "EXPO_PUBLIC_ORCHESTRATOR_URL=ws://127.0.0.1:$API_PORT/api/ws" -t micold-web:local "$ROOT" 9>&-
kind_load_image "$CLUSTER" micold-orchestrator:local 9>&-
kind_load_image "$CLUSTER" micold-web:local 9>&-
kind_load_image "$CLUSTER" micold-daemon:local 9>&-
# pullPolicy: Never runs only what the node's CRI lists under the chart's exact name: check it now,
# rather than leaving a pod in ErrImageNeverPull. kind_load_image already waited for each (#2469).
node_images="$("$CONTAINER_RT" exec "$CLUSTER-control-plane" crictl images 9>&- 2>/dev/null || true)"
for img in micold-orchestrator micold-web micold-daemon; do
  if ! printf '%s\n' "$node_images" | grep -Eq "^docker.io/library/$img[[:space:]]+local[[:space:]]"; then
    say "the node has no docker.io/library/$img:local after kind load; it holds:" >&2
    printf '%s\n' "$node_images" | grep -i micold >&2 || say "  (no micold images)" >&2
    kind_node_image_evidence "$CLUSTER" "docker.io/library/$img:local" 9>&- >&2
    exit 1
  fi
done

# MICOLD_LOCAL_DEMO=1: the chart seeds the demo project (tests only, BUG-2093).
# MICOLD_LOCAL_FAKES=1: a stand-in `claude` and a fake GitHub for scripts/local-stack-session-probe.sh (tests only, #2115).
KC=(kubectl --context "$CONTEXT")
FAKES_VALUES=""
kubectl "${KC[@]:1}" create namespace "$NS" --dry-run=client -o yaml 9>&- | "${KC[@]}" apply -f - 9>&-
if [ "${MICOLD_LOCAL_FAKES:-}" = 1 ]; then
  FAKES_VALUES="$CHART/ci/local-fakes.yaml"
  # The fake GitHub (#2126): REST, GraphQL and git over HTTP as Service fake-github:8080, which
  # ci/local-fakes.yaml points the orchestrator and the daemons at. Up before the release, so the
  # first clone finds it.
  e2e_image fake-github micold-fake-github:local "$CONTAINER_RT" build -f "$ROOT/Dockerfile.orchestrator" --target fake-github -t micold-fake-github:local "$ROOT" 9>&-
  kind_load_image "$CLUSTER" micold-fake-github:local 9>&-
  "${KC[@]}" -n "$NS" apply -f "$ROOT/deploy/e2e/fake-github.yaml" 9>&-
  "${KC[@]}" -n "$NS" wait pod/fake-github --for=condition=Ready --timeout=120s 9>&-
fi
DEMO_SET=""
[ "${MICOLD_LOCAL_DEMO:-}" != 1 ] || DEMO_SET="daemons.demo=true"

# The CloudNativePG operator and the generated Secrets (from files, through pipes; no value is an argument).
"${KC[@]}" apply --server-side --force-conflicts -f "$CNPG_MANIFEST" 9>&- >/dev/null
"${KC[@]}" -n cnpg-system wait deployment/cnpg-controller-manager --for=condition=Available --timeout=300s 9>&-
secrets_apply "$SECRETS" --context "$CONTEXT" -n "$NS" 9>&-
# #2722: coordinator pods are signed in to Claude Code with the owner's long-lived token, when saved.
CLAUDE_SET=()
if [ "$(secrets_claude_apply "$SECRETS" --context "$CONTEXT" -n "$NS" 9>&-)" = yes ]; then
  CLAUDE_SET=(--set-json 'daemonTemplates.default.allowedSecrets=[{"signIn":"claude"}]')
else
  say "coordinator pods are not signed in to Claude Code: run \`claude setup-token\` and save the token in $SECRETS/claude-token (mode 600), then run this again"
fi
# #2689 (FR-020): the provisioner (backend crd) is on in ci/overlays/local.yaml. helm installs crds/
# only on a first install and never upgrades them, so they are applied before every release; the CA
# and link Secrets it needs are secrets_apply's micold-ca and micold-link-tls.
"${KC[@]}" apply --server-side --force-conflicts -f "$CHART/crds/" 9>&- >/dev/null

diagnose() {
  # Say why before the trap tears anything down: pods, their events and the last logs.
  "${KC[@]}" -n "$NS" get pods -o wide || true
  "${KC[@]}" -n "$NS" describe pods | tail -n 80 || true
  "${KC[@]}" -n "$NS" logs --all-containers --prefix --tail 40 -l app.kubernetes.io/instance="$RELEASE" || true
}
# install <daemon count>: the production chart with the local overlay (FR-002). MICOLD_LOCAL_START_GATE
# (`warn` or `block`, #2449) sets daemons.startGateMode; unset keeps the chart default (the daemon's `warn`, `block` from M5 of #2286).
# MICOLD_LOCAL_RELINK_SECS (tests only, BUG-2829) sets provisioner.crd.relinkSeconds.
install() {
  local stopped=()
  # #2657 M4: no orchestrator on the new, empty database before its restore: at start it deletes
  # every GitHub/Jira/upstream token value file (carried in orchestrator-pvc) whose row is missing.
  [ "${2:-}" != stopped ] || stopped=(--set orchestrator.replicas=0)
  if ! helm upgrade --install "$RELEASE" "$CHART" --kube-context "$CONTEXT" --namespace "$NS" --create-namespace \
    -f "$CHART/ci/prod.yaml" -f "$CHART/ci/overlays/local.yaml" ${FAKES_VALUES:+-f "$FAKES_VALUES"} \
    --set "daemons.count=$1" --set "daemons.enroll.caSha256=$CA_SHA" ${DEMO_SET:+--set "$DEMO_SET"} ${MICOLD_LOCAL_START_GATE:+--set "daemons.startGateMode=$MICOLD_LOCAL_START_GATE"} ${MICOLD_LOCAL_RELINK_SECS:+--set "provisioner.crd.relinkSeconds=$MICOLD_LOCAL_RELINK_SECS"} --set capabilityChecks=true ${CLAUDE_SET[@]+"${CLAUDE_SET[@]}"} ${stopped[@]+"${stopped[@]}"} --wait --timeout "${MICOLD_LOCAL_HELM_TIMEOUT:-10m}" 9>&-; then
    diagnose
    exit 1
  fi
}
primary_pod() { "${KC[@]}" -n "$NS" get pod -l "cnpg.io/cluster=$RELEASE-db,cnpg.io/instanceRole=primary" -o name 9>&- 2>/dev/null | head -1; }
# restore_dump <file>: into the new, empty database, with the orchestrator stopped.
restore_dump() {
  local dump="$1" pod
  "${KC[@]}" -n "$NS" wait "cluster.postgresql.cnpg.io/$RELEASE-db" --for=condition=Ready --timeout=10m 9>&- || { diagnose; exit 1; }
  pod="$(primary_pod)"
  [ -n "$pod" ] || { say "no primary database pod to restore $dump into" >&2; diagnose; exit 1; }
  say "restoring the database from $dump"
  # A dump the last `down` took is what the user stopped with; any other is a periodic snapshot (the
  # CronJob, every 10 minutes) and what happened since it is lost.
  if [ "$(basename "$dump")" != "$(cat "$DATA/dumps/LAST_DOWN" 2>/dev/null)" ]; then
    local age=$(( ($(date +%s) - $(stat -c %Y "$dump" 2>/dev/null || date +%s)) / 60 ))
    say "WARNING: $dump is a periodic snapshot, not a dump taken at down: $age minutes old; changes since then are lost" >&2
  fi
  "${KC[@]}" -n "$NS" scale "deployment/$RELEASE-orchestrator" --replicas=0 9>&-
  if ! "${KC[@]}" -n "$NS" exec -i "$pod" -c postgres -- pg_restore --clean --if-exists --no-owner --no-acl --role=app -d app 9>&- <"$dump"; then
    # The orchestrator stays at 0 replicas: nothing may run on a half-restored database.
    echo "$dump" >"$DATA/.restore-failed"
    say "pg_restore of $dump failed; the dump is untouched and the orchestrator is left stopped on a half-restored database. Run mise run local-stack-down (it deletes this new cluster without dumping it), then rerun." >&2
    exit 1
  fi
  "${KC[@]}" -n "$NS" scale "deployment/$RELEASE-orchestrator" --replicas=1 9>&-
  "${KC[@]}" -n "$NS" rollout status "deployment/$RELEASE-orchestrator" --timeout 5m 9>&-
}
# enroll: tokens for the daemons not yet enrolled, as the Secret micold-daemon-tokens, through a
# temporary forward of the API (the real forwards start after the last restart).
enroll() {
  local manifest="" ok=0 i
  [ "$DAEMONS" != 0 ] || return 0
  "${KC[@]}" -n "$NS" port-forward "deployment/$RELEASE-orchestrator" "$API_PORT:8730" 9>&- &
  forwards=("$!")
  for i in $(seq 30); do
    # A forward to a pod that restarted is gone: start it again.
    if ! kill -0 "${forwards[0]}" 2>/dev/null; then
      "${KC[@]}" -n "$NS" port-forward "deployment/$RELEASE-orchestrator" "$API_PORT:8730" 9>&- &
      forwards=("$!")
      sleep 1
    fi
    if manifest="$(node "$ROOT/scripts/local-stack-enroll.mjs" --api "$API_PORT" --count "$DAEMONS" --namespace "$NS" 9>&- 2>"$DATA/.enroll.err")" \
      && printf '%s' "$manifest" | "${KC[@]}" -n "$NS" apply -f - 9>&- >/dev/null; then ok=1; break; fi
    sleep 2
  done
  kill "${forwards[@]}" 2>/dev/null || true; wait "${forwards[@]}" 2>/dev/null || true; forwards=()
  if [ "$ok" != 1 ]; then
    say "could not enroll the daemons: $(tail -n 1 "$DATA/.enroll.err" 2>/dev/null)" >&2
    rm -f "$DATA/.enroll.err"
    diagnose
    exit 1
  fi
  rm -f "$DATA/.enroll.err"
}

if [ "$reuse" = 1 ]; then
  # A `down` that was killed while it copied volumes left both at 0 replicas, which reads as rolled out (BUG-2829).
  start_control
  # The orchestrator is already running (after a node restart it may still be restarting while the
  # cluster DNS comes back): wait for the database and it, enroll, then one install. Its container may
  # still be restarting after the rollout reads complete, so enroll retries for up to a minute.
  "${KC[@]}" -n "$NS" wait "cluster.postgresql.cnpg.io/$RELEASE-db" --for=condition=Ready --timeout=10m 9>&- || { diagnose; exit 1; }
  "${KC[@]}" -n "$NS" rollout status "deployment/$RELEASE-orchestrator" --timeout 5m 9>&-
  enroll
  install "$DAEMONS"
  # Same tags as before: only a restart makes the pods run the images just loaded.
  "${KC[@]}" -n "$NS" rollout restart deployment
  "${KC[@]}" -n "$NS" rollout restart statefulset
  "${KC[@]}" -n "$NS" rollout status deployment --timeout 5m
  "${KC[@]}" -n "$NS" rollout status statefulset --timeout 5m
else
  # A new cluster: the database and the orchestrator first (no daemon pod needs a token yet), the
  # newest dump restored when there is one, then the tokens, then the daemons.
  newest="$(ls -1 "$DATA"/dumps/app-*.dump 2>/dev/null | sort | tail -1 || true)"
  if [ "$MIGRATE" = 1 ] || [ -n "$newest" ]; then install 0 stopped; else install 0; fi
  if [ "$MIGRATE" = 1 ]; then
    migrate_restore
  else
    [ -z "$newest" ] || restore_dump "$newest"
  fi
  enroll
  install "$DAEMONS"
fi
# The carry-over's last phases: every carried daemon online, then the lists against the old database.
if [ "$MIGRATE" = 1 ]; then
  migrate_enrolled
  migrate_verified
fi

# #2689 (FR-020): the daemon listener is up before the stack is reported ready.
if ! "${KC[@]}" -n "$NS" rollout status "deployment/$RELEASE-listener" --timeout 5m 9>&-; then
  say "the daemon listener did not become ready" >&2
  kubectl --context "$CONTEXT" -n "$NS" logs --all-containers --prefix --tail 40 "deployment/$RELEASE-listener" || true
  exit 1
fi

# The API listens on the pod's loopback only (no TLS until #1733): a port-forward reaches it there.
"${KC[@]}" -n "$NS" port-forward "deployment/$RELEASE-orchestrator" "$API_PORT:8730" 9>&- &
forwards+=("$!")
"${KC[@]}" -n "$NS" port-forward "service/$RELEASE-web" "$WEB_PORT:8731" 9>&- &
forwards+=("$!")

# #1733: every request needs a token. A one-time local access link (valid ten minutes, single use) made
# in the orchestrator pod's own store signs a browser in, so the `web client` URL carries one (#2270):
# open it once; `mise run local-stack-link` prints another. The probes make their own.
# #2190: Claude Code in the daemon image is not signed in until the user does it once; the sign-in
# is kept in the daemon's HOME on its volume.
link=""
for _ in 1 2 3 4 5; do
  link="$("$ROOT/scripts/local-stack-link.sh" 9>&- 2>/dev/null)" && [ -n "$link" ] && break
  link=""; sleep 2
done
migrate_summary
say "orchestrator ws://127.0.0.1:$API_PORT/api/ws"
say "data          $DATA"
if [ -n "$link" ]; then
  say "web client    http://127.0.0.1:$WEB_PORT/?link=$link  (open this to sign in: one-time, ten minutes; mise run local-stack-link prints another; Ctrl+C stops the forwards and keeps the cluster; MICOLD_LOCAL_EPHEMERAL=1 deletes it)"
else
  say "web client    http://127.0.0.1:$WEB_PORT  (no sign-in link could be made; run mise run local-stack-link when the orchestrator pod is ready; Ctrl+C stops the forwards and keeps the cluster; MICOLD_LOCAL_EPHEMERAL=1 deletes it)"
fi
for i in $(seq 0 $((DAEMONS - 1))); do
  say "sign in      kubectl --context $CONTEXT -n $NS exec -it pod/$RELEASE-daemon-$i -c daemon -- claude auth login   (local-$i, once; kept in $DATA/daemon-pvc-$i)"
done
wait -n || true
say "a port-forward exited; stopping"
