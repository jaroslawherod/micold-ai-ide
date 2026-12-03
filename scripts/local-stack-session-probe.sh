#!/usr/bin/env bash
# Black-box check of a running kind-mode local stack (#2115): create a project from a fake GitHub
# repository by URL, let the daemon clone it, then start a fake Claude CLI session in it and read its
# output, all over ws://127.0.0.1:<api>/api/ws as a client does. The stack must run with
# MICOLD_LOCAL_FAKES=1 (deploy/helm/micold/ci/local-fakes.yaml), which puts /tmp/fake-bin first on the
# daemon's PATH and makes git clone https://github.com/<owner>/<repo> from /tmp/fake-github/<owner>/<repo>
# (a bare repository this script creates in the daemon's container, with `kubectl exec`).
#
#   MICOLD_LOCAL_API_PORT (8730)  MICOLD_PROBE_TIMEOUT (120, per step)
#   MICOLD_LOCAL_CONTEXT (kind-micold-local)  MICOLD_LOCAL_NAMESPACE (micold)  MICOLD_LOCAL_RELEASE (micold)

set -euo pipefail
ctx="${MICOLD_LOCAL_CONTEXT:-kind-micold-local}"
ns="${MICOLD_LOCAL_NAMESPACE:-micold}"
release="${MICOLD_LOCAL_RELEASE:-micold}"

# The fake GitHub and the fake CLI, made inside the daemon's container: its /tmp is an emptyDir, the
# only writable place besides the daemon's own data directory.
kubectl --context "$ctx" -n "$ns" exec "deployment/$release-orchestrator" -c daemon-0 -- sh -eu -c '
  work=$(mktemp -d)
  git init -q -b main "$work"
  echo "# hello from the fake GitHub" >"$work/README.md"
  git -C "$work" add README.md
  git -C "$work" -c user.name=fake -c user.email=fake@example.invalid commit -q -m "first commit"
  mkdir -p /tmp/fake-github/octo /tmp/fake-bin
  rm -rf /tmp/fake-github/octo/hello.git
  git clone -q --bare "$work" /tmp/fake-github/octo/hello.git
  rm -rf "$work"
  cat >/tmp/fake-bin/claude <<"CLI"
#!/bin/sh
echo "fake-claude: ready in $(pwd)"
echo "fake-claude: readme: $(cat README.md)"
exec sleep 3600
CLI
  chmod +x /tmp/fake-bin/claude
'

exec node - "${MICOLD_LOCAL_API_PORT:-8730}" "${MICOLD_PROBE_TIMEOUT:-120}" <<'JS'
const [api, timeout] = process.argv.slice(2);
const deadline = (s) => Date.now() + s * 1000;
const sleep = (ms) => new Promise((r) => setTimeout(r, ms));
const fail = (msg) => { console.error(`local-stack-session-probe: ${msg}`); process.exit(1); };
const say = (msg) => console.log(`local-stack-session-probe: ${msg}`);

/** One connection: `ask(body)` sends a request and resolves with its reply; `frames` collects the rest. */
function connect() {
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
    ws.onopen = () => resolve(conn);
  });
}

/** Repeats `step` (which returns a value, or undefined to try again) until it has one or `timeout` s pass. */
async function until(what, step) {
  const end = deadline(Number(timeout));
  let last = "";
  while (Date.now() < end) {
    try {
      const v = await step();
      if (v !== undefined) return v;
    } catch (e) { last = String(e.message ?? e); }
    await sleep(1000);
  }
  return fail(`${what} did not happen in ${timeout} s${last ? ` (last: ${last})` : ""}`);
}

// A refusal throws: `until` retries it, anywhere else it ends the run with the message.
const ok = (reply, what) => { if (reply.type === "error") throw new Error(`${what} refused: ${reply.code}: ${reply.reason ?? ""} ${reply.message}`); return reply; };
process.on("uncaughtException", (e) => fail(e.message));

const conn = await connect().catch((e) => fail(e.message));
const daemon = await until("an online daemon", async () => {
  const r = ok(await conn.ask({ type: "list_daemons" }), "list_daemons");
  return r.rows.find((d) => d.status === "online")?.id;
});
say(`daemon ${daemon} is online`);
await until("claude_code among the providers", async () => {
  const r = ok(await conn.ask({ type: "list_providers", daemon }), "list_providers");
  return r.rows.includes("claude_code") ? true : undefined;
});
say("the fake claude is found on the daemon's PATH");

const added = ok(await conn.ask({ type: "add_project", daemon, url: "https://github.com/octo/hello" }), "add_project");
if (added.type !== "project_added") fail(`add_project answered ${JSON.stringify(added)}`);
const project = added.project;
say(`project ${project} added, cloning`);

const location = await until("the clone to finish", async () => {
  const sub = await connect(); // a fresh feed each time: one subscribe per connection
  const r = ok(await sub.ask({ type: "subscribe" }), "subscribe");
  sub.close();
  const p = r.snapshot.projects.find((x) => x.id === project);
  if (!p) return undefined;
  if (p.clone?.state === "failed") fail(`the clone failed: ${JSON.stringify(p.clone)}`);
  if (p.clone) return undefined;
  return r.snapshot.locations.find((l) => l.project_id === project && l.is_default)?.id;
});
say(`cloned: ${location}`);

const created = ok(await conn.ask({ type: "create_session", daemon, project, location, kind: { provider: "claude_code" } }), "create_session");
const session = created.session;
say(`session ${session} started`);

const opened = ok(await conn.ask({ type: "open_terminal", daemon, session }), "open_terminal");
if (opened.type !== "terminal_opened") fail(`open_terminal answered ${JSON.stringify(opened)}`);
const output = await until("the fake claude's output", async () => {
  const text = conn.frames.filter((f) => f.type === "terminal_output" && f.session === session)
    .map((f) => Buffer.from(f.data, "base64").toString("utf8")).join("");
  return text.includes("fake-claude: readme: # hello from the fake GitHub") ? text : undefined;
});
if (!/fake-claude: ready in \S*\/octo\/hello\b/.test(output)) fail(`the session did not run in the clone:\n${output}`);
say("the fake claude ran in the cloned repository and printed its README");

ok(await conn.ask({ type: "end_session", daemon, session }), "end_session");
conn.close();
say("ok");
process.exit(0);
JS
