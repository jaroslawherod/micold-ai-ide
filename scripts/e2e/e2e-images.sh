#!/usr/bin/env bash
# The e2e images, built once (#2473). Every e2e job used to compile the orchestrator (6 to 9 min) and
# often the daemon (2.5 to 6.5 min) cold, inside `docker build`, where BuildKit's cargo cache mounts
# are neither kept between runs nor exported. CI's `e2e-images` job runs this instead:
#
#   compile        the binaries, in the Dockerfile's own builder image (glibc 2.36, what the runtime images
#                  have) with a target dir and cargo home on the runner, which `Swatinem/rust-cache` keeps
#                  between runs: e2e-bin/plain/ (the daemon, micold-fake-github, micold-fake-idp, micold-fake-model) and
#                  e2e-bin/auth-test-control/ (the daemon with the e2e hook), and the micold-e2e suites, one test
#                  binary each: e2e-bin/tests/<suite> (#2845; every kind job used to compile them, 2 to 3 min each).
#                  The suites compile beside the release builds (#3207)
#   build          the five images from them (packaging/orchestrator/Dockerfile, --build-arg BIN_SOURCE=prebuilt),
#                  tagged micold-prebuilt/<key>:ci (scripts/lib/e2e-prebuilt.sh)
#   save <file>    every image into one zstd archive, the job's artifact
#   load <file>    the other way, in every e2e job (`.github/actions/load-e2e-images`)
#   save-tests <file>, load-tests <file>   the same for the test binaries, a second file of that artifact
#   save-bin <file>, load-bin <file>       all of e2e-bin/, what `compile` writes: a later run with the same
#                  inputs loads it instead of compiling (#3207, scripts/ci/e2e-bin-reuse.sh)
#
# The e2e scripts tag these when MICOLD_E2E_PREBUILT=1 and build as before when it is unset.
# Environment: E2E_IMAGES_TARGET_DIR (target-e2e-images; the cargo target dir the cache keeps),
# CARGO_HOME (~/.cargo).

set -euo pipefail

ROOT="$(cd "$(dirname "$0")/../.." && pwd)"
# shellcheck source=../lib/e2e-prebuilt.sh
. "$ROOT/scripts/lib/e2e-prebuilt.sh"
DOCKERFILE="$ROOT/packaging/orchestrator/Dockerfile"
KEYS="orchestrator orchestrator-auth-test-control daemon fake-github fake-idp"

say() { echo "e2e-images: $*"; }
usage() { echo "usage: e2e-images.sh compile | build | save <file> | load <file> | save-tests <file> | load-tests <file> | save-bin <file> | load-bin <file>" >&2; exit 2; }

# What `compile` runs in the container: the same cargo commands as the Dockerfile's builder stages.
compile_script() {
  cat <<'SH'
set -euo pipefail
# rust-toolchain.toml is in the mounted source (the image build leaves it out): use the image's toolchain.
tc="$(cd / && rustup default | cut -d' ' -f1)"
[ -n "$tc" ] || { echo "e2e-images: no default toolchain in the builder image" >&2; exit 1; }
export RUSTUP_TOOLCHAIN="$tc"
# #2633: `--release`, with the workspace's own crates at opt-level 1: the e2e suites test behaviour,
# not the optimiser, and optimising them was 4 min of daemon compile plus 3 min for the auth-test-control
# build on the CI critical path. The dependencies keep release's settings, so the cache main saves for
# this job still holds them (a profile of its own would compile every dependency again). No debug
# assertions either way. The release images (packaging/orchestrator/Dockerfile's own builder stages) are unchanged.
fast=()
for crate in micold-core micold-daemon micold-orchestrator micold-e2e; do fast+=(--config "profile.release.package.$crate.opt-level=1"); done
build() { cargo build --release --locked "${fast[@]}" "$@"; }
out=/src/e2e-bin
mkdir -p "$out/plain" "$out/auth-test-control"
# #2845: the suites the kind jobs run (every tests/<suite>/main.rs), in the `test` profile they always had, so with
# debug assertions. No debuginfo: the binaries travel in the artifact, and a panic names its line without it.
# #3207: beside the release builds below, which take longer: the two profiles have a directory of the target
# dir each, so neither cargo waits for the other. Its output is printed when the release builds are done.
suites_build() {
  rm -rf "$out/tests" && mkdir -p "$out/tests"
  suites=()
  tests=()
  for main in crates/micold-e2e/tests/*/main.rs; do
    suite="$(basename "$(dirname "$main")")"
    suites+=("$suite")
    tests+=(--test "$suite")
  done
  CARGO_PROFILE_DEV_DEBUG=0 CARGO_PROFILE_TEST_DEBUG=0 cargo test --locked --no-run -p micold-e2e "${tests[@]}" 2>&1 | tee /tmp/e2e-tests.log
  for suite in "${suites[@]}"; do
    bin="$(sed -n "s|^ *Executable tests/$suite/main.rs (\(.*\))\$|\1|p" /tmp/e2e-tests.log)"
    [ -x "$bin" ] || { echo "e2e-images: cargo built no test binary for the suite $suite" >&2; exit 1; }
    install -m 0755 "$bin" "$out/tests/$suite"
  done
}
suites_build >/tmp/e2e-suites.out 2>&1 &
suites_pid=$!
build -p micold-orchestrator --bin micold-daemon
install -m 0755 /build/target/release/micold-daemon "$out/plain/micold-daemon"
build -p micold-orchestrator --bin micold-daemon --features auth-test-control
install -m 0755 /build/target/release/micold-daemon "$out/auth-test-control/micold-daemon"
build -p micold-e2e --bin micold-fake-github --bin micold-fake-idp --bin micold-fake-model
install -m 0755 /build/target/release/micold-fake-{github,idp,model} "$out/plain/"
suites_rc=0
wait "$suites_pid" || suites_rc=$?
echo "e2e-images: the e2e suites, compiled beside the release builds:"
cat /tmp/e2e-suites.out
exit "$suites_rc"
SH
}

compile() {
  local builder target="${E2E_IMAGES_TARGET_DIR:-$ROOT/target-e2e-images}" cargo_home="${CARGO_HOME:-$HOME/.cargo}"
  builder="$(sed -n 's/^FROM \(docker.io\/library\/rust:[^ ]*\) AS builder$/\1/p' "$DOCKERFILE")"
  [ -n "$builder" ] || { say "no builder image in $DOCKERFILE" >&2; exit 1; }
  mkdir -p "$target" "$cargo_home"
  say "compiling in $builder"
  docker run --rm --user "$(id -u):$(id -g)" \
    -e HOME=/tmp -e CARGO_HOME=/cargo -e CARGO_TARGET_DIR=/build/target \
    -v "$ROOT:/src" -v "$target:/build/target" -v "$cargo_home:/cargo" -w /src \
    "$builder" bash -c "$(compile_script)"
}

# image <key> <prebuilt dir> [docker build args...]
image() {
  local key="$1" dir="$2"
  shift 2
  say "building $(e2e_prebuilt_ref "$key")"
  docker build -f "$DOCKERFILE" --build-arg BIN_SOURCE=prebuilt --build-arg "PREBUILT_DIR=$dir" "$@" -t "$(e2e_prebuilt_ref "$key")" "$ROOT"
}

build_images() {
  image orchestrator e2e-bin/plain
  image orchestrator-auth-test-control e2e-bin/auth-test-control
  image daemon e2e-bin/plain --target daemon
  image fake-github e2e-bin/plain --target fake-github
  image fake-idp e2e-bin/plain --target fake-idp
}

refs() {
  local k
  for k in $KEYS; do e2e_prebuilt_ref "$k"; done
}

case "${1:-}" in
  compile) compile ;;
  build) build_images ;;
  save)
    [ -n "${2:-}" ] || usage
    # shellcheck disable=SC2046 # the refs are plain words
    docker save $(refs) | zstd -T0 -3 -o "$2"
    ;;
  load)
    [ -f "${2:-}" ] || { say "no archive ${2:-}" >&2; exit 1; }
    zstd -dc "$2" | docker load
    ;;
  save-tests)
    [ -n "${2:-}" ] || usage
    tar -C "$ROOT/e2e-bin" -cf - tests | zstd -T0 -3 -o "$2"
    ;;
  load-tests)
    [ -f "${2:-}" ] || { say "no archive ${2:-}" >&2; exit 1; }
    mkdir -p "$ROOT/e2e-bin"
    zstd -dc "$2" | tar -C "$ROOT/e2e-bin" -xf -
    ;;
  save-bin)
    [ -n "${2:-}" ] || usage
    tar -C "$ROOT" -cf - e2e-bin | zstd -T0 -3 -o "$2"
    ;;
  load-bin)
    [ -f "${2:-}" ] || { say "no archive ${2:-}" >&2; exit 1; }
    rm -rf "$ROOT/e2e-bin"
    zstd -dc "$2" | tar -C "$ROOT" -xf -
    ;;
  *) usage ;;
esac
