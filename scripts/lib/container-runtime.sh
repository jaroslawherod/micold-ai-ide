# Sourced by scripts/local-stack/local-stack-kind.sh and scripts/e2e/e2e-kind.sh (#2045): one container runtime for
# building images and loading them into kind. MICOLD_CONTAINER_RUNTIME names it (docker or podman);
# otherwise docker when installed, else podman. Podman also exports KIND_EXPERIMENTAL_PROVIDER=podman
# unless the caller set it, so kind uses the same runtime.
#
#   detect_container_runtime   sets CONTAINER_RT; returns 1 and prints why on stderr when none found
#   kind_load_image <cluster> <image>   `<rt> save` to a tar, then `kind load image-archive`;
#                                       retags localhost/<image> to docker.io/library/<image> in the node
#                                       (`kind load docker-image` shells out to `docker save`); then waits
#                                       until the node's CRI lists it (MICOLD_KIND_LOAD_WAIT s, 60), else
#                                       fails with kind_node_image_evidence
#   kind_node_image_evidence <cluster> <image>   prints what tells the causes of a missing image apart
#   kind_mirror_docker_hub <cluster>   right after `kind create cluster`, before anything is deployed:
#                                       every node pulls docker.io images through mirror.gcr.io

detect_container_runtime() {
  CONTAINER_RT="${MICOLD_CONTAINER_RUNTIME:-}"
  if [ -z "$CONTAINER_RT" ]; then
    # Fedora's podman-docker installs a `docker` that is podman: treat it as podman, or images are
    # saved as localhost/<name> and pods end in ErrImageNeverPull.
    if command -v docker >/dev/null 2>&1 && ! grep -qi podman <<<"$(docker --version 2>/dev/null)"; then CONTAINER_RT=docker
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
    if ! grep -qxF "$want" <<<"$("$CONTAINER_RT" exec "$node" ctr -n k8s.io images ls -q 2>/dev/null)" &&
      grep -qxF "localhost/$image" <<<"$("$CONTAINER_RT" exec "$node" ctr -n k8s.io images ls -q 2>/dev/null)"; then
      "$CONTAINER_RT" exec "$node" ctr -n k8s.io images tag "localhost/$image" "$want" >/dev/null || return 1
    fi
  fi
  kind_wait_cri_image "$cluster" "$(containerd_ref "$image")"
}

# containerd_ref <image>: the name containerd stores it under (img -> docker.io/library/img:latest).
containerd_ref() {
  local ref="$1"
  case "${ref##*/}" in *:* | *@*) ;; *) ref="$ref:latest" ;; esac
  case "$ref" in
    */*) case "${ref%%/*}" in *.* | *:* | localhost) echo "$ref" ;; *) echo "docker.io/$ref" ;; esac ;;
    *) echo "docker.io/library/$ref" ;;
  esac
}

# kind_wait_cri_image <cluster> <ref> (#2469): `ctr import` returns once containerd holds the image,
# but the CRI's image list, which crictl and the kubelet (pullPolicy: Never) read, is a cache that
# containerd's CRI plugin updates from image events, one event loop shared with the task events and
# retried with back-off on error. So the last image loaded can be missing from `crictl images` right
# after `kind load` exits 0. Wait for the CRI to list it; the load is not repeated.
kind_wait_cri_image() {
  local cluster="$1" ref="$2" node="$1-control-plane" tries=0 limit="${MICOLD_KIND_LOAD_WAIT:-60}"
  until "$CONTAINER_RT" exec "$node" crictl inspecti "$ref" >/dev/null 2>&1; do
    if [ "$tries" -ge $((limit * 2)) ]; then
      if grep -qxF "$ref" <<<"$("$CONTAINER_RT" exec "$node" ctr -n k8s.io images ls -q 2>/dev/null)"; then
        echo "kind load: containerd holds $ref, but the CRI (crictl, the kubelet) has not listed it in ${limit}s: its image events are stuck or failing (containerd log below)" >&2
      else
        echo "kind load: containerd does not hold $ref after the import exited 0: the archive did not name it, or it was removed (containerd's names below)" >&2
      fi
      kind_node_image_evidence "$cluster" "$ref" >&2
      return 1
    fi
    sleep 0.5
    tries=$((tries + 1))
  done
}

# kind_node_image_evidence <cluster> <image>: what tells apart why the node lacks an image (#2469):
# containerd's names (a localhost/ or import-<date>@sha256 name: the archive named it otherwise), the
# CRI's list, the node's disk, containerd's image events and errors, and the kubelet's image GC.
# Never fails, so a `set -e` caller still reaches its own message.
kind_node_image_evidence() {
  local node="$1-control-plane" base="${2##*/}"
  base="${base%%[:@]*}"
  echo "-- containerd's image names (ctr -n k8s.io images ls -q) matching $base, localhost/ or import-:"
  { "$CONTAINER_RT" exec "$node" ctr -n k8s.io images ls -q 2>&1 | grep -E "$base|^localhost/|^import-" || echo "(none)"; } | sed 's/^/   /'
  echo "-- the CRI's images (crictl images), what the kubelet sees:"
  { "$CONTAINER_RT" exec "$node" crictl images 2>&1 || true; } | sed 's/^/   /'
  echo "-- the node's disk (df -h /var/lib/containerd):"
  { "$CONTAINER_RT" exec "$node" df -h /var/lib/containerd 2>&1 || true; } | sed 's/^/   /'
  echo "-- containerd's events and errors for $base (journalctl -u containerd):"
  { "$CONTAINER_RT" exec "$node" journalctl -u containerd --no-pager -o cat 2>&1 |
    grep -E "$base|[Bb]ackOff|get image info" | tail -n 20 || echo "(none)"; } | sed 's/^/   /'
  echo "-- the kubelet's image garbage collection (journalctl -u kubelet):"
  { "$CONTAINER_RT" exec "$node" journalctl -u kubelet --no-pager -o cat 2>&1 |
    grep -iE "image garbage|imageGC|Removing image|disk ?pressure" | tail -n 10 || echo "(none)"; } | sed 's/^/   /'
  return 0
}

# kind_mirror_docker_hub <cluster> (#3351): a node pulls docker.io images anonymously, from an address
# it shares with other CI runners, so Docker Hub answers 429 Too Many Requests and the pods never
# start. containerd asks Google's pull-through cache of Docker Hub first, and Docker Hub only for what
# the cache cannot serve. Fails when a node cannot take it.
kind_mirror_docker_hub() {
  local cluster="$1" nodes node
  if ! nodes="$(kind get nodes --name "$cluster")" || [ -z "$nodes" ]; then
    echo "docker.io mirror: kind names no node of cluster $cluster" >&2
    return 1
  fi
  for node in $nodes; do
    # containerd reads hosts.toml at each pull, so no restart; but only below its config_path.
    "$CONTAINER_RT" exec "$node" sh -c 'containerd config dump | grep -q /etc/containerd/certs.d' || {
      echo "docker.io mirror: containerd on $node does not read /etc/containerd/certs.d" >&2
      return 1
    }
    "$CONTAINER_RT" exec -i "$node" sh -c 'mkdir -p /etc/containerd/certs.d/docker.io && cat >/etc/containerd/certs.d/docker.io/hosts.toml' <<'TOML' || return 1
server = "https://registry-1.docker.io"

[host."https://mirror.gcr.io"]
  capabilities = ["pull", "resolve"]
TOML
  done
}
