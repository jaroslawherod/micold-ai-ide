// Verifies a carried-over local stack (#2657 M2, phase `verified`; FR-021, FR-022): the client API's
// projects (old `projects` rows and `project_registry` identities), sessions and daemons against migration/expected.json (written by the dump Job from the old
// database), and every carried daemon online. Rows made since are allowed; a missing or renamed one is not.
// Prints one problem per line and exits 1 when there is any.
//
//   node scripts/local-stack-verify.mjs --api <port> --expected <expected.json> [--online local-0,local-1]
import { readFileSync } from "node:fs";
import { pathToFileURL } from "node:url";

const idOf = (r) => r.id ?? r.session_id ?? r.identity ?? r.name;

/** The problems found; `ask` answers one client API request. */
export async function verify(ask, expected, online) {
  const problems = [];
  const list = async (type, key) => {
    const r = await ask({ type });
    if (!r || r.type === "error") { problems.push(`${type} refused: ${r?.code ?? ""} ${r?.message ?? ""}`.trim()); return null; }
    return r[key] ?? [];
  };
  const projects = await list("list_project_registry", "projects");
  if (projects) {
    const got = new Map(projects.map((p) => [idOf(p), p]));
    for (const p of expected.projects ?? []) {
      const g = got.get(p.id);
      if (!g) problems.push(`missing project ${p.id} (${p.name})`);
      else if ((g.name ?? g.title) !== p.name) problems.push(`project ${p.id} is named ${g.name ?? g.title}, not ${p.name}`);
    }
    // The old orchestrator keeps its projects in `project_registry`, keyed by identity (the dump's `registry`).
    for (const p of expected.registry ?? []) {
      const g = got.get(p.identity);
      if (!g) problems.push(`missing project ${p.identity} (${p.name})`);
      // An empty stored name is derived from the identity (0004_project_registry.sql): only presence counts.
      else if (p.name && g.name !== p.name) problems.push(`project ${p.identity} is named ${g.name}, not ${p.name}`);
    }
  }
  const sessions = await list("list_sessions", "rows");
  if (sessions) {
    const got = new Set(sessions.map(idOf));
    for (const s of expected.sessions ?? []) if (!got.has(s.id)) problems.push(`missing session ${s.id}`);
  }
  const daemons = await list("list_daemons", "rows");
  if (daemons) {
    const got = new Map(daemons.map((d) => [idOf(d), d]));
    for (const d of daemons) if (d.name) got.set(d.name, d);
    for (const d of expected.daemons ?? []) if (!got.has(d.id)) problems.push(`missing daemon ${d.id}`);
    for (const name of online) if (got.get(name)?.status !== "online") problems.push(`daemon ${name} is not online`);
  }
  return problems;
}

async function main(argv) {
  const opt = (name, fallback) => { const i = argv.indexOf(name); return i >= 0 ? argv[i + 1] : fallback; };
  const api = opt("--api"), file = opt("--expected"), online = (opt("--online", "") || "").split(",").filter(Boolean);
  if (!api || !file) { console.error("local-stack-verify: usage: --api <port> --expected <file> [--online names]"); process.exit(2); }
  const expected = JSON.parse(readFileSync(file, "utf8"));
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
  let problems;
  try { problems = await verify(ask, expected, online); } finally { ws.close(); }
  for (const p of problems) console.log(p);
  if (problems.length) process.exit(1);
  console.log(`local-stack-verify: ${(expected.projects?.length ?? 0) + (expected.registry?.length ?? 0)} projects, ${expected.sessions?.length ?? 0} sessions, ${expected.daemons?.length ?? 0} daemons present`);
}

if (process.argv[1] && import.meta.url === pathToFileURL(process.argv[1]).href) {
  main(process.argv.slice(2)).catch((e) => { console.error(`local-stack-verify: ${e.message}`); process.exit(1); });
}
