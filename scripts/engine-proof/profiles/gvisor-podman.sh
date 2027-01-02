# shellcheck shell=bash disable=SC2034
# The same layout under a gVisor RuntimeClass (its handler with --allow-suid and --net-raw). runsc
# takes no user namespace of the pod and no procMount; the sandbox is the boundary instead.
. "$here/profiles/runc.sh"
GOALS="testcontainers build"
HELPERS_PATH="/opt/suid:"  # gvisor#13944: setuid helpers, with runsc --allow-suid
RUNTIME_CLASS=gvisor
HOST_USERS=""
PROC_MOUNT=""
SECCOMP=Unconfined
APPARMOR=""
STORAGE=vfs                # gvisor#13944: overlay on overlay does not work
ENGINE_CONF=/opt/proof/gvisor.conf
BUILD_ARGS=""
INNER_SYS=0
CAPS="SETUID, SETGID, DAC_OVERRIDE"  # a setuid helper opens another user's uid_map
SETTINGS="privilege-escalation capabilities seccomp dac-override setuid-helpers net-tun fuse allow-suid net-raw packet-socket-write handler-spec bare-handler"
