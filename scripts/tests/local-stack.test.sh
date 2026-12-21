#!/usr/bin/env bash
# scripts/local-stack.sh in process mode (#1732, FR-017, research R12) with a stub daemon and a stub web export:
# it seeds a project with two sessions, starts the orchestrator with the API address and both
# allowed origins, a daemon that dials it, and the web server; it refuses a second copy; Ctrl+C
# stops everything. down and reset reach the kind script (#2071). The real daemon and export are exercised by the quickstart's visual pass.

set -euo pipefail
cd "$(git rev-parse --show-toplevel)"
command -v node >/dev/null || { echo "skip  node is not installed"; exit 0; }

failures=0
fail() { printf 'FAIL  %s\n' "$1"; failures=$((failures + 1)); }
pass() { printf 'ok    %s\n' "$1"; }

tmp="$(mktemp -d)"
trap 'kill "${stack:-0}" 2>/dev/null || true; rm -rf "$tmp"' EXIT

# A daemon that records its arguments and sleeps.
cat >"$tmp/daemon" <<'STUB'
#!/usr/bin/env bash
echo "$*" >>"$STUB_LOG"
# `orchestrator auth local-link` prints a token and exits (#2270).
case "$*" in *"auth local-link"*) echo "stub-link-token"; exit 0 ;; esac
echo "$$" >>"$STUB_LOG.pids"
exec sleep 300
STUB
chmod +x "$tmp/daemon"
mkdir "$tmp/web"
echo "<html>stack</html>" >"$tmp/web/index.html"

port() { node -e 'const s=require("net").createServer().listen(0,"127.0.0.1",()=>{console.log(s.address().port);s.close()})'; }
api="$(port)"
web="$(port)"
export MICOLD_LOCAL_MODE=process STUB_LOG="$tmp/log" MICOLD_LOCAL_API_PORT="$api" MICOLD_LOCAL_WEB_PORT="$web" \
  MICOLD_LOCAL_DAEMON_BIN="$tmp/daemon" MICOLD_LOCAL_WEB_DIR="$tmp/web" MICOLD_LOCAL_DIR="$tmp/data"

MICOLD_LOCAL_DEMO=1 setsid scripts/local-stack.sh >"$tmp/out" 2>&1 &
stack=$!
for _ in $(seq 1 100); do
  curl -fs "http://127.0.0.1:$web/" >/dev/null 2>&1 && break
  sleep 0.1
done

if curl -fs "http://127.0.0.1:$web/" | grep -q stack; then pass "the web export is served on the web port"; else fail "nothing served on $web"; fi
if grep -q -- "orchestrator --data-dir $tmp/data/orchestrator --api-addr 127.0.0.1:$api --allow-origin http://127.0.0.1:$web --allow-origin http://localhost:$web --allow-origin http://127.0.0.1:8081 --allow-origin http://localhost:8081" "$tmp/log"; then
  pass "the orchestrator gets the API address and both origins"
else fail "orchestrator arguments: $(cat "$tmp/log")"; fi
# The line the stack prints for the web client carries a one-time sign-in link (#2270); local-stack-link.sh makes another.
if grep -q "web client    http://127.0.0.1:$web/?link=stub-link-token" "$tmp/out"; then pass "the web client line carries a sign-in link"; else fail "web client line: $(grep 'web client' "$tmp/out")"; fi
if grep -q -- "orchestrator auth local-link --data-dir $tmp/data/orchestrator" "$tmp/log"; then pass "the link is made against the stack's store"; else fail "no local-link call: $(cat "$tmp/log")"; fi
if [ "$(scripts/local-stack-link.sh --url)" = "http://127.0.0.1:$web/?link=stub-link-token" ] && [ "$(scripts/local-stack-link.sh)" = "stub-link-token" ]; then
  pass "local-stack-link.sh prints the URL with --url and the token alone without"
else fail "local-stack-link.sh output"; fi
# The printed "another link" command names this stack's own store, binary and port, so it works with no other env.
again="$(sed -n 's/.*another link  //p' "$tmp/out" | head -n 1)"
if [ -n "$again" ] && [ "$(env -u MICOLD_LOCAL_MODE -u MICOLD_LOCAL_DIR -u MICOLD_LOCAL_DAEMON_BIN -u MICOLD_LOCAL_WEB_PORT bash -c "$again")" = "http://127.0.0.1:$web/?link=stub-link-token" ]; then
  pass "the printed another-link command prints a URL for this stack"
else fail "another link: ${again:-not printed}"; fi
if grep -q -- "--config $tmp/data/daemon.toml" "$tmp/log" && grep -q "enabled = true" "$tmp/data/daemon.toml"; then
  pass "the daemon is configured to dial the orchestrator"
else fail "daemon not configured to dial"; fi
if python3 - "$tmp/data/daemon/projects.json" <<'PY'
import json, sys
p = json.load(open(sys.argv[1]))["projects"][0]
assert len(p["sessions"]) == 2 and p["sessions"][1]["worktree_dir"] == "feature"
PY
then pass "the seed has a project, a worktree and two sessions"; else fail "seed projects.json"; fi
[ -d "$tmp/data/seed/demo/.claude/worktrees/feature" ] && pass "the worktree exists" || fail "no worktree"

# The seed keeps an existing projects.json (#2071) and writes a missing one; daemon.toml follows each run.
seed="$tmp/seed-rerun"
SEED_DEMO=1 SEED_NAME=one sh deploy/helm/micold/files/seed-catalog.sh "$seed" >/dev/null 2>&1
echo '{"schema_version":1,"projects":[]}' >"$seed/daemon/projects.json"
SEED_DEMO=1 SEED_NAME=two sh deploy/helm/micold/files/seed-catalog.sh "$seed" >/dev/null 2>&1
grep -qx '{"schema_version":1,"projects":\[\]}' "$seed/daemon/projects.json" && pass "the seed leaves an existing projects.json unchanged" || fail "seed overwrote projects.json: $(cat "$seed/daemon/projects.json")"
grep -q 'name = "two"' "$seed/daemon.toml" && pass "the seed regenerates daemon.toml each run" || fail "daemon.toml not regenerated"
rm "$seed/daemon/projects.json"
SEED_DEMO=1 SEED_NAME=two sh deploy/helm/micold/files/seed-catalog.sh "$seed" >/dev/null 2>&1
grep -q '"display_name":"demo"' "$seed/daemon/projects.json" && pass "the seed writes a missing projects.json" || fail "seed did not write projects.json"

# The seeded daemon clones GitHub projects out of the box: storage.clone_root under its own directory.
grep -q "^\[storage\]" "$seed/daemon.toml" && grep -qx "clone_root = \"$seed/repos\"" "$seed/daemon.toml" && [ -d "$seed/repos" ] && pass "the seed sets storage.clone_root to <dir>/repos" || fail "no clone_root: $(cat "$seed/daemon.toml")"

# BUG-2093: without SEED_DEMO the catalog starts empty: no repo, no projects.json, no [[projects]].
empty="$tmp/seed-empty"
SEED_NAME=none sh deploy/helm/micold/files/seed-catalog.sh "$empty" >/dev/null 2>&1
if [ ! -e "$empty/seed" ] && [ ! -e "$empty/daemon/projects.json" ] && ! grep -q 'projects' "$empty/daemon.toml" && grep -q 'name = "none"' "$empty/daemon.toml"; then
  pass "the default seed writes a daemon.toml and no demo project"
else fail "default seed: $(ls -R "$empty"; cat "$empty/daemon.toml")"; fi
# An earlier run's catalog (any content, even the legacy seed) is never touched or deleted.
legacy='{"schema_version":1,"projects":[{"path":"/x/seed/demo","display_name":"demo","is_git_repo":true,"sessions":[]}]}'
printf '%s\n' "$legacy" >"$empty/daemon/projects.json"
SEED_NAME=none sh deploy/helm/micold/files/seed-catalog.sh "$empty" >/dev/null 2>&1
[ "$(cat "$empty/daemon/projects.json")" = "$legacy" ] && pass "the default seed leaves an existing projects.json alone" || fail "default seed touched projects.json"
SEED_DEMO=1 SEED_NAME=none sh deploy/helm/micold/files/seed-catalog.sh "$tmp/seed-demo" >/dev/null 2>&1
grep -q '^\[\[projects\]\]' "$tmp/seed-demo/daemon.toml" && [ -d "$tmp/seed-demo/seed/demo/.claude/worktrees/feature" ] && pass "SEED_DEMO=1 seeds the demo project and lists it" || fail "SEED_DEMO=1 output"
# #2778: the start gate's load limit is seeded like its mode (kind: the runner's load average is the whole host's).
SEED_NAME=gate SEED_START_GATE_MAX_LOAD=1000000.0 sh deploy/helm/micold/files/seed-catalog.sh "$tmp/seed-gate" >/dev/null 2>&1
grep -q '^\[session.start_gate\]$' "$tmp/seed-gate/daemon.toml" && grep -q '^max_load = 1000000.0$' "$tmp/seed-gate/daemon.toml" \
  && pass "SEED_START_GATE_MAX_LOAD seeds [session.start_gate] max_load" || fail "max_load seed: $(cat "$tmp/seed-gate/daemon.toml")"

if MICOLD_LOCAL_DIR="$tmp/second" scripts/local-stack.sh >"$tmp/second.out" 2>&1; then
  fail "a second copy started"
elif grep -q "port $web is already in use" "$tmp/second.out"; then pass "a second copy reports the port conflict and exits"; else fail "second copy: $(cat "$tmp/second.out")"; fi

if MICOLD_LOCAL_MODE=kind MICOLD_LOCAL_DIR="$tmp/kind" scripts/local-stack.sh >"$tmp/kind.out" 2>&1; then
  fail "kind mode started on a held port"
elif grep -q "port $web is already in use" "$tmp/kind.out" && ! grep -q "is not installed" "$tmp/kind.out"; then
  pass "kind mode reports the port conflict before anything else"
else fail "kind mode on a held port: $(cat "$tmp/kind.out")"; fi

# down and reset (#2071) go to the kind script in any mode, even with the stack's ports held: a stub
# kind records the subcommand reaching it (nothing else is on that PATH, so no real cluster is touched).
mkdir -p "$tmp/kbin" "$tmp/krun"
printf '#!/usr/bin/env bash\necho "$(basename "$0") $*" >>"$STUB_LOG.kind"\n' >"$tmp/kbin/kind"
chmod +x "$tmp/kbin/kind"; ln -s "$tmp/kbin/kind" "$tmp/kbin/docker"
for cmd in down reset; do
  : >"$tmp/log.kind"
  if PATH="$tmp/kbin:/usr/bin:/bin" XDG_RUNTIME_DIR="$tmp/krun" MICOLD_LOCAL_DATA_DIR="$tmp/kdata-$cmd" scripts/local-stack.sh "$cmd" >"$tmp/$cmd.out" 2>&1 &&
    grep -qx "kind delete cluster --name micold-local" "$tmp/log.kind" && ! grep -q "already in use" "$tmp/$cmd.out"; then
    pass "local-stack.sh $cmd passes the subcommand to the kind script"
  else fail "$cmd: $(cat "$tmp/$cmd.out" "$tmp/log.kind")"; fi
done

# #2098 T036: the stack writes the daemon's pid; with MICOLD_LOCAL_DAEMON_OPTIONAL=1 the daemon alone
# may stop and the orchestrator and web server stay up; without it, a stopped daemon ends the stack.
for optional in 1 0; do
  d="$tmp/opt$optional" w="$(port)"
  MICOLD_LOCAL_DAEMON_OPTIONAL="$optional" MICOLD_LOCAL_DIR="$d" MICOLD_LOCAL_API_PORT="$(port)" MICOLD_LOCAL_WEB_PORT="$w" \
    setsid scripts/local-stack.sh >"$tmp/opt$optional.out" 2>&1 &
  s=$!
  for _ in $(seq 1 100); do curl -fs "http://127.0.0.1:$w/" >/dev/null 2>&1 && break; sleep 0.1; done
  if [ -s "$d/daemon.pid" ] && kill "$(cat "$d/daemon.pid")" 2>/dev/null; then
    sleep 1
    if [ "$optional" = 1 ]; then
      if kill -0 "$s" 2>/dev/null && curl -fs "http://127.0.0.1:$w/" >/dev/null 2>&1; then pass "MICOLD_LOCAL_DAEMON_OPTIONAL=1 keeps the stack up when the daemon stops"; else fail "optional daemon: $(cat "$tmp/opt1.out")"; fi
    else
      for _ in $(seq 1 50); do kill -0 "$s" 2>/dev/null || break; sleep 0.1; done
      if kill -0 "$s" 2>/dev/null; then fail "a stopped daemon did not end the stack"; else pass "by default a stopped daemon ends the stack"; fi
    fi
  else fail "no daemon.pid in $d"; fi
  kill -INT "-$s" 2>/dev/null || true
  wait "$s" 2>/dev/null || true
done

# #1733 M3 (T034): MICOLD_LOCAL_IDP_PORT starts the fake identity provider and gives the orchestrator an [auth]
# table naming it, the web client's /sign-in as the redirect and the invite hook's address; without it none of that.
cat >"$tmp/fake-idp" <<'STUB'
#!/usr/bin/env bash
echo "$*" >"$STUB_LOG.idp"
exec node -e 'require("net").createServer().listen(Number(process.argv[1]),"127.0.0.1")' "$STUB_PORT_IDP"
STUB
chmod +x "$tmp/fake-idp"
cat >"$tmp/daemon-env" <<'STUB'
#!/usr/bin/env bash
echo "$*|control=${MICOLD_AUTH_TEST_CONTROL:-}" >>"$STUB_LOG.env"
case "$*" in *"auth local-link"*) echo "stub-link-token"; exit 0 ;; esac
exec sleep 300
STUB
chmod +x "$tmp/daemon-env"
idp="$(port)" w="$(port)" a="$(port)"
STUB_PORT_IDP="$idp" MICOLD_LOCAL_IDP_PORT="$idp" MICOLD_LOCAL_CONTROL_PORT="$((idp + 7))" MICOLD_LOCAL_FAKE_IDP_BIN="$tmp/fake-idp" \
  MICOLD_LOCAL_DAEMON_BIN="$tmp/daemon-env" MICOLD_LOCAL_DIR="$tmp/withidp" MICOLD_LOCAL_API_PORT="$a" MICOLD_LOCAL_WEB_PORT="$w" \
  setsid scripts/local-stack.sh >"$tmp/idp.out" 2>&1 &
s=$!
for _ in $(seq 1 100); do curl -fs "http://127.0.0.1:$w/" >/dev/null 2>&1 && break; sleep 0.1; done
conf="$tmp/withidp/orchestrator.toml"
if grep -q -- "--listen 127.0.0.1:$idp --issuer http://127.0.0.1:$idp" "$tmp/log.idp" &&
  grep -q -- "orchestrator --data-dir $tmp/withidp/orchestrator --api-addr 127.0.0.1:$a --config $conf" "$tmp/log.env" &&
  grep -q "control=127.0.0.1:$((idp + 7))" "$tmp/log.env" &&
  grep -q "redirect_uris = \[\"http://127.0.0.1:$w/sign-in\"\]" "$conf" &&
  grep -q "discovery_url = \"http://127.0.0.1:$idp/.well-known/openid-configuration\"" "$conf" &&
  grep -q "authorize_url = \"http://127.0.0.1:$idp/login/oauth/authorize\"" "$conf" &&
  [ "$(stat -c %a "$tmp/withidp/auth-secrets/github")" = 600 ]; then
  pass "an identity provider port starts the fake provider and configures GitHub and Google against it"
else fail "idp mode: $(cat "$tmp/idp.out" "$tmp/log.idp" "$tmp/log.env" "$conf" 2>&1)"; fi
kill -INT "-$s" 2>/dev/null || true
wait "$s" 2>/dev/null || true
if grep -q "auth.providers" "$tmp/data/orchestrator.toml" 2>/dev/null; then fail "the default stack configured a provider"; else pass "without an identity provider port no [auth] table is written"; fi

printf '#!/usr/bin/env bash\nexit 3\n' >"$tmp/dies"
chmod +x "$tmp/dies"
if MICOLD_LOCAL_DIR="$tmp/third" MICOLD_LOCAL_API_PORT="$(port)" MICOLD_LOCAL_WEB_PORT="$(port)" MICOLD_LOCAL_DAEMON_BIN="$tmp/dies" \
  timeout 20 scripts/local-stack.sh >"$tmp/third.out" 2>&1 && grep -Eq "the (orchestrator|daemon) \(pid [0-9]+\) exited" "$tmp/third.out"; then
  pass "an exiting process is named and ends the stack"
else fail "exit not named: $(cat "$tmp/third.out")"; fi

kill -INT "-$stack" 2>/dev/null || kill -INT "$stack"
for _ in $(seq 1 50); do kill -0 "$stack" 2>/dev/null || break; sleep 0.1; done
if kill -0 "$stack" 2>/dev/null; then fail "the stack did not stop on interrupt"; else pass "the stack stops on interrupt"; fi
if curl -fs "http://127.0.0.1:$web/" >/dev/null 2>&1; then fail "the web server outlived the stack"; else pass "the web server stopped"; fi
alive=0
while read -r pid; do if kill -0 "$pid" 2>/dev/null; then alive=1; fi; done <"$tmp/log.pids"
if [ "$alive" = 1 ]; then fail "a daemon outlived the stack"; else pass "the orchestrator and the daemon stopped"; fi

exit "$failures"
