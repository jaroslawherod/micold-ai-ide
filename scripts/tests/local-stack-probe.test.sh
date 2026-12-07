#!/usr/bin/env bash
# scripts/local-stack-probe.sh (#1732 M5, SC-008, US5.1) against stub servers: a tiny WebSocket
# server answering list_sessions, and a static web root. The probe passes when the seeded session
# is listed and the web root answers 200, fails naming what is missing, and gives up at its timeout.
# #1733: the probe signs in first: it mints a link (MICOLD_LOCAL_LINK_CMD), redeems it at POST
# /auth/local and sends the auth frame before list_sessions; the stub closes a socket that does not.

set -uo pipefail
ROOT="$(git -C "$(dirname "$0")" rev-parse --show-toplevel)"
PROBE="$ROOT/scripts/local-stack-probe.sh"
command -v node >/dev/null || { echo "skip  node is not installed"; exit 0; }
failures=0
fail() { printf 'FAIL  %s\n' "$1"; failures=$((failures + 1)); }
pass() { printf 'ok    %s\n' "$1"; }
tmp="$(mktemp -d)"
pids=()
trap 'kill "${pids[@]}" 2>/dev/null; rm -rf "$tmp"' EXIT

# stub <port> <rows json> <web status>: one HTTP server, /api/ws upgrades, / answers the status.
cat >"$tmp/stub.mjs" <<'JS'
import { createServer } from "node:http";
import { createHash } from "node:crypto";
const [port, rows, status] = process.argv.slice(2);
const frame = (s) => { const b = Buffer.from(s); const h = b.length < 126 ? Buffer.from([0x81, b.length]) : Buffer.from([0x81, 126, b.length >> 8, b.length & 255]); return Buffer.concat([h, b]); };
const srv = createServer((req, res) => {
  if (req.url === "/auth/local") {
    let body = "";
    req.on("data", (c) => { body += c; });
    req.on("end", () => {
      const good = req.method === "POST" && JSON.parse(body || "{}").token === "stub-link";
      res.writeHead(good ? 200 : 401, { "content-type": "application/json" });
      res.end(good ? JSON.stringify({ access_token: "stub-access" }) : "{}");
    });
    return;
  }
  res.writeHead(Number(status)); res.end("<html>web</html>");
});
srv.on("upgrade", (req, sock) => {
  let authed = false;
  const key = createHash("sha1").update(req.headers["sec-websocket-key"] + "258EAFA5-E914-47DA-95CA-C5AB0DC85B11").digest("base64");
  sock.write(`HTTP/1.1 101 Switching Protocols\r\nUpgrade: websocket\r\nConnection: Upgrade\r\nSec-WebSocket-Accept: ${key}\r\n\r\n`);
  let buf = Buffer.alloc(0);
  // The probe sends the auth frame and list_sessions back to back: read every frame in a chunk.
  sock.on("data", (d) => {
    buf = Buffer.concat([buf, d]);
    while (buf.length >= 6) {
      const len = buf[1] & 0x7f, mask = buf.subarray(2, 6);
      if (buf.length < 6 + len) return;
      const body = Buffer.from(buf.subarray(6, 6 + len).map((x, i) => x ^ mask[i % 4])).toString();
      const op = buf[0] & 0x0f;
      buf = buf.subarray(6 + len);
      if (op === 1) answer(JSON.parse(body));
    }
  });
  function answer(req) {
    if (!authed) { if (req.type === "auth" && req.token === "stub-access") { authed = true; sock.write(frame(JSON.stringify({ type: "auth_ok" }))); } else sock.destroy(); return; }
    // Like the orchestrator: a request without a numeric id is refused, not answered.
    if (typeof req.id !== "number") sock.write(frame(JSON.stringify({ type: "error", code: "bad_request", message: "missing field `id`" })));
    else if (req.type === "list_sessions") sock.write(frame(JSON.stringify({ id: req.id, type: "sessions", rows: JSON.parse(rows) })));
  }
  sock.on("error", () => {});
});
srv.listen(Number(port), "127.0.0.1");
JS
export MICOLD_LOCAL_LINK_CMD="echo stub-link"
port() { node -e 'const s=require("net").createServer().listen(0,"127.0.0.1",()=>{console.log(s.address().port);s.close()})'; }
# start <var> <rows> <status>: sets <var> to the stub's port.
start() { local p; p="$(port)"; node "$tmp/stub.mjs" "$p" "$2" "$3" >/dev/null 2>&1 & pids+=($!); sleep 0.5; printf -v "$1" %s "$p"; }
seeded='[{"id":"6f1c2a54-0000-4000-8000-000000000001","title":"Fix the login bug"}]'

start good "$seeded" 200
if MICOLD_LOCAL_API_PORT="$good" MICOLD_LOCAL_WEB_PORT="$good" MICOLD_PROBE_TIMEOUT=10 "$PROBE" >"$tmp/o" 2>&1; then pass "passes when both answer"; else fail "good: $(cat "$tmp/o")"; fi

start empty '[]' 200
if MICOLD_LOCAL_API_PORT="$empty" MICOLD_LOCAL_WEB_PORT="$empty" MICOLD_PROBE_TIMEOUT=3 "$PROBE" >"$tmp/o" 2>&1; then fail "passed with no session"
elif grep -q "seeded session 6f1c2a54-0000-4000-8000-000000000001 not listed" "$tmp/o"; then pass "names the missing session"; else fail "empty: $(cat "$tmp/o")"; fi

start bad "$seeded" 503
if MICOLD_LOCAL_API_PORT="$bad" MICOLD_LOCAL_WEB_PORT="$bad" MICOLD_PROBE_TIMEOUT=3 "$PROBE" >"$tmp/o" 2>&1; then fail "passed with a 503 web root"
elif grep -q "web root http://127.0.0.1:$bad/ did not answer 200" "$tmp/o"; then pass "names a failing web root"; else fail "503: $(cat "$tmp/o")"; fi

# A link that cannot be made fails the probe naming why (nothing is sent without a token).
if MICOLD_LOCAL_LINK_CMD="echo no cluster >&2; exit 1" MICOLD_LOCAL_API_PORT="$good" MICOLD_LOCAL_WEB_PORT="$good" MICOLD_PROBE_TIMEOUT=3 "$PROBE" >"$tmp/o" 2>&1; then fail "passed without a link"
elif grep -q "cannot make a local access link: no cluster" "$tmp/o"; then pass "names a link that cannot be made"; else fail "no link: $(cat "$tmp/o")"; fi
# A link the API refuses fails naming the refusal.
if MICOLD_LOCAL_LINK_CMD="echo other-link" MICOLD_LOCAL_API_PORT="$good" MICOLD_LOCAL_WEB_PORT="$good" MICOLD_PROBE_TIMEOUT=3 "$PROBE" >"$tmp/o" 2>&1; then fail "passed with a refused link"
elif grep -q "sign-in refused: POST http://127.0.0.1:$good/auth/local answered 401" "$tmp/o"; then pass "names a refused sign-in"; else fail "refused: $(cat "$tmp/o")"; fi

dead="$(port)"
start_s=$SECONDS
MICOLD_LOCAL_API_PORT="$dead" MICOLD_LOCAL_WEB_PORT="$dead" MICOLD_PROBE_TIMEOUT=3 "$PROBE" >"$tmp/o" 2>&1
rc=$?
[ "$rc" -ne 0 ] && [ $((SECONDS - start_s)) -le 8 ] && pass "gives up at its timeout" || fail "timeout: rc $rc after $((SECONDS - start_s)) s"
exit "$failures"
