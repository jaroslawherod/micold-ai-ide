#!/usr/bin/env bash
# Render-free checks of the compose example (#1740 M6, T049-T050, FR-013): the files exist, the
# secrets are files and no value is written down, Postgres is the chart's pinned image, /readyz is
# published, and scripts/e2e/e2e-compose.sh skips (exit 0) without docker. The real run is CI's
# `compose-example` job (scripts/e2e/e2e-compose.sh).

set -uo pipefail
ROOT="$(git -C "$(dirname "$0")" rev-parse --show-toplevel)"
D="$ROOT/deploy/examples/compose"
failures=0
cases=0
ok() { cases=$((cases + 1)); printf 'ok    %s\n' "$1"; }
fail() { cases=$((cases + 1)); failures=$((failures + 1)); printf 'FAIL  %s\n' "$1"; }
check() { # <name> <command...>
  local name="$1"; shift
  if "$@" >/dev/null 2>&1; then ok "$name"; else fail "$name"; fi
}

for f in compose.yaml daemon.toml .env.example; do check "$f exists" test -f "$D/$f"; done
check "e2e-compose.sh is executable" test -x "$ROOT/scripts/e2e/e2e-compose.sh"
check ".env.example is not git-ignored" bash -c "! git -C '$ROOT' check-ignore -q deploy/examples/compose/.env.example"

pg="$(sed -n 's/^  image: \(docker.io\/library\/postgres:[^ ]*\)$/\1/p' "$ROOT/deploy/helm/micold/values.yaml" | sed -n 1p)"
check "Postgres is the chart's pinned image ($pg)" bash -c "[ -n '$pg' ] && grep -qF 'image: $pg' '$D/compose.yaml'"
check "Postgres password comes from a file" grep -q 'POSTGRES_PASSWORD_FILE: /run/secrets/postgres-password' "$D/compose.yaml"
check "the database URL is read from a file" grep -q 'url_file = "/run/secrets/database-url"' "$D/daemon.toml"
check "secrets are file-based, under ./secrets" bash -c "grep -qx 2 < <(grep -c 'file: ./secrets/' '$D/compose.yaml')"
check "/readyz port is published on loopback" grep -q '127.0.0.1:${MICOLD_OPS_PORT:-9090}:9090' "$D/compose.yaml"
check "no inline password or URL with a password" bash -c "! grep -E 'postgres://[^:]+:[^@\$%]+@|PASSWORD: [^/]' '$D/compose.yaml' '$D/daemon.toml' '$D/.env.example' | grep -v 'printf'"
check "orchestrator waits for a healthy Postgres" grep -q 'condition: service_healthy' "$D/compose.yaml"

nobin="$(mktemp -d)"; trap 'rm -rf "$nobin"' EXIT; ln -s "$(command -v dirname)" "$nobin/dirname"
out="$(env PATH="$nobin" /bin/bash "$ROOT/scripts/e2e/e2e-compose.sh" 2>&1)"; rc=$?
if [ "$rc" -eq 0 ] && grep -q 'skip: docker is not installed' <<<"$out"; then ok "e2e-compose.sh skips without docker"; else fail "e2e-compose.sh skips without docker (rc=$rc: $out)"; fi
out="$(env PATH="$nobin" MICOLD_COMPOSE_REQUIRED=1 /bin/bash "$ROOT/scripts/e2e/e2e-compose.sh" 2>&1)"; rc=$?
if [ "$rc" -ne 0 ]; then ok "e2e-compose.sh fails without docker when required"; else fail "e2e-compose.sh fails without docker when required"; fi

# #2473: with MICOLD_E2E_PREBUILT=1 the script tags the image CI loaded and builds nothing; unset, it builds.
stubs="$(mktemp -d)"; trap 'rm -rf "$nobin" "$stubs"' EXIT
printf '#!/usr/bin/env bash\necho "docker $*" >>"$STUB_LOG"\n' >"$stubs/docker"
printf '#!/usr/bin/env bash\necho 200\n' >"$stubs/curl"
chmod +x "$stubs/docker" "$stubs/curl"
for t in bash env dirname mktemp cp mkdir chmod head base64 tr id rm cat sleep; do ln -s "$(command -v "$t")" "$stubs/$t"; done
STUB_LOG="$stubs/log" env -i PATH="$stubs" STUB_LOG="$stubs/log" MICOLD_E2E_PREBUILT=1 MICOLD_NO_BUILD_LOCK=1 /bin/bash "$ROOT/scripts/e2e/e2e-compose.sh" >"$stubs/out" 2>&1; rc=$?
if [ "$rc" -eq 0 ] && ! grep -q '^docker build' "$stubs/log" && grep -q '^docker tag micold-prebuilt/orchestrator:ci micold-orchestrator:compose-e2e' "$stubs/log"; then ok "MICOLD_E2E_PREBUILT=1 tags the prebuilt image and builds nothing"; else fail "MICOLD_E2E_PREBUILT=1 (rc=$rc: $(cat "$stubs/out" "$stubs/log"))"; fi
: >"$stubs/log"
env -i PATH="$stubs" STUB_LOG="$stubs/log" MICOLD_NO_BUILD_LOCK=1 /bin/bash "$ROOT/scripts/e2e/e2e-compose.sh" >"$stubs/out" 2>&1; rc=$?
if [ "$rc" -eq 0 ] && grep -q '^docker build -f .*packaging/orchestrator/Dockerfile -t micold-orchestrator:compose-e2e' "$stubs/log" && ! grep -q '^docker tag' "$stubs/log"; then ok "without the switch it still builds"; else fail "switch unset (rc=$rc: $(cat "$stubs/out" "$stubs/log"))"; fi

printf '%s cases, %s failures\n' "$cases" "$failures"
[ "$failures" -eq 0 ]
