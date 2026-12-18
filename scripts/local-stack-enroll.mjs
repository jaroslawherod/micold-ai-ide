// Mints the enrollment tokens the local stack's daemon pods redeem (#2657, FR-004). Signs in to the
// forwarded client API with the one-time local link (scripts/local-stack-signin.mjs), asks which daemons
// are already enrolled with a certificate, mints a token bound to `local-<i>` for each other one, and
// prints a Secret manifest `micold-daemon-tokens` (stringData) on stdout for `kubectl apply -f -`.
// An enrolled ordinal keeps its key with the value `enrolled`: the StatefulSet mounts the Secret, and a
// token not asked for is never minted. No token appears in argv, the environment or any log.
//
//   node scripts/local-stack-enroll.mjs --api <port> --count <1..8> [--namespace micold]
import { pathToFileURL } from "node:url";

const SECRET = "micold-daemon-tokens";

/** Asks the API which daemons are enrolled and mints one token each for `count` ordinals not. */
export async function mintTokens(ask, count) {
  const details = await ask({ type: "list_daemon_details" });
  if (details.type === "error") throw new Error(`list_daemon_details refused: ${details.message ?? details.code}`);
  const enrolled = new Set((details.rows ?? []).filter((d) => d.cert).map((d) => d.name ?? d.id));
  const out = {};
  for (let i = 0; i < count; i++) {
    const name = `local-${i}`;
    if (enrolled.has(name)) { out[`token-${i}`] = "enrolled"; continue; }
    const r = await ask({ type: "create_enrollment_token", ttl_seconds: 3600, label: name, bound_daemon_id: name });
    if (r.type === "error" || !r.token) throw new Error(`create_enrollment_token for ${name} refused: ${r.message ?? r.code ?? r.type}`);
    out[`token-${i}`] = r.token;
  }
  return out;
}

export function secretManifest(tokens, namespace) {
  return JSON.stringify({ apiVersion: "v1", kind: "Secret", metadata: { name: SECRET, namespace }, type: "Opaque", stringData: tokens });
}

async function main(argv) {
  const opt = (name, fallback) => { const i = argv.indexOf(name); return i >= 0 ? argv[i + 1] : fallback; };
  const api = opt("--api"), count = Number(opt("--count")), namespace = opt("--namespace", "micold");
  if (!api || !Number.isInteger(count) || count < 1 || count > 8) {
    console.error("local-stack-enroll: usage: --api <port> --count <1 to 8> [--namespace <ns>] (the count is a whole number from 1 to 8)");
    process.exit(2);
  }
  const { signIn, authFrame } = await import("./local-stack-signin.mjs");
  const token = await signIn(api);
  const ws = new WebSocket(`ws://127.0.0.1:${api}/api/ws`);
  const waiting = new Map();
  let next = 1;
  await new Promise((resolve, reject) => {
    ws.onerror = () => reject(new Error(`cannot connect to ws://127.0.0.1:${api}/api/ws`));
    ws.onmessage = (m) => { const msg = JSON.parse(m.data); const w = msg.id !== undefined ? waiting.get(msg.id) : undefined; if (w) { waiting.delete(msg.id); w(msg); } };
    ws.onopen = () => { ws.send(authFrame(token)); resolve(); };
  });
  const ask = (body) => new Promise((res, rej) => {
    const id = next++;
    const timer = setTimeout(() => rej(new Error(`no answer to ${body.type}`)), 30_000);
    waiting.set(id, (msg) => { clearTimeout(timer); res(msg); });
    ws.send(JSON.stringify({ id, ...body }));
  });
  try { process.stdout.write(secretManifest(await mintTokens(ask, count), namespace)); }
  finally { ws.close(); }
}

if (process.argv[1] && import.meta.url === pathToFileURL(process.argv[1]).href) {
  main(process.argv.slice(2)).catch((e) => { console.error(`local-stack-enroll: ${e.message}`); process.exit(1); });
}
