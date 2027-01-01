#!/usr/bin/env bash
# Proof of #3479: `kind create cluster` from an unprivileged container through a podman sidecar, in a
# pod with its own user namespace. Runs against the current kubectl context; the node-side
# prerequisites are in docs/development/worker-container-engine.md. Not for a worker pod.
#
#   engine-proof.sh                      the full settings; exit 0 only when the inner cluster runs
#   engine-proof.sh --without SETTING    the same with one setting removed
#   engine-proof.sh --ablate             the full settings, then each removal, then a table
#   engine-proof.sh --minimize-caps      drop capabilities one at a time while the cluster still runs
#   engine-proof.sh --render             print the manifests and stop
#
# --caps A,B replaces the added capabilities (default ALL). --runtime-class NAME (default engine) is
# the RuntimeClass with writable cgroups. --namespace NAME (default engine-proof) is created and
# deleted. ENGINE_PROOF_KEEP=1 keeps it. RUNC_VERSION=... names the node's runc in the report.
# Exit: 0 the cluster ran, 1 it did not, 2 usage or a prerequisite.

set -uo pipefail

here="$(cd "$(dirname "${BASH_SOURCE[0]}")" && pwd)"

PODMAN_VERSION=5.8.9
KIND_VERSION=0.33.0
KUBECTL_VERSION=1.37.2
ENGINE_IMAGE="quay.io/podman/stable:v$PODMAN_VERSION"
AGENT_IMAGE="curlimages/curl:8.17.0"
NODE_IMAGE="kindest/node:v1.37.0@sha256:a1ed56cfb0e7b93589bdf97c8cd566405a265939e3620fc4f5de89adff580ae5"
PROBE_IMAGE="registry.k8s.io/pause:3.10"

SETTINGS="run-as-root capabilities privilege-escalation proc-mount seccomp apparmor writable-rootfs writable-cgroups sys-bind inner-sys kind-config"
# Every capability Linux names, for --minimize-caps to start from.
ALL_CAPS="AUDIT_CONTROL AUDIT_READ AUDIT_WRITE BLOCK_SUSPEND BPF CHECKPOINT_RESTORE CHOWN DAC_OVERRIDE DAC_READ_SEARCH FOWNER FSETID IPC_LOCK IPC_OWNER KILL LEASE LINUX_IMMUTABLE MAC_ADMIN MAC_OVERRIDE MKNOD NET_ADMIN NET_BIND_SERVICE NET_BROADCAST NET_RAW PERFMON SETFCAP SETGID SETPCAP SETUID SYSLOG SYS_ADMIN SYS_BOOT SYS_CHROOT SYS_MODULE SYS_NICE SYS_PACCT SYS_PTRACE SYS_RAWIO SYS_RESOURCE SYS_TIME SYS_TTY_CONFIG WAKE_ALARM"

mode=once
without=""
caps="ALL"
runtime_class=engine
namespace=engine-proof

usage() {
  sed -n '2,/^$/s/^# \{0,1\}//p' "${BASH_SOURCE[0]}" >&2
  exit 2
}

while [ $# -gt 0 ]; do
  case "$1" in
    --without) without="${2:-}"; case " $SETTINGS " in *" $without "*) ;; *) echo "unknown setting '$without'; one of: $SETTINGS" >&2; exit 2 ;; esac; shift ;;
    --caps) caps="${2:?}"; shift ;;
    --runtime-class) runtime_class="${2:?}"; shift ;;
    --namespace) namespace="${2:?}"; shift ;;
    --ablate) mode=ablate ;;
    --minimize-caps) mode=minimize ;;
    --render) mode=render ;;
    *) usage ;;
  esac
  shift
done

k() { kubectl -n "$namespace" "$@"; }
engine() { k exec engine-proof -c engine -- "$@"; }
agent() { k exec engine-proof -c agent -- "$@"; }

render() {
  local run_as=0 non_root=false cap_list esc=true proc=Unmasked seccomp=Unconfined apparmor=Unconfined
  local sys_conf=/engine-conf/sys.conf ro_root=false rc_line="  runtimeClassName: $runtime_class" storage=/var/lib/containers engine_home=/root
  cap_list="[$(printf '%s' "$caps" | sed 's/,/, /g')]"
  case "$without" in
    # Rootless podman as the image's own user, which has sub-ID ranges within the pod's 65536.
    run-as-root) run_as=1000 non_root=true storage=/home/podman/.local/share/containers engine_home=/home/podman ;;
    capabilities) cap_list="[]" ;;
    privilege-escalation) esc=false ;;
    proc-mount) proc=Default ;;
    seccomp) seccomp=RuntimeDefault ;;
    apparmor) apparmor=RuntimeDefault ;;
    writable-rootfs) ro_root=true ;;
    writable-cgroups) rc_line="" ;;
    sys-bind) sys_conf=/dev/null ;;
  esac
  cat <<YAML
apiVersion: v1
kind: Pod
metadata:
  name: engine-proof
spec:
  hostUsers: false
$rc_line
  automountServiceAccountToken: false
  restartPolicy: Never
  securityContext:
    fsGroup: 65532
  initContainers:
    - name: tools
      image: $AGENT_IMAGE
      command: [sh, -ec]
      args:
        - |
          cd /tools
          curl -fsSLo kind https://github.com/kubernetes-sigs/kind/releases/download/v$KIND_VERSION/kind-linux-amd64
          curl -fsSLo kubectl https://dl.k8s.io/release/v$KUBECTL_VERSION/bin/linux/amd64/kubectl
          curl -fsSL https://github.com/containers/podman/releases/download/v$PODMAN_VERSION/podman-remote-static-linux_amd64.tar.gz | tar -xz
          mv bin/podman-remote-static-linux_amd64 podman
          chmod +x kind kubectl podman
      securityContext: &restricted
        runAsUser: 65532
        runAsGroup: 65532
        runAsNonRoot: true
        allowPrivilegeEscalation: false
        readOnlyRootFilesystem: true
        capabilities: {drop: [ALL]}
        seccompProfile: {type: RuntimeDefault}
      volumeMounts: [{name: tools, mountPath: /tools}]
  containers:
    - name: engine
      image: $ENGINE_IMAGE
      command: [bash, /engine-conf/engine.sh]
      env:
        - {name: HOME, value: $engine_home}
        - {name: CONTAINERS_CONF_OVERRIDE, value: $sys_conf}
        - {name: XDG_RUNTIME_DIR, value: /run/user-engine}
        - {name: CONTAINERS_CONF, value: /engine-conf/containers.conf}
        - {name: CONTAINERS_STORAGE_CONF, value: /engine-conf/storage.conf}
      securityContext:
        runAsUser: $run_as
        runAsNonRoot: $non_root
        capabilities: {add: $cap_list}
        allowPrivilegeEscalation: $esc
        procMount: $proc
        seccompProfile: {type: $seccomp}
        appArmorProfile: {type: $apparmor}
        readOnlyRootFilesystem: $ro_root
      volumeMounts:
        - {name: conf, mountPath: /engine-conf}
        - {name: socket, mountPath: /run/engine}
        - {name: storage, mountPath: $storage}
        - {name: engine-run, mountPath: /run/user-engine}
        - {name: engine-tmp, mountPath: /tmp}
        - {name: engine-var-tmp, mountPath: /var/tmp}
        - {name: modules, mountPath: /lib/modules}
    - name: agent
      image: $AGENT_IMAGE
      command: [sleep, "7200"]
      env:
        - {name: HOME, value: /home/agent}
        - {name: PATH, value: "/tools:/usr/local/sbin:/usr/local/bin:/usr/sbin:/usr/bin:/sbin:/bin"}
        - {name: CONTAINER_HOST, value: "unix:///run/engine/podman.sock"}
        - {name: KIND_EXPERIMENTAL_PROVIDER, value: podman}
      securityContext: *restricted
      volumeMounts:
        - {name: tools, mountPath: /tools}
        - {name: socket, mountPath: /run/engine}
        - {name: home, mountPath: /home/agent}
        - {name: agent-tmp, mountPath: /tmp}
        - {name: conf, mountPath: /engine-conf}
  volumes:
    - {name: conf, configMap: {name: engine-proof}}
    - {name: tools, emptyDir: {}}
    - {name: socket, emptyDir: {}}
    - {name: storage, emptyDir: {sizeLimit: 20Gi}}
    - {name: engine-run, emptyDir: {}}
    - {name: engine-tmp, emptyDir: {}}
    - {name: engine-var-tmp, emptyDir: {}}
    - {name: modules, emptyDir: {}}
    - {name: home, emptyDir: {}}
    - {name: agent-tmp, emptyDir: {}}
YAML
}

if [ "$mode" = render ]; then
  render
  exit 0
fi

note() { printf '\n== %s\n' "$*"; }

cleanup() {
  [ "${ENGINE_PROOF_KEEP:-}" = 1 ] && return 0
  kubectl delete namespace "$namespace" --ignore-not-found --wait=true --timeout=180s >/dev/null 2>&1
}

# What the cluster said, for the "needed" column of the result.
diagnose() {
  note "pod"
  k get pod engine-proof -o wide 2>&1
  k get events --sort-by=.lastTimestamp 2>&1 | tail -n 15
  note "engine log"
  k logs engine-proof -c engine 2>&1 | grep -m 6 '^engine:'
  k logs engine-proof -c engine --tail=20 2>&1
  note "a privileged container in the sidecar"
  engine timeout 120 podman run --rm --privileged --network kind --entrypoint /bin/true "$NODE_IMAGE" 2>&1 | tail -n 5
  note "node container"
  agent podman logs --tail=30 kind-control-plane 2>&1
  agent podman exec kind-control-plane journalctl -u kubelet -u containerd -p err --no-pager -n 25 2>&1
  agent podman exec kind-control-plane sh -c 'journalctl -u containerd --no-pager | grep -m 3 "runc create failed"' 2>&1
  note "inner pods"
  agent kubectl get pods -A 2>&1
  agent kubectl get events -A --field-selector type=Warning 2>&1 | tail -n 10
}

# The node's /sys for the inner pods too (runc-sys.sh says why): as the inner containerd's runtime.
inner_sys() {
  agent sh -c 'podman exec -i kind-control-plane sh -c "cat >/usr/local/bin/runc-sys && chmod 755 /usr/local/bin/runc-sys" </engine-conf/runc-sys.sh' || return 1
  agent podman exec kind-control-plane sh -ec '
    test -x /usr/local/sbin/runc
    f=/etc/containerd/config.toml
    sed -i "s#^\( *\)SystemdCgroup *=.*#&\n\1BinaryName = \"/usr/local/bin/runc-sys\"#" "$f"
    grep -q runc-sys "$f" || { echo "engine-proof: no runtime options to extend in $f" >&2; cat "$f" >&2; exit 1; }
    systemctl restart containerd'
}

# One cluster attempt with the current $without and $caps.
attempt() {
  note "attempt: without=${without:-nothing} caps=$caps"
  cleanup
  kubectl create namespace "$namespace" >/dev/null || return 2
  k create configmap engine-proof --from-file="$here/engine.sh" --from-file="$here/containers.conf" \
    --from-file="$here/storage.conf" --from-file="$here/sys.conf" --from-file="$here/kind.yaml" --from-file="$here/runc-sys.sh" >/dev/null || return 2
  local i
  for i in $(seq 1 60); do
    k get serviceaccount default >/dev/null 2>&1 && break
    sleep 1
  done
  render | k apply -f - || return 1
  if ! k wait --for=condition=Ready pod/engine-proof --timeout=300s; then
    return 1
  fi

  # An API server without user namespaces drops hostUsers without an error, so look inside.
  local map
  map="$(engine cat /proc/self/uid_map)" || return 1
  echo "uid_map: $map"
  if printf '%s' "$map" | grep -qE '^ *0 +0 +4294967295'; then
    echo "the pod is in the node's user namespace" >&2
    return 2
  fi

  for i in $(seq 1 30); do
    agent podman info >/dev/null 2>&1 && break
    [ "$i" = 30 ] && { agent podman info; return 1; }
    sleep 2
  done

  local config=(--config /engine-conf/kind.yaml)
  [ "$without" = kind-config ] && config=()
  agent timeout 600 kind create cluster "${config[@]}" --image "$NODE_IMAGE" --wait 240s --retain 2>&1 || return 1
  if [ "$without" != inner-sys ]; then inner_sys || return 1; fi
  agent kubectl wait --for=condition=Ready node --all --timeout=120s || return 1
  for i in $(seq 1 30); do
    agent kubectl run probe --image="$PROBE_IMAGE" --restart=Never && break
    sleep 2
  done
  agent kubectl wait --for=condition=Ready pod/probe --timeout=180s || return 1
  # kube-proxy and the CNI are privileged pods of the inner cluster: a cluster without them is not one.
  local ready=0
  agent kubectl wait --for=condition=Ready pod --all -A --timeout=240s || ready=1
  agent kubectl get nodes,pods -A -o wide
  return "$ready"
}

report() {
  note "versions"
  local node
  node="$(k get pod engine-proof -o jsonpath='{.spec.nodeName}')"
  echo "kubernetes: $(kubectl get node "$node" -o jsonpath='{.status.nodeInfo.kubeletVersion}')"
  echo "containerd: $(kubectl get node "$node" -o jsonpath='{.status.nodeInfo.containerRuntimeVersion}')"
  echo "runc: ${RUNC_VERSION:-unknown (set RUNC_VERSION)}"
  echo "kernel: $(kubectl get node "$node" -o jsonpath='{.status.nodeInfo.kernelVersion}')"
  echo "os: $(kubectl get node "$node" -o jsonpath='{.status.nodeInfo.osImage}')"
  echo "podman: $(engine podman --version)"
  echo "kind: $(agent kind version)"
  echo "inner kubernetes: $NODE_IMAGE"

  note "/sys"
  echo "sidecar:"
  engine grep -E ' /sys( |/fs/cgroup )' /proc/self/mountinfo
  echo "kind node:"
  agent podman exec kind-control-plane grep -E ' /sys( |/fs/cgroup )' /proc/self/mountinfo

  note "agent container"
  agent ls -ldn /sys/fs/cgroup
  if agent sh -c 'mkdir /sys/fs/cgroup/agent-probe && rmdir /sys/fs/cgroup/agent-probe'; then
    echo "agent can create cgroups: yes"
  else
    echo "agent can create cgroups: no"
  fi

  note "resources of one single-node cluster (sidecar cgroup)"
  local before after
  before="$(engine awk '/^usage_usec/ {print $2}' /sys/fs/cgroup/cpu.stat)"
  sleep 60
  after="$(engine awk '/^usage_usec/ {print $2}' /sys/fs/cgroup/cpu.stat)"
  echo "cpu idle: $(((after - before) / 60000)) millicores over 60 s"
  echo "cpu used to create: $((before / 1000000)) CPU-seconds"
  echo "memory current: $(($(engine cat /sys/fs/cgroup/memory.current) / 1048576)) MiB"
  echo "memory peak: $(($(engine cat /sys/fs/cgroup/memory.peak) / 1048576)) MiB"
  echo "memory anonymous (not reclaimable): $(($(engine awk '$1 == "anon" {print $2}' /sys/fs/cgroup/memory.stat) / 1048576)) MiB"
  # shellcheck disable=SC2016  # expanded in the sidecar
  echo "disk: $(engine sh -c 'podman unshare true 2>/dev/null && d=podman\ unshare; $d du -sh "$(podman info --format "{{.Store.GraphRoot}}")"' 2>/dev/null | tail -n 1)"

  note "Pod Security baseline on the namespace"
  kubectl label namespace "$namespace" pod-security.kubernetes.io/enforce=baseline --overwrite >/dev/null
  render | sed 's/^  name: engine-proof$/  name: engine-proof-baseline/' | k apply --dry-run=server -f - 2>&1
}

run_once() {
  attempt
  local rc=$?
  if [ "$rc" = 0 ]; then
    report
    note "RESULT without=${without:-nothing} caps=$caps: the cluster ran"
  else
    diagnose
    note "RESULT without=${without:-nothing} caps=$caps: FAILED (exit $rc)"
  fi
  return "$rc"
}

command -v kubectl >/dev/null || { echo "engine-proof: kubectl is not on the PATH" >&2; exit 2; }
kubectl version >/dev/null 2>&1 || { echo "engine-proof: no cluster answers the current context" >&2; exit 2; }
trap cleanup EXIT

case "$mode" in
  once) run_once ;;
  ablate)
    run_once || exit $?
    table=""
    for without in $SETTINGS; do
      if run_once; then table+="$without: not needed"$'\n'; else table+="$without: needed"$'\n'; fi
    done
    note "settings"
    printf '%s' "$table"
    ;;
  minimize)
    keep="$ALL_CAPS"
    caps="$(printf '%s' "$keep" | tr ' ' ',')"
    run_once || exit $?
    for cap in $ALL_CAPS; do
      rest="$(printf '%s\n' $keep | grep -vx "$cap" | tr '\n' ' ')"
      caps="$(printf '%s' "${rest% }" | tr ' ' ',')"
      if attempt >"/tmp/engine-proof-$cap.log" 2>&1; then
        keep="${rest% }"
        echo "capability $cap: not needed"
      else
        echo "capability $cap: needed"
        grep -iE 'error|denied|not permitted|forbidden' "/tmp/engine-proof-$cap.log" | head -n 8
      fi
    done
    caps="$(printf '%s' "$keep" | tr ' ' ',')"
    note "smallest capability set found: $caps"
    run_once
    ;;
esac
