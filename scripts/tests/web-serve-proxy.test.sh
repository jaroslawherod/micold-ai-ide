#!/usr/bin/env bash
# apps/client/e2e/serve.mjs in front of the orchestrator (#3530): with MICOLD_WEB_API_UPSTREAM it forwards the
# orchestrator's /auth/* routes and the /api/ws upgrade with the page's Origin unchanged, and refuses an upgrade without
# one; without it nothing is forwarded. A fake upstream stands for the orchestrator. Needs `node`.

set -uo pipefail
ROOT="$(git -C "$(dirname "$0")" rev-parse --show-toplevel)"
if ! command -v node >/dev/null 2>&1; then
  [ "${CI:-}" = true ] && { echo "web-serve-proxy.test: FAIL: node is not on PATH and CI=true"; exit 1; }
  echo "web-serve-proxy.test: SKIP: node is not on PATH"; exit 0
fi
tmp="$(mktemp -d)"
trap 'rm -rf "$tmp"' EXIT
mkdir "$tmp/web"
echo page >"$tmp/web/index.html"

timeout 60 node - "$ROOT/apps/client/e2e/serve.mjs" "$tmp/web" <<'JS'
const { spawn } = require("node:child_process");
const http = require("node:http");
const net = require("node:net");
const [serve, dir] = process.argv.slice(2);

let failures = 0;
const check = (label, ok, got) => {
  if (ok) return console.log(`ok    ${label}`);
  failures++;
  console.log(`FAIL  ${label}: ${JSON.stringify(got)}`);
};
const listen = (server) => new Promise((r) => server.listen(0, "127.0.0.1", () => r(server.address().port)));
const freePort = async () => {
  const s = net.createServer();
  const port = await listen(s);
  await new Promise((r) => s.close(r));
  return port;
};

const seen = [];
const upstream = http.createServer((req, res) => {
  let body = "";
  req.on("data", (d) => (body += d));
  req.on("end", () => {
    seen.push({ method: req.method, url: req.url, headers: req.headers, body });
    res.writeHead(201, { "set-cookie": "micold_refresh=x; HttpOnly", "content-type": "application/json" });
    res.end('{"from":"upstream"}');
  });
});
upstream.on("upgrade", (req, socket) => {
  seen.push({ method: req.method, url: req.url, headers: req.headers });
  socket.write("HTTP/1.1 101 Switching Protocols\r\nUpgrade: websocket\r\nConnection: Upgrade\r\n\r\n");
  socket.on("data", (d) => socket.write(`echo:${d}`));
  socket.on("end", () => socket.end());
  socket.on("error", () => {});
});

const children = [];
async function start(env) {
  const port = await freePort();
  const child = spawn(process.execPath, [serve, dir, String(port)], { env: { ...process.env, ...env }, stdio: "inherit" });
  children.push(child);
  for (let i = 0; i < 100; i++) {
    try { await fetch(`http://127.0.0.1:${port}/`); return port; } catch { await new Promise((r) => setTimeout(r, 50)); }
  }
  throw new Error("serve.mjs did not start");
}

// What an upgrade of `path` comes back with, after sending "ping" through it when it was accepted.
const upgrade = (port, path, origin) =>
  new Promise((resolve) => {
    const socket = net.connect(port, "127.0.0.1");
    let got = "";
    let sent = false;
    const done = () => { clearTimeout(timer); socket.destroy(); resolve(got); };
    const timer = setTimeout(done, 2000);
    socket.on("data", (d) => {
      got += d;
      if (!sent && got.includes("101 ")) { sent = true; socket.write("ping"); }
      if (got.includes("echo:ping")) done();
    });
    socket.on("end", done);
    socket.on("error", done);
    socket.write(`GET ${path} HTTP/1.1\r\nHost: x\r\nUpgrade: websocket\r\nConnection: Upgrade\r\n${origin ? `Origin: ${origin}\r\n` : ""}\r\n`);
  });

(async () => {
  const origin = "https://myhost.example.net";
  const up = await listen(upstream);
  const port = await start({ MICOLD_WEB_API_UPSTREAM: `127.0.0.1:${up}` });
  const base = `http://127.0.0.1:${port}`;

  const reply = await fetch(`${base}/auth/local`, { method: "POST", headers: { origin, "content-type": "application/json" }, body: '{"token":"t"}' });
  const text = await reply.text();
  check("an auth call is forwarded with its body and the page's Origin", seen[0]?.url === "/auth/local" && seen[0].body === '{"token":"t"}' && seen[0].headers.origin === origin, seen);
  check("the reply and its cookie come back", reply.status === 201 && text.includes("upstream") && reply.headers.get("set-cookie")?.startsWith("micold_refresh="), [reply.status, text]);

  seen.length = 0;
  await fetch(`${base}/auth/refresh`, { method: "POST", headers: { origin, cookie: "micold_refresh=x" } });
  check("an empty POST is forwarded with its cookie", seen[0]?.url === "/auth/refresh" && seen[0].headers.cookie === "micold_refresh=x", seen);

  seen.length = 0;
  await fetch(`${base}/auth/callback?state=s&code=c`);
  check("the query is kept", seen[0]?.url === "/auth/callback?state=s&code=c", seen);

  seen.length = 0;
  for (const path of ["/sign-in", "/auth/other", "/auth", "/api/ws", "/api/other"]) await fetch(`${base}${path}`);
  check("only the orchestrator's routes are forwarded; the rest is the web client", seen.length === 0, seen);

  seen.length = 0;
  const ok = await upgrade(port, "/api/ws", origin);
  check("the socket is forwarded both ways with the page's Origin", ok.includes("101 ") && ok.includes("echo:ping") && seen[0]?.headers.origin === origin, [ok, seen]);

  seen.length = 0;
  const bare = await upgrade(port, "/api/ws");
  check("an upgrade without an Origin is refused and never reaches the orchestrator", bare.startsWith("HTTP/1.1 403") && seen.length === 0, [bare, seen]);
  const other = await upgrade(port, "/other", origin);
  check("an upgrade of another path is not forwarded", !other.includes("101 ") && seen.length === 0, [other, seen]);

  upstream.closeAllConnections();
  await new Promise((r) => upstream.close(r));
  const gone = await fetch(`${base}/auth/providers`);
  check("an orchestrator that is not there is a 502", gone.status === 502, gone.status);
  const dead = await upgrade(port, "/api/ws", origin);
  check("and closes the socket, the server living on", !dead.includes("101 ") && (await fetch(`${base}/`)).status === 200, dead);

  const plain = await start({ MICOLD_WEB_API_UPSTREAM: "" });
  const page = await (await fetch(`http://127.0.0.1:${plain}/auth/providers`)).text();
  const none = await upgrade(plain, "/api/ws", origin);
  check("without the setting nothing is forwarded", page.trim() === "page" && !none.includes("101 "), [page, none]);
})()
  .catch((e) => { failures++; console.log(`FAIL  ${e.stack}`); })
  .finally(() => { children.forEach((c) => c.kill()); upstream.close(() => {}); process.exit(failures); });
JS
