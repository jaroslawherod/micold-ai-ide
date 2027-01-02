# shellcheck shell=bash disable=SC2034
# For comparison only: podman as root inside the sandbox, not the rootless layout.
. "$here/profiles/gvisor-podman.sh"
RUNTIME_CLASS=gvisor-root   # runsc with --allow-suid, --net-raw and packet sockets
RUN_AS=0
CAPS="ALL"
DROP=""
ROOTFS_READONLY=false
SETTINGS=""
