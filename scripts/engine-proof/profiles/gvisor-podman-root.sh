# shellcheck shell=bash disable=SC2034
# For comparison only: podman as root inside the sandbox, not the rootless layout.
. "$here/profiles/gvisor-podman.sh"
HELPERS_PATH=""
RUN_AS=0
CAPS="ALL"
DROP=""
ROOTFS_READONLY=false
SETTINGS=""
