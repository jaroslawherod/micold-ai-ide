#!/usr/bin/env bash
# scripts/local-stack/local-stack-session-probe.sh's preflight (#2190) against a stub kubectl: the probe fails
# naming Claude Code when the daemon image lacks it, fails on an unwritable HOME, and runs the real
# `claude --version` with the image's own PATH (never the fake's).
#
# #2199: then the flow against a stub kubectl and a stub /api/ws: a worktree, the REAL claude's own
# screen ("Claude Code") in a session there before the stand-in CLI is planted, a scripted session in
# the same worktree that pushes, and the assertions on the fake GitHub's record of the push (branch,
# commit, token) and on the worktree (clean, ahead 0). #2126 M9: the daemon is restarted and, being stateless,
# has lost the structured session; the project is added again. BUG-2222: a session an agent starts over the daemon's MCP
# tools, whose issue read must carry it. The probe stops there (MICOLD_PROBE_STOP_AFTER).

set -uo pipefail
ROOT="$(git -C "$(dirname "$0")" rev-parse --show-toplevel)"
PROBE="$ROOT/scripts/local-stack/local-stack-session-probe.sh"
failures=0
fail() { printf 'FAIL  %s\n' "$1"; failures=$((failures + 1)); }
pass() { printf 'ok    %s\n' "$1"; }
tmp="$(mktemp -d)"
trap 'rm -rf "$tmp"' EXIT
mkdir "$tmp/bin"
# The stub logs each exec's arguments; STUB_NO_CLAUDE / STUB_RO_HOME make that step fail.
cat >"$tmp/bin/kubectl" <<'STUB'
#!/usr/bin/env bash
echo "$*" >>"$STUB_LOG"
T=fake-good-probe-push-token
S='Logged in to github.com account probe (GH_TOKEN)'
A='Probe Author <probe-author@example.invalid>'
# #2255: what a session's `gh auth token`, `gh auth status`, `git credential fill` and `git var
# GIT_AUTHOR_IDENT` give: creds <gh> <git> <status> <author>.
creds() { printf 'gh=%s\nstatus=%s\ngit=%s\nauthor=%s\n' "$1" "$3" "$2" "$4"; }
MCP_REPLY='{"jsonrpc":"2.0","id":1,"result":{"isError":false,"structuredContent":{"branch":"fix/7_slow-start","directory":"fix-7_slow-start","session":"m1"}}}'
MCP_REQUESTS='[{"method":"POST","path":"/graphql","authorization":"Bearer '"$T"'"}]'
case "$*" in
  # #2816: the probe's lines run inside a session.
  *"session_runner.py install") cat >/dev/null; echo "${STUB_RUNNER-installed}" ;;
  # BUG-2222: the structured session's own gh and git credential.
  *"session_runner.py run directory */.claude/worktrees/issue-probe-"*) creds "$T" "$T" "$S" "$A" ;;
  # BUG-2222: the agent's MCP create_worktree from issue #7 and the session it started (s2 is the
  # agent); STUB_MCP_* replace the tool's reply, the fake GitHub's log and the session's credentials.
  *"grep -h -F 's2.json'"*) echo /data/mcp/s2.json ;;
  *"-- node -e"*) printf '%s' "${STUB_MCP_REPLY-$MCP_REPLY}" ;;
  # The fake GitHub's log before the MCP call (STUB_MCP_REQUESTS_BEFORE, none by default), then after.
  *"get --raw"*"/__requests")
    if [ -e "$STUB_LOG.requests" ]; then printf '%s\n' "${STUB_MCP_REQUESTS-$MCP_REQUESTS}"
    else : >"$STUB_LOG.requests"; printf '%s\n' "${STUB_MCP_REQUESTS_BEFORE-[]}"; fi ;;
  # #2255: the MCP-made session's credentials, then its own commit and push (STUB_MCP_COMMIT / _PUSH).
  *"session_runner.py run directory "*fix-7_slow-start*)
    creds "${STUB_MCP_GH-$T}" "${STUB_MCP_GIT-$T}" "${STUB_MCP_STATUS-$S}" "${STUB_MCP_AUTHOR-$A}"
    printf 'commit=%s\npush=%s\n' "${STUB_MCP_COMMIT-$A|$A}" "${STUB_MCP_PUSH-ok}" ;;
  *" claude --version"*) [ -z "${STUB_NO_CLAUDE:-}" ] && echo "2.1.337 (Claude Code)" || { echo 'exec: "claude": executable file not found in $PATH' >&2; exit 1; } ;;
  # #2247: the session tools of the image; STUB_NO_UPTIME / STUB_NO_JQ / STUB_NO_MISE make one fail.
  *"-- uptime") [ -z "${STUB_NO_UPTIME:-}" ] && echo " 10:00:00 up 1 day, load average: 0.00" || { echo 'exec: "uptime": executable file not found in $PATH' >&2; exit 1; } ;;
  *"-- jq --version") [ -z "${STUB_NO_JQ:-}" ] && echo "jq-1.6" || { echo 'exec: "jq": executable file not found in $PATH' >&2; exit 1; } ;;
  *"-- mise --version") [ -z "${STUB_NO_MISE:-}" ] && echo "2026.10.19 linux-x64" || { echo 'exec: "mise": executable file not found in $PATH' >&2; exit 1; } ;;
  # #2247: the preflight is copied into the daemon (tar on stdin) and run there; STUB_PREFLIGHT_MISSING
  # names a tool its output reports missing. Identity and gh lines may remain, as in the real image.
  *"tar -xC /tmp/preflight"*) cat >/dev/null ;;
  *"preflight.sh"*)
    echo "PREFLIGHT-FAILED this environment cannot run the flow, because:"
    [ -z "${STUB_PREFLIGHT_MISSING:-}" ] || echo "  - missing tool $STUB_PREFLIGHT_MISSING: needed by the autopilot scripts; install: apt-get install $STUB_PREFLIGHT_MISSING"
    echo "  - git config user.email is not set"
    echo "  - gh is not authenticated (gh auth status fails): no merge route"
    exit 1 ;;
  *'HOME is not set'*) [ -z "${STUB_RO_HOME:-}" ] || { echo "touch: Read-only file system" >&2; exit 1; } ;;
  *"get --raw"*"/__pushes") printf '%s\n' "${STUB_PUSHES:-[]}" ;;
  *"cat >/tmp/fake-bin/claude"*) echo planted >>"$STUB_LOG" ;;
  *"worktree list --porcelain"*) echo /data/octo/repo/.claude/worktrees/probe-work ;;
  *"git rev-parse HEAD"*) echo "$STUB_HEAD" ;;
  *"git status --porcelain"*) printf '%s' "${STUB_STATUS:-}" ;;
  *"git rev-list --count"*) echo "${STUB_AHEAD:-0}" ;;
  *"rm -f /tmp/fake-bin/claude"*) ;;
  # BUG-2216: the daemon's restart count, and the restart itself, which adds one.
  *"get pod"*"restartCount"*) cat "$STUB_LOG.restarts" 2>/dev/null || echo 0 ;;
  *"-c kill 1") echo $(( $(cat "$STUB_LOG.restarts" 2>/dev/null || echo 0) + 1 )) >"$STUB_LOG.restarts" ;;
  *) echo "stub kubectl: unexpected $*" >&2; exit 42 ;;
esac
STUB
chmod +x "$tmp/bin/kubectl"
# The stub /api/ws: the requests the probe makes up to the push flow; the sessions are s1 (the real
# claude), s2 (the stand-in at the root) and s3 (the scripted push in the worktree).
cat >"$tmp/api.mjs" <<'JS'
import { createServer } from "node:http";
import { createHash } from "node:crypto";
import { appendFileSync, existsSync } from "node:fs";
const [port] = process.argv.slice(2);
const HEAD = process.env.STUB_HEAD;
const text = [process.env.STUB_REAL_TEXT, "fake-claude: ready in /data/octo/repo\r\nfake-claude: readme: # hello from the fake GitHub\r\n",
  process.env.STUB_PUSH_TEXT ?? `fake-claude: pushed ${HEAD}\r\n`];
const frame = (s) => { const b = Buffer.from(s); const h = b.length < 126 ? Buffer.from([0x81, b.length]) : Buffer.from([0x81, 126, b.length >> 8, b.length & 255]); return Buffer.concat([h, b]); };
// #1733: POST /auth/local redeems the link the probe minted (MICOLD_LOCAL_LINK_CMD prints "stub-link").
const srv = createServer((req, res) => {
  let body = "";
  req.on("data", (c) => { body += c; });
  req.on("end", () => {
    const good = req.method === "POST" && req.url === "/auth/local" && !process.env.STUB_LINK_REFUSED && JSON.parse(body || "{}").token === "stub-link";
    res.writeHead(good ? 200 : 401, { "content-type": "application/json" });
    res.end(good ? JSON.stringify({ access_token: "stub-access" }) : "{}");
  });
});
let sessions = 0;
srv.on("upgrade", (req, sock) => {
  const key = createHash("sha1").update(req.headers["sec-websocket-key"] + "258EAFA5-E914-47DA-95CA-C5AB0DC85B11").digest("base64");
  sock.write(`HTTP/1.1 101 Switching Protocols\r\nUpgrade: websocket\r\nConnection: Upgrade\r\nSec-WebSocket-Accept: ${key}\r\n\r\n`);
  let buf = Buffer.alloc(0);
  sock.on("data", (d) => {
    buf = Buffer.concat([buf, d]);
    for (;;) {
      if (buf.length < 2) return;
      let len = buf[1] & 0x7f, at = 2;
      if (len === 126) { if (buf.length < 4) return; len = buf.readUInt16BE(2); at = 4; }
      if (buf.length < at + 4 + len) return;
      const mask = buf.subarray(at, at + 4), op = buf[0] & 0x0f;
      const body = Buffer.from(buf.subarray(at + 4, at + 4 + len).map((x, i) => x ^ mask[i % 4])).toString();
      buf = buf.subarray(at + 4 + len);
      if (op !== 1) continue;
      const r = JSON.parse(body);
      // Like the orchestrator: the first frame is the sign-in; anything else closes the socket.
      if (!authed) {
        if (r.type !== "auth" || r.token !== "stub-access") return sock.destroy();
        authed = true;
        send({ type: "auth_ok", user: { id: "u1", name: "owner", role: "owner" } });
      } else if (r.type === "auth") send({ type: "auth_ok", user: { id: "u1", name: "owner", role: "owner" } });
      else answer(r);
    }
  });
  sock.on("error", () => {});
  let authed = false;
  const send = (o) => sock.write(frame(JSON.stringify(o)));
  function answer(r) {
    const reply = (o) => send({ id: r.id, ...o });
    if ((r.type === "list_providers" || r.type === "add_project") && process.env.STUB_LOG) appendFileSync(`${process.env.STUB_LOG}.daemons`, `${r.type} ${r.daemon}\n`);
    switch (r.type) {
      // #2317: two online daemons, local-other listed first; the probe works on local-prov (the daemon's).
      case "list_daemons": return reply({ type: "daemons", rows: [{ id: "local-other", name: "local-other", status: "online" }, { id: "local-prov", name: "local-prov", status: "online" }] });
      case "list_providers": return reply({ type: "providers", rows: ["claude_code"] });
      case "add_github_token": return reply({ type: "github_token_list", tokens: [] });
      case "update_project": return reply({ type: "project_registry", projects: [] });
      case "add_project": return reply({ type: "project_added", project: "p1" });
      case "subscribe": return reply({ type: "snapshot", snapshot: { projects: [{ id: "p1" }], locations: [{ id: "p1#", project_id: "p1", is_default: true }] } });
      case "create_worktree": return reply({ type: "worktree_created", location: "p1#probe-work" });
      // #2205: the structured session and the Codex one have ids of their own, so the terminal
      // sessions keep their numbers.
      case "create_session":
        if (r.structured) return reply({ type: "session_created", session: "st1" });
        if (r.kind?.provider === "codex") return reply({ type: "session_created", session: "cx1" });
        return reply({ type: "session_created", session: `s${++sessions}` });
      case "open_transcript": {
        // #2309: the daemon restores the structured session from its record after a restart
        // (STUB_LOST_SESSION=1: a daemon that lost it).
        if (r.session === "st1" && process.env.STUB_LOST_SESSION && process.env.STUB_LOG && existsSync(`${process.env.STUB_LOG}.restarts`))
          return reply({ type: "error", code: "not_found", message: "no session st1" });
        const entry = { seq: 2, role: "assistant", kind: "text", text: "Not logged in · Please run /login", truncated: false };
        return reply({ type: "transcript_opened", session: r.session, entries: [process.env.STUB_NO_SIGN_IN ? entry : { ...entry, sign_in_needed: true }] });
      }
      case "list_sessions": {
        const codex = { id: "cx1", state: "error", ...(process.env.STUB_NO_START_FAILURE ? {} : { start_failure: "Codex isn't in the image." }) };
        return reply({ type: "sessions", rows: [{ id: "st1", state: "waiting" }, codex] });
      }
      case "open_terminal": {
        reply({ type: "terminal_opened" });
        const data = Buffer.from(text[Number(r.session.slice(1)) - 1]).toString("base64");
        return send({ type: "terminal_output", session: r.session, data });
      }
      // BUG-2216: the prompt after the daemon restart; a resumed session answers again.
      case "send_prompt":
        if (process.env.STUB_PROMPT_REFUSED) return reply({ type: "error", code: "refused", reason: "refused", message: "The session is not running: start it to send a message" });
        reply({ type: "ok" });
        return send({ type: "transcript_entries", session: r.session, entries: [{ seq: 4, role: "assistant", kind: "text", text: "Not logged in · Please run /login", truncated: false, sign_in_needed: true }] });
      case "end_session": return reply({ type: "ok" });
      default: return reply({ type: "error", code: "stub", message: `the stub does not know ${r.type}` });
    }
  }
});
srv.listen(Number(port), "127.0.0.1");
JS
port() { node -e 'const s=require("net").createServer().listen(0,"127.0.0.1",()=>{console.log(s.address().port);s.close()})'; }
GOOD_HEAD=0123456789abcdef0123456789abcdef01234567
GOOD_PUSH="[{\"repo\":\"octo/repo\",\"ref\":\"refs/heads/probe-pushed\",\"commit\":\"$GOOD_HEAD\",\"token\":\"fake-good-probe-push-token\"},{\"repo\":\"octo/repo\",\"ref\":\"refs/heads/probe-mcp-pushed\",\"commit\":\"$GOOD_HEAD\",\"token\":\"fake-good-probe-push-token\"}]"
REAL=$'\e[1mWelcome to Claude\e[1C Code v2.1.337\e[0m\r\nLet\'s get started.\r\n'
export MICOLD_LOCAL_LINK_CMD='echo stub-link' MICOLD_PROBE_POD=micold-probe1 MICOLD_PROBE_DAEMON=local-prov
pids=()
trap 'kill "${pids[@]}" 2>/dev/null; rm -rf "$tmp"' EXIT
# flow <name> <expected stderr text, or "ok"> VAR=value...: one probe run against a fresh stub API.
flow() {
  local name="$1" want="$2" p; shift 2
  p="$(port)"
  local scenario=(STUB_HEAD="$GOOD_HEAD" STUB_PUSHES="$GOOD_PUSH" STUB_REAL_TEXT="$REAL" "$@")
  rm -f "$tmp/log.restarts"
  env STUB_LOG="$tmp/log" "${scenario[@]}" node "$tmp/api.mjs" "$p" >/dev/null 2>&1 & pids+=($!); sleep 0.5
  : >"$tmp/log"; rm -f "$tmp/log.requests" "$tmp/log.daemons"
  if env PATH="$tmp/bin:$PATH" STUB_LOG="$tmp/log" "${scenario[@]}" \
      MICOLD_LOCAL_API_PORT="$p" MICOLD_PROBE_TIMEOUT=3 MICOLD_PROBE_STOP_AFTER=push "$PROBE" >"$tmp/o" 2>&1; then
    [ "$want" = ok ] && pass "$name" || fail "$name: passed, wanted: $want"
  elif [ "$want" != ok ] && grep -qF -- "$want" "$tmp/o"; then pass "$name"
  else fail "$name: $(tail -n 3 "$tmp/o")"; fi
}
run() { rm -f "$tmp/log.requests"; env PATH="$tmp/bin:$PATH" STUB_LOG="$tmp/log" "$@" "$PROBE" >"$tmp/o" 2>&1; }

: >"$tmp/log"
if run STUB_NO_CLAUDE=1; then fail "passed without Claude Code"
elif grep -q "Claude Code (claude) is not installed in the daemon image" "$tmp/o"; then pass "names the missing Claude Code"; else fail "no claude: $(cat "$tmp/o")"; fi

if run STUB_RO_HOME=1; then fail "passed with a read-only HOME"
elif grep -q "HOME is not writable in local-prov" "$tmp/o"; then pass "names the unwritable HOME"; else fail "ro home: $(cat "$tmp/o")"; fi

# #2247: the preflight runs in the daemon, and a `missing tool` line in its output fails the probe naming it;
# other lines (identity, gh auth) may remain.
: >"$tmp/log"
if run STUB_PREFLIGHT_MISSING=jq; then fail "passed with a missing-tool line from the preflight in the daemon"
elif grep -q "preflight.sh in local-prov reports a missing tool: .*missing tool jq" "$tmp/o"; then pass "a missing-tool line from the preflight fails the probe (#2247)"
else fail "preflight missing tool: $(cat "$tmp/o")"; fi

# #2247: the session tools of the autopilot are in the daemon's image: uptime, jq and mise each run, and a
# missing one fails the probe naming it.
for pair in uptime:UPTIME jq:JQ mise:MISE; do
  tool="${pair%%:*}"; var="STUB_NO_${pair##*:}"
  : >"$tmp/log"
  if run "$var=1"; then fail "passed without $tool"
  elif grep -q "$tool is not usable in the daemon image of local-prov" "$tmp/o"; then pass "names the missing $tool (#2247)"; else fail "no $tool: $(cat "$tmp/o")"; fi
done

: >"$tmp/log"
flow "a worktree, the real claude's screen, then a commit and a push the fake GitHub received" ok
# #2317 FR-005: with local-other listed first, the probe asks for providers and adds the project on local-prov,
# the daemon of the pod it execs into.
if grep -q "^list_providers local-prov$" "$tmp/log.daemons" && grep -q "^add_project local-prov$" "$tmp/log.daemons" && ! grep -qv " local-prov$" "$tmp/log.daemons"; then
  pass "works on local-prov when local-other is listed first"; else fail "daemon picked: $(cat "$tmp/log.daemons" 2>&1)"; fi
if grep -q "env PATH=/usr/local/sbin:/usr/local/bin:/usr/sbin:/usr/bin:/sbin:/bin claude --version" "$tmp/log" && ! grep "claude --version" "$tmp/log" | grep -q fake-bin; then
  pass "runs the real claude on the image's PATH"; else fail "version check: $(cat "$tmp/log")"; fi
if grep -q -- "-- uptime$" "$tmp/log" && grep -q -- "-- jq --version$" "$tmp/log" && grep -q -- "-- mise --version$" "$tmp/log"; then
  pass "runs uptime, jq --version and mise --version in the daemon (#2247)"; else fail "session tools: $(cat "$tmp/log")"; fi
if grep -q -- "tar -xC /tmp/preflight" "$tmp/log" && grep -q -- "-- bash .*/scripts/autopilot/preflight.sh$" "$tmp/log"; then
  pass "copies the preflight into the daemon and runs it there, identity and gh lines tolerated (#2247)"; else fail "preflight run: $(cat "$tmp/log")"; fi
rm_at="$(grep -n 'rm -f /tmp/fake-bin/claude' "$tmp/log" | head -n 1 | cut -d: -f1)"; plant_at="$(grep -n '^planted$' "$tmp/log" | head -n 1 | cut -d: -f1)"
if [ -n "$rm_at" ] && [ -n "$plant_at" ] && [ "$rm_at" -lt "$plant_at" ]; then
  pass "clears a leftover stand-in first and plants the stand-in only after the real claude's session"
else fail "order: $(cat "$tmp/log")"; fi
grep -q "worktree .* created on probe-work" "$tmp/o" && grep -q 'the real claude drew its own screen ("Claude Code")' "$tmp/o" \
  && pass "reports the worktree and the real claude's screen" || fail "report: $(cat "$tmp/o")"

flow "fails naming the refused sign-in when the link is not redeemed (#1733)" "sign-in refused: POST http://127.0.0.1:" STUB_LINK_REFUSED=1
flow "fails when a signed-out answer lacks sign_in_needed (#2205)" "the signed-out answer lacks sign_in_needed" STUB_NO_SIGN_IN=1
flow "fails when a failed start carries no reason (#2205)" "a failed start carries no reason naming Codex" STUB_NO_START_FAILURE=1
flow "fails when a daemon lost the session after its restart (#2309)" "the session to come back after the restart did not happen" STUB_LOST_SESSION=1
flow "fails when an agent's MCP create_worktree fails (BUG-2222)" "the MCP create_worktree failed" STUB_MCP_REPLY='{"jsonrpc":"2.0","id":1,"result":{"isError":true,"structuredContent":{"error":{"message":"Couldn'"'"'t read issues: you'"'"'re not signed in to GitHub"}}}}'
flow "fails when the worktree is not named from issue #7 (BUG-2222)" "the worktree from issue #7 is on" STUB_MCP_REPLY='{"jsonrpc":"2.0","id":1,"result":{"isError":false,"structuredContent":{"branch":"fix/7","directory":"fix-7"}}}'
flow "fails when the issue was not read with the project's token (BUG-2222)" "the issue was not read from GitHub with the project's token" STUB_MCP_REQUESTS='[{"method":"POST","path":"/graphql","authorization":""}]'
flow "fails when only a read before the MCP call carried the token (BUG-2222)" "the issue was not read from GitHub with the project's token" STUB_MCP_REQUESTS_BEFORE='[{"method":"POST","path":"/graphql","authorization":"Bearer fake-good-probe-push-token"}]' STUB_MCP_REQUESTS='[{"method":"POST","path":"/graphql","authorization":"Bearer fake-good-probe-push-token"}]'
flow "fails when an agent-made session's gh is not authenticated (BUG-2222)" "in a session an agent started over MCP, the session's gh is not authenticated" STUB_MCP_GH="no oauth token found for github.com"
flow "fails when an agent-made session's git gets no credential (BUG-2222)" "in a session an agent started over MCP, the session's git credential is not the project's token" STUB_MCP_GIT=
# #2255: gh auth status, the git author, and the commit and push an MCP-made session makes itself.
flow "fails when an agent-made session's gh auth status fails (#2255)" "in a session an agent started over MCP, \`gh auth status\` does not use the project's token (GH_TOKEN) in the session: You are not logged in" STUB_MCP_STATUS="You are not logged in"
flow "fails when an agent-made session has no git author (#2255)" "in a session an agent started over MCP, the session's git author is not the project's" STUB_MCP_AUTHOR="fatal: no email was given and auto-detection is disabled"
flow "fails when an agent-made session's git commit fails (#2255)" "in a session an agent started over MCP, git commit did not give the project's author" STUB_MCP_COMMIT="failed: Author identity unknown"
flow "fails when an agent-made session's git push fails (#2255)" "in a session an agent started over MCP, git push failed" STUB_MCP_PUSH="failed: could not read Username"
flow "fails when the fake GitHub received no push from the agent-made session (#2255)" "the fake GitHub received no push of probe-mcp-pushed" STUB_PUSHES="${GOOD_PUSH%,\{*}]"
flow "fails when the agent-made session's push carried another token (#2255)" "the MCP-started session's push reached the fake GitHub as" STUB_PUSHES="${GOOD_PUSH%fake-good-probe-push-token\"\}]}fake-good-other\"}]"
grep -q "pod/micold-probe1 -c daemon -- sh -eu -c kill 1" "$tmp/log" && pass "restarts the daemon and finds the session restored (#2309)" || fail "restart: $(cat "$tmp/log")"
flow "fails when the real claude does not start" "the session did not start claude" STUB_REAL_TEXT=$'bash: claude: command not found\r\n'
flow "fails when the real claude never draws its own screen" "Claude Code's own screen in the terminal did not happen" STUB_REAL_TEXT=$'loading\r\n'
flow "fails when the session's push fails" "the push from the session failed" STUB_PUSH_TEXT=$'fake-claude: push failed\r\n'
flow "fails when the fake GitHub received no push" "the fake GitHub received no push of probe-pushed" STUB_PUSHES="[${GOOD_PUSH#*\},}"
flow "fails when the push carried another token" "the push carried a token other than the project's" STUB_PUSHES="${GOOD_PUSH/fake-good-probe-push-token/fake-good-other}"
flow "fails when the fake GitHub has another commit" "the fake GitHub received" STUB_PUSHES="${GOOD_PUSH/0123456789abcdef/ffffffffffffffff}"
flow "fails when the worktree is dirty after the push" "the worktree is not clean after the push" STUB_STATUS=$' M README.md\n'
flow "fails when the worktree is ahead of the push" "the worktree is 1 commits ahead" STUB_AHEAD=1

# #2206: the stand-in `claude` the probe installs records every launch's arguments one per line, and
# a structured launch (stream-json) execs the REAL claude of the image's PATH with the same arguments;
# a terminal launch does not. The stand-in is the probe's own heredoc, run here against a fake real one.
standin="$tmp/standin"
awk '/<<"CLI"$/{on=1;next} /^CLI$/{on=0} on' "$PROBE" >"$standin"
mkdir -p "$tmp/real" "$tmp/work"
printf '#!/bin/sh\necho "real-claude: $*"\n' >"$tmp/real/claude"
chmod +x "$tmp/standin" "$tmp/real/claude"
# The stand-in looks the real one up on the image's own PATH (/usr/local/bin ...), which this host
# does not have: point that lookup at the fake real one.
sed -i "s#/usr/local/sbin:/usr/local/bin:/usr/sbin:/usr/bin:/sbin:/bin#$tmp/real#" "$standin"
rm -f /tmp/fake-claude-argv.*
out="$(cd "$tmp/work" && echo "# hello" >README.md && timeout 5 "$standin" -p --output-format stream-json --permission-mode auto 2>&1)"
rec="$(cat /tmp/fake-claude-argv.* 2>/dev/null | tr '\n' ' ')"
if [ "$out" = "real-claude: -p --output-format stream-json --permission-mode auto" ] && [ "$rec" = "-p --output-format stream-json --permission-mode auto " ]; then
  pass "a structured launch is recorded and exec'd into the real claude"; else fail "structured: out=[$out] rec=[$rec]"; fi
rm -f /tmp/fake-claude-argv.*
out="$(cd "$tmp/work" && timeout 2 "$standin" --session-id abc 2>&1 || true)"
rec="$(cat /tmp/fake-claude-argv.* 2>/dev/null | tr '\n' ' ')"
if [ "$rec" = "--session-id abc " ] && printf '%s' "$out" | grep -q "fake-claude: ready in" && ! printf '%s' "$out" | grep -q real-claude; then
  pass "a terminal launch is recorded and stays the stand-in"; else fail "terminal: out=[$out] rec=[$rec]"; fi
rm -f /tmp/fake-claude-argv.*
# Every setting the probe changes is one `update_settings` still takes: an unknown field is ignored,
# and only the kind run (L06) would tell (#2999 removed `notifications`, main went red).
MESSAGES="$ROOT/crates/micold-core/src/platform/client_api/messages.rs"
known="$(sed -n '/^pub struct SettingsChange {/,/^}/s/^ *pub \([a-z_]*\):.*/\1/p' "$MESSAGES")"
used="$(sed -n 's/.*type: "update_settings", daemon, \([a-z_]*\):.*/\1/p' "$PROBE" | sort -u)"
unknown="$(comm -23 <(printf '%s\n' "$used") <(printf '%s\n' "$known" | sort))"
if [ -n "$used" ] && [ -z "$unknown" ]; then pass "the probe changes only settings that exist"; else
  fail "update_settings fields that do not exist: ${unknown:-none found in the probe}"; fi
exit "$failures"
