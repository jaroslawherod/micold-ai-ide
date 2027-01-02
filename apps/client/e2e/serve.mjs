#!/usr/bin/env node
// Static server for the mock web export (#1735, T055): serves `dist-mock/`, resolving a route
// `/x` to `x.html` (expo-router's static output) and an unknown one to `index.html`, so a reload
// on any route works as it would behind the real host. Usage: node e2e/serve.mjs <dir> <port>.
// SERVE_HOST sets the listen address (127.0.0.1); packaging/web/Dockerfile sets 0.0.0.0 for the pod.
// MICOLD_WEB_API_UPSTREAM (`host:port` of the orchestrator's API, #3530) makes this server forward the
// orchestrator's `/auth/*` routes and the `/api/ws` upgrade to it, so that the page and the API are one
// origin. Headers, `Origin` included, go as they came: the orchestrator decides which origins it allows.
import { createServer, request } from "node:http";
import { connect } from "node:net";
import { statSync } from "node:fs";
import { readFile, stat } from "node:fs/promises";
import { extname, join, normalize } from "node:path";

const [dir = "dist-mock", port = "8081"] = process.argv.slice(2);
const TYPES = { ".html": "text/html", ".js": "text/javascript", ".css": "text/css", ".json": "application/json", ".ttf": "font/ttf", ".png": "image/png", ".ico": "image/x-icon" };

if (!statSync(join(dir, "index.html"), { throwIfNoEntry: false })?.isFile()) {
  console.error(`serve.mjs: no ${join(dir, "index.html")}; run \`pnpm web:export:mock\` first`);
  process.exit(2);
}

const upstream = process.env.MICOLD_WEB_API_UPSTREAM ? new URL(`http://${process.env.MICOLD_WEB_API_UPSTREAM}`) : null;
// The orchestrator's ROUTES (crates/micold-orchestrator/src/access/auth_http.rs); `/sign-in` is the client's page.
const API_ROUTES = new Set(["providers", "refresh", "logout", "local", "start", "callback", "token", "link/start"].map((r) => `/auth/${r}`));

function forward(req, res, url) {
  const headers = { ...req.headers };
  // A POST with neither would go on chunked, which the orchestrator does not read.
  if (req.method === "POST" && !headers["content-length"] && !headers["transfer-encoding"]) headers["content-length"] = "0";
  const call = request({ host: upstream.hostname, port: upstream.port, method: req.method, path: url.pathname + url.search, headers, agent: false }, (reply) => {
    res.writeHead(reply.statusCode, reply.headers);
    reply.pipe(res);
  });
  call.on("error", () => {
    if (res.headersSent) return res.destroy();
    res.writeHead(502, { "content-type": "text/plain" });
    res.end("the orchestrator is not there");
  });
  req.pipe(call);
}

function upgrade(req, socket, head) {
  socket.on("error", () => socket.destroy());
  // Split, not parsed: a URL that does not parse would throw here, outside any handler, and stop the server.
  if (req.url.split("?")[0] !== "/api/ws") return socket.destroy();
  // The orchestrator lets a loopback peer without an `Origin` in, and every forwarded call looks like one to it.
  // A browser always names the page's origin on a socket, so one without it is not the web client.
  if (!req.headers.origin) return socket.end("HTTP/1.1 403 Forbidden\r\nContent-Length: 0\r\nConnection: close\r\n\r\n");
  const api = connect(Number(upstream.port), upstream.hostname, () => {
    const lines = [`GET ${req.url} HTTP/1.1`];
    for (let i = 0; i < req.rawHeaders.length; i += 2) lines.push(`${req.rawHeaders[i]}: ${req.rawHeaders[i + 1]}`);
    api.write(`${lines.join("\r\n")}\r\n\r\n`, "latin1");
    api.write(head);
    socket.pipe(api).pipe(socket);
  });
  api.on("error", () => socket.destroy());
  api.on("close", () => socket.destroy());
  socket.on("close", () => api.destroy());
}

async function file(p) {
  return (await stat(p).catch(() => null))?.isFile() ? p : null;
}

const server = createServer(async (req, res) => {
  try {
    if (upstream) {
      const url = new URL(req.url, "http://x");
      if (API_ROUTES.has(url.pathname)) return forward(req, res, url);
    }
    await respond(req, res);
  } catch (err) {
    res.writeHead(400, { "content-type": "text/plain" });
    res.end(`bad request: ${err instanceof Error ? err.message : String(err)}`);
  }
});
if (upstream) server.on("upgrade", upgrade);
server.listen(Number(port), process.env.SERVE_HOST ?? "127.0.0.1");

async function respond(req, res) {
  const path = normalize(decodeURIComponent(new URL(req.url, "http://x").pathname)).replace(/^(\.\.[/\\])+/, "");
  const base = join(dir, path);
  const hit = (await file(base)) ?? (await file(`${base}.html`)) ?? (await file(join(base, "index.html"))) ?? join(dir, "index.html");
  const body = await readFile(hit);
  res.writeHead(200, { "content-type": TYPES[extname(hit)] ?? "application/octet-stream" });
  res.end(body);
}
