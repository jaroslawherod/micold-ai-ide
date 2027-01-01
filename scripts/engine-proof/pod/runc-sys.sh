#!/bin/sh
# The OCI runtime of the inner cluster's containerd. Two things the kernel refuses in this pod are
# rewritten in each bundle:
# - a new writable sysfs (a privileged pod, kube-proxy first, asks for one): the node's read-only /sys is bound;
# - the pause sandbox's user 65535: a rootless engine in a pod of 65536 IDs has 0..65534 to give.
prev=""
for arg in "$@"; do
  if [ "$prev" = --bundle ]; then
    sed -i -E \
      -e 's#"destination":"/sys","type":"sysfs","source":"sysfs","options":\[([^]]*)\]#"destination":"/sys","type":"bind","source":"/sys","options":["rbind",\1,"ro"]#' \
      -e 's#"user":\{"uid":65535,"gid":65535(,"additionalGids":\[[0-9,]*\])?#"user":{"uid":65534,"gid":65534#' \
      "$arg/config.json"
  fi
  prev="$arg"
done
exec /usr/local/sbin/runc "$@"
