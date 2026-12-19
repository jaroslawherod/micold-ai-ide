// #2722: a provisioned (coordinator) daemon works end to end on the local stack: it is listed online
// (it enrolled over the link), a project from the fake GitHub (olden/repo: no other check adds it, so
// its only location is in this pod) is added on it and cloned there, and a
// structured Claude Code session in that clone answers. CI's pod is not signed in to Claude Code, so
// the real CLI's answer carries `sign_in_needed`; a stack with a saved token gets a real answer.
// Usage: node e2e-provisioned-session.mjs <local-stack-signin.mjs> <api port> <timeout s> <daemon name>
const [signin, api, timeout, name] = process.argv.slice(2);
const { signIn, authFrame } = await import(signin);
const say = (msg) => console.log(`e2e-provisioned-session: ${msg}`);
const fail = (msg) => { console.error(`e2e-provisioned-session: ${msg}`); process.exit(1); };
const sleep = (ms) => new Promise((r) => setTimeout(r, ms));
const end = Date.now() + Number(timeout) * 1000;

/** One signed-in socket: `ask(body)` resolves with the reply to `body`; other frames go to `frames`. */
async function connect() {
  const token = await signIn(api);
  return new Promise((resolve, reject) => {
    const ws = new WebSocket(`ws://127.0.0.1:${api}/api/ws`);
    const waiting = new Map();
    const conn = { frames: [], close: () => ws.close() };
    let next = 1;
    ws.onerror = () => reject(new Error(`cannot connect to ws://127.0.0.1:${api}/api/ws`));
    ws.onmessage = (m) => {
      const msg = JSON.parse(m.data);
      const done = msg.id !== undefined ? waiting.get(msg.id) : undefined;
      if (done) { waiting.delete(msg.id); done(msg); } else conn.frames.push(msg);
    };
    conn.ask = (body) => new Promise((res, rej) => {
      const id = next++;
      const timer = setTimeout(() => rej(new Error(`no answer to ${body.type}`)), 30_000);
      waiting.set(id, (msg) => { clearTimeout(timer); res(msg); });
      ws.send(JSON.stringify({ id, ...body }));
    });
    ws.onopen = () => { ws.send(authFrame(token)); resolve(conn); };
  });
}

/** Repeats `step` until it returns a value, or fails naming `what` at the deadline. */
async function until(what, step) {
  let last = "";
  while (Date.now() < end) {
    try {
      const v = await step();
      if (v !== undefined) return v;
    } catch (e) { last = String(e.message ?? e); }
    await sleep(2000);
  }
  return fail(`${what} did not happen in ${timeout} s${last ? ` (last: ${last})` : ""}`);
}
const ok = (reply, what) => { if (reply.type === "error") throw new Error(`${what} refused: ${reply.code}: ${reply.message}`); return reply; };

process.on("uncaughtException", (e) => fail(e.message));
process.on("unhandledRejection", (e) => fail(String(e?.message ?? e)));
const conn = await connect().catch((e) => fail(e.message));
const daemon = await until(`daemon ${name} online`, async () => {
  const r = ok(await conn.ask({ type: "list_daemons" }), "list_daemons");
  return r.rows.find((d) => d.status === "online" && (d.name ?? d.id) === name)?.id;
});
say(`daemon ${name} (${daemon}) enrolled and is online`);

// Asked once: a retry after a lost reply would be refused as a duplicate.
const added = ok(await conn.ask({ type: "add_project", daemon, url: "https://github.com/olden/repo" }).catch((e) => fail(e.message)), "add_project");
if (added.type !== "project_added") fail(`add_project answered ${JSON.stringify(added)}`);
const project = added.project;
const location = await until("the clone in the provisioned pod", async () => {
  const sub = await connect();
  const r = ok(await sub.ask({ type: "subscribe" }), "subscribe");
  sub.close();
  const p = r.snapshot.projects.find((x) => x.id === project);
  if (!p) return undefined;
  if (p.clone?.state === "failed") fail(`the clone failed: ${JSON.stringify(p.clone)}`);
  if (p.clone) return undefined;
  return r.snapshot.locations.find((l) => l.project_id === project && l.is_default)?.id;
});
say(`cloned in the provisioned pod: ${location}`);

const s = ok(await conn.ask({ type: "create_session", daemon, project, location, kind: { provider: "claude_code" }, structured: true, prompt: "Reply with the single word OK." }), "create_session");
const opened = ok(await conn.ask({ type: "open_transcript", daemon, project, session: s.session }), "open_transcript");
const answer = await until("Claude's answer in the provisioned pod", async () => {
  const rows = (await conn.ask({ type: "list_sessions" })).rows ?? [];
  const row = rows.find((r) => r.id === s.session);
  if (row?.state === "error") fail(`the session did not start: ${row.start_failure ?? "(no start_failure)"}`);
  const entries = [...(opened.entries ?? []), ...conn.frames.filter((f) => f.type === "transcript_entries" && f.session === s.session).flatMap((f) => f.entries)];
  return entries.find((e) => e.role === "assistant" && e.kind === "text");
});
if (/not logged in/i.test(answer.text) && !answer.sign_in_needed) fail(`the signed-out answer lacks sign_in_needed: ${JSON.stringify(answer)}`);
say(answer.sign_in_needed ? "Claude in the provisioned pod answered, signed out (sign_in_needed)" : `Claude in the provisioned pod answered: ${answer.text.slice(0, 80)}`);
await conn.ask({ type: "end_session", daemon, session: s.session }).catch(() => {});
conn.close();
process.exit(0);
