#!/usr/bin/env bash
# The podman sidecar of the proof (#3479): delegates the container's cgroup, serves the API on the
# shared socket and lets the agent's group use it.
set -eu

# cgroup v2 allows child cgroups with controllers only when the parent holds no process.
if mkdir -p /sys/fs/cgroup/init 2>/dev/null; then
  while read -r pid; do echo "$pid" >/sys/fs/cgroup/init/cgroup.procs 2>/dev/null || :; done </sys/fs/cgroup/cgroup.procs
  for c in $(cat /sys/fs/cgroup/cgroup.controllers); do echo "+$c" >/sys/fs/cgroup/cgroup.subtree_control || :; done
else
  echo "engine: /sys/fs/cgroup is not writable" >&2
fi

echo "engine: $(grep ' /sys ' /proc/self/mountinfo)"

mkdir -p "${XDG_RUNTIME_DIR:-/run/podman}"
sock=/run/engine/podman.sock
podman system service --time=0 "unix://$sock" &
service=$!
until [ -S "$sock" ]; do
  kill -0 "$service" || exit 1
  sleep 1
done
chgrp 65532 "$sock"
chmod 0660 "$sock"
wait "$service"
