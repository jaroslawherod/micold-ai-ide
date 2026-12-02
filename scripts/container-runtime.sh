# Sourced by scripts/local-stack-kind.sh and scripts/e2e-kind.sh (#2045): one container runtime for
# building images and loading them into kind. MICOLD_CONTAINER_RUNTIME names it (docker or podman);
# otherwise docker when installed, else podman. Podman also exports KIND_EXPERIMENTAL_PROVIDER=podman
# unless the caller set it, so kind uses the same runtime.
#
#   detect_container_runtime   sets CONTAINER_RT; returns 1 and prints why on stderr when none found
#   kind_load_image <cluster> <image>   `<rt> save` to a tar, then `kind load image-archive`;
#                                       retags localhost/<image> to docker.io/library/<image> in the node
#                                       (`kind load docker-image` shells out to `docker save`)

detect_container_runtime() {
  CONTAINER_RT="${MICOLD_CONTAINER_RUNTIME:-}"
  if [ -z "$CONTAINER_RT" ]; then
    # Fedora's podman-docker installs a `docker` that is podman: treat it as podman, or images are
    # saved as localhost/<name> and pods end in ErrImageNeverPull.
    if command -v docker >/dev/null 2>&1 && ! docker --version 2>/dev/null | grep -qi podman; then CONTAINER_RT=docker
    elif command -v podman >/dev/null 2>&1; then CONTAINER_RT=podman
    else
      echo "no container runtime: install docker or podman (or set MICOLD_CONTAINER_RUNTIME)" >&2
      return 1
    fi
  fi
  command -v "$CONTAINER_RT" >/dev/null 2>&1 || {
    echo "container runtime $CONTAINER_RT is not installed (MICOLD_CONTAINER_RUNTIME)" >&2
    return 1
  }
  if [ "$CONTAINER_RT" = podman ]; then
    export KIND_EXPERIMENTAL_PROVIDER="${KIND_EXPERIMENTAL_PROVIDER:-podman}"
  fi
}

kind_load_image() {
  local cluster="$1" image="$2" ref="$2" tar rc=0
  # Podman stores a bare name as localhost/<name>, which the node's containerd would not match to
  # the chart's <name> (docker.io/library/<name>) under pullPolicy: Never: save it under that ref.
  if [ "$CONTAINER_RT" = podman ] && [ "${image#*/}" = "$image" ]; then
    ref="docker.io/library/$image"
    podman tag "$image" "$ref" || return 1
  fi
  tar="$(mktemp "${TMPDIR:-/tmp}/micold-image-XXXXXX.tar")" || return 1
  # `|| rc=$?` keeps a failure from exiting a `set -e` caller before the tar is removed.
  { "$CONTAINER_RT" save -o "$tar" "$ref" && kind load image-archive --name "$cluster" "$tar"; } || rc=$?
  rm -f "$tar"
  [ $rc = 0 ] || return $rc
  # `podman save` can still write the archive under localhost/<name> (#2071): the node then holds
  # localhost/<name> only. Add the docker.io/library/<name> name in the node's containerd.
  if [ "${image#*/}" = "$image" ]; then
    local node="$cluster-control-plane" want="docker.io/library/$image"
    if ! "$CONTAINER_RT" exec "$node" ctr -n k8s.io images ls -q 2>/dev/null | grep -qxF "$want" &&
      "$CONTAINER_RT" exec "$node" ctr -n k8s.io images ls -q 2>/dev/null | grep -qxF "localhost/$image"; then
      "$CONTAINER_RT" exec "$node" ctr -n k8s.io images tag "localhost/$image" "$want" >/dev/null || return 1
    fi
  fi
}
