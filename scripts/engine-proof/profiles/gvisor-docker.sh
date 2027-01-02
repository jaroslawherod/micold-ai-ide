# shellcheck shell=bash disable=SC2034
# The comparison: Docker Engine under gVisor, as its tutorial runs it: root in the sandbox.
. "$here/profiles/gvisor-podman.sh"
RUNTIME_CLASS=gvisor-root   # runsc with --allow-suid, --net-raw and packet sockets
ENGINE=docker
ROOTFS_READONLY=false
RUN_AS=0
CAPS="ALL"
DROP=""
STORAGE=""
ENGINE_CONF=""
BUILD_ARGS=""
DOCKER_TMPFS=6Gi           # overlay needs a tmpfs under it in gVisor
SETTINGS="read-only-root"   # this profile runs with a writable one
