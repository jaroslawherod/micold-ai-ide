# shellcheck shell=bash disable=SC2034
# The chosen gVisor profile (owner, 2027-01-02). gvisor#13944's recipe: every container on the pod's
# network, and tests that know it.
. "$here/profiles/gvisor-podman.sh"
ENGINE_CONF=/opt/proof/gvisor-hostnet.conf
BUILD_ARGS="--network=host"
TC_HOST_NETWORK=1
