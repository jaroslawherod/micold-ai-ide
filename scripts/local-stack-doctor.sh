#!/usr/bin/env bash
# Diagnose a running kind-mode local stack (`mise run local-stack`) and say in plain words what is
# wrong: the cluster and its pods, Claude Code in each daemon (installed, writable HOME, signed in),
# the daemon's and orchestrator's recent warnings and errors, and, over the client API, the online
# daemons, their providers and each project's GitHub issue list (the token's reach). Read-only by
# default. With MICOLD_DOCTOR_SESSION=1 it also does what the web client's "new worktree from an
# issue" does: a new worktree on a fresh branch, then a structured Claude Code session in it with a
# first prompt, and prints what the transcript shows; it ends the session but keeps the worktree.
#
#   MICOLD_LOCAL_CONTEXT (kind-micold-local)  MICOLD_LOCAL_NAMESPACE (micold)  MICOLD_LOCAL_RELEASE (micold)
#   MICOLD_LOCAL_API_PORT (8730)  MICOLD_DOCTOR_SINCE (2h, how far back logs are read)
#   MICOLD_DOCTOR_SESSION (unset; 1 runs the session check, which uses a little of the Claude plan)
#
# Exit 0 when nothing is wrong, 1 otherwise. Paste the whole output when asking for help.

set -uo pipefail
ctx="${MICOLD_LOCAL_CONTEXT:-kind-micold-local}"
ns="${MICOLD_LOCAL_NAMESPACE:-micold}"
release="${MICOLD_LOCAL_RELEASE:-micold}"
since="${MICOLD_DOCTOR_SINCE:-2h}"
api="${MICOLD_LOCAL_API_PORT:-8730}"
problems=0
ok() { printf 'OK       %s\n' "$*"; }
bad() { printf 'PROBLEM  %s\n' "$*"; problems=$((problems + 1)); }
info() { printf '         %s\n' "$*"; }
k() { kubectl --context "$ctx" -n "$ns" "$@"; }
orch="deployment/$release-orchestrator"

echo "micold local-stack doctor: context $ctx, namespace $ns, release $release"

if ! command -v kubectl >/dev/null 2>&1; then
  bad "kubectl is not on PATH: run this as 'mise run doctor', which fetches it"
  exit 1
fi
if ! k get deployment "$release-orchestrator" >/dev/null 2>"${TMPDIR:-/tmp}/doctor.$$"; then
  bad "no $release-orchestrator deployment in context $ctx: is 'mise run local-stack' running? ($(tail -n 1 "${TMPDIR:-/tmp}/doctor.$$"))"
  rm -f "${TMPDIR:-/tmp}/doctor.$$"
  exit 1
fi
rm -f "${TMPDIR:-/tmp}/doctor.$$"
ok "the cluster answers and the $release-orchestrator deployment exists"

# Every container of every pod: ready, restarts, and why it is not running.
statuses="$(k get pods -o jsonpath='{range .items[*]}{.metadata.name}{"/"}{range .status.containerStatuses[*]}{.name}{" "}{.ready}{" "}{.restartCount}{" "}{.state.waiting.reason}{.state.terminated.reason}{" "}{.lastState.terminated.reason}{"\n"}{end}{end}')"
while read -r id ready restarts now last; do
  [ -n "$id" ] || continue
  # id is <pod>/<container>: a daemon pod micold-daemon-<i> is shown as daemon-<i>, the orchestrator as orchestrator.
  pod="${id%%/*}" cname="${id#*/}"
  case "$pod" in "$release"-daemon-[0-9]*) name="${pod#"$release"-}" ;; *) name="$cname" ;; esac
  logs="pod/$pod"; [ "$cname" != orchestrator ] || logs="$orch"
  if [ "$ready" != true ]; then
    bad "container $name is not ready${now:+ ($now)}${last:+, last ended: $last}; see: kubectl --context $ctx -n $ns logs $logs -c $cname --previous"
  elif [ "${restarts:-0}" -gt 0 ]; then
    bad "container $name restarted $restarts time(s)${last:+, last ended: $last}; see: kubectl --context $ctx -n $ns logs $logs -c $cname --previous"
  else
    ok "container $name is ready"
  fi
done <<<"$statuses"

daemons="$(k get pods -o jsonpath='{range .items[*]}{.metadata.name}{"\n"}{end}' | grep "^$release-daemon-[0-9]" || true)"
# #2838: no fixed daemons. A daemon is a provisioned pod (added through the client); the client API checks below cover it.
[ -n "$daemons" ] || info "no fixed daemon pod: daemons are provisioned pods, added through the client; the checks below list the online ones"
for dp in $daemons; do
  d="${dp#"$release"-}"
  pod="pod/$dp"
  kx() { k exec "$pod" -c daemon -- "$@"; }
  if ! out="$(kx claude --version 2>&1)"; then
    bad "$d: Claude Code (claude) is not installed in the daemon image, or not on its PATH: $(printf '%s' "$out" | tail -n 1). Rebuild the image: mise run local-stack"
    continue
  fi
  ok "$d: Claude Code $out"
  if ! out="$(kx sh -c 'd="${HOME:?HOME is not set}/.claude" && mkdir -p "$d" && touch "$d/.doctor" && rm "$d/.doctor" && echo "$HOME"' 2>&1)"; then
    bad "$d: HOME is not writable, so Claude Code cannot keep its sign-in: $(printf '%s' "$out" | tail -n 1)"
  else
    ok "$d: HOME $out is writable"
  fi
  if out="$(kx claude auth status --text 2>&1)"; then
    ok "$d: Claude Code is signed in: $(printf '%s' "$out" | head -n 1)"
  else
    bad "$d: Claude Code is not signed in, so every Claude session ends at once with 'Not logged in'. Sign in once (the sign-in is kept on the data volume):"
    info "kubectl --context $ctx -n $ns exec -it $pod -c daemon -- claude auth login"
  fi
  # The daemon's own log on stderr (#2082): its warnings and errors, newest last.
  lines="$(k logs "$pod" -c daemon --since="$since" 2>&1 | grep -E '\b(WARN|ERROR)\b' | tail -n 15)"
  if [ -n "$lines" ]; then
    bad "$d logged warnings or errors in the last $since (newest last):"
    while IFS= read -r l; do info "$l"; done <<<"$lines"
  else
    ok "$d logged no warnings or errors in the last $since"
  fi
done
lines="$(k logs "$orch" -c orchestrator --since="$since" 2>&1 | grep -E '\b(WARN|ERROR)\b' | tail -n 15)"
if [ -n "$lines" ]; then
  bad "the orchestrator logged warnings or errors in the last $since (newest last):"
  while IFS= read -r l; do info "$l"; done <<<"$lines"
else
  ok "the orchestrator logged no warnings or errors in the last $since"
fi

if ! command -v node >/dev/null 2>&1; then
  bad "node is not on PATH, so the client API checks were skipped"
  echo "doctor: $problems problem(s)"
  exit 1
fi
node - "$(cd "$(dirname "${BASH_SOURCE[0]}")" && pwd)/local-stack-signin.mjs" "$api" "${MICOLD_DOCTOR_SESSION:-}" <<'JS'
const [signin, api, session] = process.argv.slice(2);
const { signIn, authFrame } = await import(signin);
let problems = 0;
const ok = (m) => console.log(`OK       ${m}`);
const bad = (m) => { console.log(`PROBLEM  ${m}`); problems++; };
const info = (m) => console.log(`         ${m}`);
const sleep = (ms) => new Promise((r) => setTimeout(r, ms));
const why = (r) => `${r.code}${r.reason ? ` (${r.reason})` : ""}: ${r.message}`;

async function connect() {
  // Every request needs a token (#1733): sign in with a one-time local access link first.
  const token = await signIn(api).catch((e) => { throw new Error(`cannot sign in to ws://127.0.0.1:${api}/api/ws: ${e.message}`); });
  return new Promise((resolve, reject) => {
    const ws = new WebSocket(`ws://127.0.0.1:${api}/api/ws`);
    const waiting = new Map();
    const conn = { frames: [], close: () => ws.close() };
    let next = 1;
    ws.onerror = () => reject(new Error(`cannot connect to ws://127.0.0.1:${api}/api/ws: is the port forward of 'mise run local-stack' still running?`));
    ws.onmessage = (m) => {
      const msg = JSON.parse(m.data);
      const done = msg.id !== undefined ? waiting.get(msg.id) : undefined;
      if (done) { waiting.delete(msg.id); done(msg); } else conn.frames.push(msg);
    };
    conn.ask = (body, seconds = 30) => new Promise((res) => {
      const id = next++;
      const timer = setTimeout(() => res({ type: "error", code: "timeout", message: `no answer to ${body.type} in ${seconds} s` }), seconds * 1000);
      waiting.set(id, (msg) => { clearTimeout(timer); res(msg); });
      ws.send(JSON.stringify({ id, ...body }));
    });
    ws.onopen = () => { ws.send(authFrame(token)); resolve(conn); };
  });
}

let conn;
try { conn = await connect(); } catch (e) { bad(e.message); process.exit(1); }
ok(`the client API answers on 127.0.0.1:${api}`);
const daemons = await conn.ask({ type: "list_daemons" });
if (daemons.type === "error") { bad(`list_daemons refused: ${why(daemons)}`); process.exit(1); }
const online = daemons.rows.filter((d) => d.status === "online");
for (const d of daemons.rows) (d.status === "online" ? ok : bad)(`daemon ${d.name ?? d.id} is ${d.status}`);
const snap = await conn.ask({ type: "subscribe" });
const projects = snap.type === "error" ? [] : snap.snapshot.projects;
if (snap.type === "error") bad(`subscribe refused: ${why(snap)}`);
for (const d of online) {
  const p = await conn.ask({ type: "list_providers", daemon: d.id });
  if (p.type === "error") bad(`daemon ${d.id}: list_providers refused: ${why(p)}`);
  else if (!p.rows.includes("claude_code")) bad(`daemon ${d.id} does not offer Claude Code (claude not found on its PATH): ${p.rows.join(", ") || "no providers"}`);
  else ok(`daemon ${d.id} offers Claude Code`);
}
if (projects.length === 0) info("no projects yet: add one in the web client to check GitHub access");
for (const p of projects) {
  const r = await conn.ask({ type: "list_issues", daemon: p.daemon_id, project: p.id }, 40);
  if (r.type === "error") {
    const reason = r.reason ?? r.code;
    // A project with no GitHub remote has no issues to list: not a problem.
    if (reason === "no_github_remote" || reason === "github_disabled") info(`project ${p.name ?? p.id}: no GitHub issues (${reason})`);
    else bad(`project ${p.name ?? p.id}: its GitHub issues cannot be read: ${why(r)}. Check the project's GitHub token in Settings`);
  } else ok(`project ${p.name ?? p.id}: GitHub issues readable (${r.total_open} open)`);
}

if (session === "1") {
  const p = projects.find((x) => online.some((d) => d.id === x.daemon_id) && !x.clone);
  if (!p) { bad("session check: no project on an online daemon"); process.exit(1); }
  const daemon = p.daemon_id;
  const branch = `doctor-${Date.now()}`;
  const w = await conn.ask({ type: "create_worktree", daemon, project: p.id, branch, from: "new" }, 300);
  if (w.type === "error") { bad(`session check: create_worktree ${branch} refused: ${why(w)}`); process.exit(1); }
  ok(`session check: worktree ${branch} created in ${p.name ?? p.id} (kept; remove it in the web client)`);
  const prompt = "Reply with the single word OK and nothing else.";
  const s = await conn.ask({ type: "create_session", daemon, project: p.id, location: w.location, kind: { provider: "claude_code" }, structured: true, prompt }, 120);
  if (s.type === "error") { bad(`session check: create_session (structured, with a first prompt) refused: ${why(s)}`); process.exit(1); }
  ok(`session check: structured Claude Code session ${s.session} created`);
  const t = await conn.ask({ type: "open_transcript", daemon, project: p.id, session: s.session });
  if (t.type === "error") bad(`session check: open_transcript refused: ${why(t)}`);
  const end = Date.now() + 90_000;
  const entries = () => [...(t.entries ?? []), ...conn.frames.filter((f) => f.type === "transcript_entries" && f.session === s.session).flatMap((f) => f.entries)];
  while (Date.now() < end && !entries().some((e) => e.turn_end)) await sleep(1000);
  const all = entries();
  for (const e of all) info(`transcript ${e.role}/${e.kind}: ${e.text.replace(/\s+/g, " ").slice(0, 200)}`);
  const now = await connect().then((c) => c.ask({ type: "subscribe" }).finally(() => c.close())).catch(() => null);
  const row = now?.snapshot?.sessions?.find((x) => x.id === s.session);
  if (row) info(`session state: ${row.state}${row.exit_status != null ? `, exit status ${row.exit_status}` : ""}`);
  const text = all.map((e) => e.text).join("\n");
  if (/Not logged in|\/login|authentication/i.test(text)) bad("session check: Claude Code is not signed in in the daemon (see the sign-in command above)");
  else if (!all.some((e) => e.role === "assistant")) bad("session check: the session answered nothing in 90 s");
  else ok("session check: the agent answered");
  await conn.ask({ type: "end_session", daemon, session: s.session });
}
conn.close();
process.exit(problems ? 1 : 0);
JS
rc=$?
[ "$rc" = 0 ] || problems=$((problems + 1))
if [ "$problems" = 0 ]; then echo "doctor: no problems found"; else echo "doctor: problems found (see PROBLEM lines above)"; fi
[ "$problems" = 0 ]
