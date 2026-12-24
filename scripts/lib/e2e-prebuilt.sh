#!/usr/bin/env bash
# #2473: CI builds every e2e image once (scripts/e2e/e2e-images.sh, the `e2e-images` job) and each e2e job
# loads them (`.github/actions/load-e2e-images`) and sets MICOLD_E2E_PREBUILT=1. The e2e scripts then
# tag the prebuilt image instead of building it; with the switch unset (a local run) they build as
# before. Sourced, never run. The caller sets CONTAINER_RT (scripts/lib/container-runtime.sh) first, and
# ROOT for e2e_suite.

# e2e_prebuilt_ref <key>: the tag scripts/e2e/e2e-images.sh gives an image. Keys: orchestrator (the release
# image), orchestrator-auth-test-control (the e2e one), daemon, fake-github, fake-idp.
e2e_prebuilt_ref() { echo "micold-prebuilt/$1:ci"; }

# e2e_image <key> <image> <build command...>: <image> is the prebuilt <key> image when
# MICOLD_E2E_PREBUILT=1 (tagged under the name the chart or the script uses; fails naming the image when
# it was not loaded), else the output of the build command.
e2e_image() {
  local key="$1" image="$2" ref
  shift 2
  if [ "${MICOLD_E2E_PREBUILT:-}" != 1 ]; then
    "$@"
    return
  fi
  ref="$(e2e_prebuilt_ref "$key")"
  "$CONTAINER_RT" image inspect "$ref" >/dev/null 2>&1 || {
    echo "MICOLD_E2E_PREBUILT=1, but $ref is not loaded (CI: the e2e-images artifact, scripts/e2e/e2e-images.sh load)" >&2
    return 1
  }
  "$CONTAINER_RT" tag "$ref" "$image"
}

# e2e_suite <suite> [libtest args...]: one test target of micold-e2e, from the binary the `e2e-images` job
# built (e2e-bin/tests/<suite>, #2845; MICOLD_E2E_TESTS_DIR overrides the directory) when MICOLD_E2E_PREBUILT=1, else through cargo. Returns the suite's
# status. A missing binary, or a filter that matches no test, ends the whole script instead of returning: it is
# a fault of the harness, and the seeded-breakage matrix of e2e-kind.sh counts a red suite as a success.
e2e_suite() {
  local suite="$1" bin="${MICOLD_E2E_TESTS_DIR:-$ROOT/e2e-bin/tests}/$1" log rc=0
  shift
  log="$(mktemp "${TMPDIR:-/tmp}/micold-e2e-suite-XXXXXX")"
  if [ "${MICOLD_E2E_PREBUILT:-}" != 1 ]; then
    "$ROOT/scripts/dev/build-lock.sh" cargo test -p micold-e2e --test "$suite" -- "$@" 2>&1 | tee "$log" || rc=$?
  elif [ -x "$bin" ]; then
    # From the crate's directory, where `cargo test` runs it.
    (cd "$ROOT/crates/micold-e2e" && exec "$bin" "$@") 2>&1 | tee "$log" || rc=$?
  else
    echo "MICOLD_E2E_PREBUILT=1, but $bin is missing (CI: the e2e-images artifact, scripts/e2e/e2e-images.sh load-tests)" >&2
    rm -f "$log"
    exit 1
  fi
  if grep -qx 'running 0 tests' "$log"; then
    echo "the suite $suite ran no test (arguments: $*): nothing was checked" >&2
    rm -f "$log"
    exit 1
  fi
  rm -f "$log"
  return "$rc"
}
