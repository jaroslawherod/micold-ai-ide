#!/usr/bin/env bash
# One goal of #3479, run inside the agent's container: testcontainers, build or kind.
set -eu
here=/opt/proof
NODE_IMAGE="kindest/node:v1.37.0@sha256:a1ed56cfb0e7b93589bdf97c8cd566405a265939e3620fc4f5de89adff580ae5"

# What the node said, when kind does not get a cluster up.
kind_why() {
  echo "--- node: kubelet"
  podman exec kind-control-plane sh -c 'journalctl -u kubelet --no-pager | grep -iE " E[0-9]{4} |fail|denied|not permitted" | grep -vE "not found|dial tcp|reflector" | head -n 20 | cut -c1-600'
  echo "--- node: containers"
  podman exec kind-control-plane crictl ps -a
  echo "--- node: logs of the exited containers"
  podman exec kind-control-plane sh -c 'for c in $(crictl ps -a --state exited -q | head -n 4); do crictl inspect -o go-template --template "{{.status.metadata.name}}" $c; crictl logs --tail 6 $c 2>&1 | cut -c1-500; done'
  echo "--- node: containerd"
  podman exec kind-control-plane sh -c 'journalctl -u containerd --no-pager | grep -m 5 -E "runc create failed|level=error" | cut -c1-700'
}

case "$1" in
  testcontainers)
    if /opt/tc/bin/python "$here/tc.py"; then exit 0; fi
    echo "testcontainers: retrying without the reaper container (Ryuk)"
    TESTCONTAINERS_RYUK_DISABLED=true /opt/tc/bin/python "$here/tc.py"
    echo "testcontainers: works only with TESTCONTAINERS_RYUK_DISABLED=true"
    ;;
  build)
    rm -rf /tmp/ctx && mkdir /tmp/ctx
    # A RUN step and a second user: what an ordinary image build does.
    printf 'FROM docker.io/library/alpine:3.22\nRUN adduser -D -u 1000 app && echo built >/built\nUSER app\nCMD ["cat", "/built"]\n' >/tmp/ctx/Dockerfile
    "$ENGINE" build ${BUILD_ARGS:-} -t localhost/proof:cli /tmp/ctx
    test "$("$ENGINE" run --rm ${BUILD_ARGS:-} localhost/proof:cli)" = built
    ;;
  kind)
    kind delete cluster >/dev/null 2>&1 || :
    if ! kind create cluster --config "$here/kind.yaml" --image "$NODE_IMAGE" --wait 240s --retain >/tmp/kind.log 2>&1; then
      grep -vE 'round_trippers|^k8s.io|^github.com|^runtime\.|^main\.|^\s' /tmp/kind.log | tail -n 25
      kind_why
      exit 1
    fi
    cat /tmp/kind.log
    # A privileged pod of the inner cluster (kube-proxy first) asks for a new writable sysfs, which
    # the kernel refuses here: the inner containerd's runtime binds the node's /sys instead.
    if [ "${INNER_SYS:-1}" = 1 ]; then
      podman exec -i kind-control-plane sh -c 'cat >/usr/local/bin/runc-sys && chmod 755 /usr/local/bin/runc-sys' <"$here/runc-sys.sh"
      podman exec kind-control-plane sh -ec '
        f=/etc/containerd/config.toml
        sed -i "s#^\( *\)SystemdCgroup *=.*#&\n\1BinaryName = \"/usr/local/bin/runc-sys\"#" "$f"
        grep -q runc-sys "$f"
        systemctl restart containerd'
    fi
    kubectl wait --for=condition=Ready node --all --timeout=120s
    for _ in $(seq 1 30); do
      kubectl run probe --image=registry.k8s.io/pause:3.10 --restart=Never && break
      sleep 2
    done
    kubectl wait --for=condition=Ready pod/probe --timeout=180s
    ready=0
    kubectl wait --for=condition=Ready pod --all -A --timeout=240s || ready=1
    kubectl get nodes,pods -A -o wide
    exit "$ready"
    ;;
  *) echo "unknown goal $1" >&2; exit 2 ;;
esac
