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

# The kernel allows a new writable sysfs (a kind node mounts one) only when a writable one is already
# in sight, and the pod's /sys is read-only.
echo "engine: /sys before: $(grep ' /sys ' /proc/self/mountinfo)"
if [ "${ENGINE_SYSFS:-remount}" = remount ]; then
  mount -o remount,rw /sys || echo "engine: cannot remount /sys read-write" >&2
  echo "engine: /sys after: $(grep ' /sys ' /proc/self/mountinfo)"
fi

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
