#!/usr/bin/env bash
# The local stack in a kind cluster (#1732 M5, #2657): `mise run local-stack` runs this
# (scripts/local-stack/local-stack.sh). The `local` environment of deploy/helmfile.yaml.gotmpl, which is the production chart with
# deploy/environments/prod/micold.yaml and deploy/environments/local/micold.yaml: a CloudNativePG database, the orchestrator Deployment and the
# daemon listener. Daemons are only provisioned pods (#2689): the listener makes one from a DaemonInstance
# when a daemon or a coordinator is added through the client (#2838: no fixed daemons). Creates or reuses the kind cluster micold-local
# (deploy/kind/local.yaml), builds micold-orchestrator:local, micold-daemon:local and micold-web:local,
# `kind load`s them. The cluster publishes the API and the web client on loopback (BUG-2925: extraPortMappings to the
# NodePorts 30730 and 30731), so the command returns once the stack is up. The host data directory
# (mounted into the node at /var/micold-local) holds: dumps/ (the database, dumped at `down` and
# restored at `up` on a new cluster), orchestrator-pvc/, instance-pvc/ (one directory per
# claim of a coordinator or a worker pod, BUG-2829), secrets/ (CA and link
# certificates, kept so a recreated cluster trusts the same CA) and the `layout` file (pods-v1). The owner may put a
# network-policy.yaml there, also before the first start (#3015): what daemon pods can reach; it is read, never written.
# A rerun with the cluster present skips `kind create`,
# checks the node mounts this data directory and publishes these ports (they are set when the cluster is made), still builds, loads and upgrades, then restarts the
# workloads so the new images run: the orchestrator first, and only then is the new daemon image loaded and the rest restarted,
# so a failed upgrade leaves no daemon newer than the orchestrator (#3161). What the owner changed in a DaemonTemplate with
# `kubectl edit` is kept. A directory that is not a local-stack data directory (the old sidecar
# layout included) is refused. One run at a time: a flock on ${XDG_RUNTIME_DIR:-/tmp}/micold-local.lock, taken first.
#
#   MICOLD_LOCAL_API_PORT     the API's loopback port (8730)
#   MICOLD_LOCAL_WEB_PORT     the web client's loopback port (8731)
#   MICOLD_LOCAL_PUBLIC_URL   an https://host[:port] that a proxy on this computer forwards to the web port (#3530, unset):
#                             the web server then forwards the API, and that origin is allowed beside the loopback ones
#   MICOLD_LOCAL_DATA_DIR     the host data directory (${XDG_DATA_HOME:-$HOME/.local/share}/micold/local-stack)
#   MICOLD_LOCAL_FAKES=1      a stand-in `claude` and a fake GitHub for the provisioned daemons (tests only, #2115)
#   MICOLD_LOCAL_EPHEMERAL=1  stay, and on Ctrl+C or TERM dump the database and delete the cluster (the data directory stays)
#   MICOLD_LOCAL_KEEP         ignored: keeping the cluster is the default
#
# Subcommands (FR-006, FR-010, FR-015), under the same lock, idempotent (exit 0 with nothing there):
#   down   start a stopped node, dump the database into dumps/ and copy coordinators' volumes of an older cluster into instance-pvc/ (refused, nothing deleted, when either fails), delete the cluster; the data directory stays (`mise run local-stack-down`). Both go to the directory the cluster mounts, also when MICOLD_LOCAL_DATA_DIR names another
#   reset  delete the cluster and the data directory, without sudo (`mise run local-stack-reset`)
#
# Needs a container runtime (docker, else podman; MICOLD_CONTAINER_RUNTIME picks, scripts/lib/container-runtime.sh),
# kind, kubectl, helm, helmfile, openssl and node (scripts/dev/install-kube-tools.sh pins kind, kubectl, helm and helmfile).

set -euo pipefail

ROOT="$(cd "$(dirname "$0")/../.." && pwd)"
CLUSTER=micold-local
CONTEXT="kind-$CLUSTER"
NS=micold
RELEASE=micold
export MICOLD_LOCAL_CONTEXT="$CONTEXT" MICOLD_LOCAL_NAMESPACE="$NS" MICOLD_LOCAL_RELEASE="$RELEASE"
API_PORT="${MICOLD_LOCAL_API_PORT:-8730}"
WEB_PORT="${MICOLD_LOCAL_WEB_PORT:-8731}"
say() { echo "local-stack: $*"; }

CMD="${1:-up}"
case "$CMD" in
  up | down | reset) ;;
  *) say "unknown subcommand $CMD (down or reset, or none to start the stack)" >&2; exit 2 ;;
esac

# Fixed daemons are gone (#2838): MICOLD_LOCAL_DAEMONS is refused, so a script that still sets it is told why.
if [ "$CMD" = up ] && [ -n "${MICOLD_LOCAL_DAEMONS:-}" ]; then
  say "MICOLD_LOCAL_DAEMONS is not supported: daemons are provisioned pods, added through the client (#2838)" >&2
  exit 2
fi

# #3530: one exact https origin, and nothing else, so that no other can be allowed by it.
PUBLIC_URL="${MICOLD_LOCAL_PUBLIC_URL:-}"
PUBLIC_URL="${PUBLIC_URL%/}"
if [ "$CMD" = up ] && [ -n "${MICOLD_LOCAL_PUBLIC_URL:-}" ] && ! [[ "$PUBLIC_URL" =~ ^https://[A-Za-z0-9.-]+(:[0-9]{1,5})?$ ]]; then
  say "MICOLD_LOCAL_PUBLIC_URL=$MICOLD_LOCAL_PUBLIC_URL is not an address like https://myhost.example.net or https://myhost.example.net:8443 (no path)" >&2
  exit 2
fi

# One run at a time, before anything else is run or written (FR-014). The kernel drops the lock when
# the script exits or dies. Background children, and kind and the runtime (rootless podman's conmon
# and pause processes outlive the call), run with 9>&- so they never hold it.
exec 9>"${XDG_RUNTIME_DIR:-/tmp}/micold-local.lock"
flock -n 9 || { say "another local-stack is running; stop it first" >&2; exit 1; }

# shellcheck source=../lib/container-runtime.sh
. "$ROOT/scripts/lib/container-runtime.sh"
# shellcheck source=../lib/local-stack-secrets.sh
. "$ROOT/scripts/lib/local-stack-secrets.sh"
# shellcheck source=../lib/helmfile.sh
. "$ROOT/scripts/lib/helmfile.sh"
# shellcheck source=../lib/e2e-prebuilt.sh
. "$ROOT/scripts/lib/e2e-prebuilt.sh"
detect_container_runtime || {
  say "kind mode needs docker or podman, kind, kubectl, helm, helmfile, openssl and node." >&2
  exit 1
}
tools="kind kubectl helm helmfile openssl node"
[ "$CMD" = up ] || tools=kind
for tool in $tools; do
  command -v "$tool" >/dev/null 2>&1 || {
    say "$tool is not installed (kind mode needs docker or podman, kind, kubectl, helm, helmfile, openssl and node; mise run local-stack fetches kind, kubectl, helm and helmfile; scripts/dev/install-kube-tools.sh installs them too)." >&2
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
    why="the cluster does not answer"
  fi
  if [ -z "$why" ]; then
    pod="$(kubectl --context "$CONTEXT" -n "$NS" get pod -l "cnpg.io/cluster=$RELEASE-db,cnpg.io/instanceRole=primary" -o name 9>&- 2>/dev/null | head -1)"
    [ -n "$pod" ] || why="the database has no primary pod"
  fi
  if [ -z "$why" ] && [ ! -d "$d/dumps" ]; then
    # Only a directory of this layout, or an empty or absent one, is made one: a cluster of before the data directory was mounted
    # is given $DATA_REQ unchecked, and what is there is not ours to write a layout file into.
    if [ "$(cat "$d/layout" 2>/dev/null)" != pods-v1 ] && [ -n "$(foreign_entries "$d")" ]; then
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
# foreign_entries <dir>: what it holds beside this script's probe files and the owner's network-policy.yaml (#3015), which may be
# there before the first start. In a directory without a layout file, these say that it is not ours.
foreign_entries() { ls -A "$1" 2>/dev/null | grep -v -e '^\.probe\.' -e '^network-policy\.yaml$' || true; }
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

node_stopped() { [ "$("$CONTAINER_RT" inspect -f '{{.State.Running}}' "$CLUSTER-control-plane" 9>&- 2>/dev/null || true)" != true ]; }
# start_node: a host reboot, or a runtime restart, leaves the node container stopped (FR-008): start it and wait (bounded) for
# the API server and the node. The API server's published port can change with the restart, so the kubeconfig is refreshed,
# and /readyz is polled, since kubectl wait fails at once on a refused connection.
start_node() {
  local ready=0
  say "the node of cluster $CLUSTER is stopped; starting it"
  if "$CONTAINER_RT" start "$CLUSTER-control-plane" 9>&- >/dev/null && kind export kubeconfig --name "$CLUSTER" 9>&-; then
    for _ in $(seq 1 60); do
      kubectl --context "$CONTEXT" get --raw /readyz >/dev/null 2>&1 && { ready=1; break; }
      sleep 2
    done
  fi
  [ "$ready" = 1 ] && kubectl --context "$CONTEXT" wait node --all --for=condition=Ready --timeout=120s 9>&-
}
primary_pod() { kubectl --context "$CONTEXT" -n "$NS" get pod -l "cnpg.io/cluster=$RELEASE-db,cnpg.io/instanceRole=primary" -o name 9>&- 2>/dev/null | head -1; }
# db_answers: after a node start, the database's primary accepts connections (bounded). The pod's Ready condition can still be the
# one from before the stop, so postgres itself is asked. No database release, nothing to wait for. A database that never answers
# is for dump_db to report.
db_answers() {
  local pod
  kubectl --context "$CONTEXT" -n "$NS" get "cluster.postgresql.cnpg.io/$RELEASE-db" -o name 9>&- >/dev/null 2>&1 || return 0
  for _ in $(seq 1 60); do
    pod="$(primary_pod)" || pod=""
    [ -z "$pod" ] || ! kubectl --context "$CONTEXT" -n "$NS" exec "$pod" -c postgres -- pg_isready -q 9>&- >/dev/null 2>&1 || return 0
    sleep 2
  done
}

if [ "$CMD" != up ]; then
  if [ "$CMD" = down ] && grep -qx "$CLUSTER" <<<"$(kind get clusters 9>&- 2>/dev/null)"; then
    use_mounted_data || exit 1
    if [ -e "$DATA_REQ/.restore-failed" ]; then
      say "the last restore failed, so the database in cluster $CLUSTER is half restored: not dumping it (the dumps in $DATA_REQ/dumps are untouched)"
      rm -f "$DATA_REQ/.restore-failed"
    else
      # A stopped node cannot be dumped, and `up` refuses to start one without the port mappings (BUG-2925): start it here.
      # Without kubectl, keep_state says why nothing can be dumped.
      if command -v kubectl >/dev/null 2>&1 && node_stopped; then
        start_node || { say "the node of cluster $CLUSTER did not become Ready; nothing was deleted (free the published ports or fix what the runtime reported above, then rerun; mise run local-stack-reset discards the cluster and the data)" >&2; exit 1; }
        db_answers
      fi
      keep_state "$DATA_REQ" || exit 1
    fi
  fi
  kind delete cluster --name "$CLUSTER" 9>&- || { say "kind could not delete cluster $CLUSTER" >&2; exit 1; }
  if [ "$CMD" = reset ]; then reset_data; else say "deleted cluster $CLUSTER; its data stays in $DATA_REQ"; fi
  exit 0
fi

# A directory that is not a local-stack data directory (the old sidecar layout had no `layout` file) is refused with no change.
unwritable() { say "data directory $DATA_REQ is not writable: $*" >&2; exit 1; }
if [ -d "$DATA_REQ" ]; then
  have="$(cd "$DATA_REQ" && pwd -P)" || unwritable "cannot resolve it"
  entries="$(foreign_entries "$have")"
  if [ -n "$entries" ] && [ "$(cat "$have/layout" 2>/dev/null)" != pods-v1 ]; then
    say "$have is not a local-stack data directory (found: $(printf '%s\n' "$entries" | head -5 | sed ':a;N;$!ba;s/\n/, /g')); choose another MICOLD_LOCAL_DATA_DIR." >&2
    exit 1
  fi
fi
err="$(mkdir -p "$DATA_REQ" 2>&1 && chmod 700 "$DATA_REQ" 2>&1)" || unwritable "$err"
DATA="$(cd "$DATA_REQ" && pwd -P)" || unwritable "cannot resolve it"
echo pods-v1 >"$DATA/layout" 2>/dev/null || unwritable "cannot write the layout file"
# One directory per writer; an existing one is only made writable again, never emptied. dumps is
# sticky and world-writable (the CronJob's database user and the host both write there).
for sub in dumps orchestrator-pvc instance-pvc; do
  mode=777; [ "$sub" = dumps ] && mode=1777
  err="$(mkdir -p "$DATA/$sub" 2>&1 && chmod "$mode" "$DATA/$sub" 2>&1)" || unwritable "$err"
done
probe="$(mktemp "$DATA/.probe.XXXXXX" 2>&1)" || unwritable "$probe"
rm -f "$probe"
# The CA and the link certificate: made once, kept (FR-004), so a recreated cluster trusts the same CA.
SECRETS="$DATA/secrets"
secrets_init "$SECRETS" || unwritable "cannot make the generated secrets (is openssl working?)"

# The CloudNativePG chart: fetched through the pinned installer if missing, before any change to a
# cluster (FR-019).
CNPG_CHART="$("$ROOT/scripts/dev/install-kube-tools.sh" --path cloudnative-pg)"
if [ ! -s "$CNPG_CHART" ]; then
  if ! reason="$("$ROOT/scripts/dev/install-kube-tools.sh" cloudnative-pg 9>&- 2>&1)" || [ ! -s "$CNPG_CHART" ]; then
    url="$("$ROOT/scripts/dev/install-kube-tools.sh" --print-pins 9>&- 2>/dev/null | awk '$1 == "cloudnative-pg" { print $4 }')"
    say "cannot get the CloudNativePG chart (${url:-unknown url}): $(printf '%s' "$reason" | tail -n 1); check the network and run it again, or run scripts/dev/install-kube-tools.sh cloudnative-pg" >&2
    exit 1
  fi
fi

# The owner's choice of what daemon pods can reach (#3015, FR-016). Rendered here once, so that a file that is not valid stops the
# start with the chart's message before an image is built or a cluster, running or not, is touched.
POLICY_FILE="$DATA/network-policy.yaml"
POLICY=()
if [ -e "$POLICY_FILE" ]; then
  POLICY=(--state-values-set "networkPolicyFile=$POLICY_FILE")
  if ! reason="$(helmfile_template local "$CONTEXT" "$NS" -l tier=app "${POLICY[@]}" 9>&- 2>&1 >/dev/null)"; then
    printf '%s\n' "$reason" >&2
    say "$POLICY_FILE is not valid, see the message above; nothing was changed" >&2
    exit 1
  fi
fi

# owned: the cluster is this run's to stop. Not before a kept cluster has passed the checks: a refused one is left as it is.
owned=0
stop() {
  trap - INT TERM EXIT
  if [ "$owned" = 1 ]; then
    if [ "${MICOLD_LOCAL_EPHEMERAL:-0}" = 1 ]; then
      if keep_state "$DATA"; then kind delete cluster --name "$CLUSTER" || true; fi
      say "stopped"
    else
      say "kept cluster $CLUSTER (mise run local-stack-down removes it; mise run local-stack-reset also removes $DATA)"
    fi
  fi
}
trap 'stop; exit 130' INT TERM
trap stop EXIT

# in_use <port>: whether something already listens on 127.0.0.1:<port>.
in_use() { (exec 3<>"/dev/tcp/127.0.0.1/$1") 2>/dev/null; }
# check_ports: the node publishes both ports, so they must be free before it is created or started. A running node holds them.
check_ports() {
  local port holder bad=0
  for port in "$API_PORT" "$WEB_PORT"; do
    if in_use "$port"; then
      holder="$(ss -ltnp "sport = :$port" 2>/dev/null | awk 'NR>1 {print $NF}' | head -1 || true)"
      say "port $port is already in use${holder:+ by $holder}: is another local stack running? Stop it, or set MICOLD_LOCAL_API_PORT and MICOLD_LOCAL_WEB_PORT." >&2
      bad=1
    fi
  done
  return "$bad"
}
# publishes_ports: the node was created with both ports on loopback, to the NodePorts of deploy/environments/local/micold.yaml.
# HostConfig holds them also while the node is stopped.
publishes_ports() {
  local bindings
  bindings="$("$CONTAINER_RT" inspect -f '{{range $p, $b := .HostConfig.PortBindings}}{{range $b}}{{$p}}={{.HostIp}}:{{.HostPort}}{{"\n"}}{{end}}{{end}}' "$CLUSTER-control-plane" 9>&- 2>/dev/null || true)"
  grep -qxF "30730/tcp=127.0.0.1:$API_PORT" <<<"$bindings" && grep -qxF "30731/tcp=127.0.0.1:$WEB_PORT" <<<"$bindings"
}

reuse=0
# #3099: here-strings, not pipes: `grep -q` leaves at its first match, the writer then dies of the broken pipe, and
# pipefail reads that as "no match".
if grep -qx "$CLUSTER" <<<"$(kind get clusters)"; then
  if [ -e "$DATA/.restore-failed" ]; then
    say "the restore into cluster $CLUSTER failed earlier and its database is half restored; run mise run local-stack-down (it deletes the cluster without dumping it), then rerun" >&2
    exit 1
  fi
  reuse=1
  say "reusing cluster $CLUSTER"
  # A cluster from before #2071, or one made for another MICOLD_LOCAL_DATA_DIR, would run without
  # this data (FR-009).
  mounts="$(data_mounts)"
  if ! grep -qxF "$NODE_DATA=$DATA" <<<"$mounts"; then
    say "cluster $CLUSTER has no data mount for $DATA; run mise run local-stack-down, then rerun" >&2
    exit 1
  fi
  # A cluster from before BUG-2925, or one made for other ports: its ports cannot be changed.
  if ! publishes_ports; then
    say "cluster $CLUSTER does not publish 127.0.0.1:$API_PORT and 127.0.0.1:$WEB_PORT; run mise run local-stack-down, then rerun (your data in $DATA is kept)" >&2
    exit 1
  fi
  if node_stopped; then
    check_ports || exit 1
    owned=1
    if ! start_node; then
      say "the node of cluster $CLUSTER did not become Ready; run mise run local-stack-down, then rerun (your data in $DATA is kept)" >&2
      exit 1
    fi
  fi
  owned=1
else
  check_ports || exit 1
  owned=1
  rm -f "$DATA/.restore-failed"
  kind_config="$(mktemp)"
  sed -e "s|__MICOLD_LOCAL_DATA_DIR__|$DATA|" -e "s|__MICOLD_LOCAL_API_PORT__|$API_PORT|" -e "s|__MICOLD_LOCAL_WEB_PORT__|$WEB_PORT|" \
    "$ROOT/deploy/kind/local.yaml" >"$kind_config"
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
  if ! kind_mirror_docker_hub "$CLUSTER" 9>&-; then
    kind delete cluster --name "$CLUSTER" >/dev/null 2>&1 || true
    exit 1
  fi
fi

# BUG-2829: the claims of listener-made pods (class micold-instances) are provisioned by kind's local-path
# provisioner under <its directory>/<namespace>: a link to the data directory, so a new cluster finds them.
instance_link="/var/local-path-provisioner/$NS"
if ! err="$("$CONTAINER_RT" exec "$CLUSTER-control-plane" sh -c "mkdir -p /var/local-path-provisioner && ln -sfnT $NODE_DATA/instance-pvc $instance_link" 9>&- 2>&1)"; then
  say "cannot link $instance_link in the node to $DATA/instance-pvc: $err" >&2
  exit 1
fi

# #2473: with MICOLD_E2E_PREBUILT=1 (CI's `kube-prod-e2e` shard `local`) the orchestrator, daemon and fake GitHub images
# are the ones its `e2e-images` job built, tagged here; the web image is built here either way.
e2e_image orchestrator micold-orchestrator:local "$CONTAINER_RT" build -f "$ROOT/packaging/orchestrator/Dockerfile" -t micold-orchestrator:local "$ROOT" 9>&-
e2e_image daemon micold-daemon:local "$CONTAINER_RT" build -f "$ROOT/packaging/orchestrator/Dockerfile" --target daemon -t micold-daemon:local "$ROOT" 9>&-
# #2190: every binary the daemon starts (git, gh, claude) is in the image the sidecars run.
MICOLD_SMOKE_DAEMON_IMAGE=micold-daemon:local "$ROOT/scripts/checks/image-smoke.sh" 9>&-
# With a public URL the client calls whatever address served it, so that the loopback page keeps working too (#3530).
web_api="ws://127.0.0.1:$API_PORT/api/ws"
[ -z "$PUBLIC_URL" ] || web_api=same-origin
"$CONTAINER_RT" build -f "$ROOT/packaging/web/Dockerfile" --build-arg "EXPO_PUBLIC_ORCHESTRATOR_URL=$web_api" -t micold-web:local "$ROOT" 9>&-
# load_images <name>...: `kind load` each micold-<name>:local.
load_images() {
  local name node_images img
  for name in "$@"; do kind_load_image "$CLUSTER" "micold-$name:local" 9>&-; done
  # pullPolicy: Never runs only what the node's CRI lists under the chart's exact name: check it now,
  # rather than leaving a pod in ErrImageNeverPull. kind_load_image already waited for each (#2469).
  node_images="$("$CONTAINER_RT" exec "$CLUSTER-control-plane" crictl images 9>&- 2>/dev/null || true)"
  for name in "$@"; do
    img="micold-$name"
    if ! grep -Eq "^docker.io/library/$img[[:space:]]+local[[:space:]]" <<<"$node_images"; then
      say "the node has no docker.io/library/$img:local after kind load; it holds:" >&2
      printf '%s\n' "$node_images" | grep -i micold >&2 || say "  (no micold images)" >&2
      kind_node_image_evidence "$CLUSTER" "docker.io/library/$img:local" 9>&- >&2
      exit 1
    fi
  done
}
# #3161: on a kept cluster the daemon image is loaded only once the new orchestrator runs: every pod that starts
# takes what :local then is, and an orchestrator refuses a daemon newer than itself.
if [ "$reuse" = 1 ]; then load_images orchestrator web; else load_images orchestrator web daemon; fi

KC=(kubectl --context "$CONTEXT")
# What the helmfile's `local` environment is told on every call (deploy/helmfile.yaml.gotmpl).
STATE=(--state-values-set "secretsDir=$SECRETS" ${POLICY[@]+"${POLICY[@]}"})
# The overlay allows the origins of port 8731; another web port has to be allowed too.
[ "$WEB_PORT" = 8731 ] || STATE+=(--state-values-set "webPort=$WEB_PORT")
[ -z "$PUBLIC_URL" ] || STATE+=(--state-values-set "publicOrigin=$PUBLIC_URL")
# MICOLD_LOCAL_FAKES=1: a stand-in `claude` and a fake GitHub (#2126) for the provisioned daemons (tests only, #2115):
# REST, GraphQL and git over HTTP as Service fake-github:8080, which deploy/environments/local/fakes.yaml points the
# orchestrator and the daemons at. Up before the release, so the first clone finds it.
if [ "${MICOLD_LOCAL_FAKES:-}" = 1 ]; then
  STATE+=(--state-values-set fakes=true)
  e2e_image fake-github micold-fake-github:local "$CONTAINER_RT" build -f "$ROOT/packaging/orchestrator/Dockerfile" --target fake-github -t micold-fake-github:local "$ROOT" 9>&-
  kind_load_image "$CLUSTER" micold-fake-github:local 9>&-
fi
# MICOLD_LOCAL_RELINK_SECS (tests only, BUG-2829) sets provisioner.crd.relinkSeconds.
[ -z "${MICOLD_LOCAL_RELINK_SECS:-}" ] || STATE+=(--state-values-set "relinkSeconds=$MICOLD_LOCAL_RELINK_SECS")
# #2722: coordinator pods are signed in to Claude Code with the owner's long-lived token, when saved.
if [ -s "$SECRETS/claude-token" ]; then
  STATE+=(--state-values-set claudeSignIn=true)
else
  say "coordinator pods are not signed in to Claude Code: run \`claude setup-token\` and save the token in $SECRETS/claude-token (mode 600), then run this again"
fi

# The CloudNativePG operator, up to its webhook answering, and the fake GitHub.
helmfile_sync local "$CONTEXT" "$NS" -l 'tier!=app' "${STATE[@]}" 9>&-

diagnose() {
  # Say why before the trap tears anything down: pods, their events and the last logs.
  "${KC[@]}" -n "$NS" get pods -o wide || true
  "${KC[@]}" -n "$NS" describe pods | tail -n 80 || true
  "${KC[@]}" -n "$NS" logs --all-containers --prefix --tail 40 -l app.kubernetes.io/instance="$RELEASE" || true
}
# keep_template_edits (#3161): what the owner changed in a DaemonTemplate with `kubectl edit` becomes a value of this
# upgrade, so that it stays and Helm's server-side apply does not conflict with it.
keep_template_edits() {
  local live edits="$DATA/daemon-template-edits.json"
  if ! live="$("${KC[@]}" -n "$NS" get daemontemplates.micold.dev -o json --show-managed-fields 9>&- 2>/dev/null)"; then
    say "could not read the daemon templates; changes made with kubectl edit, if any, may stop the upgrade" >&2
    return 0
  fi
  printf '%s' "$live" | node "$ROOT/scripts/local-stack/local-stack-template-edits.mjs" 9>&- >"$edits" \
    || { say "cannot read your changes to the daemon templates; nothing was upgraded" >&2; exit 1; }
  [ -s "$edits" ] || return 0
  say "keeping your changes to the daemon templates (kubectl edit)"
  STATE+=(--values "$edits")
}
# install [stopped]: the production chart with the local values over it (FR-002), its CRDs and the generated Secrets first
# (from files, through pipes; no value is an argument).
install() {
  local stopped=()
  # #2657 M4: no orchestrator on the new, empty database before its restore: at start it deletes
  # every GitHub/Jira/upstream token value file (carried in orchestrator-pvc) whose row is missing.
  [ "${1:-}" != stopped ] || stopped=(--state-values-set orchestratorStopped=true)
  if ! helmfile_sync local "$CONTEXT" "$NS" -l tier=app "${STATE[@]}" ${stopped[@]+"${stopped[@]}"} 9>&-; then
    diagnose
    exit 1
  fi
}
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
if [ "$reuse" = 1 ]; then
  # A `down` that was killed while it copied volumes left both at 0 replicas, which reads as rolled out (BUG-2829).
  start_control
  # The orchestrator is already running (after a node restart it may still be restarting while the
  # cluster DNS comes back): wait for the database and it, then one install.
  "${KC[@]}" -n "$NS" wait "cluster.postgresql.cnpg.io/$RELEASE-db" --for=condition=Ready --timeout=10m 9>&- || { diagnose; exit 1; }
  "${KC[@]}" -n "$NS" rollout status "deployment/$RELEASE-orchestrator" --timeout 5m 9>&-
  keep_template_edits
  # Helm does not wait: what it starts now runs the old daemon image until the restart below (#3161).
  STATE+=(--state-values-set wait=false)
  install
  # Same tags as before: only a restart makes the pods run the images just loaded. The orchestrator first.
  "${KC[@]}" -n "$NS" rollout restart "deployment/$RELEASE-orchestrator" 9>&-
  "${KC[@]}" -n "$NS" rollout status "deployment/$RELEASE-orchestrator" --timeout 5m 9>&- || { diagnose; exit 1; }
  load_images daemon
  "${KC[@]}" -n "$NS" rollout restart deployment -l 'app.kubernetes.io/component!=orchestrator' 9>&-
  "${KC[@]}" -n "$NS" rollout status deployment --timeout 5m || { diagnose; exit 1; }
else
  # A new cluster: the database and the orchestrator first, the newest dump restored when there is one.
  newest="$(ls -1 "$DATA"/dumps/app-*.dump 2>/dev/null | sort | tail -1 || true)"
  if [ -n "$newest" ]; then install stopped; else install; fi
  [ -z "$newest" ] || restore_dump "$newest"
  [ -z "$newest" ] || install
fi

# #2689 (FR-020): the daemon listener is up before the stack is reported ready.
if ! "${KC[@]}" -n "$NS" rollout status "deployment/$RELEASE-listener" --timeout 5m 9>&-; then
  say "the daemon listener did not become ready" >&2
  kubectl --context "$CONTEXT" -n "$NS" logs --all-containers --prefix --tail 40 "deployment/$RELEASE-listener" || true
  exit 1
fi

# #1733: every request needs a token. A one-time local access link (valid ten minutes, single use) made
# in the orchestrator pod's own store signs a browser in, so the `web client` URL carries one (#2270):
# open it once; `mise run local-stack-link` prints another. The probes make their own.
# #2190: Claude Code in the daemon image is not signed in until the user does it once; the sign-in
# is kept in the daemon's HOME on its volume.
link=""
for _ in 1 2 3 4 5; do
  link="$("$ROOT/scripts/local-stack/local-stack-link.sh" 9>&- 2>/dev/null)" && [ -n "$link" ] && break
  link=""; sleep 2
done
say "orchestrator ws://127.0.0.1:$API_PORT/api/ws"
web_url="${PUBLIC_URL:-http://127.0.0.1:$WEB_PORT}"
say "data          $DATA"
if [ -n "$link" ]; then
  say "web client    $web_url/?link=$link  (open this to sign in: one-time, ten minutes; mise run local-stack-link prints another)"
else
  say "web client    $web_url  (no sign-in link could be made; run mise run local-stack-link when the orchestrator pod is ready)"
fi
# #3015 (FR-015): whether daemon pods are really restricted. A failed check is told, and does not fail the start.
MICOLD_LOCAL_DATA_DIR="$DATA" "$ROOT/scripts/local-stack/local-stack-policy.sh" 9>&- || true
# The cluster publishes both ports (BUG-2925), so there is nothing to keep running.
[ "${MICOLD_LOCAL_EPHEMERAL:-0}" = 1 ] || exit 0
say "MICOLD_LOCAL_EPHEMERAL=1: Ctrl+C dumps the database and deletes the cluster"
while :; do sleep 1 9>&-; done
