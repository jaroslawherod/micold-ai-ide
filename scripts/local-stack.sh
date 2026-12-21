#!/usr/bin/env bash
# Run the whole stack locally (#1732). Two modes, by MICOLD_LOCAL_MODE:
#   kind     (default, M5, FR-019) a kind cluster running it all: scripts/local-stack-kind.sh
#   process  (M4, FR-017) the processes below, directly on this machine
# `down` and `reset` (#2071) and `remove-old-layout [--yes]` (#2657 M2) go to scripts/local-stack-kind.sh in any mode.
#
# Process mode (research R11/R12): the orchestrator with its
# client API, one daemon that dials it (with MICOLD_LOCAL_DEMO=1 on a demo project: a worktree and two sessions), and
# the web client's export served against it, allowing that client's origin. Ctrl+C stops all three.
#
#   MICOLD_LOCAL_API_PORT   the orchestrator's /api/ws port (8730)
#   MICOLD_LOCAL_WEB_PORT   the web client's port (8731)
#   MICOLD_LOCAL_DEV_PORT   the Expo dev server's origin (`mise run web`, 8081), also allowed
#   MICOLD_LOCAL_DEMO       1 seeds a demo project with two sessions (tests only; default: none)
#   MICOLD_LOCAL_DIR        the private data directory (a fresh one under /tmp, removed at exit)
# For tests and for a prebuilt tree:
#   MICOLD_LOCAL_DAEMON_BIN the micold-daemon binary (built with cargo when unset)
#   MICOLD_LOCAL_WEB_DIR    an existing web export to serve (built with pnpm when unset)
#   MICOLD_LOCAL_ENROLL_PORT  turns on the orchestrator's enrollment endpoint and CA (#1729) on this port, and its
#                           TLS daemon-link listener on MICOLD_LOCAL_LINK_PORT (default: the next port), for a
#                           test that enrolls a second daemon; both on 127.0.0.1, public URL https://127.0.0.1:<port>
#   MICOLD_LOCAL_IDP_PORT   turns on provider sign-in (#1733 M3): the fake identity provider (`micold-fake-idp`) on this
#                           port, GitHub and Google configured against it in the orchestrator's [auth] table (client
#                           sign-in returns to http://127.0.0.1:<web port>/sign-in), and the orchestrator's
#                           `auth-test-control` hook (invites) on MICOLD_LOCAL_CONTROL_PORT (default: the next port).
#                           Needs a daemon built with `--features auth-test-control`. For a test that signs in through
#                           a provider; without it the stack signs in with a local access link only.
#   MICOLD_LOCAL_FAKE_IDP_BIN the micold-fake-idp binary (built with cargo when unset)
#   MICOLD_LOCAL_START_GATE_PER_UNIT_MIB the daemon's [session.start_gate] per_unit_mib (tests: 10000000 caps it at
#                           one worker, which the orchestrator's placement enforces; #2778 M5)
#   MICOLD_LOCAL_DAEMON_OPTIONAL 1 keeps the orchestrator and web server up when the daemon alone exits (tests)
#
# Both modes check the two ports first and exit, naming the port and its holder, if one is in use.
# Only the host's loopback is used; nothing is reachable from another machine.

set -euo pipefail

ROOT="$(cd "$(dirname "$0")/.." && pwd)"
API_PORT="${MICOLD_LOCAL_API_PORT:-8730}"
WEB_PORT="${MICOLD_LOCAL_WEB_PORT:-8731}"
DEV_PORT="${MICOLD_LOCAL_DEV_PORT:-8081}"
ENROLL_PORT="${MICOLD_LOCAL_ENROLL_PORT:-}"
LINK_PORT="${MICOLD_LOCAL_LINK_PORT:-$((${ENROLL_PORT:-0} + 1))}"
IDP_PORT="${MICOLD_LOCAL_IDP_PORT:-}"
CONTROL_PORT="${MICOLD_LOCAL_CONTROL_PORT:-$((${IDP_PORT:-0} + 1))}"

say() { echo "local-stack: $*"; }

# in_use <port>: whether something already listens on 127.0.0.1:<port>.
in_use() { (exec 3<>"/dev/tcp/127.0.0.1/$1") 2>/dev/null; }

check_ports() {
  local port holder bad=0
  for port in "$API_PORT" "$WEB_PORT" ${ENROLL_PORT:+"$ENROLL_PORT" "$LINK_PORT"} ${IDP_PORT:+"$IDP_PORT" "$CONTROL_PORT"}; do
    if in_use "$port"; then
      holder="$(ss -ltnp "sport = :$port" 2>/dev/null | awk 'NR>1 {print $NF}' | head -1 || true)"
      say "port $port is already in use${holder:+ by $holder}: is another local stack running? Stop it, or set MICOLD_LOCAL_API_PORT and MICOLD_LOCAL_WEB_PORT." >&2
      bad=1
    fi
  done
  return "$bad"
}

# seed <dir>: the seeded catalog, shared with the chart's seed init container (kind mode).
seed() { SEED_DEMO="${MICOLD_LOCAL_DEMO:-}" SEED_START_GATE_PER_UNIT_MIB="${MICOLD_LOCAL_START_GATE_PER_UNIT_MIB:-}" sh "$ROOT/deploy/helm/micold/files/seed-catalog.sh" "$1"; }

# idp_config: the orchestrator's [auth] table for the fake identity provider (#1733 M3, FR-024). The client
# secrets are files only this user reads; the fake accepts any secret. The page returns to /sign-in on the
# web origin, the one URL the client sends as its redirect_uri.
idp_config() {
  local base="http://127.0.0.1:$IDP_PORT" secrets="$dir/auth-secrets"
  (umask 077 && mkdir -p "$secrets" && echo "stack-github-secret" >"$secrets/github" && echo "stack-google-secret" >"$secrets/google")
  cat <<TOML

[auth]
callback_url = "http://127.0.0.1:$API_PORT/auth/callback"
redirect_uris = ["http://127.0.0.1:$WEB_PORT/sign-in"]
rate_limit_per_minute = 600

[auth.providers.github]
client_id = "stack-github"
client_secret_file = "$secrets/github"
authorize_url = "$base/login/oauth/authorize"
token_url = "$base/login/oauth/access_token"
api_url = "$base"

[auth.providers.google]
client_id = "stack-google"
client_secret_file = "$secrets/google"
discovery_url = "$base/.well-known/openid-configuration"
TOML
}

# start_idp: the fake identity provider, up before the orchestrator reads its discovery document.
start_idp() {
  local idp="${MICOLD_LOCAL_FAKE_IDP_BIN:-}" waited=0
  if [ -z "$idp" ]; then
    say "building the fake identity provider"
    "$ROOT/scripts/build-lock.sh" cargo build -p micold-e2e --bin micold-fake-idp
    idp="$("$ROOT/scripts/build-lock.sh" --print-target-dir)/debug/micold-fake-idp"
  fi
  "$idp" --listen "127.0.0.1:$IDP_PORT" --issuer "http://127.0.0.1:$IDP_PORT" &
  pids+=("$!")
  names+=("fake identity provider")
  until in_use "$IDP_PORT"; do
    waited=$((waited + 1))
    if [ "$waited" -gt 100 ]; then say "the fake identity provider did not start on port $IDP_PORT" >&2; exit 1; fi
    sleep 0.2
  done
}

# Globals, not locals: the EXIT trap runs `stop` after `main` has returned.
dir="${MICOLD_LOCAL_DIR:-}"
own_dir=0
pids=()
names=()

stop() {
  trap - INT TERM EXIT
  local pid
  for pid in "${pids[@]}"; do kill "$pid" 2>/dev/null || true; done
  for pid in "${pids[@]}"; do wait "$pid" 2>/dev/null || true; done
  if [ "$own_dir" = 1 ]; then rm -rf "$dir"; fi
  say "stopped"
}

main() {
  check_ports || exit 1
  if [ -z "$dir" ]; then
    dir="$(mktemp -d /tmp/micold-local.XXXXXX)"
    own_dir=1
  fi
  trap 'stop; exit 130' INT TERM
  trap stop EXIT

  local web_dir="${MICOLD_LOCAL_WEB_DIR:-$ROOT/apps/client/dist}"
  if [ -z "${MICOLD_LOCAL_WEB_DIR:-}" ]; then
    say "building the web client for ws://127.0.0.1:$API_PORT/api/ws"
    (cd "$ROOT" && pnpm install --frozen-lockfile >/dev/null &&
      EXPO_PUBLIC_ORCHESTRATOR_URL="ws://127.0.0.1:$API_PORT/api/ws" pnpm --filter @micold/client web:export >/dev/null)
  fi

  local daemon="${MICOLD_LOCAL_DAEMON_BIN:-}"
  if [ -z "$daemon" ]; then
    say "building the daemon"
    "$ROOT/scripts/build-lock.sh" cargo build -p micold-daemon --features auth-test-control
    daemon="$("$ROOT/scripts/build-lock.sh" --print-target-dir)/debug/micold-daemon"
  fi

  seed "$dir"
  export XDG_RUNTIME_DIR="$dir/run"
  # Every request needs a token (#1733): a client signs in with a one-time local access link, made
  # against this store with `$daemon orchestrator auth local-link --data-dir $MICOLD_STACK_DATA_DIR`
  # (apps/client/e2e/stack/fixtures.ts mints one per page).
  export MICOLD_STACK_DATA_DIR="$dir/orchestrator"
  # The build and the seed took a while: another stack may have taken the ports since the first check.
  check_ports || exit 1

  # With enrollment on, the link listener serves with the CA's own server certificate. The listener
  # checks its files when it binds, and the orchestrator creates the CA only when it starts with
  # --enroll-listen, so a first short run creates it; the real run below then finds it on disk.
  local enroll_args=() config_args=() toml=""
  if [ -n "$ENROLL_PORT" ]; then
    local ca="$dir/orchestrator/ca" first waited=0
    "$daemon" orchestrator --data-dir "$dir/orchestrator" --enroll-listen "127.0.0.1:$ENROLL_PORT" \
      --public-url "https://127.0.0.1:$ENROLL_PORT" >/dev/null 2>&1 &
    first=$!
    until [ -s "$ca/server.key" ] && [ -s "$ca/server.crt" ] && [ -s "$ca/ca.crt" ]; do
      waited=$((waited + 1))
      if [ "$waited" -gt 100 ] || ! kill -0 "$first" 2>/dev/null; then
        kill "$first" 2>/dev/null || true
        say "the orchestrator did not create its CA under $ca" >&2
        exit 1
      fi
      sleep 0.2
    done
    kill "$first" 2>/dev/null || true
    wait "$first" 2>/dev/null || true
    toml+="
[link_listener]
listen = \"127.0.0.1:$LINK_PORT\"
cert_file = \"$ca/server.crt\"
key_file = \"$ca/server.key\"
client_ca_file = \"$ca/ca.crt\"
"
    enroll_args=(--enroll-listen "127.0.0.1:$ENROLL_PORT" --public-url "https://127.0.0.1:$ENROLL_PORT")
  fi
  if [ -n "$IDP_PORT" ]; then
    toml+="$(idp_config)"
    start_idp
    export MICOLD_AUTH_TEST_CONTROL="127.0.0.1:$CONTROL_PORT"
  fi
  if [ -n "$toml" ]; then
    printf 'schema = 1\n\n[daemon]\nname = "orchestrator"\nkind = "host"\ndata_dir = "%s"\n%s' "$dir/orchestrator" "$toml" >"$dir/orchestrator.toml"
    config_args=(--config "$dir/orchestrator.toml")
  fi
  "$daemon" orchestrator --data-dir "$dir/orchestrator" --api-addr "127.0.0.1:$API_PORT" ${config_args[@]+"${config_args[@]}"} ${enroll_args[@]+"${enroll_args[@]}"} \
    --allow-origin "http://127.0.0.1:$WEB_PORT" --allow-origin "http://localhost:$WEB_PORT" \
    --allow-origin "http://127.0.0.1:$DEV_PORT" --allow-origin "http://localhost:$DEV_PORT" &
  pids+=("$!")
  names+=("orchestrator")
  # The daemon dials the orchestrator's socket and keeps dialling until it is there.
  "$daemon" --config "$dir/daemon.toml" &
  pids+=("$!")
  names+=("daemon")
  # A test may stop the daemon alone to see the client's offline state (#2098 T036).
  echo "$!" >"$dir/daemon.pid"
  node "$ROOT/apps/client/e2e/serve.mjs" "$web_dir" "$WEB_PORT" &
  pids+=("$!")
  names+=("web server")

  # Every request needs a token (#2270): the URL printed here carries a one-time link, so the first
  # click signs in. The orchestrator creates its store when it starts: retry for a few seconds.
  local link="" try
  for try in $(seq 1 20); do
    kill -0 "${pids[0]}" 2>/dev/null || break # the orchestrator is gone: the wait below reports it
    link="$(timeout 5 "$daemon" orchestrator auth local-link --data-dir "$dir/orchestrator" 2>/dev/null | tr -d '[:space:]')" && [ -n "$link" ] && break
    link=""; sleep 0.5
  done
  say "orchestrator ws://127.0.0.1:$API_PORT/api/ws"
  # Another link names this stack's own store, binary and port: no global state another stack could overwrite.
  local again="MICOLD_LOCAL_MODE=process MICOLD_LOCAL_DIR=$dir MICOLD_LOCAL_DAEMON_BIN=$daemon MICOLD_LOCAL_WEB_PORT=$WEB_PORT scripts/local-stack-link.sh --url"
  if [ -n "$link" ]; then
    say "web client    http://127.0.0.1:$WEB_PORT/?link=$link  (open this to sign in: one-time, ten minutes; Ctrl+C stops all)"
  else
    say "web client    http://127.0.0.1:$WEB_PORT  (no sign-in link could be made yet; Ctrl+C stops all)"
  fi
  say "another link  $again"
  # One process going away ends the stack: a half stack is worse than none.
  # `-p` names the process wait -n reaped; a kill -0 probe would see an unreaped zombie as alive.
  local gone="" i
  wait -n -p gone || true
  # MICOLD_LOCAL_DAEMON_OPTIONAL=1 keeps the stack up when only the daemon exits (#2098 T036).
  while [ "${MICOLD_LOCAL_DAEMON_OPTIONAL:-}" = 1 ] && [ "$gone" = "$(cat "$dir/daemon.pid")" ]; do
    say "the daemon (pid $gone) exited; the orchestrator and web server stay up"
    # Drop the reaped pid: the cleanup must not signal a pid the system may have reused.
    for i in "${!pids[@]}"; do [ "${pids[$i]}" = "$gone" ] && unset 'pids[i]' 'names[i]'; done
    gone=""
    wait -n -p gone || true
  done
  for i in "${!pids[@]}"; do
    [ "${pids[$i]}" = "$gone" ] && say "the ${names[$i]} (pid $gone) exited" >&2
  done
  say "a process exited; stopping the others"
}

if [ "${BASH_SOURCE[0]}" = "$0" ]; then
  # down and reset (#2071) are kind mode's: they touch no port, so a running stack's ports do not stop them.
  case "${1:-}" in
    down | reset) exec "$ROOT/scripts/local-stack-kind.sh" "$1" ;;
    remove-old-layout) exec "$ROOT/scripts/local-stack-kind.sh" "$@" ;;
  esac
  case "${MICOLD_LOCAL_MODE:-kind}" in
    # The kind mode forwards the same two ports: refuse a held one before creating anything.
    kind) check_ports || exit 1; exec "$ROOT/scripts/local-stack-kind.sh" "$@" ;;
    process) main "$@" ;;
    *) say "unknown MICOLD_LOCAL_MODE=${MICOLD_LOCAL_MODE} (kind or process)" >&2; exit 2 ;;
  esac
fi
