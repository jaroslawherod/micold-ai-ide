#!/usr/bin/env bash
# scripts/check-removed-paths.sh (#2492, R1): a reference to a removed module is found, the
# module's own files and `--also` paths are not, and bad usage is refused.

set -uo pipefail

ROOT="$(git -C "$(dirname "$0")" rev-parse --show-toplevel)"
SCRIPT="$ROOT/scripts/check-removed-paths.sh"
work="$(mktemp -d)"
trap 'rm -rf "$work"' EXIT
failures=0

ok() { printf 'ok    %s\n' "$1"; }
fail() { failures=$((failures + 1)); printf 'FAIL  %s\n' "$1"; }

fx="$work/repo"
mkdir -p "$fx/crates/core/src/gone" "$fx/crates/core/tests" "$fx/crates/app/src"
echo 'pub fn a() { crate::gone::inner(); }' >"$fx/crates/core/src/gone/mod.rs"
echo 'pub fn b() {}' >"$fx/crates/core/src/kept.rs"
echo 'use micold_core::gone::Thing;' >"$fx/crates/app/src/user.rs"
echo 'use gone::Other;' >"$fx/crates/core/tests/gone_test.rs"
echo 'fn c() {}' >"$fx/crates/app/src/clean.rs"

run() { CHECK_ROOT="$fx" "$SCRIPT" "$@" >"$work/out" 2>"$work/err"; }

run gone; rc=$?
if [ "$rc" = 1 ] && grep -q 'crates/app/src/user.rs:1:' "$work/out"; then ok "a reference outside the module is a hit (exit 1)"; else fail "hit not reported (rc=$rc)"; fi
if grep -q 'crates/core/src/gone/mod.rs' "$work/out"; then fail "the module's own file is reported"; else ok "the module's own files are not hits"; fi
grep -q 'tests/gone_test.rs' "$work/out" && ok "a bare use outside the module is a hit" || fail "bare use not reported"

run --also crates/core/tests --also crates/app/src/user.rs gone; rc=$?
[ "$rc" = 0 ] && ok "--also paths (a file and a directory) are not hits" || fail "--also not honoured (rc=$rc)"

run kept; rc=$?
[ "$rc" = 0 ] && grep -q 'no reference' "$work/out" && ok "no hit exits 0" || fail "no-hit case (rc=$rc)"

run; rc=$?
[ "$rc" = 2 ] && ok "no module is a usage error (exit 2)" || fail "usage (rc=$rc)"
run 'bad name'; rc=$?
[ "$rc" = 2 ] && ok "a non-identifier module is refused (exit 2)" || fail "bad name (rc=$rc)"
run --bogus gone; rc=$?
[ "$rc" = 2 ] && ok "an unknown flag is refused (exit 2)" || fail "unknown flag (rc=$rc)"

# chart-daemon-env.sh reads a rendered manifest (no helm needed).
cat >"$work/r.yaml" <<'YAML'
kind: StatefulSet
spec:
  template:
    spec:
      initContainers:
        - name: seed
          env:
            - name: HOME
              value: /tmp
      containers:
        - name: daemon
          command: ["/micold-daemon", "--config", "/var/lib/micold-daemon/daemon.toml"]
          env:
            - name: HOME
              value: "/var/lib/micold-daemon/home"
          securityContext:
            x: y
YAML
out="$(CHART_RENDERED="$work/r.yaml" "$ROOT/scripts/chart-daemon-env.sh")"
[ "$out" = $'DATA_DIR=/var/lib/micold-daemon\nENV_HOME=/var/lib/micold-daemon/home' ] \
  && ok "chart-daemon-env prints the daemon container's data dir and env only" || fail "chart-daemon-env output: $out"

[ "$failures" -eq 0 ] || { echo "$failures failure(s)"; exit 1; }
