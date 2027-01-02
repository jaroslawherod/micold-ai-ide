#!/usr/bin/env bash
# The container's start: gives the engine a delegated cgroup and serves its API socket for
# Testcontainers. With podman the service is a process of the agent's user, not a daemon of the pod.
set -u

# What the sandbox or the node allows this process, for a run that gets no further.
echo "start: $(id) $(grep -E '^(CapEff|CapBnd|NoNewPrivs|Seccomp):' /proc/self/status | tr -s '[:space:]' ' ')"
echo "start: user namespace of its own: $(unshare -U true 2>&1 && echo yes)"

# cgroup v2 allows child cgroups with controllers only when the parent holds no process.
if mkdir -p /sys/fs/cgroup/init 2>/dev/null; then
  while read -r pid; do echo "$pid" >/sys/fs/cgroup/init/cgroup.procs 2>/dev/null || :; done </sys/fs/cgroup/cgroup.procs
  for c in $(cat /sys/fs/cgroup/cgroup.controllers); do echo "+$c" >/sys/fs/cgroup/cgroup.subtree_control || :; done 2>/dev/null
else
  echo "start: /sys/fs/cgroup is not writable"
fi

if [ "$ENGINE" = docker ]; then
  # gVisor's docker-in-gvisor recipe: no iptables in the daemon, source NAT set by hand.
  dev=$(ip route show default | sed 's/.*\sdev\s\(\S*\)\s.*$/\1/')
  addr=$(ip addr show dev "$dev" | grep -w inet | sed 's/^\s*inet\s\(\S*\)\/.*$/\1/')
  echo 1 >/proc/sys/net/ipv4/ip_forward || echo "start: cannot enable ip_forward"
  for proto in tcp udp; do
    iptables-legacy -t nat -A POSTROUTING -o "$dev" -j SNAT --to-source "$addr" -p "$proto" || echo "start: no SNAT for $proto"
  done
  exec dockerd --iptables=false --ip6tables=false
fi

mkdir -p "$XDG_RUNTIME_DIR/podman"
exec podman system service --time=0 "unix://$XDG_RUNTIME_DIR/podman/podman.sock"
