#!/usr/bin/env bash
# The local stack in a kind cluster (#1732 M5, FR-019..FR-023): `mise run local-stack` runs this
# (scripts/local-stack.sh, MICOLD_LOCAL_MODE=kind, the default). Creates or reuses the kind cluster
# micold-local (deploy/kind/local.yaml), builds micold-orchestrator:local and micold-daemon:local (Dockerfile.orchestrator, the latter with
# git for cloning) and micold-web:local (Dockerfile.web, for the forwarded API address), `kind load`s them, installs
# the chart with ci/local.yaml (Postgres state, the daemon sidecars, the web client), and
# port-forwards the API and the web client to loopback. All state (Postgres, the orchestrator, each
# daemon) lives in a host data directory mounted into the node at /var/micold-local (#2071), and
# Ctrl+C stops the forwards but keeps the cluster, so a rerun finds the same projects and sessions.
# A rerun with the cluster present skips `kind create`, checks the node mounts this data directory,
# still builds, loads and upgrades, then restarts the Deployments so the new images run. One run at
# a time: a flock on ${XDG_RUNTIME_DIR:-/tmp}/micold-local.lock, taken first.
#
#   MICOLD_LOCAL_API_PORT     the API's loopback port (8730)
#   MICOLD_LOCAL_WEB_PORT     the web client's loopback port (8731)
#   MICOLD_LOCAL_DATA_DIR     the host data directory (${XDG_DATA_HOME:-$HOME/.local/share}/micold/local-stack)
#   MICOLD_LOCAL_DEMO=1       seed a demo project with two sessions (tests only; default: none)
#   MICOLD_LOCAL_FAKES=1      a stand-in `claude` and a fake GitHub on the daemon (tests only, #2115)
#   MICOLD_LOCAL_DAEMONS      how many daemons run, 1 to 8 (2); `up` only, any other value is refused (exit 2)
#   MICOLD_LOCAL_EPHEMERAL=1  delete the cluster at exit (the data directory stays)
#   MICOLD_LOCAL_KEEP         ignored: keeping the cluster is the default
#
# Subcommands (FR-006, FR-010, FR-015), under the same lock, idempotent (exit 0 with nothing there):
#   down   delete the cluster; the data directory stays (`mise run local-stack-down`)
#   reset  delete the cluster and the data directory, without sudo (`mise run local-stack-reset`)
#
# Needs a container runtime (docker, else podman; MICOLD_CONTAINER_RUNTIME picks, scripts/container-runtime.sh),
# kind, kubectl and helm (scripts/install-kube-tools.sh pins kind, kubectl and helm).

set -euo pipefail

ROOT="$(cd "$(dirname "$0")/.." && pwd)"
CLUSTER=micold-local
CONTEXT="kind-$CLUSTER"
NS=micold
RELEASE=micold
CHART="$ROOT/deploy/helm/micold"
API_PORT="${MICOLD_LOCAL_API_PORT:-8730}"
WEB_PORT="${MICOLD_LOCAL_WEB_PORT:-8731}"
say() { echo "local-stack: $*"; }

CMD="${1:-up}"
case "$CMD" in
  up | down | reset) ;;
  *) say "unknown subcommand $CMD (down or reset, or none to start the stack)" >&2; exit 2 ;;
esac

# The daemons the stack runs (#2317 FR-001, FR-002), each a sidecar daemon-<i> with its own data
# directory. A string match, so no arithmetic runs on a long value; refused before any change.
DAEMONS="${MICOLD_LOCAL_DAEMONS:-2}"
if [ "$CMD" = up ] && ! [[ "$DAEMONS" =~ ^[1-8]$ ]]; then
  say "MICOLD_LOCAL_DAEMONS=$DAEMONS is not a whole number from 1 to 8" >&2
  exit 2
fi

# One run at a time, before anything else is run or written (FR-014). The kernel drops the lock when
# the script exits or dies. Background children, and kind and the runtime (rootless podman's conmon
# and pause processes outlive the call), run with 9>&- so they never hold it.
exec 9>"${XDG_RUNTIME_DIR:-/tmp}/micold-local.lock"
flock -n 9 || { say "another local-stack is running; stop it first" >&2; exit 1; }

# shellcheck source=container-runtime.sh
. "$ROOT/scripts/container-runtime.sh"
# shellcheck source=lib/e2e-prebuilt.sh
. "$ROOT/scripts/lib/e2e-prebuilt.sh"
detect_container_runtime || {
  say "kind mode needs docker or podman, kind, kubectl and helm. MICOLD_LOCAL_MODE=process runs the stack as local processes instead." >&2
  exit 1
}
tools="kind kubectl helm"
[ "$CMD" = up ] || tools=kind
for tool in $tools; do
  command -v "$tool" >/dev/null 2>&1 || {
    say "$tool is not installed (kind mode needs docker or podman, kind, kubectl and helm; mise run local-stack fetches the last three; scripts/install-kube-tools.sh installs them too). MICOLD_LOCAL_MODE=process runs the stack as local processes instead." >&2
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

if [ "$CMD" != up ]; then
  kind delete cluster --name "$CLUSTER" 9>&- || { say "kind could not delete cluster $CLUSTER" >&2; exit 1; }
  if [ "$CMD" = reset ]; then reset_data; else say "deleted cluster $CLUSTER; its data stays in $DATA_REQ"; fi
  exit 0
fi
unwritable() { say "data directory $DATA_REQ is not writable: $*" >&2; exit 1; }
err="$(mkdir -p "$DATA_REQ" 2>&1 && chmod 700 "$DATA_REQ" 2>&1)" || unwritable "$err"
DATA="$(cd "$DATA_REQ" && pwd -P)" || unwritable "cannot resolve it"
# One subdirectory per writer; an existing one is only made writable again, never emptied (#2317 FR-004).
for sub in postgres orchestrator $(seq -f 'daemon-%g' 0 $((DAEMONS - 1))); do
  err="$(mkdir -p "$DATA/$sub" 2>&1 && chmod 777 "$DATA/$sub" 2>&1)" || unwritable "$err"
done
probe="$(mktemp "$DATA/.probe.XXXXXX" 2>&1)" || unwritable "$probe"
rm -f "$probe"
NODE_DATA=/var/micold-local
# The Postgres password is kept beside the data it protects: a new cluster has no Secret, but the
# kept PGDATA still holds the old password. Generated once, 0600, passed to the chart (postgres.password).
PGPASS="$DATA/postgres-password"
if [ ! -s "$PGPASS" ]; then
  err="$(umask 077 && od -An -N24 -tx1 /dev/urandom | tr -d ' \n' 2>&1 >"$PGPASS")" || unwritable "$err"
fi
chmod 600 "$PGPASS"

forwards=()
stop() {
  trap - INT TERM EXIT
  local pid
  for pid in "${forwards[@]}"; do kill "$pid" 2>/dev/null || true; done
  for pid in "${forwards[@]}"; do wait "$pid" 2>/dev/null || true; done
  if [ "${MICOLD_LOCAL_EPHEMERAL:-0}" = 1 ]; then
    kind delete cluster --name "$CLUSTER" || true
  else
    say "kept cluster $CLUSTER (mise run local-stack-down removes it; mise run local-stack-reset also removes $DATA)"
  fi
  say "stopped"
}
trap 'stop; exit 130' INT TERM
trap stop EXIT

reuse=0
if kind get clusters | grep -qx "$CLUSTER"; then
  reuse=1
  say "reusing cluster $CLUSTER"
  # A cluster from before #2071, or one made for another MICOLD_LOCAL_DATA_DIR, would run without
  # this data (FR-009).
  mounts="$("$CONTAINER_RT" inspect -f '{{range .Mounts}}{{.Destination}}={{.Source}}{{"\n"}}{{end}}' "$CLUSTER-control-plane" 9>&- 2>/dev/null || true)"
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

# #2473: with MICOLD_E2E_PREBUILT=1 (CI's `local-stack-kind` job) the orchestrator, daemon and fake GitHub images
# are the ones its `e2e-images` job built, tagged here; the web image is built here either way.
e2e_image orchestrator micold-orchestrator:local "$CONTAINER_RT" build -f "$ROOT/Dockerfile.orchestrator" -t micold-orchestrator:local "$ROOT" 9>&-
e2e_image daemon micold-daemon:local "$CONTAINER_RT" build -f "$ROOT/Dockerfile.orchestrator" --target daemon -t micold-daemon:local "$ROOT" 9>&-
# #2190: every binary the daemon starts (git, gh, claude) is in the image the sidecars run.
MICOLD_SMOKE_DAEMON_IMAGE=micold-daemon:local "$ROOT/scripts/image-smoke.sh" 9>&-
"$CONTAINER_RT" build -f "$ROOT/Dockerfile.web" --build-arg "EXPO_PUBLIC_ORCHESTRATOR_URL=ws://127.0.0.1:$API_PORT/api/ws" -t micold-web:local "$ROOT" 9>&-
kind_load_image "$CLUSTER" micold-orchestrator:local 9>&-
kind_load_image "$CLUSTER" micold-web:local 9>&-
kind_load_image "$CLUSTER" micold-daemon:local 9>&-
# pullPolicy: Never runs only what the node's containerd holds under the chart's exact name:
# check it now, rather than leaving a pod in ErrImageNeverPull.
node_images="$("$CONTAINER_RT" exec "$CLUSTER-control-plane" crictl images 9>&- 2>/dev/null || true)"
for img in micold-orchestrator micold-web micold-daemon; do
  if ! printf '%s\n' "$node_images" | grep -Eq "^docker.io/library/$img[[:space:]]+local[[:space:]]"; then
    say "the node has no docker.io/library/$img:local after kind load; it holds:" >&2
    printf '%s\n' "$node_images" | grep -i micold >&2 || say "  (no micold images)" >&2
    exit 1
  fi
done

# MICOLD_LOCAL_DEMO=1: the chart seeds the demo project (tests only, BUG-2093).
# MICOLD_LOCAL_FAKES=1: a stand-in `claude` and a fake GitHub for scripts/local-stack-session-probe.sh (tests only, #2115).
FAKES_VALUES=""
if [ "${MICOLD_LOCAL_FAKES:-}" = 1 ]; then
  FAKES_VALUES="$CHART/ci/local-fakes.yaml"
  # The fake GitHub (#2126): REST, GraphQL and git over HTTP as Service fake-github:8080, which
  # ci/local-fakes.yaml points the orchestrator and the daemon at. Up before the release, so the
  # first clone finds it.
  e2e_image fake-github micold-fake-github:local "$CONTAINER_RT" build -f "$ROOT/Dockerfile.orchestrator" --target fake-github -t micold-fake-github:local "$ROOT" 9>&-
  kind_load_image "$CLUSTER" micold-fake-github:local 9>&-
  kubectl --context "$CONTEXT" create namespace "$NS" --dry-run=client -o yaml | kubectl --context "$CONTEXT" apply -f - 9>&-
  kubectl --context "$CONTEXT" -n "$NS" apply -f "$ROOT/deploy/e2e/fake-github.yaml" 9>&-
  kubectl --context "$CONTEXT" -n "$NS" wait pod/fake-github --for=condition=Ready --timeout=120s 9>&-
fi
DEMO_SET=""
[ "${MICOLD_LOCAL_DEMO:-}" != 1 ] || DEMO_SET="daemons.demo=true"
# #2689 (FR-020): the provisioner (backend crd) is on in ci/local.yaml. helm installs crds/ only on
# a first install and never upgrades them, so apply them before every release; the CA and link
# Secrets the provisioner needs are made once, at random, and kept across reruns.
kubectl --context "$CONTEXT" apply --server-side --force-conflicts -f "$CHART/crds/" 9>&-
kubectl --context "$CONTEXT" create namespace "$NS" --dry-run=client -o yaml | kubectl --context "$CONTEXT" apply -f - 9>&-
if ! kubectl --context "$CONTEXT" -n "$NS" get secret micold-ca micold-link-tls >/dev/null 2>&1; then
  pki="$(mktemp -d)"
  link_svc="$RELEASE-orchestrator-link"
  openssl req -x509 -newkey rsa:2048 -nodes -keyout "$pki/ca.key" -out "$pki/ca.crt" -days 3650 -subj "/CN=micold local CA" 2>/dev/null &&
    openssl req -newkey rsa:2048 -nodes -keyout "$pki/link.key" -out "$pki/link.csr" -subj "/CN=$link_svc" 2>/dev/null &&
    printf 'subjectAltName=DNS:%s,DNS:%s.%s.svc,DNS:%s.%s.svc.cluster.local\n' "$link_svc" "$link_svc" "$NS" "$link_svc" "$NS" >"$pki/link.ext" &&
    openssl x509 -req -in "$pki/link.csr" -CA "$pki/ca.crt" -CAkey "$pki/ca.key" -CAcreateserial -out "$pki/link.crt" -days 3650 -extfile "$pki/link.ext" 2>/dev/null &&
    kubectl --context "$CONTEXT" -n "$NS" delete secret micold-ca micold-link-tls --ignore-not-found 9>&- &&
    kubectl --context "$CONTEXT" -n "$NS" create secret generic micold-ca --from-file=ca.key="$pki/ca.key" --from-file=ca.crt="$pki/ca.crt" 9>&- &&
    kubectl --context "$CONTEXT" -n "$NS" create secret tls micold-link-tls --cert="$pki/link.crt" --key="$pki/link.key" 9>&-
  rc=$?
  rm -rf "$pki"
  [ "$rc" = 0 ] || { say "could not make the CA and link Secrets" >&2; exit 1; }
fi
if ! helm upgrade --install "$RELEASE" "$CHART" --kube-context "$CONTEXT" --namespace "$NS" --create-namespace \
  -f "$CHART/ci/local.yaml" ${FAKES_VALUES:+-f "$FAKES_VALUES"} --set "hostData.path=$NODE_DATA" --set "daemons.count=$DAEMONS" ${DEMO_SET:+--set "$DEMO_SET"} --set-file "postgres.password=$PGPASS" --wait --timeout 10m; then
  # Say why before the trap tears anything down: pods, their events and the last logs.
  kubectl --context "$CONTEXT" -n "$NS" get pods -o wide || true
  kubectl --context "$CONTEXT" -n "$NS" describe pods | tail -n 80 || true
  kubectl --context "$CONTEXT" -n "$NS" logs --all-containers --prefix --tail 40 -l app.kubernetes.io/instance="$RELEASE" || true
  exit 1
fi
if [ "$reuse" = 1 ]; then
  # Same tags as before: only a restart makes the pods run the images just loaded.
  kubectl --context "$CONTEXT" -n "$NS" rollout restart deployment
  kubectl --context "$CONTEXT" -n "$NS" rollout status deployment --timeout 5m
fi

# #2689 (FR-020): the daemon listener is up before the stack is reported ready.
if ! kubectl --context "$CONTEXT" -n "$NS" rollout status "deployment/$RELEASE-listener" --timeout 5m 9>&-; then
  say "the daemon listener did not become ready" >&2
  kubectl --context "$CONTEXT" -n "$NS" logs --all-containers --prefix --tail 40 "deployment/$RELEASE-listener" || true
  exit 1
fi

# The API listens on the pod's loopback only (no TLS until #1733): a port-forward reaches it there.
kubectl --context "$CONTEXT" -n "$NS" port-forward "deployment/$RELEASE-orchestrator" "$API_PORT:8730" 9>&- &
forwards+=("$!")
kubectl --context "$CONTEXT" -n "$NS" port-forward "service/$RELEASE-web" "$WEB_PORT:8731" 9>&- &
forwards+=("$!")

# #1733: every request needs a token. A one-time local access link (valid ten minutes, single use) made
# in the orchestrator pod's own store signs a browser in, so the `web client` URL carries one (#2270):
# open it once; `mise run local-stack-link` prints another. The probes make their own.
# #2190: Claude Code in the daemon image is not signed in until the user does it once; the sign-in
# is kept in the daemon's HOME on the data volume.
link=""
for _ in 1 2 3 4 5; do
  link="$(MICOLD_LOCAL_CONTEXT="$CONTEXT" MICOLD_LOCAL_NAMESPACE="$NS" MICOLD_LOCAL_RELEASE="$RELEASE" "$ROOT/scripts/local-stack-link.sh" 9>&- 2>/dev/null)" && [ -n "$link" ] && break
  link=""; sleep 2
done
say "orchestrator ws://127.0.0.1:$API_PORT/api/ws"
say "data          $DATA"
if [ -n "$link" ]; then
  say "web client    http://127.0.0.1:$WEB_PORT/?link=$link  (open this to sign in: one-time, ten minutes; mise run local-stack-link prints another; Ctrl+C stops the forwards and keeps the cluster; MICOLD_LOCAL_EPHEMERAL=1 deletes it)"
else
  say "web client    http://127.0.0.1:$WEB_PORT  (no sign-in link could be made; run mise run local-stack-link when the orchestrator pod is ready; Ctrl+C stops the forwards and keeps the cluster; MICOLD_LOCAL_EPHEMERAL=1 deletes it)"
fi
for i in $(seq 0 $((DAEMONS - 1))); do
  say "sign in      kubectl --context $CONTEXT -n $NS exec -it deployment/$RELEASE-orchestrator -c daemon-$i -- claude auth login   (local-$i, once; kept in $DATA/daemon-$i)"
done
wait -n || true
say "a port-forward exited; stopping"
