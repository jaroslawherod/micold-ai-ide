# shellcheck shell=bash disable=SC2034
# runc with a user namespace of the pod: the layout that has to work now.
ENGINE=podman
HELPERS_PATH=""            # newuidmap and newgidmap with file capabilities
GOALS="testcontainers build kind"
RUNTIME_CLASS=engine       # writable cgroups, /dev/net/tun and /dev/fuse
HOST_USERS=false
PROC_MOUNT=Unmasked
SECCOMP=Unconfined
APPARMOR=Unconfined
RUN_AS=65532
CAPS="SETUID, SETGID"      # for newuidmap and newgidmap
DROP=ALL
ESCALATION=true
ROOTFS_READONLY=true
STORAGE=overlay
ENGINE_CONF=/opt/proof/sys.conf
BUILD_ARGS=""
TC_HOST_NETWORK=0
INNER_SYS=1
DOCKER_TMPFS=""
SETTINGS="user-namespace privilege-escalation capabilities proc-mount seccomp apparmor writable-cgroups net-tun fuse sys-bind inner-sys handler-nnp handler-rlimit handler-plain"
