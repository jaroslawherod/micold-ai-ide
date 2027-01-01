#!/bin/sh
# The OCI runtime of the inner cluster's containerd: a privileged pod (kube-proxy first) asks for a new
# writable sysfs, which the kernel refuses in this pod, so its bundle binds the node's /sys instead.
prev=""
for arg in "$@"; do
  if [ "$prev" = --bundle ]; then
    sed -i 's#"destination":"/sys","type":"sysfs","source":"sysfs","options":\[#"destination":"/sys","type":"bind","source":"/sys","options":["rbind",#' "$arg/config.json"
  fi
  prev="$arg"
done
exec /usr/local/sbin/runc "$@"
