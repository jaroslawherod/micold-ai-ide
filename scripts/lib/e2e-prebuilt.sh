#!/usr/bin/env bash
# #2473: CI builds every e2e image once (scripts/e2e-images.sh, the `e2e-images` job) and each e2e job
# loads them (`.github/actions/load-e2e-images`) and sets MICOLD_E2E_PREBUILT=1. The e2e scripts then
# tag the prebuilt image instead of building it; with the switch unset (a local run) they build as
# before. Sourced, never run. The caller sets CONTAINER_RT (scripts/container-runtime.sh) first.

# e2e_prebuilt_ref <key>: the tag scripts/e2e-images.sh gives an image. Keys: orchestrator (the release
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
    echo "MICOLD_E2E_PREBUILT=1, but $ref is not loaded (CI: the e2e-images artifact, scripts/e2e-images.sh load)" >&2
    return 1
  }
  "$CONTAINER_RT" tag "$ref" "$image"
}
