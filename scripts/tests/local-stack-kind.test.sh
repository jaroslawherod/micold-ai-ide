#!/usr/bin/env bash
# scripts/local-stack/local-stack.sh in kind mode, pod topology (#2657 S2) with stub docker, kind, kubectl, helm,
# helmfile and node on PATH recording their argv: mode selection, the missing-tool refusal, the host layout
# (dumps, orchestrator-pvc, secrets, layout) and its modes, secrets kept across runs and
# never in argv or logs, what the helmfile is told, one install (two when a dump is restored),
# the dump at `down` and the restore at `up`, refusal of foreign directories, cluster reuse, the data mount check, a stopped node, down and reset,
# ephemeral, the refused daemon count (#2838), the CloudNativePG fetch failure and the single-run lock. No cluster is
# needed; the live run is CI's `kube-prod-e2e` shard `local`.

set -uo pipefail
ROOT="$(git -C "$(dirname "$0")" rev-parse --show-toplevel)"
SCRIPT="$ROOT/scripts/local-stack/local-stack.sh"

failures=0
fail() { printf 'FAIL  %s\n' "$1"; failures=$((failures + 1)); }
pass() { printf 'ok    %s\n' "$1"; }

tmp="$(mktemp -d)"
# A setgid TMPDIR (the daemon host's /tmp) would hand every directory made below it mode 2xxx (#2418).
chmod g-s "$tmp"
trap 'pkill -f "$tmp/bin" 2>/dev/null || true; rm -rf "$tmp"' EXIT
mkdir "$tmp/bin"
# What `helm get values -a` and the notes of the release hold (#3015); `enabled` is a key of other values too.
printf 'listener:\n  enabled: true\nnetworkPolicy:\n  clusterCIDRs: []\n  daemons:\n    enabled: true\n    exceptions: []\n  enabled: false\nprovisioner:\n  enabled: true\n' >"$tmp/values"
grep -F 'NOT RESTRICTED' "$ROOT/deploy/helm/micold/templates/NOTES.txt" >"$tmp/notes"
for tool in docker kind kubectl helm helmfile node; do
  cat >"$tmp/bin/$tool" <<STUB
#!/usr/bin/env bash
echo "$tool \$*" >>"\$STUB_LOG"
case "$tool \$*" in
  "kind get clusters") printf '%s\n' \${STUB_CLUSTERS:-} ;;
  "kind get nodes"*) echo micold-local-control-plane ;;
  "docker exec -i "*hosts.toml*) cat >/dev/null; [ -z "\${STUB_MIRROR_FAIL:-}" ] || exit 1 ;;
  # A reader that exits before the writer's echo would hand the writer SIGPIPE and fail the script's pipelines: read it all.
  "kubectl"*"apply -f -") cat >/dev/null ;;
  kubectl*pg_dump*) [ -z "\${STUB_DUMP_FAIL:-}" ] || exit 1; echo DUMPDATA ;;
  kubectl*pg_restore*) [ -z "\${STUB_RESTORE_FAIL:-}" ] || exit 1 ;;
  kubectl*"get cluster.postgresql.cnpg.io"*) [ -z "\${STUB_NO_DB:-}" ] || exit 1 ;;
  kubectl*"get --raw"*) [ -z "\${STUB_NO_API:-}" ] || exit 1 ;;
  "kubectl"*"get pod -l cnpg.io/cluster=micold-db"*) [ -n "\${STUB_NO_PRIMARY:-}" ] || echo pod/micold-db-1 ;;
  "kubectl"*"create secret"*) echo "kind: Secret" ;;
  "node "*local-stack-template-edits.mjs) cat >/dev/null; printf '%s' "\${STUB_TEMPLATE_EDITS:-}" ;;
  "node "*) echo '{"kind":"Secret"}' ;;
  kubectl*"exec deployment/micold-orchestrator -c orchestrator -- /micold-daemon orchestrator auth local-link"*) echo stub-link-token ;;
  # The look at the owner's network-policy.yaml before anything is changed (#3015).
  "helmfile "*" template "*) [ -z "\${STUB_POLICY_BAD:-}" ] || { echo 'networkPolicy.daemons.exceptions[0]: no destination' >&2; exit 1; } ;;
  "helm get values"*) [ -z "\${STUB_NO_RELEASE:-}" ] || { echo "Error: release: not found" >&2; exit 1; }; printf '%b' "\${STUB_VALUES-\$(cat "$tmp/values")}" ;;
  # Helm prints the notes after the pods' lines, and the notes hold the command of the check.
  "helm test"*) printf '%s\n' "\${STUB_CHECK:-ok: a daemon pod cannot reach 10.0.0.1:8080}"; cat "$tmp/notes"; exit "\${STUB_CHECK_RC:-0}" ;;
  "helmfile "*tier=app*) [ -z "\${STUB_HELM_FAIL:-}" ] || exit 1 ;;
  "docker inspect -f {{.State.Running}}"*) printf '%s\n' "\${STUB_RUNNING:-true}" ;;
  # The new orchestrator never gets ready after its restart (#3161).
  "kubectl"*"rollout status deployment/micold-orchestrator"*)
    [ -z "\${STUB_ROLLOUT_FAIL:-}" ] || ! grep -q "rollout restart deployment/micold-orchestrator" "\$STUB_LOG" || exit 1 ;;
  "docker start "*) [ -z "\${STUB_START_FAIL:-}" ] || exit 1 ;;
  "kubectl"*" wait "*) [ -z "\${STUB_WAIT_FAIL:-}" ] || exit 1 ;;
  "docker inspect"*PortBindings*) printf '%b' "\${STUB_PORTS-30730/tcp=127.0.0.1:\$MICOLD_LOCAL_API_PORT\\n30731/tcp=127.0.0.1:\$MICOLD_LOCAL_WEB_PORT\\n}" ;;
  "docker inspect"*) printf '%s\n' "\${STUB_MOUNTS:-}" ;;
  # BUG-2829: claims of listener-made pods as "<name>|<class>|<volume>" lines, their volumes' paths in the node.
  kubectl*"get pvc -l micold.dev/instance"*) [ -z "\${STUB_PVC_FAIL:-}" ] || exit 1; printf '%b' "\${STUB_PVCS:-}" ;;
  kubectl*"get deployment -l micold.dev/instance"*) echo deployment.apps/micold-d1 ;;
  kubectl*"get pv "*) [ -n "\${STUB_NO_PATH:-}" ] || echo "/var/local-path-provisioner/\$5" ;;
  "docker exec"*"cp -a"*) [ -z "\${STUB_COPY_FAIL:-}" ] || exit 1; [ -z "\${STUB_COPY_WAIT:-}" ] || sleep 3 ;;
  # image-smoke pipes its initialize request to the daemon image (#2981): read it, as docker does, or a stub that
  # leaves first breaks the writer's pipe and fails the whole run.
  "docker run --rm -i "*) cat >/dev/null ;;
  "docker run"*) [ -z "\${STUB_RM_FAIL:-}" ] || [ -n "\${STUB_KEEP:-}" ] || unlink "\$STUB_RM_FAIL" ;;
  # The daemon data directories as they are when kind is called (#2317 FR-004).
  "kind create cluster"*) cp "\${@: -1}" "\$STUB_LOG.kind-config"
    d="\$(sed -n 's/^.*hostPath: //p' "\${@: -1}" | sed -n 1p)"; stat -c '%n %a' "\$d"/daemon-* >"\$STUB_LOG.daemon-dirs" 2>&1 ;;
  *"crictl images") printf 'docker.io/library/micold-orchestrator  local  1  1MB\ndocker.io/library/micold-web  local  2  1MB\n'
    [ -n "\${STUB_NO_DAEMON_IMAGE:-}" ] || echo 'docker.io/library/micold-daemon  local  3  1MB'
    [ -z "\${STUB_MANY_IMAGES:-}" ] || seq -f 'registry.k8s.io/filler-%g  v1  4  1MB' 5000 ;;
esac
exit 0
STUB
  chmod +x "$tmp/bin/$tool"
done
# PATH with the stubs and the base tools only, so a real kind on the host is never reached.
base="$tmp/base"
mkdir "$base"
for t in bash env awk seq sleep cat grep mkdir mktemp rm kill dirname git setsid printf pkill timeout flock sed chmod cp od tr stat head ls unlink ln openssl date mv find sort touch wc basename tail id uname cmp; do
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
# start_stack <log> <env...>: start the stack in its own session (pid in $stack) and wait for its summary, with
# MICOLD_LOCAL_EPHEMERAL=1 for the line that says it now waits.
start_stack() {
  local log="$1"; shift
  : >"$log"
  env -i "${ports[@]}" PATH="$tmp/bin:$base" HOME="$tmp" XDG_RUNTIME_DIR="$tmp/run" STUB_LOG="$log" "$@" setsid "$SCRIPT" >"$log.out" 2>&1 &
  stack=$!
  local i line='local-stack: web client'
  case " $* " in *" MICOLD_LOCAL_EPHEMERAL=1 "*) line='Ctrl+C dumps the database and deletes the cluster' ;; esac
  for i in $(seq 1 "${START_WAIT:-100}"); do
    grep -q "$line" "$log.out" && break
    kill -0 "$stack" 2>/dev/null || break
    sleep 0.1
  done
}
# run_stack <log> <env...>: start_stack, then wait for it to return (ephemeral: TERM it first). Its status in $stack_rc.
run_stack() {
  start_stack "$@"
  local pid=$stack i
  case " $* " in *" MICOLD_LOCAL_EPHEMERAL=1 "*) kill -TERM "$pid" 2>/dev/null ;; esac
  for i in $(seq 1 100); do kill -0 "$pid" 2>/dev/null || break; sleep 0.1; done
  kill -0 "$pid" 2>/dev/null && { fail "the stack did not return: $1"; kill -KILL "$pid"; }
  wait "$pid" 2>/dev/null
  stack_rc=$?
  # Why it exited, for a failure that does not happen again (a CI run keeps nothing else).
  case "$stack_rc" in 0|130) ;; *) echo "the stack exited $stack_rc ($*); its last lines:"; tail -n 20 "$1.out" | sed 's/^/  | /' ;; esac
}
# listen_on <port>: something else listens on the loopback port, until `unlisten`.
listen_on() {
  python3 -I -c 'import socket,sys,time
s=socket.socket(); s.setsockopt(socket.SOL_SOCKET, socket.SO_REUSEADDR, 1)
s.bind(("127.0.0.1", int(sys.argv[1]))); s.listen(64); time.sleep(120)' "$1" &
  listener=$!
  local i
  for i in $(seq 1 50); do (exec 3<>"/dev/tcp/127.0.0.1/$1") 2>/dev/null && break; sleep 0.1; done
}
unlisten() { kill "$listener" 2>/dev/null; wait "$listener" 2>/dev/null; }
has() { grep -qF -- "$2" "$1"; }
# all <description> <condition>...: pass once if every condition holds, else one FAIL per failing one.
all() {
  local all_desc="$1" c ok=1; shift
  for c in "$@"; do eval "$c" || { fail "$all_desc: $c"; ok=0; }; done
  [ "$ok" = 1 ] && pass "$all_desc"
  true
}
# only_probe <log>: the log holds no call but the runtime probe (docker --version).
only_probe() { [ -z "$(grep -vx 'docker --version' "$1")" ]; }
printf 'docker --version\nkubectl get pods\n' >"$tmp/probe-check"
only_probe "$tmp/probe-check" && fail "only_probe accepts a kubectl call" || pass "only_probe rejects any call beside docker --version"

KIND_SCRIPT="$ROOT/scripts/local-stack/local-stack-kind.sh"
grep -qF 'API_PORT="${MICOLD_LOCAL_API_PORT:-8730}"' "$KIND_SCRIPT" && grep -qF 'WEB_PORT="${MICOLD_LOCAL_WEB_PORT:-8731}"' "$KIND_SCRIPT" \
  && pass "the default ports are 8730 and 8731" || fail "the default ports changed"

mkdir "$tmp/manifests"; echo chart >"$(KUBE_MANIFESTS_DEST="$tmp/manifests" "$ROOT/scripts/dev/install-kube-tools.sh" --path cloudnative-pg)"
ports+=(KUBE_MANIFESTS_DEST="$tmp/manifests")
# Every install is one call of the helmfile's `local` environment (#2913): the operator and the fakes, then the release.
HELMFILE="helmfile --no-color -f $ROOT/deploy/helmfile.yaml.gotmpl -e local --state-values-set context=kind-micold-local,namespace=micold sync"
# run_fg <log> <env...>: one foreground run (no TERM), output in <log>.out.
run_fg() {
  local log="$1"; shift
  : >"$log"
  env -i "${ports[@]}" PATH="${SUB_PATH:-$tmp/bin:$base}" HOME="$tmp" XDG_RUNTIME_DIR="$tmp/run" STUB_LOG="$log" "$@" timeout 60 "$SCRIPT" >"$log.out" 2>&1
}

# Fresh cluster, default mode is kind.
run_stack "$tmp/fresh"
l="$tmp/fresh"
has "$l" "kind create cluster --retain --name micold-local --config " && pass "default mode is kind and creates micold-local" || fail "no kind create: $(cat "$l" "$l.out")"
has "$l" "docker build -f $ROOT/packaging/orchestrator/Dockerfile -t micold-orchestrator:local $ROOT" && has "$l" "docker build -f $ROOT/packaging/orchestrator/Dockerfile --target daemon -t micold-daemon:local $ROOT" \
  && has "$l" "docker build -f $ROOT/packaging/web/Dockerfile --build-arg EXPO_PUBLIC_ORCHESTRATOR_URL=ws://127.0.0.1:$api/api/ws -t micold-web:local $ROOT" && pass "the three images are built" || fail "images not built"
[ "$(grep -c '^kind load image-archive --name micold-local ' "$l")" = 3 ] && pass "all three images loaded" || fail "images not loaded"
has "$l" "docker exec -i micold-local-control-plane sh -c mkdir -p /etc/containerd/certs.d/docker.io" && pass "the node pulls docker.io through the mirror (#3351)" || fail "no docker.io mirror"
run_fg "$tmp/nomirror" STUB_MIRROR_FAIL=1 MICOLD_LOCAL_DATA_DIR="$tmp/nomirror-data" && rc=0 || rc=$?
all "a node that cannot take the mirror stops the stack and deletes the cluster" '[ "$rc" != 0 ]' \
  'has "$tmp/nomirror" "kind delete cluster --name micold-local"' '! has "$tmp/nomirror" "tier=app"'
# #2469: an image the node's CRI does not list after the loads stops the stack before helm, with the evidence.
run_fg "$tmp/noimg" STUB_NO_DAEMON_IMAGE=1 && rc=0 || rc=$?
all "a node without micold-daemon:local after kind load exits non-zero with the evidence, before helm" '[ "$rc" != 0 ]' \
  'has "$tmp/noimg.out" "the node has no docker.io/library/micold-daemon:local after kind load"' \
  'has "$tmp/noimg.out" "containerd'"'"'s image names"' 'has "$tmp/noimg.out" "df -h /var/lib/containerd"' \
  'has "$tmp/noimg" "crictl images"' '! has "$tmp/noimg" "tier=app"'
# #3099: a reader that leaves at its first match breaks the writer's pipe, and pipefail then reads "no match". A list longer
# than a pipe holds makes that happen every time.
run_fg "$tmp/manyimg" STUB_MANY_IMAGES=1 MICOLD_LOCAL_DATA_DIR="$tmp/many-data" && rc=0 || rc=$?
all "an image listed before many others is found (#3099)" '[ "$rc" = 0 ]' '! has "$tmp/manyimg.out" "the node has no"'
run_fg "$tmp/manyclusters" STUB_CLUSTERS="micold-local $(seq -s ' ' -f 'other-%g' 5000)" MICOLD_LOCAL_DATA_DIR="$tmp/many-data" \
  STUB_MOUNTS="/var/micold-local=$tmp/many-data" && rc=0 || rc=$?
all "a cluster listed before many others is reused (#3099)" '[ "$rc" = 0 ]' 'has "$tmp/manyclusters.out" "reusing cluster micold-local"' \
  '! has "$tmp/manyclusters" "kind create cluster"'
# The layout (FR-004, FR-006): modes, files, no sidecar paths.
all "the layout has dumps (1777), orchestrator-pvc (0777), secrets (0700), data 0700, and no daemon-pvc (#2838)" \
  '[ "$(stat -c %a "$data")" = 700 ]' '[ "$(stat -c %a "$data/dumps")" = 1777 ]' '[ "$(stat -c %a "$data/orchestrator-pvc")" = 777 ]' \
  '[ "$(stat -c %a "$data/secrets")" = 700 ]' \
  '[ "$(cat "$data/layout")" = pods-v1 ]' '[ ! -e "$data/postgres" ]' '[ ! -e "$data/postgres-password" ]' '[ ! -e "$data/daemon-pvc-0" ]'
all "the secrets files are 0600" '[ "$(stat -c %a "$data/secrets/ca.key")" = 600 ]' '[ "$(stat -c %a "$data/secrets/ca.crt")" = 600 ]' \
  '[ "$(stat -c %a "$data/secrets/link.key")" = 600 ]' '[ "$(stat -c %a "$data/secrets/link.crt")" = 600 ]'
c="$l.kind-config"
grep -qF "hostPath: $data" "$c" && grep -qF "containerPath: /var/micold-local" "$c" && grep -qF "selinuxRelabel: true" "$c" && ! grep -q __MICOLD "$c" && pass "the kind config mounts the data directory at /var/micold-local" || fail "kind config: $(cat "$c" 2>&1)"
all "the listener's claims go to <data>/instance-pvc through a link in the node, made before the chart (BUG-2829)" \
  '[ "$(stat -c %a "$data/instance-pvc")" = 777 ]' \
  'has "$l" "ln -sfnT /var/micold-local/instance-pvc /var/local-path-provisioner/micold"' \
  '[ "$(grep -n "ln -sfnT" "$l" | sed -n 1p | cut -d: -f1)" -lt "$(grep -n "^helmfile .*tier=app" "$l" | sed -n 1p | cut -d: -f1)" ]'
# CloudNativePG (FR-019) before the release, both through the helmfile and nothing beside it.
all "the operator and the fakes are installed before the release, all by the helmfile (#2913)" \
  'has "$l" "$HELMFILE -l tier!=app --state-values-set secretsDir=$data/secrets"' \
  '[ "$(grep -n "tier!=app" "$l" | sed -n 1p | cut -d: -f1)" -lt "$(grep -n "tier=app" "$l" | sed -n 1p | cut -d: -f1)" ]' \
  '! grep -vqE "^helm (get values|test) " < <(grep -E "^helm |^kubectl .* apply " "$l")'
# Install, one step on a new cluster with no dump, the values sources of FR-002.
[ "$(grep -c '^helmfile .*tier=app' "$l")" = 1 ] && pass "a new cluster installs in one step" || fail "installs: $(grep helmfile "$l")"
all "the release is told where the generated Secrets are and nothing it was not asked for" \
  'grep -qxF "$HELMFILE -l tier=app --state-values-set secretsDir=$data/secrets --state-values-set webPort=$web" "$l"'
# No generated value reaches argv, the environment or a log (SC-007).
leak=0
for f in "$data"/secrets/*.key; do
  while read -r line; do case "$line" in -----*) ;; *) grep -qF -- "$line" "$l" "$l.out" && leak=1 ;; esac; done <"$f"
done
[ "$leak" = 0 ] && pass "no secret key line appears in a call or the output" || fail "a secret value leaked"
# #2689 (FR-020): the listener is waited for after the release.
lis_at="$(grep -n "rollout status deployment/micold-listener" "$l" | tail -1 | cut -d: -f1)"
app_at="$(grep -n "^helmfile .*tier=app" "$l" | tail -1 | cut -d: -f1)"
[ -n "$app_at" ] && [ -n "$lis_at" ] && [ "$app_at" -lt "$lis_at" ] && pass "the listener is waited for after the release" || fail "order: release $app_at listener $lis_at"
has "$l" "rollout restart" && fail "a fresh cluster was restarted" || pass "a fresh cluster is not restarted"
has "$l" "pg_restore" && fail "a restore ran with no dump" || pass "no dump, no restore"
has "$l" "kubectl --context kind-micold-local -n micold exec deployment/micold-orchestrator -c orchestrator -- /micold-daemon orchestrator auth local-link --data-dir /var/lib/micold --config /etc/micold/daemon.toml" \
  && grep -qF "http://127.0.0.1:$web/?link=stub-link-token" "$l.out" && pass "a one-time local access link is minted and printed as a web URL" || fail "no sign-in link: $(cat "$l" "$l.out")"
# BUG-2925: no port forward: the cluster publishes both ports on loopback, and the command returns.
all "up returns after the summary and starts no port forward (BUG-2925)" '[ "$stack_rc" = 0 ]' '! has "$l" "port-forward"' 'grep -q "^local-stack: web client" "$l.out"'
kind_config="$c"
published() { grep -A2 "containerPort: $1" "$kind_config" | tr -d ' \n'; }
all "the kind config publishes both ports on loopback, to the NodePorts 30730 and 30731" \
  '[ "$(published 30730)" = "-containerPort:30730hostPort:${api}listenAddress:\"127.0.0.1\"" ]' \
  '[ "$(published 30731)" = "-containerPort:30731hostPort:${web}listenAddress:\"127.0.0.1\"" ]'
has "$l" "kind delete cluster" && fail "a returned up deleted the cluster" || pass "the cluster is kept"
grep -qF "local-stack: kept cluster micold-local (mise run local-stack-down removes it; mise run local-stack-reset also removes $data)" "$l.out" && pass "the kept cluster is named with how to remove it" || fail "no kept message: $(cat "$l.out")"
# #2838: no fixed daemons, so no per-daemon sign-in line.
! grep -q '^local-stack: sign in' "$l.out" && pass "no daemon sign-in line" || fail "a daemon sign-in line: $(cat "$l.out")"
ca1="$(cat "$data/secrets/ca.crt")"; link1="$(cat "$data/secrets/link.crt")"

# #3015 (FR-015): the start tells whether daemon pods are restricted, once the listener is there and after the addresses.
RESTRICTED="local-stack: network       daemon pods are restricted (checked)"
line_of() { grep -nF -- "$2" "$1" | tail -1 | cut -d: -f1; }
all "the start checks the daemon pods' policy after the listener and says the result after the addresses" 'grep -qxF "$RESTRICTED" "$l.out"' \
  'grep -qxF "helm test micold -n micold --kube-context kind-micold-local --timeout 1m" "$l"' \
  '[ "$(line_of "$l" "rollout status deployment/micold-listener")" -lt "$(line_of "$l" "helm test")" ]' \
  '[ "$(line_of "$l.out" "local-stack: web client")" -lt "$(line_of "$l.out" "$RESTRICTED")" ]'

# A rerun on the same data keeps the CA and the link certificate (FR-004); a kept cluster is reused.
run_stack "$tmp/reuse" STUB_CLUSTERS=micold-local MICOLD_LOCAL_KEEP=0 STUB_MOUNTS="/var/micold-local=$data"
l="$tmp/reuse"
all "a rerun keeps the CA and the link certificate" '[ "$(cat "$data/secrets/ca.crt")" = "$ca1" ]' '[ "$(cat "$data/secrets/link.crt")" = "$link1" ]'
all "a reuse starts an orchestrator and a listener that a killed down left stopped, before it waits for them (BUG-2829)" \
  '[ "$(grep -nF "scale deployment/micold-orchestrator deployment/micold-listener --replicas=1" "$l" | sed -n 1p | cut -d: -f1)" -lt "$(grep -nF "rollout status deployment/micold-orchestrator" "$l" | sed -n 1p | cut -d: -f1)" ]'
has "$l" "kind create cluster" && fail "reuse created a cluster" || pass "reuse skips kind create"
grep -qF "local-stack: reusing cluster micold-local" "$l.out" && pass "reuse says so" || fail "no reuse line"
[ "$(grep -c '^docker build' "$l")" = 3 ] && [ "$(grep -c '^kind load image-archive' "$l")" = 3 ] && pass "reuse rebuilds and reloads all three images" || fail "reuse build/load: $(cat "$l")"
[ "$(grep -c '^helmfile .*tier=app' "$l")" = 1 ] && ! has "$l" "daemons.count" && pass "a reuse installs in one step" || fail "reuse: $(grep helmfile "$l")"
all "a reuse restarts the Deployments, and there is no StatefulSet to restart" 'has "$l" "-n micold rollout restart deployment"' '! has "$l" "rollout restart statefulset"'
has "$l" "kind delete cluster" && fail "MICOLD_LOCAL_KEEP=0 deleted the cluster" || pass "MICOLD_LOCAL_KEEP is ignored, the cluster is kept"
has "$l" "pg_restore" && fail "a reuse restored a dump" || pass "a reuse never restores"

# #3161: the daemon image reaches the node only once the new orchestrator runs.
at() { grep -nE -- "$2" "$1" | sed -n 1p | cut -d: -f1; }
all "a reuse loads the daemon image after the upgrade and the orchestrator's restart, then restarts the rest (#3161)" \
  '[ "$(at "$l" "^helmfile .*tier=app")" -lt "$(at "$l" "rollout restart deployment/micold-orchestrator")" ]' \
  '[ "$(at "$l" "rollout restart deployment/micold-orchestrator")" -lt "$(at "$l" "^kind load .*micold-daemon|^docker save.*micold-daemon")" ]' \
  '[ "$(at "$l" "^docker save .*micold-daemon")" -lt "$(at "$l" "rollout restart deployment -l app.kubernetes.io/component!=orchestrator")" ]' \
  'grep -q "^helmfile .*tier=app.* wait=false$" "$l"' '! has "$l" "--values $data/daemon-template-edits.json"'
run_fg "$tmp/reusefail" STUB_CLUSTERS=micold-local STUB_MOUNTS="/var/micold-local=$data" STUB_HELM_FAIL=1
rc=$?
all "a failed upgrade never loads the new daemon image or restarts a workload (#3161)" '[ "$rc" = 1 ]' \
  'has "$tmp/reusefail" "micold-orchestrator:local"' '! grep -qE "^docker save .*micold-daemon" "$tmp/reusefail"' '! has "$tmp/reusefail" "rollout restart"'
run_fg "$tmp/rolloutfail" STUB_CLUSTERS=micold-local STUB_MOUNTS="/var/micold-local=$data" STUB_ROLLOUT_FAIL=1
rc=$?
all "an orchestrator that does not get ready keeps the new daemon image off the node and is diagnosed (#3161)" '[ "$rc" = 1 ]' \
  '! grep -qE "^docker save .*micold-daemon" "$tmp/rolloutfail"' 'has "$tmp/rolloutfail" "-n micold describe pods"'
run_stack "$tmp/edits" STUB_CLUSTERS=micold-local STUB_MOUNTS="/var/micold-local=$data" \
  STUB_TEMPLATE_EDITS='{"daemonTemplates":{"default":{"maxInstances":7}}}'
all "what the owner changed with kubectl edit is a value of the upgrade, and said (#3161)" '[ "$stack_rc" = 0 ]' \
  'has "$tmp/edits" "get daemontemplates.micold.dev -o json --show-managed-fields"' \
  'grep -q "^helmfile .*tier=app.* --values $data/daemon-template-edits.json" "$tmp/edits"' \
  '! grep -q "^helmfile .*tier!=app.*daemon-template-edits" "$tmp/edits"' \
  'grep -q "maxInstances\":7" "$data/daemon-template-edits.json"' \
  'grep -qF "keeping your changes to the daemon templates" "$tmp/edits.out"'
# The values themselves, from what kubectl answers (the script, with the real node).
edits_of() { printf '%s' "$1" | node "$ROOT/scripts/local-stack/local-stack-template-edits.mjs"; }
live='{"items":[{"metadata":{"name":"default","managedFields":[
 {"manager":"helm","fieldsV1":{"f:spec":{"f:image":{},"f:maxInstances":{}}}},
 {"manager":"kubectl-edit","fieldsV1":{"f:spec":{"f:maxInstances":{},"f:roles":{"f:coordinator":{"f:memory":{"f:requests":{}}},"f:worker":{"f:cpu":{"f:limits":{},"f:requests":{}}}}}}},
 {"manager":"orchestrator","subresource":"status","fieldsV1":{"f:status":{"f:phase":{}}}}]},
 "spec":{"image":"micold-daemon:local","maxInstances":3,"roles":{"coordinator":{"memory":{"limits":"8Gi","requests":"4Gi"}},"worker":{"cpu":{"limits":"2","requests":"2"}}}}},
 {"metadata":{"name":"mine","managedFields":[{"manager":"kubectl-create","fieldsV1":{"f:spec":{"f:image":{}}}}]},"spec":{"image":"x"}}]}'
want='{"daemonTemplates":{"default":{"maxInstances":3,"roles":{"coordinator":{"memory":{"requests":"4Gi"}},"worker":{"cpu":{"limits":"2","requests":"2"}}}}}}'
all "the values hold the fields another manager than Helm owns, of the chart's templates only (#3161)" '[ "$(edits_of "$live")" = "$want" ]'
no_limit="${live/\"limits\":\"8Gi\",/}"
all "a limit removed beside an edited request stays removed (#3161)" \
  '[ "$(edits_of "$no_limit")" = "${want/\"requests\":\"4Gi\"/\"requests\":\"4Gi\",\"limits\":null}" ]'
all "an untouched template gives no values (#3161)" \
  '[ -z "$(edits_of "{\"items\":[{\"metadata\":{\"name\":\"default\",\"managedFields\":[{\"manager\":\"helm\"}]},\"spec\":{}}]}")" ]'

# A stopped node: started, awaited, then the reuse path; the mount check comes first.
run_stack "$tmp/stopped" STUB_CLUSTERS=micold-local STUB_RUNNING=false STUB_MOUNTS="/var/micold-local=$data"
l="$tmp/stopped"
all "a stopped node is started, its kubeconfig refreshed and awaited until Ready, not recreated" \
  'has "$l" "docker start micold-local-control-plane"' 'has "$l" "kind export kubeconfig --name micold-local"' \
  'has "$l" "kubectl --context kind-micold-local wait node --all --for=condition=Ready --timeout=120s"' '! has "$l" "kind create cluster"' 'has "$l" "rollout restart"'
has "$tmp/reuse" "docker start" && fail "a running node was started" || pass "a running node is not started"
run_fg "$tmp/notready" STUB_CLUSTERS=micold-local STUB_RUNNING=false STUB_WAIT_FAIL=1 STUB_MOUNTS="/var/micold-local=$data"
rc=$?
all "a node that never gets Ready exits 1 naming local-stack-down, nothing built" '[ "$rc" = 1 ]' 'grep -qF "mise run local-stack-down" "$tmp/notready.out"' '! grep -q "^docker build" "$tmp/notready"' '! grep -q "kind delete" "$tmp/notready"'
# Reuse without the mount, or with another source: refused, nothing built (FR-009).
for m in "" "/var/micold-local=$tmp/elsewhere"; do
  run_fg "$tmp/nomount" STUB_CLUSTERS=micold-local STUB_MOUNTS="$m"
  rc=$?
  all "reuse without the data mount is refused (mounts: ${m:-none})" '[ "$rc" = 1 ]' \
    'grep -qF "local-stack: cluster micold-local has no data mount for $data; run mise run local-stack-down, then rerun" "$tmp/nomount.out"' '! grep -q "^docker build" "$tmp/nomount"' '! grep -q "^helm" "$tmp/nomount"'
done
# helm fails: exit 1 with the pods' diagnostics, cluster and data kept.
run_fg "$tmp/helmfail" STUB_HELM_FAIL=1
rc=$?
all "a failed helm install exits 1 with the pod diagnostics, cluster and data kept" '[ "$rc" = 1 ]' \
  'has "$tmp/helmfail" "kubectl --context kind-micold-local -n micold get pods -o wide"' 'has "$tmp/helmfail" "kubectl --context kind-micold-local -n micold describe pods"' \
  '! has "$tmp/helmfail" "kind delete"' '! has "$tmp/helmfail" "port-forward"' '[ -d "$data/dumps" ]'
# A kept cluster that does not publish exactly these ports (made before BUG-2925, or for other ports) is refused.
for bindings in '6443/tcp=127.0.0.1:40000\n' "30730/tcp=127.0.0.1:$api\n" "30730/tcp=0.0.0.0:$api\n30731/tcp=127.0.0.1:$web\n" "30730/tcp=127.0.0.1:1\n30731/tcp=127.0.0.1:$web\n"; do
  for extra in STUB_RUNNING=true STUB_RUNNING=false MICOLD_LOCAL_EPHEMERAL=1; do
    run_fg "$tmp/noports" STUB_CLUSTERS=micold-local STUB_MOUNTS="/var/micold-local=$data" STUB_PORTS="$bindings" "$extra"
    rc=$?
    all "a kept cluster without the port mappings is refused, nothing changed ($bindings, $extra)" '[ "$rc" = 1 ]' \
      'grep -qF "mise run local-stack-down" "$tmp/noports.out"' '! grep -qE "^(docker (build|start|run)|kind (create|delete)|helmfile|kubectl)" "$tmp/noports"'
  done
done
# The port check: a running kept cluster holds both ports itself; a new cluster and a stopped node need them free.
listen_on "$api"
run_stack "$tmp/own-ports" STUB_CLUSTERS=micold-local STUB_MOUNTS="/var/micold-local=$data"
all "a rerun of a kept cluster does not fail on its own ports" '[ "$stack_rc" = 0 ]' '! grep -q "already in use" "$tmp/own-ports.out"'
for case in "STUB_CLUSTERS=" "STUB_CLUSTERS=micold-local STUB_RUNNING=false"; do
  run_fg "$tmp/busy" $case STUB_MOUNTS="/var/micold-local=$data"
  rc=$?
  all "a port in use before the node needs it exits 1 naming it ($case)" '[ "$rc" = 1 ]' \
    'grep -qF "port $api is already in use" "$tmp/busy.out"' '! grep -qE "^(docker (build|start)|kind (create|delete)|helmfile)" "$tmp/busy"'
done
unlisten
# MICOLD_LOCAL_EPHEMERAL=1 stays until it is stopped.
start_stack "$tmp/eph-waits" MICOLD_LOCAL_EPHEMERAL=1
sleep 0.5
kill -0 "$stack" 2>/dev/null && ! has "$tmp/eph-waits" "kind delete" && pass "an ephemeral stack waits after its summary" || fail "ephemeral did not wait: $(cat "$tmp/eph-waits.out")"
kill -TERM "$stack" 2>/dev/null; wait "$stack" 2>/dev/null
has "$tmp/eph-waits" "kind delete cluster --name micold-local" && pass "TERM of an ephemeral stack deletes the cluster" || fail "ephemeral TERM: $(cat "$tmp/eph-waits.out")"

# A new cluster with a dump in dumps/: installed with no orchestrator, the newest dump restored,
# the orchestrator back, then the release installed again (plan D7 fallback b).
printf OLD >"$data/dumps/app-20260101T000000Z.dump"; printf NEW >"$data/dumps/app-20260301T000000Z.dump"
run_stack "$tmp/restore"
l="$tmp/restore"
all "a new cluster restores the newest dump between the installs" \
  'has "$l" "-n micold scale deployment/micold-orchestrator --replicas=0"' \
  'has "$l" "-n micold exec -i pod/micold-db-1 -c postgres -- pg_restore --clean --if-exists --no-owner --no-acl --role=app -d app"' \
  'has "$l" "-n micold scale deployment/micold-orchestrator --replicas=1"' \
  '[ "$(grep -n "scale deployment.*replicas=0" "$l" | cut -d: -f1)" -lt "$(grep -n "pg_restore" "$l" | cut -d: -f1)" ]' \
  '[ "$(grep -n "pg_restore" "$l" | cut -d: -f1)" -lt "$(grep -n "replicas=1" "$l" | cut -d: -f1)" ]' \
  '[ "$(grep -n "replicas=1" "$l" | cut -d: -f1)" -lt "$(grep -n "^helmfile .*tier=app" "$l" | tail -1 | cut -d: -f1)" ]' \
  '[ "$(grep -c "^helmfile .*tier=app" "$l")" = 2 ]' \
  '[ "$(grep -n "^helmfile .*tier=app" "$l" | sed -n 1p | cut -d: -f1)" -lt "$(grep -n "scale deployment.*replicas=0" "$l" | cut -d: -f1)" ]'
# #2657 M4: the first install starts no orchestrator on the empty database: it would delete the
# carried token value files whose rows the restore brings back.
[ "$(grep -c "tier=app.*orchestratorStopped=true$" "$l")" = 1 ] && grep -q "orchestratorStopped=true" < <(grep "^helmfile .*tier=app" "$l" | sed -n 1p) \
  && pass "a restoring first install starts no orchestrator" || fail "restore: $(grep '^helmfile' "$l")"
rm -f "$data"/dumps/app-*.dump

# down: a dump first, then the cluster is deleted; the data stays (FR-006, L10).
echo keep >"$data/orchestrator-pvc/marker"
sub() {
  local name="$1" cmd="$2"; shift 2
  : >"$tmp/$name"
  env -i "${ports[@]}" PATH="${SUB_PATH:-$tmp/bin:$base}" HOME="$tmp" XDG_RUNTIME_DIR="$tmp/run" STUB_LOG="$tmp/$name" "$@" timeout 60 "$SCRIPT" "$cmd" >"$tmp/$name.out" 2>&1
}
sub down down STUB_CLUSTERS=micold-local
rc=$?
dump="$(ls "$data"/dumps/app-*.dump 2>/dev/null | sed -n 1p)"
all "down dumps the database from the primary pod, then deletes the cluster, keeping the data" '[ "$rc" = 0 ]' \
  'has "$tmp/down" "-n micold exec pod/micold-db-1 -c postgres -- pg_dump -Fc -d app"' 'has "$tmp/down" "kind delete cluster --name micold-local"' \
  '[ "$(cat "$dump")" = DUMPDATA ]' '[ -z "$(ls "$data"/dumps/*.tmp 2>/dev/null)" ]' '[ "$(cat "$data/orchestrator-pvc/marker")" = keep ]' \
  '[ "$(grep -n "pg_dump" "$tmp/down" | cut -d: -f1)" -lt "$(grep -n "kind delete" "$tmp/down" | cut -d: -f1)" ]'
all "down writes the dump's name to dumps/LAST_DOWN" '[ "$(cat "$data/dumps/LAST_DOWN")" = "$(basename "$dump")" ]'
# A restore of the dump the last down took says nothing; any other dump is a periodic snapshot and says so with its age.
run_stack "$tmp/restore-down"
all "restoring the dump taken at down prints no warning" 'has "$tmp/restore-down" "pg_restore"' '! grep -q "periodic snapshot" "$tmp/restore-down.out"'
rm -f "$data/dumps/LAST_DOWN"; touch -d '2 hours ago' "$dump"
run_stack "$tmp/restore-periodic"
all "restoring a periodic snapshot warns with its age" 'grep -qE "WARNING: .*app-.*\.dump is a periodic snapshot, not a dump taken at down: 1[12][0-9] minutes old" "$tmp/restore-periodic.out"'
rm -f "$data"/dumps/app-*.dump "$data/dumps/LAST_DOWN"
# F1: a cluster that holds a database nobody could dump is never deleted (the node stopped, no primary pod, no kubectl).
for case in "STUB_NO_DB=1 STUB_NO_API=1" "STUB_RUNNING=false STUB_START_FAIL=1" "STUB_RUNNING=false STUB_WAIT_FAIL=1" "STUB_NO_PRIMARY=1"; do
  sub down-nodump down STUB_CLUSTERS=micold-local $case
  rc=$?
  all "down with nothing it can dump ($case) exits 1 and deletes nothing" '[ "$rc" = 1 ]' '! has "$tmp/down-nodump" "kind delete"' 'grep -qF "nothing was deleted" "$tmp/down-nodump.out"' '[ -z "$(ls "$data"/dumps/app-*.dump 2>/dev/null)" ]'
done
# A stopped node (a host reboot): `down` starts it, waits for the API and the database, then dumps and deletes. Also a cluster
# from before BUG-2925, which `up` refuses without starting: `down` is the way out, so it must not need the port mappings.
sub down-stopped down STUB_CLUSTERS=micold-local STUB_RUNNING=false STUB_PORTS='6443/tcp=127.0.0.1:40000\n'
rc=$?
l="$tmp/down-stopped"
all "down starts a stopped node of a cluster without the port mappings, dumps, then deletes it" '[ "$rc" = 0 ]' \
  'has "$l" "docker start micold-local-control-plane"' 'has "$l" "kind export kubeconfig --name micold-local"' 'has "$l" "get --raw /readyz"' \
  'has "$l" "wait node --all --for=condition=Ready"' 'has "$l" "kind delete cluster --name micold-local"' \
  '[ "$(grep -n "docker start" "$l" | cut -d: -f1)" -lt "$(grep -n "pg_isready" "$l" | cut -d: -f1)" ]' \
  '[ "$(grep -n "pg_isready" "$l" | cut -d: -f1)" -lt "$(grep -n "pg_dump" "$l" | cut -d: -f1)" ]' \
  '[ "$(grep -n "pg_dump" "$l" | cut -d: -f1)" -lt "$(grep -n "kind delete" "$l" | cut -d: -f1)" ]'
all "down does not start a running node" '! has "$tmp/down" "docker start"'
rm -f "$data"/dumps/app-*.dump "$data/dumps/LAST_DOWN"
sub down-nodump down STUB_CLUSTERS=micold-local STUB_NO_DB=1
all "down on a running cluster that has no database release yet deletes it" '[ $? = 0 ]' 'has "$tmp/down-nodump" "kind delete cluster --name micold-local"'
run_stack "$tmp/eph-nodump" MICOLD_LOCAL_EPHEMERAL=1 STUB_NO_PRIMARY=1
all "an ephemeral stop that cannot dump keeps the cluster" '! has "$tmp/eph-nodump" "kind delete"' 'grep -qF "nothing was deleted" "$tmp/eph-nodump.out"'
# #2657 L10: the CronJob's pod writes app-<UTC>.dump.tmp in dumps/ as another user; a down in the same second must not open that
# name. A read-only file stands for the other user's (a non-root user cannot open it for writing, as the runner could not).
if [ "$(id -u)" != 0 ]; then
  mkdir "$tmp/datebin"
  printf '#!/usr/bin/env bash\ncase "$*" in "-u +%%Y%%m%%dT%%H%%M%%SZ") echo 20260101T120000Z ;; *) exec /usr/bin/env -i /bin/date "$@" ;; esac\n' >"$tmp/datebin/date"
  chmod +x "$tmp/datebin/date"
  printf CRON >"$data/dumps/app-20260101T120000Z.dump.tmp"; chmod 444 "$data/dumps/app-20260101T120000Z.dump.tmp"
  SUB_PATH="$tmp/datebin:$tmp/bin:$base" sub down-samesec down STUB_CLUSTERS=micold-local
  rc=$?
  all "down in the second the CronJob's pod writes its dump still dumps (distinct file names), then deletes the cluster" '[ "$rc" = 0 ]' \
    '[ "$(cat "$data/dumps/app-20260101T120000Z-host.dump")" = DUMPDATA ]' '[ "$(cat "$data/dumps/LAST_DOWN")" = app-20260101T120000Z-host.dump ]' \
    '[ "$(cat "$data/dumps/app-20260101T120000Z.dump.tmp")" = CRON ]' 'has "$tmp/down-samesec" "kind delete cluster --name micold-local"'
  rm -f "$data"/dumps/app-*.dump* "$data/dumps/LAST_DOWN"
fi
# F3: a failed pg_restore leaves the orchestrator stopped, marks the cluster, refuses a rerun and a dump; down deletes it.
printf OLD >"$data/dumps/app-20260101T000000Z.dump"
run_fg "$tmp/restore-fail" STUB_RESTORE_FAIL=1
rc=$?
all "a failed pg_restore exits 1, leaves the orchestrator at 0 replicas and marks the cluster" '[ "$rc" = 1 ]' '! has "$tmp/restore-fail" "replicas=1"' \
  '[ -e "$data/.restore-failed" ]' 'grep -qF "mise run local-stack-down" "$tmp/restore-fail.out"' '! has "$tmp/restore-fail" "port-forward"'
run_fg "$tmp/restore-rerun" STUB_CLUSTERS=micold-local STUB_MOUNTS="/var/micold-local=$data"
rc=$?
all "a rerun on the half-restored cluster is refused before anything is built" '[ "$rc" = 1 ]' 'grep -qF "half restored" "$tmp/restore-rerun.out"' '! grep -q "^docker build" "$tmp/restore-rerun"' '! grep -q "^helm" "$tmp/restore-rerun"'
sub down-half down STUB_CLUSTERS=micold-local
rc=$?
all "down after a failed restore deletes the cluster without dumping it, and clears the mark" '[ "$rc" = 0 ]' 'has "$tmp/down-half" "kind delete cluster --name micold-local"' '! has "$tmp/down-half" "pg_dump"' '[ ! -e "$data/.restore-failed" ]'
rm -f "$data"/dumps/app-*.dump
sub down-fail down STUB_CLUSTERS=micold-local STUB_DUMP_FAIL=1
rc=$?
all "a failed dump keeps the cluster and exits 1, no dump file left" '[ "$rc" = 1 ]' '! has "$tmp/down-fail" "kind delete"' '[ -z "$(ls -A "$data/dumps")" ]' 'grep -q "dump" "$tmp/down-fail.out"'
# BUG-2829: claims of coordinator pods that an older cluster keeps outside the data directory are copied into it by down.
pvcs='micold-d1-data|standard|pvc-1\nmicold-d2-data|micold-instances|pvc-2\nmicold-d3-data|standard|\n'
at() { grep -nF -- "$2" "$1" | sed -n 1p | cut -d: -f1; }
rm -f "$data"/dumps/app-*.dump
sub down-claims down STUB_CLUSTERS=micold-local STUB_PVCS="$pvcs"
rc=$?
l="$tmp/down-claims"
all "down copies the volume of a claim of another class into instance-pvc, and only that one" '[ "$rc" = 0 ]' \
  '[ "$(grep -c "cp -a" "$l")" = 1 ]' 'has "$l" " sh /var/micold-local micold-d1-data /var/local-path-provisioner/pvc-1"'
all "the order is orchestrator and listener stopped, dump, pods stopped, copy, delete" \
  '[ "$(at "$l" "scale deployment/micold-orchestrator deployment/micold-listener --replicas=0")" -lt "$(at "$l" pg_dump)" ]' '[ "$(at "$l" pg_dump)" -lt "$(at "$l" "scale -l micold.dev/instance deployment --replicas=0")" ]' \
  '[ "$(at "$l" "deployment/micold-listener --replicas=0")" -lt "$(at "$l" "scale -l micold.dev/instance deployment --replicas=0")" ]' \
  '[ "$(at "$l" "scale -l micold.dev/instance deployment --replicas=0")" -lt "$(at "$l" "cp -a")" ]' '[ "$(at "$l" "cp -a")" -lt "$(at "$l" "kind delete")" ]'
sub down-noclaims down STUB_CLUSTERS=micold-local STUB_PVCS='micold-d2-data|micold-instances|pvc-2\n'
all "down with every volume in the data directory stops and copies nothing" '[ $? = 0 ]' '! has "$tmp/down-noclaims" " scale "' '! has "$tmp/down-noclaims" "cp -a"' 'has "$tmp/down-noclaims" "kind delete"'
for case in STUB_COPY_FAIL STUB_NO_PATH STUB_PVC_FAIL STUB_DUMP_FAIL; do
  sub down-copyfail down STUB_CLUSTERS=micold-local STUB_PVCS="$pvcs" "$case=1"
  rc=$?
  all "down that cannot copy a volume ($case) exits 1 and deletes nothing" '[ "$rc" = 1 ]' '! has "$tmp/down-copyfail" "kind delete"' 'grep -qF "nothing was deleted" "$tmp/down-copyfail.out"'
  [ "$case" = STUB_PVC_FAIL ] || all "and starts the orchestrator and the listener again ($case)" 'has "$tmp/down-copyfail" "scale deployment/micold-orchestrator deployment/micold-listener --replicas=1"'
done
# Stopped while it copies: both are started again, nothing is deleted.
rm -f "$data"/dumps/app-*.dump
sub down-int down STUB_CLUSTERS=micold-local STUB_PVCS="$pvcs" STUB_COPY_WAIT=1 &
for _ in $(seq 1 100); do grep -qF "cp -a" "$tmp/down-int" 2>/dev/null && break; sleep 0.1; done
pkill -TERM -f "$ROOT/scripts/local-stack/local-stack-kind.sh down" || true
wait "$!"
rc=$?
all "down stopped while it copies starts the orchestrator and the listener again and deletes nothing" '[ "$rc" != 0 ]' '! has "$tmp/down-int" "kind delete"' \
  'has "$tmp/down-int" "scale deployment/micold-orchestrator deployment/micold-listener --replicas=1"'
# The cluster's own data directory is the one kept in, whatever MICOLD_LOCAL_DATA_DIR says now, and a missing dumps/ is not "nothing to keep".
rm -f "$data"/dumps/app-*.dump; mkdir "$tmp/other"
for other in "$tmp/other" "$tmp/not-there"; do
  sub down-other down STUB_CLUSTERS=micold-local STUB_MOUNTS="/var/micold-local=$data" STUB_PVCS="$pvcs" MICOLD_LOCAL_DATA_DIR="$other"
  rc=$?
  all "down with another data directory ($other) keeps the dump and the volumes in the one the cluster mounts" '[ "$rc" = 0 ]' \
    '[ -n "$(ls "$data"/dumps/app-*-host.dump 2>/dev/null)" ]' '[ ! -e "$other/dumps" ]' 'has "$tmp/down-other" "cp -a"' 'grep -qF "keeps its data in $data" "$tmp/down-other.out"'
  rm -f "$data"/dumps/app-*.dump
done
sub down-gone down STUB_CLUSTERS=micold-local STUB_MOUNTS="/var/micold-local=$tmp/not-there"
rc=$?
all "down whose cluster mounts a directory that is gone refuses, naming it" '[ "$rc" = 1 ]' '! has "$tmp/down-gone" "kind delete"' 'grep -qF "$tmp/not-there" "$tmp/down-gone.out"'
mkdir "$tmp/nodumps"
sub down-nodumps down STUB_CLUSTERS=micold-local STUB_MOUNTS="/var/micold-local=$tmp/nodumps" MICOLD_LOCAL_DATA_DIR="$tmp/nodumps"
rc=$?
all "down with no dumps directory makes it and dumps" '[ "$rc" = 0 ]' '[ -n "$(ls "$tmp/nodumps"/dumps/app-*-host.dump 2>/dev/null)" ]' '[ "$(cat "$tmp/nodumps/layout")" = pods-v1 ]'
# A directory that is not of this layout (a cluster from before the data directory was mounted is given MICOLD_LOCAL_DATA_DIR unchecked)
# gets no dumps/ and no layout file, and nothing is deleted.
mkdir "$tmp/foreign-down"; echo hi >"$tmp/foreign-down/notes.txt"
sub down-foreign down STUB_CLUSTERS=micold-local MICOLD_LOCAL_DATA_DIR="$tmp/foreign-down"
rc=$?
all "down with a foreign data directory refuses, writes nothing there and deletes nothing" '[ "$rc" = 1 ]' '! has "$tmp/down-foreign" "kind delete"' \
  '[ ! -e "$tmp/foreign-down/dumps" ]' '[ ! -e "$tmp/foreign-down/layout" ]' 'grep -qF "$tmp/foreign-down is not a local-stack data directory" "$tmp/down-foreign.out"'
mkdir "$tmp/own-down"; echo 'enabled: true' >"$tmp/own-down/network-policy.yaml"
sub down-own down STUB_CLUSTERS=micold-local MICOLD_LOCAL_DATA_DIR="$tmp/own-down"
rc=$?
all "down with a data directory that holds only the owner's network-policy.yaml dumps into it (#3015)" '[ "$rc" = 0 ]' '[ -n "$(ls "$tmp/own-down"/dumps/app-*-host.dump 2>/dev/null)" ]'
run_stack "$tmp/eph-claims" MICOLD_LOCAL_EPHEMERAL=1 STUB_PVCS="$pvcs" STUB_COPY_FAIL=1
all "an ephemeral stop that cannot copy a volume keeps the cluster" '! has "$tmp/eph-claims" "kind delete"' 'grep -qF "could not copy the volume of micold-d1-data" "$tmp/eph-claims.out"'
rm -f "$data"/dumps/app-*.dump "$data/dumps/LAST_DOWN"
sub down-none down MICOLD_LOCAL_DATA_DIR="$tmp/absent"
[ $? = 0 ] && [ ! -e "$tmp/absent" ] && ! has "$tmp/down-none" "pg_dump" && pass "down with no cluster and no data directory exits 0, dumps nothing, creates nothing" || fail "down none: $(cat "$tmp/down-none.out")"
sub reset-none reset MICOLD_LOCAL_DATA_DIR="$tmp/absent"
[ $? = 0 ] && grep -qF "local-stack: nothing to remove at $tmp/absent" "$tmp/reset-none.out" && has "$tmp/reset-none" "kind delete cluster --name micold-local" && pass "reset with nothing there exits 0" || fail "reset none: $(cat "$tmp/reset-none.out")"
mkdir -p "$tmp/rd/postgres"; echo x >"$tmp/rd/postgres/f"
sub reset reset MICOLD_LOCAL_DATA_DIR="$tmp/rd"
rc=$?
all "reset deletes the cluster and the data directory without a dump" '[ "$rc" = 0 ]' '[ ! -e "$tmp/rd" ]' 'grep -qF "local-stack: removed $tmp/rd" "$tmp/reset.out"' 'has "$tmp/reset" "kind delete cluster --name micold-local"' '! has "$tmp/reset" "docker run"' '! has "$tmp/reset" "pg_dump"'
mkdir -p "$tmp/rmbin" "$tmp/rf/postgres"; : >"$tmp/rmflag"
printf '#!/usr/bin/env bash\n[ -e "$STUB_RM_FAIL" ] && exit 1\nexec %s "$@"\n' "$(command -v rm)" >"$tmp/rmbin/rm"; chmod +x "$tmp/rmbin/rm"
SUB_PATH="$tmp/rmbin:$tmp/bin:$base" sub reset-rf reset MICOLD_LOCAL_DATA_DIR="$tmp/rf" STUB_RM_FAIL="$tmp/rmflag"
[ $? = 0 ] && [ ! -e "$tmp/rf" ] && grep -qE "^docker run --rm -v $tmp/rf:/d:z --entrypoint sh kindest/node:[^ ]+ -c find /d -mindepth 1 -delete" "$tmp/reset-rf" && pass "reset removes container-written files through the runtime when the host rm fails" || fail "reset rm fail: $(cat "$tmp/reset-rf.out" "$tmp/reset-rf")"
mkdir -p "$tmp/rk/postgres"; : >"$tmp/rmflag2"
SUB_PATH="$tmp/rmbin:$tmp/bin:$base" sub reset-left reset MICOLD_LOCAL_DATA_DIR="$tmp/rk" STUB_RM_FAIL="$tmp/rmflag2" STUB_KEEP=1
[ $? = 1 ] && grep -qF "local-stack: could not remove all of $tmp/rk" "$tmp/reset-left.out" && pass "reset that cannot remove everything exits 1 naming the leftover" || fail "reset left: $(cat "$tmp/reset-left.out")"
mkdir "$tmp/real"
for bad in / "$tmp" "$(dirname "$tmp")" "$tmp/real/" "$tmp/real/."; do
  sub reset-bad reset MICOLD_LOCAL_DATA_DIR="$bad"
  [ $? = 1 ] && grep -q "refusing to remove" "$tmp/reset-bad.out" && [ -d "$tmp/real" ] && [ -d "$tmp/bin" ] && pass "reset refuses $bad" || fail "reset $bad: $(cat "$tmp/reset-bad.out")"
done

# Old-layout-looking directories and foreign directories: refused with no file written or removed
# (the carry-over of a real old layout was removed in #2826, so it is refused too).
snapshot() { (cd "$1" && find . -printf '%p %m %s\n' | sort); }
mk_old() {
  rm -rf "$1"; mkdir -p "$1"
  case "$2" in
    od) mkdir -p "$1/orchestrator" ;;
    dd) mkdir -p "$1/daemon-0" ;;
  esac
  chmod 755 "$1"
}
for kind in od dd; do
  d="$tmp/old-$kind"; mk_old "$d" "$kind"
  before="$(snapshot "$d")"
  run_fg "$tmp/old-$kind.log" MICOLD_LOCAL_DATA_DIR="$d"
  rc=$?
  all "a partial old layout ($kind) is refused as foreign, no file changed, no tool called beyond the probe" '[ "$rc" = 1 ]' \
    'grep -q "is not a local-stack data directory" "$tmp/old-$kind.log.out"' '[ "$(snapshot "$d")" = "$before" ]' 'only_probe "$tmp/old-$kind.log"'
done
d="$tmp/foreign"; rm -rf "$d"; mkdir -p "$d"; echo hi >"$d/notes.txt"; chmod 755 "$d"
before="$(snapshot "$d")"
run_fg "$tmp/foreign.log" MICOLD_LOCAL_DATA_DIR="$d"
rc=$?
all "a foreign directory is refused naming what it found, no file changed" '[ "$rc" = 1 ]' \
  'grep -qxF "local-stack: $d is not a local-stack data directory (found: notes.txt); choose another MICOLD_LOCAL_DATA_DIR." "$tmp/foreign.log.out"' \
  '[ "$(snapshot "$d")" = "$before" ]' 'only_probe "$tmp/foreign.log"'

# #3015 (FR-016): the owner's network-policy.yaml may be there before the first start; it is read, never written, and its path passed on.
own="$tmp/own"; mkdir "$own"; printf 'exceptions:\n  - cidr: 192.168.1.20/32\n    ports: [443]\n' >"$own/network-policy.yaml"
cp -p "$own/network-policy.yaml" "$tmp/own.before"
run_stack "$tmp/own.log" MICOLD_LOCAL_DATA_DIR="$own"
l="$tmp/own.log"
all "the owner's network-policy.yaml before the first start is accepted, unchanged, and told to every helmfile call" '[ "$stack_rc" = 0 ]' \
  '[ "$(cat "$own/layout")" = pods-v1 ]' 'cmp "$own/network-policy.yaml" "$tmp/own.before"' '[ "$(stat -c "%a %Y" "$own/network-policy.yaml")" = "$(stat -c "%a %Y" "$tmp/own.before")" ]' \
  '[ "$(grep -c "^helmfile " "$l")" = 3 ]' '[ "$(grep -c "^helmfile .*networkPolicyFile=$own/network-policy.yaml" "$l")" = 3 ]' '! has "$tmp/fresh" networkPolicyFile'
all "it is looked at before the cluster is made" '[ "$(line_of "$l" " template ")" -lt "$(line_of "$l" "kind create cluster")" ]'
for clusters in "" micold-local; do
  run_fg "$tmp/own-bad" MICOLD_LOCAL_DATA_DIR="$own" STUB_POLICY_BAD=1 STUB_CLUSTERS="$clusters" STUB_MOUNTS="/var/micold-local=$own"
  rc=$?
  all "a network-policy.yaml that is not valid stops the start with the chart's message, nothing changed (cluster: ${clusters:-none})" '[ "$rc" = 1 ]' \
    'has "$tmp/own-bad.out" "networkPolicy.daemons.exceptions[0]: no destination"' 'has "$tmp/own-bad.out" "local-stack: $own/network-policy.yaml is not valid"' \
    '! grep -qE "^(docker (build|start|exec|run)|kind (create|delete|load)|kubectl|helmfile .* sync )" "$tmp/own-bad"'
done
echo hi >"$tmp/foreign/network-policy.yaml"
run_fg "$tmp/foreign2.log" MICOLD_LOCAL_DATA_DIR="$tmp/foreign"
rc=$?
all "a foreign directory with a network-policy.yaml stays refused" '[ "$rc" = 1 ]' 'has "$tmp/foreign2.log.out" "(found: notes.txt)"' 'only_probe "$tmp/foreign2.log"'

# The check's four answers (specs/3015-pod-network-policy/contracts/local-stack.md), from the script and from the start.
off='networkPolicy:\n  daemons:\n    enabled: false\nprovisioner:\n  enabled: true\n'
UNCHECKED="WARNING: the network check did not work, so it is not known whether daemon pods are restricted:"
OPEN="WARNING: daemon pods are not restricted:"
# policy <env...>: the script alone; its status in $rc, its output in $tmp/policy.out, the calls in $tmp/policy.
policy() {
  : >"$tmp/policy"
  env -i PATH="$tmp/bin:$base" HOME="$tmp" STUB_LOG="$tmp/policy" "$@" "$ROOT/scripts/local-stack/local-stack-policy.sh" >"$tmp/policy.out" 2>&1
  rc=$?
}
last() { tail -n 1 "$tmp/policy.out"; }
policy
all "the check: restricted" '[ "$rc" = 0 ]' '[ "$(last)" = "$RESTRICTED" ]'
policy STUB_CHECK_RC=1 STUB_CHECK="NOT RESTRICTED: a daemon pod reached 10.0.0.1:8080"
all "the check: not restricted is a warning and exit 1" '[ "$rc" = 1 ]' 'grep -qF "local-stack: $OPEN" < <(last)' '! has "$tmp/policy.out" "$UNCHECKED"'
for case in "STUB_CHECK_RC=1 STUB_CHECK=no-pod-line" "STUB_CHECK_RC=1 STUB_CHECK=THE_TEST_DID_NOT_WORK" "STUB_NO_RELEASE=1" "STUB_VALUES=networkPolicy:\\n__clusterCIDRs:_[]\\n"; do
  policy $case
  all "the check: any other failure says it is not known, although the notes hold the command ($case)" '[ "$rc" = 1 ]' 'grep -qF "local-stack: $UNCHECKED" < <(last)' '! has "$tmp/policy.out" "$OPEN"'
done
policy STUB_NO_RELEASE=1
all "the check that cannot ask the release says why" 'grep -qF "release: not found" < <(last)' '! has "$tmp/policy" "helm test"'
policy STUB_VALUES="$off" MICOLD_LOCAL_DATA_DIR="$own"
all "the check: turned off names the file, exits 0 and tries nothing" '[ "$rc" = 0 ]' \
  '[ "$(last)" = "local-stack: network       daemon pods are not restricted: turned off in $own/network-policy.yaml" ]' '! has "$tmp/policy" "helm test"'
policy STUB_VALUES="$off"
all "the check without MICOLD_LOCAL_DATA_DIR names the default directory" 'grep -qF "turned off in $data/network-policy.yaml" < <(last)'
for case in STUB_CHECK_RC=1 STUB_NO_RELEASE=1 STUB_VALUES="$off"; do
  run_stack "$tmp/check-start" MICOLD_LOCAL_DATA_DIR="$own" "$case"
  all "a start does not fail on the check and says its result after the addresses ($case)" '[ "$stack_rc" = 0 ]' '! has "$tmp/check-start.out" "$RESTRICTED"' \
    '[ "$(line_of "$tmp/check-start.out" "local-stack: web client")" -lt "$(line_of "$tmp/check-start.out" "restricted:")" ]'
done

# MICOLD_LOCAL_DATA_DIR through a symlink: created and resolved; EPHEMERAL dumps then deletes the cluster.
ln -s "$tmp/real" "$tmp/link"
run_stack "$tmp/custom" MICOLD_LOCAL_DATA_DIR="$tmp/link/d" MICOLD_LOCAL_EPHEMERAL=1
l="$tmp/custom"
grep -qF "hostPath: $tmp/real/d" "$l.kind-config" && [ -d "$tmp/real/d/orchestrator-pvc" ] && pass "MICOLD_LOCAL_DATA_DIR is created and canonicalised" || fail "custom data dir: $(cat "$l.kind-config" "$l.out")"
all "MICOLD_LOCAL_EPHEMERAL=1 dumps the database and deletes the cluster" 'has "$l" "kind delete cluster --name micold-local"' 'has "$l" "pg_dump -Fc -d app"' \
  '[ "$(grep -n "pg_dump" "$l" | cut -d: -f1)" -lt "$(grep -n "kind delete" "$l" | cut -d: -f1)" ]'
# An unwritable data directory (a path under a file) stops before any kind call.
: >"$tmp/afile"
run_fg "$tmp/unw" MICOLD_LOCAL_DATA_DIR="$tmp/afile/d"
rc=$?
[ "$rc" = 1 ] && grep -qF "local-stack: data directory $tmp/afile/d is not writable: " "$tmp/unw.out" && ! grep -q '^kind' "$tmp/unw" && pass "an unwritable data directory exits 1 by name before any kind call" || fail "unwritable ($rc): $(cat "$tmp/unw.out" "$tmp/unw")"

# MICOLD_E2E_PREBUILT=1 and the fakes: three images tagged not built (plus the fake GitHub), web built.
run_stack "$tmp/prebuilt" MICOLD_E2E_PREBUILT=1 MICOLD_LOCAL_FAKES=1 MICOLD_LOCAL_DATA_DIR="$tmp/pb"
l="$tmp/prebuilt"
all "prebuilt images are tagged, only the web image is built, the fakes are asked for" \
  '[ "$(grep -c "^docker build" "$l")" = 1 ]' 'has "$l" "docker tag micold-prebuilt/orchestrator:ci micold-orchestrator:local"' 'has "$l" "docker tag micold-prebuilt/daemon:ci micold-daemon:local"' \
  'has "$l" "docker tag micold-prebuilt/fake-github:ci micold-fake-github:local"' '[ "$(grep -c "^kind load image-archive" "$l")" = 4 ]' \
  '[ "$(grep -c "^helmfile .*fakes=true" "$l")" = 2 ]'

# The lock: a second run while one runs, even for another data directory, is refused first.
start_stack "$tmp/holder" MICOLD_LOCAL_DATA_DIR="$tmp/lk" MICOLD_LOCAL_EPHEMERAL=1
holder=$stack
for s in down reset; do
  sub "held-$s" "$s"
  rc=$?
  [ "$rc" = 1 ] && grep -qF "another local-stack is running" "$tmp/held-$s.out" && [ ! -s "$tmp/held-$s" ] && pass "$s is refused while a stack holds the lock" || fail "held $s ($rc): $(cat "$tmp/held-$s.out")"
done
run_fg "$tmp/second" MICOLD_LOCAL_DATA_DIR="$tmp/second-data"
rc=$?
[ "$rc" = 1 ] && grep -qF "local-stack: another local-stack is running; stop it first" "$tmp/second.out" && [ ! -s "$tmp/second" ] && [ ! -e "$tmp/second-data" ] && pass "a second run is refused and writes nothing" || fail "second run ($rc)"
kill -KILL "$holder"; wait "$holder" 2>/dev/null
run_stack "$tmp/after" MICOLD_LOCAL_DATA_DIR="$tmp/lk"
has "$tmp/after" "tier=app" && pass "a run after a killed holder proceeds" || fail "after killed holder: $(cat "$tmp/after.out")"

# #2838: fixed daemons are gone. The coordinator's local memory stays 8Gi; MICOLD_LOCAL_DAEMONS is refused for `up` whatever its
# value, before any change; `down` and `reset` do not read it.
grep -q 'coordinator: {cpu: {requests: 500m, limits: 500m}, memory: {requests: 8Gi, limits: 8Gi}}' "$ROOT/deploy/environments/local/micold.yaml" && pass "local coordinator memory is 8Gi" || fail "local coordinator memory is not 8Gi"
grep -q 'worker: {cpu: {requests: "1", limits: "4"}, memory: {requests: 2Gi, limits: 2Gi}}' "$ROOT/deploy/environments/local/micold.yaml" && pass "local worker requests 1 CPU and may use 4" || fail "local worker does not request 1 CPU with a limit of 4"
grep -qx '    maxInstances: 8' "$ROOT/deploy/environments/local/micold.yaml" && pass "local stack has 8 places" || fail "local stack does not have 8 places"
grep -qE '^  (count|mode|storage|enroll):' "$ROOT/deploy/environments/local/micold.yaml" && fail "the overlay names a fixed-daemon value" || pass "the overlay runs no fixed daemon"
for v in 0 1 3 9 02 -1 two 1.5; do
  rm -rf "$tmp/d-bad-home"; mkdir "$tmp/d-bad-home"
  : >"$tmp/d-bad"
  rc=0
  env -i "${ports[@]}" PATH="$tmp/bin:$base" HOME="$tmp/d-bad-home" XDG_RUNTIME_DIR="$tmp/run" STUB_LOG="$tmp/d-bad" MICOLD_LOCAL_DAEMONS="$v" timeout 60 "$SCRIPT" >"$tmp/d-bad.out" 2>&1 || rc=$?
  [ "$rc" = 2 ] && grep -qxF "local-stack: MICOLD_LOCAL_DAEMONS is not supported: daemons are provisioned pods, added through the client (#2838)" "$tmp/d-bad.out" && only_probe "$tmp/d-bad" && [ -z "$(ls -A "$tmp/d-bad-home")" ] \
    && pass "MICOLD_LOCAL_DAEMONS=$v is refused with exit 2 before any change" || fail "MICOLD_LOCAL_DAEMONS=$v: rc=$rc $(cat "$tmp/d-bad.out" "$tmp/d-bad")"
done

# The CloudNativePG chart cannot be fetched: named with its URL, exit 1, a kept cluster untouched (FR-019).
for reuse in "" micold-local; do
  mkdir -p "$tmp/nomanifests"
  run_fg "$tmp/nocnpg" KUBE_TOOLS_PAUSE=0 KUBE_MANIFESTS_DEST="$tmp/nomanifests" STUB_CLUSTERS="$reuse" STUB_MOUNTS="/var/micold-local=$data" MICOLD_LOCAL_DATA_DIR="$data"
  rc=$?
  all "a CloudNativePG fetch failure exits 1 with its message before any cluster change (cluster: ${reuse:-none})" '[ "$rc" = 1 ]' \
    'grep -q "^local-stack: cannot get the CloudNativePG chart (https://github.com/cloudnative-pg/charts/releases/download/.*): .*; check the network and run it again, or run scripts/dev/install-kube-tools.sh cloudnative-pg$" "$tmp/nocnpg.out"' \
    '! grep -qE "^(kind create|kind delete|helm|kubectl)" "$tmp/nocnpg"'
done

# #2722: a saved Claude token signs the daemons in; the helmfile is told that it exists, never what it is.
mkdir -p "$tmp/ct/secrets"; chmod 700 "$tmp/ct"; echo pods-v1 >"$tmp/ct/layout"; echo sk-stub-token >"$tmp/ct/secrets/claude-token"
run_stack "$tmp/claude" MICOLD_LOCAL_DATA_DIR="$tmp/ct" MICOLD_LOCAL_RELINK_SECS=20
all "a saved Claude token and the test relink bound reach the release, the token itself no call and no log" \
  'grep -q "relinkSeconds=20 --state-values-set claudeSignIn=true" < <(grep "^helmfile .*tier=app" "$tmp/claude")' \
  '! grep -q sk-stub-token "$tmp/claude" "$tmp/claude.out"' '! has "$tmp/fresh" claudeSignIn' '! has "$tmp/fresh" relinkSeconds'

# Ports overridable.
run_stack "$tmp/ports" MICOLD_LOCAL_API_PORT=9730 MICOLD_LOCAL_WEB_PORT=9731 MICOLD_LOCAL_DATA_DIR="$tmp/p-data"
all "port overrides reach the build and the published ports, and the web port is an allowed origin" \
  'has "$tmp/ports" "EXPO_PUBLIC_ORCHESTRATOR_URL=ws://127.0.0.1:9730/api/ws"' 'grep -qF "hostPort: 9730" "$tmp/ports.kind-config"' \
  'grep -qF "hostPort: 9731" "$tmp/ports.kind-config"' 'grep -q "webPort=9731" < <(grep "^helmfile .*tier=app" "$tmp/ports")' \
  'grep -q "^helmfile .*tier=app" "$tmp/fresh"'
grep -q "webPort=$web" "$tmp/fresh" && pass "a web port other than 8731 is passed to the helmfile" || fail "no webPort=$web: $(grep '^helmfile' "$tmp/fresh")"
run_stack "$tmp/defports" MICOLD_LOCAL_API_PORT=8730 MICOLD_LOCAL_WEB_PORT=8731 MICOLD_LOCAL_DATA_DIR="$tmp/dp-data" STUB_CLUSTERS=micold-local STUB_MOUNTS="/var/micold-local=$tmp/dp-data" 
all "the default web port passes no webPort" 'grep -q "^helmfile .*tier=app" "$tmp/defports"' '! grep -q "webPort" "$tmp/defports"'

# #3530: an HTTPS address in front of the web client. Unset, nothing of it appears; anything but an https origin is refused.
public=https://myhost.example.net
run_stack "$tmp/public" MICOLD_LOCAL_PUBLIC_URL="$public/" MICOLD_LOCAL_DATA_DIR="$tmp/pub-data"
all "the public URL builds a same-origin client, reaches the helmfile and is in the sign-in link" \
  'has "$tmp/public" "EXPO_PUBLIC_ORCHESTRATOR_URL=same-origin "' \
  'grep -q -- "--state-values-set publicOrigin=$public\( \|$\)" < <(grep "^helmfile .*tier=app" "$tmp/public")' \
  'has "$tmp/public.out" "web client    $public/?link=stub-link-token"'
all "without it no build, release value or link mentions it" '! has "$tmp/fresh" same-origin' '! has "$tmp/fresh" publicOrigin' \
  'has "$tmp/fresh.out" "web client    http://127.0.0.1:$web/?link=stub-link-token"'
n=0
for bad in http://myhost.example.net https://myhost.example.net/app 'https://*.example.net' '*' https:// https://a.example,https://b.example; do
  n=$((n + 1))
  run_fg "$tmp/badurl$n" MICOLD_LOCAL_PUBLIC_URL="$bad" MICOLD_LOCAL_DATA_DIR="$tmp/bad-data" && rc=0 || rc=$?
  all "the public URL '$bad' is refused before anything runs" '[ "$rc" = 2 ]' 'has "$tmp/badurl$n.out" "MICOLD_LOCAL_PUBLIC_URL"' \
    '! has "$tmp/badurl$n" "kind "' '[ ! -e "$tmp/bad-data" ]'
done

# A missing tool: named, nothing created.
for t in kind helmfile openssl; do
  if [ -e "$tmp/bin/$t" ]; then mv "$tmp/bin/$t" "$tmp/bin/$t.off"; else rm -f "$base/$t"; fi
  run_fg "$tmp/missing-$t" MICOLD_LOCAL_DATA_DIR="$tmp/m-$t"
  rc=$?
  [ "$rc" != 0 ] && grep -q "$t is not installed" "$tmp/missing-$t.out" && only_probe "$tmp/missing-$t" && [ ! -e "$tmp/m-$t" ] && pass "a missing $t is named and nothing runs" || fail "missing $t: $(cat "$tmp/missing-$t.out" "$tmp/missing-$t")"
  [ ! -e "$tmp/bin/$t.off" ] || mv "$tmp/bin/$t.off" "$tmp/bin/$t"
done
env -i "${ports[@]}" PATH="$tmp/bin:$base" HOME="$tmp" MICOLD_LOCAL_MODE=bogus timeout 60 "$SCRIPT" >"$tmp/bogus.out" 2>&1 && fail "an unknown mode ran" || { grep -q "MICOLD_LOCAL_MODE=bogus" "$tmp/bogus.out" && pass "an unknown mode is refused by name" || fail "bogus: $(cat "$tmp/bogus.out")"; }

exit "$failures"
