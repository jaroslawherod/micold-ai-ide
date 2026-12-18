#!/usr/bin/env bash
# scripts/local-stack.sh in kind mode (#1732 M5, FR-019, FR-023, FR-025) with stub docker, kind,
# kubectl and helm on PATH recording their argv: mode selection, the missing-tool refusal, cluster
# create or reuse, both images built and loaded, the chart installed with ci/local.yaml, both
# port-forwards, and teardown on TERM (cluster kept unless MICOLD_LOCAL_EPHEMERAL=1); the host data
# directory, its node mount and reuse check, and the single-run lock (#2071). No cluster is
# needed; the live run is CI's `local-stack-kind` job.

set -uo pipefail
ROOT="$(git -C "$(dirname "$0")" rev-parse --show-toplevel)"
SCRIPT="$ROOT/scripts/local-stack.sh"

failures=0
fail() { printf 'FAIL  %s\n' "$1"; failures=$((failures + 1)); }
pass() { printf 'ok    %s\n' "$1"; }

tmp="$(mktemp -d)"
# A setgid TMPDIR (the daemon host's /tmp) would hand every directory made below it mode 2xxx (#2418).
chmod g-s "$tmp"
trap 'pkill -f "$tmp/bin" 2>/dev/null || true; rm -rf "$tmp"' EXIT
mkdir "$tmp/bin"
for tool in docker kind kubectl helm; do
  cat >"$tmp/bin/$tool" <<STUB
#!/usr/bin/env bash
echo "$tool \$*" >>"\$STUB_LOG"
case "$tool \$*" in
  "kind get clusters") printf '%s\n' \${STUB_CLUSTERS:-} ;;
  kubectl*port-forward*) [ -n "\${STUB_FWD_EXIT:-}" ] && exit 1; exec sleep 300 ;;
  kubectl*"exec deployment/micold-orchestrator -c orchestrator -- /micold-daemon orchestrator auth local-link"*) echo stub-link-token ;;
  "helm upgrade"*) [ -z "\${STUB_HELM_FAIL:-}" ] || exit 1 ;;
  "docker inspect -f {{.State.Running}}"*) printf '%s\n' "\${STUB_RUNNING:-true}" ;;
  "kubectl"*" wait "*) [ -z "\${STUB_WAIT_FAIL:-}" ] || exit 1 ;;
  "docker inspect"*) printf '%s\n' "\${STUB_MOUNTS:-}" ;;
  "docker run"*) [ -z "\${STUB_RM_FAIL:-}" ] || [ -n "\${STUB_KEEP:-}" ] || unlink "\$STUB_RM_FAIL" ;;
  # The daemon data directories as they are when kind is called (#2317 FR-004).
  "kind create cluster"*) cp "\${@: -1}" "\$STUB_LOG.kind-config"
    d="\$(sed -n 's/^.*hostPath: //p' "\${@: -1}" | head -1)"; stat -c '%n %a' "\$d"/daemon-* >"\$STUB_LOG.daemon-dirs" 2>&1 ;;
  *"crictl images") printf 'docker.io/library/micold-orchestrator  local  1  1MB\ndocker.io/library/micold-web  local  2  1MB\ndocker.io/library/micold-daemon  local  3  1MB\n' ;;
esac
exit 0
STUB
  chmod +x "$tmp/bin/$tool"
done
# PATH with the stubs and the base tools only, so a real kind on the host is never reached.
base="$tmp/base"
mkdir "$base"
for t in bash env awk seq sleep cat grep mkdir mktemp rm kill dirname git setsid printf pkill timeout flock sed chmod cp od tr stat head ls unlink ln; do
  p="$(command -v "$t")" && ln -s "$p" "$base/$t"
done

# The stack's default ports are 8730 and 8731, which a daemon host may already be listening on (#2418:
# the check refuses to start then). Every run here gets two free ports instead; the defaults are
# pinned against the script's text below.
free_port() {
  local p
  for p in $(seq "$1" $(($1 + 200))); do
    (exec 3<>"/dev/tcp/127.0.0.1/$p") 2>/dev/null || { echo "$p"; return; }
  done
  echo "no free port from $1" >&2
  exit 1
}
api="$(free_port 18730)"
web="$(free_port $((api + 1)))"
ports=(MICOLD_LOCAL_API_PORT="$api" MICOLD_LOCAL_WEB_PORT="$web")
mkdir "$tmp/run"
tmp="$(cd "$tmp" && pwd -P)"
data="$tmp/.local/share/micold/local-stack"
# start_stack <log> <env...>: start the stack in its own session (pid in $stack), wait for both forwards
# and the web client line.
start_stack() {
  local log="$1"; shift
  : >"$log"
  env -i "${ports[@]}" PATH="$tmp/bin:$base" HOME="$tmp" XDG_RUNTIME_DIR="$tmp/run" STUB_LOG="$log" "$@" setsid "$SCRIPT" >"$log.out" 2>&1 &
  stack=$!
  local i
  for i in $(seq 1 100); do
    # The sign-in link is minted after the forwards start: wait for the line that prints it too.
    [ "$(grep -c 'port-forward' "$log")" -ge 2 ] && grep -q 'local-stack: sign in' "$log.out" && break
    kill -0 "$stack" 2>/dev/null || break
    sleep 0.1
  done
}
# run_stack <log> <env...>: start_stack, then TERM it and wait for it to stop.
run_stack() {
  start_stack "$@"
  local pid=$stack i
  kill -TERM "$pid" 2>/dev/null
  for i in $(seq 1 50); do kill -0 "$pid" 2>/dev/null || break; sleep 0.1; done
  kill -0 "$pid" 2>/dev/null && { fail "the stack did not stop on TERM"; kill -KILL "$pid"; }
  wait "$pid" 2>/dev/null
  true
}
has() { grep -qF -- "$2" "$1"; }
# all <description> <condition>...: pass once if every condition holds, else one FAIL per failing one.
all() {
  local d="$1" c ok=1; shift
  for c in "$@"; do eval "$c" || { fail "$d: $c"; ok=0; }; done
  [ "$ok" = 1 ] && pass "$d"
  true
}
# only_probe <log>: the log holds no call but the runtime probe (docker --version).
only_probe() { [ -z "$(grep -vx 'docker --version' "$1")" ]; }
printf 'docker --version\nkubectl get pods\n' >"$tmp/probe-check"
only_probe "$tmp/probe-check" && fail "only_probe accepts a kubectl call" || pass "only_probe rejects any call beside docker --version"

grep -qF 'API_PORT="${MICOLD_LOCAL_API_PORT:-8730}"' "$SCRIPT" && grep -qF 'WEB_PORT="${MICOLD_LOCAL_WEB_PORT:-8731}"' "$SCRIPT" \
  && pass "the default ports are 8730 and 8731" || fail "the default ports changed"

# Fresh cluster, default mode is kind.
run_stack "$tmp/fresh"
l="$tmp/fresh"
has "$l" "kind create cluster --retain --name micold-local --config " && pass "default mode is kind and creates micold-local" || fail "no kind create: $(cat "$l" "$l.out")"
has "$l" "docker build -f $ROOT/Dockerfile.orchestrator -t micold-orchestrator:local $ROOT" && pass "orchestrator image built" || fail "orchestrator image not built"
has "$l" "docker build -f $ROOT/Dockerfile.orchestrator --target daemon -t micold-daemon:local $ROOT" && pass "daemon image (with git) built" || fail "daemon image not built"
has "$l" "docker build -f $ROOT/Dockerfile.web --build-arg EXPO_PUBLIC_ORCHESTRATOR_URL=ws://127.0.0.1:$api/api/ws -t micold-web:local $ROOT" && pass "web image built with the forwarded URL" || fail "web image not built"
has "$l" "docker save -o " && [ "$(grep -c '^kind load image-archive --name micold-local ' "$l")" = 3 ] && pass "all three images loaded" || fail "images not loaded"
has "$l" "helm upgrade --install micold $ROOT/deploy/helm/micold --kube-context kind-micold-local --namespace micold --create-namespace -f $ROOT/deploy/helm/micold/ci/local.yaml --set hostData.path=/var/micold-local --set daemons.count=2 --set-file postgres.password=$data/postgres-password --wait --timeout 10m" && pass "chart installed with ci/local.yaml" || fail "helm: $(grep helm "$l")"
# #2689 (FR-020): the CRDs are applied before the release (helm never upgrades crds/), the listener waited for after.
crd_at="$(grep -n "kubectl --context kind-micold-local apply --server-side --force-conflicts -f $ROOT/deploy/helm/micold/crds/" "$l" | head -1 | cut -d: -f1)"
helm_at="$(grep -n "^helm upgrade --install" "$l" | head -1 | cut -d: -f1)"
lis_at="$(grep -n "rollout status deployment/micold-listener" "$l" | head -1 | cut -d: -f1)"
[ -n "$crd_at" ] && [ -n "$helm_at" ] && [ -n "$lis_at" ] && [ "$crd_at" -lt "$helm_at" ] && [ "$helm_at" -lt "$lis_at" ] &&
  pass "CRDs applied before the release, the listener waited for after" || fail "crd order: crds $crd_at helm $helm_at listener $lis_at"
has "$l" "kubectl --context kind-micold-local -n micold port-forward deployment/micold-orchestrator $api:8730" && pass "API forwarded to its port" || fail "no API forward"
has "$l" "kubectl --context kind-micold-local -n micold port-forward service/micold-web $web:8731" && pass "web forwarded to its port" || fail "no web forward"
# #1733: the link is made in the orchestrator pod against its Postgres store, and the URL is printed.
has "$l" "kubectl --context kind-micold-local -n micold exec deployment/micold-orchestrator -c orchestrator -- /micold-daemon orchestrator auth local-link --data-dir /var/lib/micold --config /etc/micold/daemon.toml" \
  && grep -qF "http://127.0.0.1:$web/?link=stub-link-token" "$l.out" && pass "a one-time local access link is minted in the pod and printed as a web URL" || fail "no sign-in link: $(cat "$l" "$l.out")"
has "$l" "rollout restart" && fail "a fresh cluster was restarted" || pass "a fresh cluster is not restarted"
has "$l" "kind delete cluster" && fail "TERM deleted the cluster" || pass "TERM keeps the cluster"
grep -qF "local-stack: kept cluster micold-local (mise run local-stack-down removes it; mise run local-stack-reset also removes $data)" "$l.out" && pass "the kept cluster is named with how to remove it" || fail "no kept message: $(cat "$l.out")"
# The data directory (FR-005): default XDG path, one subdirectory per writer.
[ -d "$data/postgres" ] && [ -d "$data/orchestrator" ] && [ -d "$data/daemon-0" ] && pass "the default data directory has postgres, orchestrator and daemon-0" || fail "data dir: $(ls -la "$data" 2>&1)"
# Modes (#2071 F6): 0700 keeps other host users out; 0777 lets the pods' UIDs write.
all "the data directory is 0700, its subdirectories 0777" '[ "$(stat -c %a "$data")" = 700 ]' \
  '[ "$(stat -c %a "$data/postgres")" = 777 ]' '[ "$(stat -c %a "$data/orchestrator")" = 777 ]' '[ "$(stat -c %a "$data/daemon-0")" = 777 ]'
# #2317 FR-001, FR-004: one directory per daemon, daemon-0 and daemon-1, made 0777 before kind is called.
all "daemon-0 and daemon-1 exist with mode 0777 when kind is called" \
  'has "$l.daemon-dirs" "$data/daemon-0 777"' 'has "$l.daemon-dirs" "$data/daemon-1 777"'
# Spec edge case 1: a data directory from a one-daemon stack keeps daemon-0's data and gains daemon-1.
mkdir -p "$tmp/one/daemon-0"; echo keep >"$tmp/one/daemon-0/marker"
run_stack "$tmp/onedaemon" MICOLD_LOCAL_DATA_DIR="$tmp/one"
all "a one-daemon data directory keeps daemon-0's files and gains daemon-1" \
  '[ "$(cat "$tmp/one/daemon-0/marker")" = keep ]' '[ "$(stat -c %a "$tmp/one/daemon-1" 2>&1)" = 777 ]'
# The Postgres password lives in the data directory (a new cluster has no Secret, but PGDATA keeps the
# old password): generated once, 0600, and the same on every later run.
pw="$data/postgres-password"
pw1="$(cat "$pw" 2>/dev/null)"
[ "${#pw1}" -ge 32 ] && [ "$(stat -c %a "$pw")" = 600 ] && pass "a Postgres password is generated once in the data directory, mode 0600" || fail "password file: $(ls -l "$pw" 2>&1)"
# The kind config mounts it (FR-003, FR-004).
c="$l.kind-config"
grep -qF "hostPath: $data" "$c" && grep -qF "containerPath: /var/micold-local" "$c" && grep -qF "selinuxRelabel: true" "$c" && ! grep -q __MICOLD "$c" && pass "the kind config mounts the data directory at /var/micold-local with selinuxRelabel" || fail "kind config: $(cat "$c" 2>&1)"

# MICOLD_LOCAL_DATA_DIR, through a symlink: created and resolved; EPHEMERAL deletes the cluster.
mkdir "$tmp/real"; ln -s "$tmp/real" "$tmp/link"
run_stack "$tmp/custom" MICOLD_LOCAL_DATA_DIR="$tmp/link/d" MICOLD_LOCAL_EPHEMERAL=1
l="$tmp/custom"
grep -qF "hostPath: $tmp/real/d" "$l.kind-config" && [ -d "$tmp/real/d/daemon-0" ] && pass "MICOLD_LOCAL_DATA_DIR is created and canonicalised" || fail "custom data dir: $(cat "$l.kind-config" "$l.out")"
has "$l" "kind delete cluster --name micold-local" && pass "MICOLD_LOCAL_EPHEMERAL=1 deletes the cluster" || fail "EPHEMERAL kept the cluster"

# An unwritable data directory (a path under a file, refused even for root) stops before any kind call (FR-013).
: >"$tmp/afile"
: >"$tmp/unw"
env -i "${ports[@]}" PATH="$tmp/bin:$base" HOME="$tmp" XDG_RUNTIME_DIR="$tmp/run" STUB_LOG="$tmp/unw" MICOLD_LOCAL_DATA_DIR="$tmp/afile/d" timeout 60 "$SCRIPT" >"$tmp/unw.out" 2>&1
rc=$?
[ "$rc" = 1 ] && grep -qF "local-stack: data directory $tmp/afile/d is not writable: " "$tmp/unw.out" && ! grep -q '^kind' "$tmp/unw" && pass "an unwritable data directory exits 1 by name before any kind call" || fail "unwritable ($rc): $(cat "$tmp/unw.out" "$tmp/unw")"

# #2473: MICOLD_E2E_PREBUILT=1 (CI loads the images the `e2e-images` job built): the orchestrator, daemon and
# fake GitHub images are tagged, not built; the web image is still built here.
run_stack "$tmp/prebuilt" MICOLD_E2E_PREBUILT=1 MICOLD_LOCAL_FAKES=1
l="$tmp/prebuilt"
all "MICOLD_E2E_PREBUILT=1 builds only the web image and tags the other three" \
  '[ "$(grep -c "^docker build" "$l")" = 1 ]' 'has "$l" "docker build -f $ROOT/Dockerfile.web"' \
  'has "$l" "docker tag micold-prebuilt/orchestrator:ci micold-orchestrator:local"' \
  'has "$l" "docker tag micold-prebuilt/daemon:ci micold-daemon:local"' \
  'has "$l" "docker tag micold-prebuilt/fake-github:ci micold-fake-github:local"' \
  '[ "$(grep -c "^kind load image-archive" "$l")" = 4 ]'

# Reuse with the mount: no create, still build, load, upgrade, restart; kept. MICOLD_LOCAL_KEEP is ignored.
run_stack "$tmp/reuse" STUB_CLUSTERS=micold-local MICOLD_LOCAL_KEEP=0 STUB_MOUNTS="/var/micold-local=$data"
l="$tmp/reuse"
has "$l" "kind create cluster" && fail "reuse created a cluster" || pass "reuse skips kind create"
[ "$(grep -c '^docker build' "$l")" = 3 ] && [ "$(grep -c '^kind load image-archive' "$l")" = 3 ] && pass "reuse rebuilds and reloads all three images" || fail "reuse build/load: $(cat "$l")"
has "$l" "helm upgrade --install micold" && pass "reuse upgrades the release" || fail "reuse no helm upgrade"
has "$l" "kubectl --context kind-micold-local -n micold rollout restart deployment" && pass "reuse restarts the deployments" || fail "reuse no restart"
has "$l" "kind delete cluster" && fail "MICOLD_LOCAL_KEEP=0 deleted the cluster" || pass "MICOLD_LOCAL_KEEP is ignored, the cluster is kept"

# A stopped node (host reboot, FR-008): started, waited on until Ready, then the normal reuse path;
# the mount check comes first, so a refused cluster is not started.
run_stack "$tmp/stopped" STUB_CLUSTERS=micold-local STUB_RUNNING=false STUB_MOUNTS="/var/micold-local=$data"
l="$tmp/stopped"
has "$l" "docker start micold-local-control-plane" && has "$l" "kubectl --context kind-micold-local wait node --all --for=condition=Ready --timeout=120s" && pass "a stopped node is started and awaited until Ready" || fail "stopped node: $(cat "$l" "$l.out")"
has "$l" "kind export kubeconfig --name micold-local" && has "$l" "get --raw /readyz" && pass "the kubeconfig is refreshed and the API awaited after the restart" || fail "no kubeconfig refresh: $(cat "$l")"
has "$l" "kind create cluster" && fail "a stopped node was recreated" || pass "a stopped node is not recreated"
has "$l" "helm upgrade --install micold" && has "$l" "rollout restart" && pass "after the restart the stack continues as a reuse" || fail "stopped node: no reuse path"
has "$tmp/reuse" "docker start" && fail "a running node was started" || pass "a running node is not started"
# The node does not become Ready: exit 1 naming the down command, data kept, nothing built.
: >"$tmp/notready"
echo keep >"$data/postgres/marker"
env -i "${ports[@]}" PATH="$tmp/bin:$base" HOME="$tmp" XDG_RUNTIME_DIR="$tmp/run" STUB_LOG="$tmp/notready" STUB_CLUSTERS=micold-local STUB_RUNNING=false STUB_WAIT_FAIL=1 STUB_MOUNTS="/var/micold-local=$data" timeout 60 "$SCRIPT" >"$tmp/notready.out" 2>&1
rc=$?
all "a node that never gets Ready exits 1 naming local-stack-down, data kept" '[ "$rc" = 1 ]' \
  'grep -qF "mise run local-stack-down" "$tmp/notready.out"' '! grep -q "^docker build" "$tmp/notready"' \
  '! grep -q "kind delete" "$tmp/notready"' '[ "$(cat "$data/postgres/marker")" = keep ]'
# helm fails (#2071 F5): exit 1 with the pods' diagnostics, the cluster and the data kept.
: >"$tmp/helmfail"
env -i "${ports[@]}" PATH="$tmp/bin:$base" HOME="$tmp" XDG_RUNTIME_DIR="$tmp/run" STUB_LOG="$tmp/helmfail" STUB_HELM_FAIL=1 timeout 60 "$SCRIPT" >"$tmp/helmfail.out" 2>&1
rc=$?
all "a failed helm install exits 1 with the pod diagnostics, cluster and data kept" '[ "$rc" = 1 ]' \
  'has "$tmp/helmfail" "kubectl --context kind-micold-local -n micold get pods -o wide"' \
  'has "$tmp/helmfail" "kubectl --context kind-micold-local -n micold describe pods"' \
  '! has "$tmp/helmfail" "kind delete"' '[ "$(cat "$data/postgres/marker")" = keep ]' '! has "$tmp/helmfail" "port-forward"'
# A port-forward exits: the stack stops by itself, the cluster kept.
: >"$tmp/fwdexit"
env -i "${ports[@]}" PATH="$tmp/bin:$base" HOME="$tmp" XDG_RUNTIME_DIR="$tmp/run" STUB_LOG="$tmp/fwdexit" STUB_FWD_EXIT=1 timeout 60 "$SCRIPT" >"$tmp/fwdexit.out" 2>&1
rc=$?
all "an exited port-forward stops the stack, the cluster kept" '[ "$rc" = 0 ]' \
  'grep -qF "a port-forward exited; stopping" "$tmp/fwdexit.out"' '! has "$tmp/fwdexit" "kind delete"' '[ "$(cat "$data/postgres/marker")" = keep ]'
# The cluster is gone but the data directory is not: created with the same mount, data untouched (FR-008).
echo keep >"$data/orchestrator/marker"
run_stack "$tmp/recreate"
l="$tmp/recreate"
all "a missing cluster is recreated with the existing data directory untouched" 'has "$l" "kind create cluster --retain --name micold-local --config "' \
  'grep -qF "hostPath: $data" "$l.kind-config"' '[ "$(cat "$data/orchestrator/marker")" = keep ]' '[ "$(cat "$data/postgres/marker")" = keep ]'

[ "$(cat "$pw")" = "$pw1" ] && has "$tmp/recreate" "--set-file postgres.password=$pw" && pass "a rerun and a recreated cluster get the same Postgres password" || fail "password changed: $(cat "$pw")"

# Reuse without the mount, or with another source: refused, nothing built (FR-009).
for m in "" "/var/micold-local=$tmp/elsewhere"; do
  : >"$tmp/nomount"
  env -i "${ports[@]}" PATH="$tmp/bin:$base" HOME="$tmp" XDG_RUNTIME_DIR="$tmp/run" STUB_LOG="$tmp/nomount" STUB_CLUSTERS=micold-local STUB_MOUNTS="$m" timeout 60 "$SCRIPT" >"$tmp/nomount.out" 2>&1
  rc=$?
  all "reuse without the data mount is refused (mounts: ${m:-none})" '[ "$rc" = 1 ]' \
    'grep -qF "local-stack: cluster micold-local has no data mount for $data; run mise run local-stack-down, then rerun" "$tmp/nomount.out"' \
    '! grep -q "^docker build" "$tmp/nomount"'
done

# The lock (FR-014): a second run while one runs, even for another data directory, is refused
# before any tool call and writes nothing.
start_stack "$tmp/holder"
holder=$stack
for sub in down reset; do
  : >"$tmp/held-$sub"
  env -i "${ports[@]}" PATH="$tmp/bin:$base" HOME="$tmp" XDG_RUNTIME_DIR="$tmp/run" STUB_LOG="$tmp/held-$sub" timeout 60 "$SCRIPT" "$sub" >"$tmp/held-$sub.out" 2>&1
  rc=$?
  [ "$rc" = 1 ] && grep -qF "another local-stack is running" "$tmp/held-$sub.out" && [ ! -s "$tmp/held-$sub" ] && [ -d "$data/postgres" ] && pass "$sub is refused while a stack holds the lock" || fail "held $sub ($rc): $(cat "$tmp/held-$sub.out" "$tmp/held-$sub")"
done
: >"$tmp/second"
env -i "${ports[@]}" PATH="$tmp/bin:$base" HOME="$tmp" XDG_RUNTIME_DIR="$tmp/run" STUB_LOG="$tmp/second" MICOLD_LOCAL_DATA_DIR="$tmp/second-data" timeout 60 "$SCRIPT" >"$tmp/second.out" 2>&1
rc=$?
[ "$rc" = 1 ] && grep -qF "local-stack: another local-stack is running; stop it first" "$tmp/second.out" && [ ! -s "$tmp/second" ] && [ ! -e "$tmp/second-data" ] && pass "a second run is refused, runs nothing and writes nothing" || fail "second run ($rc): $(cat "$tmp/second.out" "$tmp/second")"
# A killed holder whose port-forward children live on does not hold the lock (children get 9>&-).
kill -KILL "$holder"; wait "$holder" 2>/dev/null
run_stack "$tmp/after"
has "$tmp/after" "helm upgrade" && pass "a run after a killed holder, its forwards still alive, proceeds" || fail "after killed holder: $(cat "$tmp/after.out")"

# down and reset (FR-006, FR-010, FR-015). sub <log> <subcommand> <env...> runs one with the stubs.
sub() {
  local name="$1" cmd="$2"; shift 2
  : >"$tmp/$name"
  env -i "${ports[@]}" PATH="${SUB_PATH:-$tmp/bin:$base}" HOME="$tmp" XDG_RUNTIME_DIR="$tmp/run" STUB_LOG="$tmp/$name" "$@" timeout 60 "$SCRIPT" "$cmd" >"$tmp/$name.out" 2>&1
}
echo keep >"$data/postgres/marker"
sub down down
rc=$?
all "down deletes the cluster and keeps the data" '[ "$rc" = 0 ]' 'has "$tmp/down" "kind delete cluster --name micold-local"' '[ "$(cat "$data/postgres/marker")" = keep ]'
sub down-none down MICOLD_LOCAL_DATA_DIR="$tmp/absent"
[ $? = 0 ] && [ ! -e "$tmp/absent" ] && pass "down exits 0 with no cluster and no data directory, and creates none" || fail "down none: $(cat "$tmp/down-none.out")"
sub reset-none reset MICOLD_LOCAL_DATA_DIR="$tmp/absent"
[ $? = 0 ] && grep -qF "local-stack: nothing to remove at $tmp/absent" "$tmp/reset-none.out" && has "$tmp/reset-none" "kind delete cluster --name micold-local" && [ ! -e "$tmp/absent" ] && pass "reset with nothing there exits 0: nothing to remove" || fail "reset none: $(cat "$tmp/reset-none.out")"
mkdir -p "$tmp/rd/postgres"; echo x >"$tmp/rd/postgres/f"
sub reset reset MICOLD_LOCAL_DATA_DIR="$tmp/rd"
rc=$?
all "reset deletes the cluster and the data directory" '[ "$rc" = 0 ]' '[ ! -e "$tmp/rd" ]' 'grep -qF "local-stack: removed $tmp/rd" "$tmp/reset.out"' \
  'has "$tmp/reset" "kind delete cluster --name micold-local"' '! has "$tmp/reset" "docker run"'
# Files the host rm cannot remove (the pods' UIDs): an rm that fails until the container rm ran.
mkdir -p "$tmp/rmbin" "$tmp/rf/postgres" "$tmp/rf/daemon-0"; : >"$tmp/rmflag"
printf '#!/usr/bin/env bash\n[ -e "$STUB_RM_FAIL" ] && exit 1\nexec %s "$@"\n' "$(command -v rm)" >"$tmp/rmbin/rm"; chmod +x "$tmp/rmbin/rm"
SUB_PATH="$tmp/rmbin:$tmp/bin:$base" sub reset-rf reset MICOLD_LOCAL_DATA_DIR="$tmp/rf" STUB_RM_FAIL="$tmp/rmflag"
[ $? = 0 ] && [ ! -e "$tmp/rf" ] && grep -qE "^docker run --rm -v $tmp/rf:/d:z --entrypoint sh kindest/node:[^ ]+ -c find /d -mindepth 1 -delete" "$tmp/reset-rf" && pass "reset removes container-written files through the runtime when the host rm fails" || fail "reset rm fail: $(cat "$tmp/reset-rf.out" "$tmp/reset-rf")"
# A container rm that cannot help either: exit 1, naming what is left.
mkdir -p "$tmp/rk/postgres"; : >"$tmp/rmflag2"
SUB_PATH="$tmp/rmbin:$tmp/bin:$base" sub reset-left reset MICOLD_LOCAL_DATA_DIR="$tmp/rk" STUB_RM_FAIL="$tmp/rmflag2" STUB_KEEP=1
[ $? = 1 ] && grep -qF "local-stack: could not remove all of $tmp/rk" "$tmp/reset-left.out" && pass "reset that cannot remove everything exits 1 naming the leftover path" || fail "reset left: $(cat "$tmp/reset-left.out")"
# Safety: /, $HOME, an ancestor of $HOME and a path with an empty last component are refused, nothing deleted.
for bad in / "$tmp" "$(dirname "$tmp")" "$tmp/real/" "$tmp/real/."; do
  sub reset-bad reset MICOLD_LOCAL_DATA_DIR="$bad"
  [ $? = 1 ] && grep -q "refusing to remove" "$tmp/reset-bad.out" && [ -d "$tmp/real" ] && [ -d "$tmp/bin" ] && pass "reset refuses $bad" || fail "reset $bad: $(cat "$tmp/reset-bad.out")"
done

# #2317 FR-002: MICOLD_LOCAL_DAEMONS sets daemons.count (1 to 8, default 2); empty is the default.
run_stack "$tmp/d-empty" MICOLD_LOCAL_DAEMONS=
has "$tmp/d-empty" "--set daemons.count=2 " && pass "an empty MICOLD_LOCAL_DAEMONS is the default of 2" || fail "empty daemons: $(grep helm "$tmp/d-empty")"
run_stack "$tmp/d-one" MICOLD_LOCAL_DAEMONS=1 MICOLD_LOCAL_DATA_DIR="$tmp/d-one-data"
all "MICOLD_LOCAL_DAEMONS=1 gives daemons.count=1 and only daemon-0" \
  'has "$tmp/d-one" "--set daemons.count=1 "' '[ -d "$tmp/d-one-data/daemon-0" ]' '[ ! -e "$tmp/d-one-data/daemon-1" ]'
run_stack "$tmp/d-three" MICOLD_LOCAL_DAEMONS=3 MICOLD_LOCAL_DATA_DIR="$tmp/d-three-data"
all "MICOLD_LOCAL_DAEMONS=3 gives daemons.count=3 and creates daemon-2" \
  'has "$tmp/d-three" "--set daemons.count=3 "' '[ -d "$tmp/d-three-data/daemon-2" ]'
for v in 0 9 02 -1 two 1.5; do
  : >"$tmp/d-bad"
  rm -rf "$tmp/d-bad-home"; mkdir "$tmp/d-bad-home"
  rc=0
  env -i "${ports[@]}" PATH="$tmp/bin:$base" HOME="$tmp/d-bad-home" XDG_RUNTIME_DIR="$tmp/run" STUB_LOG="$tmp/d-bad" MICOLD_LOCAL_DAEMONS="$v" timeout 60 "$SCRIPT" >"$tmp/d-bad.out" 2>&1 || rc=$?
  [ "$rc" = 2 ] && grep -qxF "local-stack: MICOLD_LOCAL_DAEMONS=$v is not a whole number from 1 to 8" "$tmp/d-bad.out" && only_probe "$tmp/d-bad" && [ -z "$(ls -A "$tmp/d-bad-home")" ] \
    && pass "MICOLD_LOCAL_DAEMONS=$v is refused before any change" || fail "MICOLD_LOCAL_DAEMONS=$v: rc=$rc $(cat "$tmp/d-bad.out" "$tmp/d-bad"; ls -A "$tmp/d-bad-home")"
done

# #2317 FR-011: one sign-in line per daemon after the web client line, in index order.
exp2="local-stack: sign in      kubectl --context kind-micold-local -n micold exec -it deployment/micold-orchestrator -c daemon-0 -- claude auth login   (local-0, once; kept in $data/daemon-0)"
exp2b="${exp2//daemon-0/daemon-1}"; exp2b="${exp2b//local-0/local-1}"
grep -A2 '^local-stack: web client' "$tmp/d-empty.out" >"$tmp/si2"
[ "$(sed -n 2p "$tmp/si2")" = "$exp2" ] && [ "$(sed -n 3p "$tmp/si2")" = "$exp2b" ] && [ "$(grep -c '^local-stack: sign in' "$tmp/d-empty.out")" = 2 ] \
  && pass "the default run prints one sign-in line per daemon, daemon-0 then daemon-1" || fail "sign-in lines: $(cat "$tmp/d-empty.out")"
all "MICOLD_LOCAL_DAEMONS=3 prints three sign-in lines in index order" \
  '[ "$(grep -c "^local-stack: sign in" "$tmp/d-three.out")" = 3 ]' \
  '[ "$(grep "^local-stack: sign in" "$tmp/d-three.out" | grep -o -- "-c daemon-[0-9]" | tr "\n" " ")" = "-c daemon-0 -c daemon-1 -c daemon-2 " ]'

# Ports overridable.
run_stack "$tmp/ports" MICOLD_LOCAL_API_PORT=9730 MICOLD_LOCAL_WEB_PORT=9731
has "$tmp/ports" "port-forward deployment/micold-orchestrator 9730:8730" && has "$tmp/ports" "EXPO_PUBLIC_ORCHESTRATOR_URL=ws://127.0.0.1:9730/api/ws" && has "$tmp/ports" "port-forward service/micold-web 9731:8731" && pass "port overrides reach the build and the forwards" || fail "port overrides"

# A missing tool: named, with the process hint, non-zero, nothing created (the runtime probe, docker --version, aside).
rm "$tmp/bin/kind"
: >"$tmp/missing"
if env -i "${ports[@]}" PATH="$tmp/bin:$base" HOME="$tmp" XDG_RUNTIME_DIR="$tmp/run" STUB_LOG="$tmp/missing" timeout 60 "$SCRIPT" >"$tmp/missing.out" 2>&1; then
  fail "a missing kind exited 0"
elif grep -q "kind is not installed" "$tmp/missing.out" && grep -q "MICOLD_LOCAL_MODE=process" "$tmp/missing.out" && only_probe "$tmp/missing"; then
  pass "a missing tool is named with the process hint and nothing runs"
else fail "missing tool: $(cat "$tmp/missing.out" "$tmp/missing")"; fi

# An unknown mode is refused.
if env -i "${ports[@]}" PATH="$tmp/bin:$base" HOME="$tmp" MICOLD_LOCAL_MODE=bogus timeout 60 "$SCRIPT" >"$tmp/bogus.out" 2>&1; then fail "an unknown mode ran"
elif grep -q "MICOLD_LOCAL_MODE=bogus" "$tmp/bogus.out"; then pass "an unknown mode is refused by name"; else fail "bogus: $(cat "$tmp/bogus.out")"; fi

exit "$failures"
