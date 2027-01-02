#!/usr/bin/env bash
# Proof of #3479: Testcontainers, image builds and kind with an engine inside the agent's own
# container, by a hand-made pod on the current kubectl context. Use a throwaway cluster; the node
# prerequisites are in docs/development/worker-container-engine.md. Not for a worker pod.
#
#   engine-proof.sh                    runc; exit 0 only when every goal works
#   engine-proof.sh --profile NAME     another runtime: a file of profiles/
#   engine-proof.sh --without SETTING  one setting removed; "a,b" removes both
#   engine-proof.sh --goals "..."      only these of the profile's goals
#   engine-proof.sh --render           print the pod and stop
#   engine-proof.sh --pod-security L   only ask the API server whether a namespace that enforces the
#                                      Pod Security level L admits the pod; exit 1 when it refuses
#
# ENGINE_IMAGE names the experiment image (Dockerfile beside this script, target podman or docker).
# ENGINE_PROOF_KEEP=1 keeps the namespace. Exit: 0 every goal, 1 a goal failed, 2 usage or a
# prerequisite.

set -uo pipefail

here="$(cd "$(dirname "${BASH_SOURCE[0]}")" && pwd)"
namespace=engine-proof
profile=runc
without=""
goals=""
render_only=0
pod_security=""

usage() {
  sed -n '2,/^$/s/^# \{0,1\}//p' "${BASH_SOURCE[0]}" >&2
  exit 2
}

while [ $# -gt 0 ]; do
  case "$1" in
    --profile) profile="${2:?}"; shift ;;
    --without) without="${2:?}"; shift ;;
    --goals) goals="${2:?}"; shift ;;
    --render) render_only=1 ;;
    --pod-security) pod_security="${2:?}"; shift ;;
    *) usage ;;
  esac
  shift
done

[ -f "$here/profiles/$profile.sh" ] || { echo "unknown profile '$profile'" >&2; exit 2; }
# shellcheck source=/dev/null
. "$here/profiles/$profile.sh"
goals="${goals:-$GOALS}"

for setting in ${without//,/ }; do
  case " $SETTINGS " in *" $setting "*) ;; *) echo "profile $profile has no setting '$setting'; one of: $SETTINGS" >&2; exit 2 ;; esac
  case "$setting" in
    user-namespace) HOST_USERS="" ;;
    privilege-escalation) ESCALATION=false ;;
    capabilities) CAPS="" ;;
    proc-mount) PROC_MOUNT="" ;;
    seccomp) SECCOMP=RuntimeDefault ;;
    apparmor) APPARMOR=RuntimeDefault ;;
    writable-cgroups) RUNTIME_CLASS=engine-nocgroup ;;
    net-tun) RUNTIME_CLASS=$RUNTIME_CLASS-notun ;;
    fuse) RUNTIME_CLASS=$RUNTIME_CLASS-nofuse ;;
    allow-suid | net-raw | packet-socket-write) RUNTIME_CLASS=$RUNTIME_CLASS-no-$setting ;;
    handler-nnp | handler-rlimit | handler-plain) RUNTIME_CLASS=engine-$setting ;;
    handler-spec) RUNTIME_CLASS=gvisor-nospec ;;  # no base_runtime_spec on the handler
    bare-handler) RUNTIME_CLASS=gvisor-bare ;;    # nor any runsc flag
    read-only-root) ROOTFS_READONLY=true ;;
    sys-bind) ENGINE_CONF=/dev/null ;;
    inner-sys) INNER_SYS=0 ;;
    dac-override) CAPS="SETUID, SETGID" ;;
    setuid-helpers) HELPERS_PATH="" ;;
  esac
done
image="${ENGINE_IMAGE:-docker.io/library/engine-proof:$ENGINE}"

optional() { [ -z "$2" ] || printf '%s%s\n' "$1" "$2"; }

render() {
  cat <<YAML
apiVersion: v1
kind: Pod
metadata:
  name: engine-proof
spec:
  runtimeClassName: $RUNTIME_CLASS
$(optional '  hostUsers: ' "$HOST_USERS")
  automountServiceAccountToken: false
  restartPolicy: Never
  securityContext:
    fsGroup: 65532
  containers:
    - name: agent
      image: $image
      imagePullPolicy: IfNotPresent
      command: [bash, /opt/proof/start.sh]
      env:
        - {name: HOME, value: /home/agent}
        - {name: PATH, value: "${HELPERS_PATH}/usr/local/sbin:/usr/local/bin:/usr/sbin:/usr/bin:/sbin:/bin"}
        - {name: XDG_RUNTIME_DIR, value: /run/user/engine}
        - {name: ENGINE, value: "$ENGINE"}
        - {name: KIND_EXPERIMENTAL_PROVIDER, value: $ENGINE}
        - {name: CONTAINERS_CONF, value: /opt/proof/containers.conf}
        - {name: CONTAINERS_CONF_OVERRIDE, value: "$ENGINE_CONF"}
        - {name: STORAGE_DRIVER, value: "$STORAGE"}
        - {name: BUILD_ARGS, value: "$BUILD_ARGS"}
        - {name: INNER_SYS, value: "$INNER_SYS"}
        - {name: TC_HOST_NETWORK, value: "$TC_HOST_NETWORK"}
        - {name: DOCKER_HOST, value: "$([ "$ENGINE" = docker ] && echo unix:///var/run/docker.sock || echo unix:///run/user/engine/podman/podman.sock)"}
        - {name: TESTCONTAINERS_DOCKER_SOCKET_OVERRIDE, value: "$([ "$ENGINE" = docker ] && echo /var/run/docker.sock || echo /run/user/engine/podman/podman.sock)"}
      securityContext:
        runAsUser: $RUN_AS
        runAsGroup: $RUN_AS
        runAsNonRoot: $([ "$RUN_AS" = 0 ] && echo false || echo true)
        capabilities: {drop: [$DROP], add: [$CAPS]}
        allowPrivilegeEscalation: $ESCALATION
        readOnlyRootFilesystem: $ROOTFS_READONLY
$(optional '        procMount: ' "$PROC_MOUNT")
        seccompProfile: {type: $SECCOMP}
$([ -z "$APPARMOR" ] || printf '        appArmorProfile: {type: %s}' "$APPARMOR")
      volumeMounts:
        - {name: proof, mountPath: /opt/proof}
        - {name: home, mountPath: /home/agent}
        - {name: run, mountPath: /run}
        - {name: tmp, mountPath: /tmp}
        - {name: var-tmp, mountPath: /var/tmp}
$([ -z "$DOCKER_TMPFS" ] || printf '        - {name: docker, mountPath: /var/lib/docker}')
  volumes:
    - {name: proof, configMap: {name: engine-proof}}
    - {name: home, emptyDir: {sizeLimit: 20Gi}}
    - {name: run, emptyDir: {}}
    - {name: tmp, emptyDir: {}}
    - {name: var-tmp, emptyDir: {}}
$([ -z "$DOCKER_TMPFS" ] || printf '    - {name: docker, emptyDir: {medium: Memory, sizeLimit: %s}}' "$DOCKER_TMPFS")
YAML
}

if [ "$render_only" = 1 ]; then
  render
  exit 0
fi

note() { printf '\n== %s\n' "$*"; }
k() { kubectl -n "$namespace" "$@"; }
agent() { k exec engine-proof -c agent -- "$@"; }

cleanup() {
  [ "${ENGINE_PROOF_KEEP:-}" = 1 ] && return 0
  kubectl delete namespace "$namespace" --ignore-not-found --wait=true --timeout=180s >/dev/null 2>&1
}

finish() { # <exit> <summary>
  note "RESULT profile=$profile without=${without:-nothing}: $2"
  exit "$1"
}

diagnose() {
  note "pod"
  k get pod engine-proof -o wide 2>&1
  k get events --sort-by=.lastTimestamp 2>&1 | tail -n 6
  note "engine log"
  k logs engine-proof -c agent 2>&1 | grep "^start:"
  k logs engine-proof -c agent --tail=15 2>&1
}

start_pod() {
  local i
  cleanup
  kubectl create namespace "$namespace" >/dev/null || return 2
  k create configmap engine-proof --from-file="$here/pod" >/dev/null || return 2
  for i in $(seq 1 60); do
    k get serviceaccount default >/dev/null 2>&1 && break
    sleep 1
  done
  render | k apply -f - || return 1
  k wait --for=condition=Ready pod/engine-proof --timeout=300s || return 1
  for i in $(seq 1 30); do
    agent "$ENGINE" info >/dev/null 2>&1 && return 0
    sleep 2
  done
  agent "$ENGINE" info 2>&1 | tail -n 5
  return 1
}

report() {
  note "versions"
  local node
  node="$(k get pod engine-proof -o jsonpath='{.spec.nodeName}')"
  echo "kubernetes: $(kubectl get node "$node" -o jsonpath='{.status.nodeInfo.kubeletVersion}')"
  echo "containerd: $(kubectl get node "$node" -o jsonpath='{.status.nodeInfo.containerRuntimeVersion}')"
  echo "kernel: $(kubectl get node "$node" -o jsonpath='{.status.nodeInfo.kernelVersion}')"
  echo "runc: ${RUNC_VERSION:-unknown (set RUNC_VERSION)}"
  echo "runsc: ${RUNSC_VERSION:-unknown (set RUNSC_VERSION)}"
  echo "engine: $(agent "$ENGINE" --version)"
  echo "kind: $(agent sh -c 'command -v kind >/dev/null && kind version || echo none')"
  note "facts"
  agent sh -c 'echo "uid_map:"; cat /proc/self/uid_map; grep -E " /sys( |/fs/cgroup )" /proc/self/mountinfo; ls -l /dev/net/tun /dev/fuse 2>&1
    mkdir /sys/fs/cgroup/agent-probe 2>/dev/null && rmdir /sys/fs/cgroup/agent-probe && echo "can create cgroups: yes" || echo "can create cgroups: no"'
  note "resources (the agent container's cgroup)"
  agent sh -c 'for f in memory.current memory.peak; do [ -r /sys/fs/cgroup/$f ] && echo "$f: $(($(cat /sys/fs/cgroup/$f) / 1048576)) MiB"; done
    awk "\$1 == \"anon\" {print \"memory anonymous: \" int(\$2 / 1048576) \" MiB\"}" /sys/fs/cgroup/memory.stat 2>/dev/null
    awk "\$1 == \"usage_usec\" {print \"cpu used: \" int(\$2 / 1000000) \" CPU-seconds\"}" /sys/fs/cgroup/cpu.stat 2>/dev/null
    du -sh "$HOME/.local/share/containers" 2>/dev/null'
}

command -v kubectl >/dev/null || { echo "engine-proof: kubectl is not on the PATH" >&2; exit 2; }
kubectl version >/dev/null 2>&1 || { echo "engine-proof: no cluster answers the current context" >&2; exit 2; }
trap cleanup EXIT

if [ -n "$pod_security" ]; then
  note "profile=$profile pod-security=$pod_security"
  cleanup
  kubectl create namespace "$namespace" >/dev/null || finish 2 "no namespace"
  kubectl label namespace "$namespace" "pod-security.kubernetes.io/enforce=$pod_security" >/dev/null ||
    finish 2 "the namespace did not take the level"
  render | k apply --dry-run=server -f - 2>&1 && finish 0 "$pod_security admits the pod"
  finish 1 "$pod_security refuses the pod"
fi

note "profile=$profile without=${without:-nothing} goals=$goals"
start_pod
rc=$?
if [ "$rc" != 0 ]; then
  diagnose
  finish "$rc" "the pod or its engine did not start"
fi

# A node that ignores hostUsers (an old API server drops the field) gives no user namespace.
if [ "$HOST_USERS" = false ]; then
  map="$(agent cat /proc/self/uid_map)" || finish 1 "cannot read uid_map"
  if printf '%s' "$map" | grep -qE '^ *0 +0 +4294967295'; then
    finish 2 "the pod is in the node's user namespace"
  fi
fi

summary=""
status=0
for goal in $goals; do
  note "goal $goal"
  if agent timeout 1800 bash /opt/proof/goals.sh "$goal" 2>&1; then
    summary+=" $goal=ok"
  else
    summary+=" $goal=FAILED"
    status=1
    note "why $goal failed"
    k logs engine-proof -c agent --tail=8 2>&1
  fi
done
report
finish "$status" "${summary# }"
