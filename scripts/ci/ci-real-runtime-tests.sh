#!/usr/bin/env bash
# #2623: run one filter of the real-runtime nextest archive (ci.yml `real-runtime-build`), one test
# at a time, without stopping at the first failure.
#
#   scripts/ci/ci-real-runtime-tests.sh '<nextest filterset>' [archive]
#
# The archive's tests carry compile-time paths into the build's target dir
# (`env!("CARGO_BIN_EXE_micold-daemon-host")`, `env!("CARGO_MANIFEST_DIR")`), and the checkout sits at the
# same path on every runner. So the archive is extracted to where it was built: nextest extracts
# its `target/` under --extract-to, and `target/target -> .` puts the files at target/<profile>/…,
# the paths compiled in (the `test` job's shard extraction does the same, #2382 M4b). nextest
# refuses to extract onto an existing `target` without --extract-overwrite; a second run re-extracts.
set -euo pipefail
filter="${1:?usage: ci-real-runtime-tests.sh <filterset> [archive]}"
archive="${2:-real-runtime-archive.tar.zst}"
[ -f "$archive" ] || { echo "no archive at $archive" >&2; exit 2; }
mkdir -p target
ln -sfn . target/target
exec cargo nextest run --archive-file "$archive" --workspace-remap . \
  --extract-to target --extract-overwrite \
  --no-fail-fast --test-threads 1 --no-tests fail -E "$filter"
