#!/usr/bin/env bash
# scripts/lib/container-runtime.sh (#2045): runtime detection and image loading with fake docker and
# podman on PATH. No container runtime is needed.

set -uo pipefail
ROOT="$(git -C "$(dirname "$0")" rev-parse --show-toplevel)"

failures=0
fail() { printf 'FAIL  %s\n' "$1"; failures=$((failures + 1)); }
pass() { printf 'ok    %s\n' "$1"; }

tmp="$(mktemp -d)"
trap 'rm -rf "$tmp"' EXIT
mkdir "$tmp/base" "$tmp/both" "$tmp/podman" "$tmp/none" "$tmp/shim"
for t in bash env mktemp rm cat grep sleep sed tail; do ln -s "$(command -v "$t")" "$tmp/base/$t"; done
mkstub() { # <dir> <name>
  printf '#!/usr/bin/env bash\necho "%s $*" >>"$STUB_LOG"\nif [ "%s" != kind ] && [ "$1" = save ]; then : >"$3"; fi\n' "$2" "$2" >"$1/$2"
  chmod +x "$1/$2"
}
for t in docker podman kind; do mkstub "$tmp/both" "$t"; done
for t in podman kind; do mkstub "$tmp/podman" "$t"; done
for t in podman kind; do mkstub "$tmp/shim" "$t"; done
printf '#!/usr/bin/env bash\necho "podman version 5.7.0"\n' >"$tmp/shim/docker"; chmod +x "$tmp/shim/docker"

# probe <path-dirs> <env...>: prints "<runtime> <provider>" or the error.
probe() {
  local dirs="$1"; shift
  env -i PATH="$dirs:$tmp/base" STUB_LOG="$tmp/log" "$@" bash -c \
    ". '$ROOT/scripts/lib/container-runtime.sh' && detect_container_runtime && echo \"\$CONTAINER_RT \${KIND_EXPERIMENTAL_PROVIDER:-}\"" 2>&1
}
check() { [ "$2" = "$3" ] && pass "$1" || fail "$1: got '$3', want '$2'"; }

check "docker wins when both are installed" "docker " "$(probe "$tmp/both")"
check "podman when docker is absent, with the kind provider" "podman podman" "$(probe "$tmp/podman")"
check "MICOLD_CONTAINER_RUNTIME overrides" "podman podman" "$(probe "$tmp/both" MICOLD_CONTAINER_RUNTIME=podman)"
check "an existing provider is kept" "podman docker" "$(probe "$tmp/podman" KIND_EXPERIMENTAL_PROVIDER=docker)"
check "a docker that is podman (podman-docker) counts as podman" "podman podman" "$(probe "$tmp/shim")"
out="$(probe "$tmp/none")"
case "$out" in *"no container runtime"*) pass "none installed is refused" ;; *) fail "none installed: $out" ;; esac
out="$(probe "$tmp/podman" MICOLD_CONTAINER_RUNTIME=docker)"
case "$out" in *"docker is not installed"*) pass "an uninstalled override is refused by name" ;; *) fail "override: $out" ;; esac

# kind_load_image: <rt> save -o <tar> <image>, then kind load image-archive, tar removed.
: >"$tmp/log"
env -i PATH="$tmp/podman:$tmp/base" STUB_LOG="$tmp/log" TMPDIR="$tmp" bash -c \
  ". '$ROOT/scripts/lib/container-runtime.sh' && detect_container_runtime && kind_load_image c img:1"
if grep -q "^podman tag img:1 docker.io/library/img:1" "$tmp/log" \
  && grep -q "^podman save -o $tmp/micold-image-.*\.tar docker.io/library/img:1" "$tmp/log" \
  && grep -q "^kind load image-archive --name c $tmp/micold-image-.*\.tar" "$tmp/log" \
  && ! ls "$tmp"/micold-image-* >/dev/null 2>&1; then pass "image saved with the runtime, loaded from the archive, tar removed"
else fail "load: $(cat "$tmp/log")"; fi

# A failing kind load under set -e still removes the tar.
printf '#!/usr/bin/env bash\nexit 1\n' >"$tmp/kindfail"; mkdir "$tmp/kf"; cp "$tmp/kindfail" "$tmp/kf/kind"; chmod +x "$tmp/kf/kind"
env -i PATH="$tmp/kf:$tmp/podman:$tmp/base" STUB_LOG="$tmp/log" TMPDIR="$tmp" bash -c \
  "set -euo pipefail; . '$ROOT/scripts/lib/container-runtime.sh'; detect_container_runtime; kind_load_image c img:1" && rc=0 || rc=$?
if [ "$rc" -ne 0 ] && ! ls "$tmp"/micold-image-* >/dev/null 2>&1; then pass "failed load removes the tar"
else fail "failed load: rc=$rc, $(ls "$tmp")"; fi

# #2071: a node holding only localhost/<image> (podman save) gets docker.io/library/<image> tagged in.
mkdir "$tmp/lh"; cp "$tmp/podman/kind" "$tmp/lh/kind"
cat >"$tmp/lh/podman" <<'STUB'
#!/usr/bin/env bash
echo "podman $*" >>"$STUB_LOG"
if [ "$1" = save ]; then : >"$3"; fi
case "$*" in *"images ls -q"*) [ -n "${NODE_HAS:-}" ] && echo "$NODE_HAS" ;; esac
exit 0
STUB
chmod +x "$tmp/lh/podman"
: >"$tmp/log"
env -i PATH="$tmp/lh:$tmp/base" STUB_LOG="$tmp/log" TMPDIR="$tmp" NODE_HAS=localhost/img:1 bash -c \
  ". '$ROOT/scripts/lib/container-runtime.sh' && detect_container_runtime && kind_load_image c img:1" && rc=0 || rc=$?
if [ "$rc" = 0 ] && grep -q "^podman exec c-control-plane ctr -n k8s.io images tag localhost/img:1 docker.io/library/img:1" "$tmp/log"
then pass "localhost/ name in the node is retagged to docker.io/library/"
else fail "retag: rc=$rc $(cat "$tmp/log")"; fi
: >"$tmp/log"
env -i PATH="$tmp/lh:$tmp/base" STUB_LOG="$tmp/log" TMPDIR="$tmp" NODE_HAS=docker.io/library/img:1 bash -c \
  ". '$ROOT/scripts/lib/container-runtime.sh' && detect_container_runtime && kind_load_image c img:1"
if ! grep -q "images tag" "$tmp/log"; then pass "no retag when the node already has docker.io/library/"
else fail "needless retag: $(cat "$tmp/log")"; fi

# #2469: the node's CRI image list (what crictl and the kubelet read) follows containerd's image
# store by events, so it can lag `ctr import`. A docker stub whose node holds NODE_CTR in containerd
# and whose CRI lists the image from the CRI_AFTER-th `crictl inspecti` on (never: not at all).
mkdir "$tmp/cri"; cp "$tmp/podman/kind" "$tmp/cri/kind"
cat >"$tmp/cri/docker" <<'STUB'
#!/usr/bin/env bash
echo "docker $*" >>"$STUB_LOG"
case "$*" in
  save*) : >"$3" ;;
  *"ctr -n k8s.io images ls -q"*) printf '%s\n' ${NODE_CTR:-} ;;
  *"crictl inspecti"*)
    n=$(( $(cat "$STUB_LOG.cri" 2>/dev/null || echo 0) + 1 )); echo "$n" >"$STUB_LOG.cri"
    [ "$CRI_AFTER" != never ] && [ "$n" -ge "$CRI_AFTER" ] || { echo "no such image" >&2; exit 1; } ;;
  *"crictl images"*) echo "IMAGE  TAG  IMAGE ID  SIZE (crictl stub)" ;;
  *" df "*) echo "overlay 72G 70G 2G 98% /var/lib/containerd (df stub)" ;;
  *"journalctl -u containerd"*) echo 'ImageCreate event name:"docker.io/library/img:1" (containerd stub)'; echo "unrelated line" ;;
  *"journalctl -u kubelet"*) echo "Removing image to free bytes (kubelet stub)" ;;
esac
exit 0
STUB
chmod +x "$tmp/cri/docker"
# load_cri <env...>: kind_load_image c img:1 with the CRI stub; output in $tmp/cri.out, exit code in rc.
load_cri() {
  : >"$tmp/log"; rm -f "$tmp/log.cri"
  env -i PATH="$tmp/cri:$tmp/base" STUB_LOG="$tmp/log" TMPDIR="$tmp" "$@" bash -c \
    "set -euo pipefail; . '$ROOT/scripts/lib/container-runtime.sh'; detect_container_runtime; kind_load_image c img:1" >"$tmp/cri.out" 2>&1 && rc=0 || rc=$?
}
load_cri NODE_CTR=docker.io/library/img:1 CRI_AFTER=3
if [ "$rc" = 0 ] && [ "$(cat "$tmp/log.cri" 2>/dev/null)" = 3 ] \
  && grep -q "^docker exec c-control-plane crictl inspecti docker.io/library/img:1" "$tmp/log"
then pass "kind_load_image returns once the node's CRI lists the image, not when ctr import does"
else fail "CRI lag: rc=$rc, inspecti calls $(cat "$tmp/log.cri" 2>/dev/null || echo 0): $(cat "$tmp/cri.out")"; fi
load_cri NODE_CTR=docker.io/library/img:1 CRI_AFTER=never MICOLD_KIND_LOAD_WAIT=1
if [ "$rc" != 0 ] && grep -q "containerd holds docker.io/library/img:1, but the CRI" "$tmp/cri.out" \
  && grep -q "(crictl stub)" "$tmp/cri.out" && grep -q "(df stub)" "$tmp/cri.out" \
  && grep -q "(containerd stub)" "$tmp/cri.out" && grep -q "(kubelet stub)" "$tmp/cri.out" \
  && ! grep -q "unrelated line" "$tmp/cri.out"
then pass "a CRI that never lists the image fails the load within MICOLD_KIND_LOAD_WAIT, with the evidence"
else fail "CRI never: rc=$rc $(cat "$tmp/cri.out")"; fi
load_cri NODE_CTR="localhost/img:1 import-2026-12-19@sha256:abc" CRI_AFTER=never MICOLD_KIND_LOAD_WAIT=1
if [ "$rc" != 0 ] && grep -q "containerd does not hold docker.io/library/img:1" "$tmp/cri.out" \
  && grep -q "localhost/img:1" "$tmp/cri.out" && grep -q "import-2026-12-19@sha256:abc" "$tmp/cri.out"
then pass "an import that left the name out fails the load, naming what containerd holds"
else fail "import unnamed: rc=$rc $(cat "$tmp/cri.out")"; fi

# containerd_ref: the name containerd stores an image under.
for c in "img:1=docker.io/library/img:1" "img=docker.io/library/img:latest" "org/img:2=docker.io/org/img:2" \
  "ghcr.io/o/img=ghcr.io/o/img:latest" "localhost:5000/img@sha256:ab=localhost:5000/img@sha256:ab"; do
  check "containerd_ref ${c%%=*}" "${c#*=}" "$(bash -c ". '$ROOT/scripts/lib/container-runtime.sh'; containerd_ref '${c%%=*}'")"
done

exit "$failures"
