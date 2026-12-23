#!/usr/bin/env bash
# Black-box check of a running kind-mode local stack (#2115): create a project from a fake GitHub
# repository by URL, let the daemon clone it, then start a fake Claude CLI session in it and read its
# output, all over ws://127.0.0.1:<api>/api/ws as a client does. The stack must run with
# MICOLD_LOCAL_FAKES=1 (deploy/helm/micold/ci/local-fakes.yaml), which puts /tmp/fake-bin first on the
# daemon's PATH and makes git clone https://github.com/<owner>/<repo> from the fake GitHub
# (deploy/e2e/fake-github.yaml, which serves octo/repo over HTTP; #2126).
#
# #2120: the same run then drives the web client's API black-box over /api/ws (the only client API;
# the orchestrator's HTTP side is the ops port, covered by crates/micold-e2e's `ops` suite): the
# project's branches, a worktree, the session list, a refused read of a terminal session and a rename, the settings (changed
# and put back), the working tree's changes and one file's diff, and the review comments and marks.
# The requests this does not make are listed in docs/development/kube-e2e.md ("Web client API
# coverage").
#
# #2126 M9 as amended by #2309: the structured session of #2205 comes back after the daemon restarts (its record is on the volume;
# FR-007, FR-008), and the project is added again; before M9 (BUG-2216) the prompt resumed the session too.
# BUG-2222: before the restart and after the resume, that session's own `gh auth token` and `git
# credential fill` (run with its process's environment) must give the project's token. So must those of
# a session an agent starts with the daemon's MCP tools (create_worktree from an issue, whose read from
# the fake GitHub must carry the project's token too).
#
# #2199: the run first covers the flow the product is for, against the real daemon image: create a
# worktree, start the REAL `claude` of the image in it (not yet unsigned-in: its own onboarding text
# "Claude Code" must reach the terminal), then, in the same worktree, a scripted session (the
# stand-in CLI) commits a new file and pushes it with `git push origin HEAD:<branch>`; the fake GitHub
# must have received that branch at that commit with the project's token (`GET /__pushes`), and the
# worktree must be clean and ahead 0 afterwards.
#
# Every socket signs in first (#1733): scripts/local-stack/local-stack-signin.mjs mints a one-time local access
# link in the orchestrator pod (scripts/local-stack/local-stack-link.sh), redeems it at POST /auth/local and
# sends the auth frame; an open socket renews its token before it expires.
#
#   MICOLD_LOCAL_API_PORT (8730)  MICOLD_PROBE_TIMEOUT (120, per step)
#   MICOLD_LOCAL_CONTEXT (kind-micold-local)  MICOLD_LOCAL_NAMESPACE (micold)  MICOLD_LOCAL_RELEASE (micold)

set -euo pipefail
ctx="${MICOLD_LOCAL_CONTEXT:-kind-micold-local}"
ns="${MICOLD_LOCAL_NAMESPACE:-micold}"
release="${MICOLD_LOCAL_RELEASE:-micold}"

# #2190: the fake CLI below stands in for the session's process, so first prove the REAL `claude` is
# installed in the daemon's image and its HOME is writable. Without this the probe passed on a daemon
# image that had no Claude Code at all, because /tmp/fake-bin comes first on the PATH. The PATH is the
# image's own, not the fake's: a plain `claude` call would run a leftover fake (it sleeps for an hour).
# The daemon to probe is a provisioned one (#2838: the stack runs no fixed daemons): its pod `micold-<id>` and its name, which
# scripts/e2e/e2e-kind-local.sh gets from the client API (add_provisioned_daemon). Its container is `daemon`.
dpod="${MICOLD_PROBE_POD:?MICOLD_PROBE_POD names the provisioned daemon pod (micold-<id>)}"
dname="${MICOLD_PROBE_DAEMON:?MICOLD_PROBE_DAEMON names the provisioned daemon (its name in the client)}"
dctr=daemon
kx() { kubectl --context "$ctx" -n "$ns" exec "pod/$dpod" -c "$dctr" -- "$@"; }
if ! out="$(kx env PATH=/usr/local/sbin:/usr/local/bin:/usr/sbin:/usr/bin:/sbin:/bin claude --version 2>&1)"; then
  echo "local-stack-session-probe: Claude Code (claude) is not installed in the daemon image of $dname: $(printf '%s' "$out" | tail -n 1)" >&2
  exit 1
fi
echo "local-stack-session-probe: real claude in $dname: $out"
if ! out="$(kx sh -c 'd="${HOME:?HOME is not set}/.claude" && mkdir -p "$d" && touch "$d/.probe" && rm "$d/.probe"' 2>&1)"; then
  echo "local-stack-session-probe: HOME is not writable in $dname, so Claude Code has no ~/.claude: $(printf '%s' "$out" | tail -n 1)" >&2
  exit 1
fi

# #2247: the autopilot's scripts run in the session, so the image's own tools for them must run too
# (`cargo` comes through mise on its first `mise run`, so it is not probed). The failing tool is named.
for tool in "uptime" "jq --version" "mise --version"; do
  # shellcheck disable=SC2086 # the tool and its flag are separate words
  if ! out="$(kx $tool 2>&1)"; then
    echo "local-stack-session-probe: ${tool%% *} is not usable in the daemon image of $dname: $(printf '%s' "$out" | tail -n 1)" >&2
    exit 1
  fi
done
echo "local-stack-session-probe: uptime, jq and mise run in $dname"

# #2247: the preflight itself, run in $dname from a copy (the image ships no scripts/): it reports no
# `missing tool` line. Identity and `gh auth status` lines may remain (#2248, #2126), and the exit
# status is not judged for the same reason.
tar -C "$(git -C "$(dirname "$0")" rev-parse --show-toplevel)" -cf - scripts/autopilot/preflight.sh scripts/checks/image-binaries.list |
  kubectl --context "$ctx" -n "$ns" exec -i "pod/$dpod" -c "$dctr" -- sh -c 'mkdir -p /tmp/preflight && tar -xC /tmp/preflight' || {
  echo "local-stack-session-probe: could not copy preflight.sh into $dname" >&2
  exit 1
}
out="$(kx bash /tmp/preflight/scripts/autopilot/preflight.sh 2>&1)" || true
if missing="$(printf '%s\n' "$out" | grep -F 'missing tool')"; then
  echo "local-stack-session-probe: preflight.sh in $dname reports a missing tool: $(printf '%s' "$missing" | head -n 1)" >&2
  exit 1
fi
echo "local-stack-session-probe: preflight.sh in $dname reports no missing tool"

# A leftover stand-in from an earlier run would lead the PATH and hide the real claude: the real
# session runs first, and the stand-in is planted by the probe itself afterwards.
kx rm -f /tmp/fake-bin/claude

export ctx ns release dpod dctr dname
exec node - "$(cd "$(dirname "${BASH_SOURCE[0]}")" && pwd)/local-stack-signin.mjs" "${MICOLD_LOCAL_API_PORT:-8730}" "${MICOLD_PROBE_TIMEOUT:-120}" <<'JS'
import { execFileSync } from "node:child_process";
const [signin, api, timeout] = process.argv.slice(2);
const { signIn, authFrame } = await import(signin);
const deadline = (s) => Date.now() + s * 1000;
const sleep = (ms) => new Promise((r) => setTimeout(r, ms));
const fail = (msg) => { console.error(`local-stack-session-probe: ${msg}`); process.exit(1); };
const say = (msg) => console.log(`local-stack-session-probe: ${msg}`);

/** One connection: `ask(body)` sends a request and resolves with its reply; `frames` collects the rest. */
async function connect() {
  let token = await signIn(api);
  let signedAt = Date.now();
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
    conn.ask = async (body) => {
      // The access token lives 15 minutes: renew it on the open socket (a first-frame-shaped frame) well before.
      if (Date.now() - signedAt > 8 * 60_000) { token = await signIn(api); signedAt = Date.now(); ws.send(authFrame(token)); }
      return conn.send(body);
    };
    conn.send = (body) => new Promise((res, rej) => {
      const id = next++;
      const timer = setTimeout(() => rej(new Error(`no answer to ${body.type}`)), 30_000);
      waiting.set(id, (msg) => { clearTimeout(timer); res(msg); });
      ws.send(JSON.stringify({ id, ...body }));
    });
    ws.onopen = () => { ws.send(authFrame(token)); resolve(conn); };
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
// #2317, #2838: the provisioned daemon of the pod this probe execs into, not any online one.
const dname = process.env.dname;
const daemon = await until(`daemon ${dname} online`, async () => {
  const r = ok(await conn.ask({ type: "list_daemons" }), "list_daemons");
  return r.rows.find((d) => d.status === "online" && (d.name ?? d.id) === dname)?.id;
});
say(`daemon ${daemon} is online`);
await until("claude_code among the providers", async () => {
  const r = ok(await conn.ask({ type: "list_providers", daemon }), "list_providers");
  return r.rows.includes("claude_code") ? true : undefined;
});
say("claude is found on the daemon's PATH");

// The project's token: the orchestrator hands it to the daemon for the sessions of this project's
// locations, and the fake GitHub takes any `fake-good*` value for a push.
const TOKEN = "fake-good-probe-push-token";
// A carried-over stack (the upgrade e2e) already holds the token an earlier probe added.
const tokenAdded = await conn.ask({ type: "add_github_token", name: "probe", value: TOKEN, owner: "octo" });
if (tokenAdded?.code !== "duplicate_name") ok(tokenAdded, "add_github_token");
const added = ok(await conn.ask({ type: "add_project", daemon, url: "https://github.com/octo/repo" }), "add_project");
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

// #2255: the project's git author. It reaches a session through the work order of the session's location
// (the web client's creates send one), and the daemon remembers it for the sessions an agent starts with
// no order of their own (MCP). Set before any session starts, so every one below must commit as it.
const AUTHOR = { name: "Probe Author", email: "probe-author@example.invalid" };
ok(await conn.ask({ type: "update_project", project: "remote:github.com/octo/repo", patch: { git_identity: AUTHOR } }), "update_project (git identity)");

const inDaemon = (script) => execFileSync("kubectl", ["--context", process.env.ctx, "-n", process.env.ns, "exec",
  `pod/${process.env.dpod}`, "-c", process.env.dctr, "--", "sh", "-eu", "-c", script], { encoding: "utf8" });
/** Runs `script` with bash in the daemon's container and returns its standard output. */
const inDaemonBash = (script) => execFileSync("kubectl", ["--context", process.env.ctx, "-n", process.env.ns, "exec",
  `pod/${process.env.dpod}`, "-c", process.env.dctr, "--", "bash", "-c", script], { encoding: "utf8" });
/**
 * BUG-2222: the GitHub credential a structured session's CLI got. In the working directory and with
 * exactly the environment of the running structured `claude` (with `--resume` on its command line
 * when `resumed`), runs the session's own `gh auth token` (the daemon's gh shim, which asks the task
 * socket) and `git credential fill` for the project's repository. Undefined while no such process runs.
 */
// #2657: only a process in this probe's worktree (`under`, a path suffix): a stack carried over from the old
// layout already runs the old probe's session, resumed, and the first stream-json process may be that one.
const sessionCredentials = (resumed, under = "") => credentialsOf(String.raw`
    for p in /proc/[0-9]*; do
      case "$(readlink $p/cwd 2>/dev/null)" in *"${under}") ;; *) continue ;; esac
      if tr '\0' '\n' <$p/cmdline 2>/dev/null | grep -qx -e stream-json; then
        if [ "${resumed ? "yes" : "no"}" = no ] || tr '\0' '\n' <$p/cmdline | grep -qx -e --resume; then pid=$p; break; fi
      fi
    done`);
/** BUG-2222: the same for the session process whose working directory is `dir`. */
const credentialsIn = (dir, act = "") => credentialsOf(String.raw`
    for p in /proc/[0-9]*; do
      if [ "$(readlink $p/cwd 2>/dev/null)" = "${dir}" ] && tr '\0' '\n' <$p/environ 2>/dev/null | grep -q '^MICOLD_'; then pid=$p; break; fi
    done`, act);
/**
 * The credentials of the process the shell `find` sets `pid` to, run with its working directory and exact
 * environment: `gh auth token` and `gh auth status` (#2255: it must name GH_TOKEN), `git credential fill`, and the author git
 * would give a commit (`git var GIT_AUTHOR_IDENT`, #2255). `act`, a shell snippet, runs last with the
 * session's environment as `"$@"` and its output appended (the commit and push of #2255).
 */
const credentialsOf = (find, act = "") => {
  const out = inDaemonBash(String.raw`
    pid=
    ${find}
    if [ -z "$pid" ]; then echo none; exit 0; fi
    cd "$(readlink $pid/cwd)"
    set --
    while IFS= read -r -d '' v; do set -- "$@" "$v"; done <$pid/environ
    echo "gh=$(env -i "$@" GIT_TERMINAL_PROMPT=0 gh auth token 2>&1 | tail -n 1)"
    echo "status=$(env -i "$@" GIT_TERMINAL_PROMPT=0 gh auth status 2>&1 | tr '\n' ' ')"
    echo "git=$(printf 'protocol=https\nhost=github.com\npath=octo/repo\n\n' | env -i "$@" GIT_TERMINAL_PROMPT=0 git credential fill 2>/dev/null | sed -n 's/^password=//p')"
    echo "author=$(env -i "$@" git var GIT_AUTHOR_IDENT 2>&1 | tail -n 1 | sed 's/ [0-9]* [-+][0-9]*$//')"
    ${act}
  `);
  if (out.trim() === "none") return undefined;
  const field = (name) => new RegExp(`^${name}=(.*)$`, "m").exec(out)?.[1] ?? "";
  return { gh: field("gh"), status: field("status"), git: field("git"), author: field("author"), commit: field("commit"), push: field("push") };
};
/** Fails unless the session's gh and git both get the project's token and git has the project's author. */
const assertCredentials = (creds, when) => {
  if (creds.gh !== TOKEN) fail(`${when}, the session's gh is not authenticated with the project's token (gh auth token: ${JSON.stringify(creds.gh === TOKEN ? "<token>" : creds.gh.replaceAll(TOKEN, "<token>"))})`);
  // The fake GitHub's token is no real one: gh, which asks api.github.com, may call it "no longer valid",
  // but still says it took it from GH_TOKEN. Not logged in at all (#2255) never names GH_TOKEN.
  if (!/GH_TOKEN/.test(creds.status)) fail(`${when}, \`gh auth status\` does not use the project's token (GH_TOKEN) in the session: ${creds.status.replaceAll(TOKEN, "<token>")}`);
  if (creds.git !== TOKEN) fail(`${when}, the session's git credential is not the project's token (got ${creds.git ? "another value" : "none"})`);
  if (creds.author !== `${AUTHOR.name} <${AUTHOR.email}>`) fail(`${when}, the session's git author is not the project's (got ${JSON.stringify(creds.author)})`);
};
const terminalText = (session) => conn.frames.filter((f) => f.type === "terminal_output" && f.session === session)
  .map((f) => Buffer.from(f.data, "base64").toString("utf8")).join("");
/** Terminal output as text: escape sequences gone (a cursor step right counts as a space). */
const plain = (text) => text.replace(/\x1b\][^\x07\x1b]*(\x07|\x1b\\)/g, "").replace(/\x1b\[\d*C/g, " ")
  .replace(/\x1b\[[0-9;?]*[ -\/]*[@-~]/g, "").replace(/\s+/g, " ");

// ---- #2205: the web client's "new worktree from an issue", structured, with the REAL claude ----
// A new worktree, then a structured Claude Code session in it with a first prompt, as the dialog
// starts it. CI's daemon is not signed in to Claude Code, so the real CLI answers "Not logged in":
// that entry must carry `sign_in_needed`, which the client turns into the sign-in steps. A signed-in
// stack gets an answer instead. Before #2205 nothing said why such a session showed only "Error".
{
  const branch = `issue-probe-${Date.now().toString(36)}`;
  const wt = ok(await conn.ask({ type: "create_worktree", daemon, project, branch, from: "new" }), "create_worktree");
  const s = ok(await conn.ask({ type: "create_session", daemon, project, location: wt.location, kind: { provider: "claude_code" }, structured: true, prompt: "Reply with the single word OK." }), "create_session structured");
  const opened = ok(await conn.ask({ type: "open_transcript", daemon, project, session: s.session }), "open_transcript");
  // BUG-2222: the baseline: the session the create started has the project's token in its gh and git.
  assertCredentials(await until("the structured claude's process", async () => sessionCredentials(false, `/.claude/worktrees/${branch}`)), "before the restart");
  say("the structured session's gh and git get the project's token");
  const answer = await until("the real claude's answer in the structured transcript", async () => {
    const rows = (await conn.ask({ type: "list_sessions" })).rows ?? [];
    const row = rows.find((r) => r.id === s.session);
    if (row?.state === "error") fail(`the structured session did not start: ${row.start_failure ?? "(no start_failure: the client would show only Error)"}`);
    const entries = [...(opened.entries ?? []), ...conn.frames.filter((f) => f.type === "transcript_entries" && f.session === s.session).flatMap((f) => f.entries)];
    return entries.find((e) => e.role === "assistant" && e.kind === "text");
  });
  if (/not logged in/i.test(answer.text) && !answer.sign_in_needed) fail(`the signed-out answer lacks sign_in_needed: ${JSON.stringify(answer)}`);
  say(answer.sign_in_needed ? "the real claude, signed out, answered with sign_in_needed" : `the real claude answered: ${answer.text.slice(0, 80)}`);

  // BUG-2216: restart the daemon, then prompt the same session. Before the fix the daemon refused it
  // ("The daemon refused the request."): nothing hosted the session after the restart. Now the prompt
  // resumes it, and the real claude answers again (signed out in CI: "Not logged in" once more).
  const restarts = () => Number(execFileSync("kubectl", ["--context", process.env.ctx, "-n", process.env.ns, "get", "pod",
    process.env.dpod, "-o", `jsonpath={.status.containerStatuses[?(@.name=="${process.env.dctr}")].restartCount}`],
    { encoding: "utf8" }).trim() || "0");
  const before = restarts();
  // The daemon is the container's first process and stops on TERM; the kubelet starts it again.
  // The exec's stream may end with the container: the restart count says whether it happened.
  try { inDaemon("kill 1"); } catch { /* checked below */ }
  await until(`${dname} to restart`, async () => (restarts() > before ? true : undefined));
  await until("the restarted daemon to be online", async () => {
    const r = ok(await conn.ask({ type: "list_daemons" }), "list_daemons");
    return r.rows.find((d) => d.id === daemon && d.status === "online") ? true : undefined;
  });
  say(`${dname} restarted and is online again`);
  // #2126 M9 (FR-023) as amended by #2309 (FR-007, FR-008): the daemon is stateless once the orchestrator
  // confirmed its migration, but it keeps one record per session on its volume. The orchestrator lists the
  // projects it places on a restarted daemon again, and the daemon restores the sessions of a listed project
  // (resuming the running ones, #2479). BUG-2657 T036: the orchestrator hands the project's token first, so the
  // session comes back with its transcript. The project is added again all the same: that is idempotent.
  const back = await until("the session to come back after the restart", async () => {
    const r = await conn.ask({ type: "open_transcript", daemon, project, session: s.session });
    return r.type === "transcript_opened" ? r : undefined;
  });
  if (!(back.entries ?? []).length) fail(`the restored session lost its transcript: ${JSON.stringify(back)}`);
  say("after the daemon restart the stateless daemon restores the session from its record");
  const again = ok(await conn.ask({ type: "add_project", daemon, url: "https://github.com/octo/repo" }), "add_project after the restart");
  if (again.type !== "project_added" || again.project !== project) fail(`add_project after the restart answered ${JSON.stringify(again)}`);
  await until("the project to be listed again after the restart", async () => {
    const sub = await connect();
    const r = ok(await sub.ask({ type: "subscribe" }), "subscribe");
    sub.close();
    const p = r.snapshot.projects.find((x) => x.id === project);
    return p && !p.clone ? true : undefined;
  });
  say("the project is added again after the restart");
}
// A start that fails says why: the image has no Codex, so its session is `error` with the reason.
{
  const wt = ok(await conn.ask({ type: "create_worktree", daemon, project, branch: `start-failure-probe-${Date.now().toString(36)}`, from: "new" }), "create_worktree");
  const s = ok(await conn.ask({ type: "create_session", daemon, project, location: wt.location, kind: { provider: "codex" } }), "create_session codex");
  const row = await until("the codex session's failed start", async () => {
    const r = (await conn.ask({ type: "list_sessions" })).rows?.find((x) => x.id === s.session);
    return r?.state === "error" ? r : undefined;
  });
  if (!/codex/i.test(row.start_failure ?? "")) fail(`a failed start carries no reason naming Codex: ${JSON.stringify(row)}`);
  say(`a failed start says why: ${row.start_failure}`);
  await conn.ask({ type: "end_session", daemon, session: s.session });
}

// ---- Worktree, the real Claude Code, then a commit and a push (#2199) ----
// #2657: unique, since a stack carried over from the old layout keeps the old probe's worktree.
const BRANCH = `probe-work-${Date.now().toString(36)}`;
const PUSHED = "probe-pushed";
const MCP_PUSHED = "probe-mcp-pushed";
const work = ok(await conn.ask({ type: "create_worktree", daemon, project, branch: BRANCH, from: "new" }), "create_worktree");
if (work.type !== "worktree_created") fail(`create_worktree answered ${JSON.stringify(work)}`);
say(`worktree ${work.location} created on ${BRANCH}`);

// The real claude of the image: nothing is planted yet, so /tmp/fake-bin holds none. It is not signed
// in, so it draws its own first screen; "Claude Code" (the welcome banner, the theme and login
// screens all name it) is the stable text asserted.
const real = ok(await conn.ask({ type: "create_session", daemon, project, location: work.location, kind: { provider: "claude_code" }, structured: false }), "create_session (real claude)");
ok(await conn.ask({ type: "open_terminal", daemon, session: real.session }), "open_terminal (real claude)");
await until("Claude Code's own screen in the terminal", async () => {
  const text = plain(terminalText(real.session));
  if (/command not found|No such file or directory/.test(text)) fail(`the session did not start claude: ${text.slice(0, 300)}`);
  // Thrown, not undefined: until() reports the last error, so a timeout shows what was on screen.
  // Claude Code draws with cursor moves, not spaces, so compare with whitespace removed. Not signed
  // in, its first screen is the onboarding theme picker (seen in CI, 2.1.337: "Syntax theme",
  // "Dark mode"); a later version may open on its "Claude Code" banner instead. Either is Claude
  // Code's own screen, which a shell or a missing binary never draws.
  const squeezed = text.replace(/\s+/g, "");
  if (!/ClaudeCode|Syntaxtheme:|Darkmode\(colorblind-friendly\)/.test(squeezed)) throw new Error(`screen so far: ${JSON.stringify(text.slice(-500))}`);
  return true;
});
say('the real claude drew its own screen ("Claude Code") in the worktree session');
ok(await conn.ask({ type: "end_session", daemon, session: real.session }), "end_session (real claude)");

// The stand-in CLI, made inside the daemon's container (its /tmp is an emptyDir, the only writable place
// besides the daemon's own data directory). #2206: it also records the arguments of every launch, one per
// line, in /tmp/fake-claude-argv.<pid> (the pid stays the same through the exec), so the probe can read the
// command line the daemon launched, and a structured launch (stream-json) runs the REAL claude of the
// image's own PATH, so its flags are parsed by the real CLI. In the worktree on BRANCH it commits a new file and pushes it
// to the fake GitHub as the session's git does: the session's own credential helper (the daemon's, which
// asks the project's token over the task socket) is reused for the fake's host; only the https://github.com
// rewrite, which the daemon's own environment has and a session's has not, is added here.
inDaemon(String.raw`
  mkdir -p /tmp/fake-bin
  rm -f /tmp/fake-claude-argv.*
  cat >/tmp/fake-bin/claude <<"CLI"
#!/bin/sh
printf "%s\n" "$@" >"/tmp/.fake-claude-argv-tmp.$$"
mv "/tmp/.fake-claude-argv-tmp.$$" "/tmp/fake-claude-argv.$$"
for a in "$@"; do
  if [ "$a" = stream-json ]; then
    real="$(PATH=/usr/local/sbin:/usr/local/bin:/usr/sbin:/usr/bin:/sbin:/bin command -v claude)"
    exec "$real" "$@"
  fi
done
echo "fake-claude: ready in $(pwd)"
echo "fake-claude: readme: $(cat README.md)"
if [ "$(git rev-parse --abbrev-ref HEAD)" = "${BRANCH}" ]; then
  helper=$(env | sed -n 's/^GIT_CONFIG_VALUE_[0-9]*=\(!.* git-credential\)$/\1/p' | head -n 1)
  g() { git -c url.http://fake-github:8080/.insteadOf=https://github.com/ -c "credential.http://fake-github:8080.helper=$helper" -c credential.http://fake-github:8080.useHttpPath=true -c user.name=probe -c user.email=probe@example.invalid "$@"; }
  echo "a session's change" >session-change.txt
  g add session-change.txt && g commit -q -m "a session's change"
  if g push origin HEAD:refs/heads/${PUSHED}; then echo "fake-claude: pushed $(git rev-parse HEAD)"; else echo "fake-claude: push failed"; fi
fi
exec sleep 3600
CLI
  chmod +x /tmp/fake-bin/claude
`);

const created = ok(await conn.ask({ type: "create_session", daemon, project, location, kind: { provider: "claude_code" }, structured: false }), "create_session");
const session = created.session;
say(`session ${session} started`);

const opened = ok(await conn.ask({ type: "open_terminal", daemon, session }), "open_terminal");
if (opened.type !== "terminal_opened") fail(`open_terminal answered ${JSON.stringify(opened)}`);
const output = await until("the fake claude's output", async () => {
  const text = conn.frames.filter((f) => f.type === "terminal_output" && f.session === session)
    .map((f) => Buffer.from(f.data, "base64").toString("utf8")).join("");
  return text.includes("fake-claude: readme: # hello from the fake GitHub") ? text : undefined;
});
if (!/fake-claude: ready in \S*\/octo\/repo\b/.test(output)) fail(`the session did not run in the clone:\n${output}`);
say("the fake claude ran in the cloned repository and printed its README");
const clonePath = /fake-claude: ready in (\S*\/octo\/repo)\b/.exec(output)[1];

// ---- BUG-2222: a session an agent starts with the daemon's MCP tools gets the project's token ----
// The root session above is the agent: its web-client create held the project's token for its
// location. As its CLI would, call the daemon's tool server with its own binding (its --mcp-config,
// read from the stand-in's recorded command line): create_worktree from issue #7 (read from the fake
// GitHub with that token) with a session in it. Before the fix the issue read used the daemon's own,
// signed-out gh ("Couldn't read issues: you're not signed in to GitHub"), and the new session got no
// token at all.
{
  const binding = await until("the root session's MCP binding", async () =>
    inDaemon(`grep -h -F '${session}.json' /tmp/fake-claude-argv.* 2>/dev/null | head -n 1`).trim() || undefined);
  const mcp = (tool, args) => {
    const out = execFileSync("kubectl", ["--context", process.env.ctx, "-n", process.env.ns, "exec",
      `pod/${process.env.dpod}`, "-c", process.env.dctr, "--", "node", "-e", String.raw`
        const [file, tool, args] = process.argv.slice(1);
        const servers = JSON.parse(require("fs").readFileSync(file, "utf8")).mcpServers;
        const server = servers.micold ?? Object.values(servers)[0];
        fetch(server.url, { method: "POST", headers: { ...server.headers, "content-type": "application/json", accept: "application/json, text/event-stream" },
          body: JSON.stringify({ jsonrpc: "2.0", id: 1, method: "tools/call", params: { name: tool, arguments: JSON.parse(args) } }) })
          .then((r) => r.text()).then((t) => process.stdout.write(t), (e) => { console.error(String(e)); process.exit(1); });`,
      binding, tool, JSON.stringify(args)], { encoding: "utf8" });
    const result = JSON.parse(out).result;
    if (!result || result.isError) fail(`the MCP ${tool} failed: ${out.replaceAll(TOKEN, "<token>")}`);
    return result.structuredContent;
  };
  // The fake GitHub's request log so far: only the reads after it are the tool's (review A nit 9).
  const requests = () => JSON.parse(execFileSync("kubectl", ["--context", process.env.ctx, "-n", process.env.ns, "get", "--raw",
    `/api/v1/namespaces/${process.env.ns}/services/fake-github:8080/proxy/__requests`], { encoding: "utf8" }));
  const before = requests().length;
  const row = mcp("create_worktree", { github_issue: 7, type: "fix", ai_cli: "claude_code", structured: false });
  if (row.branch !== "fix/7_slow-start") fail(`the worktree from issue #7 is on ${JSON.stringify(row.branch)}, not fix/7_slow-start`);
  const reads = requests().slice(before).filter((r) => r.method === "POST" && r.path === "/graphql");
  if (!reads.some((r) => r.authorization === `Bearer ${TOKEN}`)) fail("the issue was not read from GitHub with the project's token");
  say("an agent's create_worktree read issue #7 with the project's token");
  const dir = row.directory.startsWith("/") ? row.directory : `${clonePath}/.claude/worktrees/${row.directory}`;
  // #2255: the session's own `git commit` (an empty commit, as the session's git would, with its own
  // environment: no identity is passed in) and `git push` to the fake GitHub, which takes the session's
  // credential helper for its host as the stand-in CLI's push below does.
  const act = String.raw`
    helper=$(printf '%s\n' "$@" | sed -n 's/^GIT_CONFIG_VALUE_[0-9]*=\(!.* git-credential\)$/\1/p' | head -n 1)
    if env -i "$@" git commit -q --allow-empty -m "an MCP session's commit" >/tmp/mcp-commit.log 2>&1; then
      echo "commit=$(env -i "$@" git log -1 --format='%an <%ae>|%cn <%ce>')"
    else echo "commit=failed: $(tail -n 1 /tmp/mcp-commit.log)"; fi
    if env -i "$@" git -c url.http://fake-github:8080/.insteadOf=https://github.com/ -c "credential.http://fake-github:8080.helper=$helper" -c credential.http://fake-github:8080.useHttpPath=true push -q origin HEAD:refs/heads/${MCP_PUSHED} >/tmp/mcp-push.log 2>&1; then echo push=ok; else echo "push=failed: $(tail -n 1 /tmp/mcp-push.log)"; fi`;
  const creds = await until("the agent-made session's process", async () => credentialsIn(dir, act));
  assertCredentials(creds, "in a session an agent started over MCP");
  say("the session an agent started over MCP has the project's token in its gh and git, `gh auth status` passes and git has the project's author");
  const authorship = `${AUTHOR.name} <${AUTHOR.email}>`;
  if (creds.commit !== `${authorship}|${authorship}`) fail(`in a session an agent started over MCP, git commit did not give the project's author: ${JSON.stringify(creds.commit)}`);
  if (creds.push !== "ok") fail(`in a session an agent started over MCP, git push failed: ${creds.push.replaceAll(TOKEN, "<token>")}`);
  const mcpPushes = JSON.parse(execFileSync("kubectl", ["--context", process.env.ctx, "-n", process.env.ns, "get", "--raw",
    `/api/v1/namespaces/${process.env.ns}/services/fake-github:8080/proxy/__pushes`], { encoding: "utf8" }));
  const mcpPush = mcpPushes.findLast((p) => p.ref === `refs/heads/${MCP_PUSHED}`);
  if (!mcpPush) fail(`the fake GitHub received no push of ${MCP_PUSHED} from the MCP-started session: ${JSON.stringify(mcpPushes)}`);
  if (mcpPush.repo !== "octo/repo" || mcpPush.token !== TOKEN) fail(`the MCP-started session's push reached the fake GitHub as ${JSON.stringify({ ...mcpPush, token: mcpPush.token === TOKEN ? "<token>" : "another token" })}, not octo/repo with the project's token`);
  say("the session an agent started over MCP committed as the project's author and pushed with the project's token");
  if (row.session) await conn.ask({ type: "end_session", daemon, session: row.session });
}

// The scripted session in the worktree: commit and push, as the session's git does.
const pusher = ok(await conn.ask({ type: "create_session", daemon, project, location: work.location, kind: { provider: "claude_code" }, structured: false }), "create_session (scripted)");
ok(await conn.ask({ type: "open_terminal", daemon, session: pusher.session }), "open_terminal (scripted)");
const pushedLine = await until("the scripted session's push", async () => {
  const text = plain(terminalText(pusher.session));
  if (text.includes("fake-claude: push failed")) fail(`the push from the session failed:\n${text}`);
  return /fake-claude: pushed ([0-9a-f]{40})/.exec(text)?.[1];
});
const worktree = inDaemon(`git -C ${clonePath} worktree list --porcelain | awk '/^worktree /{p=substr($0,10)} /^branch refs\\/heads\\/${BRANCH}$/{print p}'`).trim();
if (!worktree) fail(`no worktree on ${BRANCH} under ${clonePath}`);
const head = inDaemon(`cd ${worktree} && git rev-parse HEAD`).trim();
if (head !== pushedLine) fail(`the worktree is at ${head}, the session pushed ${pushedLine}`);
const pushes = JSON.parse(execFileSync("kubectl", ["--context", process.env.ctx, "-n", process.env.ns, "get", "--raw",
  `/api/v1/namespaces/${process.env.ns}/services/fake-github:8080/proxy/__pushes`], { encoding: "utf8" }));
const got = pushes.findLast((p) => p.ref === `refs/heads/${PUSHED}`);
if (!got) fail(`the fake GitHub received no push of ${PUSHED}: ${JSON.stringify(pushes)}`);
if (got.repo !== "octo/repo" || got.commit !== head) fail(`the fake GitHub received ${JSON.stringify(got)}, not ${head} of octo/repo`);
if (got.token !== TOKEN) fail("the push carried a token other than the project's");
const dirty = inDaemon(`cd ${worktree} && git status --porcelain | grep -v '^?? .claude' || true`).trim();
if (dirty) fail(`the worktree is not clean after the push:\n${dirty}`);
const ahead = inDaemon(`cd ${worktree} && git rev-list --count origin/${PUSHED}..HEAD`).trim();
if (ahead !== "0") fail(`the worktree is ${ahead} commits ahead of what was pushed`);
say(`${BRANCH}: a session committed ${head.slice(0, 7)} and pushed it as ${PUSHED} with the project's token; the worktree is clean and ahead 0`);
ok(await conn.ask({ type: "end_session", daemon, session: pusher.session }), "end_session (scripted)");
if (process.env.MICOLD_PROBE_STOP_AFTER === "push") { say("ok (stopped after the push flow)"); process.exit(0); }

// ---- The web client's API (#2120) ----
const expect = (cond, what) => { if (!cond) fail(`API: ${what}`); };
const call = async (body) => ok(await conn.ask(body), body.type);
// Sessions: listed, content readable, renamed.
const listed = await call({ type: "list_sessions" });
expect(listed.type === "sessions" && listed.rows.some((s) => s.id === session), `list_sessions lacks ${session}: ${JSON.stringify(listed)}`);
const content = await conn.ask({ type: "read_session", daemon, project, session }); // a terminal session has no structured content
expect(content.type === "error" && content.code === "terminal_not_supported", `read_session of a terminal session answered ${JSON.stringify(content)}`);
const rootRename = await conn.ask({ type: "rename_session", daemon, session, name: "api probe" }); // the root has no location to name
expect(rootRename.type === "error", `rename_session of a root session answered ${JSON.stringify(rootRename)}`);
say("API: list_sessions, a refused read_session, a refused rename_session");

// The issue list (#2126 FR-021, M10): read through the orchestrator from the fake GitHub with the
// project's token; before #2126 the daemon image had no `gh` and this read failed.
const issuesWere = (await call({ type: "get_settings", daemon })).settings.github_issues;
await call({ type: "update_settings", daemon, github_issues: true });
const issues = await call({ type: "list_issues", daemon, project });
expect(issues.type === "issues" && issues.total_open === 2 && issues.issues.some((i) => i.number === 7),
  `list_issues: ${JSON.stringify(issues)}`);
await call({ type: "update_settings", daemon, github_issues: issuesWere });
say("API: list_issues lists the fake GitHub's two open issues");

// Branches and a worktree on a new branch, which the next snapshot lists as a location.
const branches = await call({ type: "list_branches", daemon, project });
expect(branches.type === "branches" && branches.rows.some((b) => b.name === "main" && b.blocked), `list_branches: ${JSON.stringify(branches)}`);
// A unique branch: a carried stack (the upgrade e2e) keeps the worktrees of an earlier probe.
const apiBranch = `api-probe-${Date.now().toString(36)}`;
const wt = await call({ type: "create_worktree", daemon, project, branch: apiBranch, from: "new" });
expect(wt.type === "worktree_created", `create_worktree answered ${JSON.stringify(wt)}`);
const snap = await connect();
const seen = ok(await snap.ask({ type: "subscribe" }), "subscribe");
snap.close();
expect(seen.snapshot.locations.some((l) => l.id === wt.location && l.branch === apiBranch), `the snapshot lacks the worktree ${wt.location}`);
expect((await call({ type: "list_changes", daemon, project, location: wt.location })).files.length === 0, "a fresh worktree has changes");
const inWt = await call({ type: "create_session", daemon, project, location: wt.location, kind: { provider: "claude_code" } });
expect((await call({ type: "rename_session", daemon, session: inWt.session, name: "api probe" })).type === "ok", "rename_session of a worktree session was not ok");
const renamed = (await call({ type: "list_sessions" })).rows.find((s) => s.id === inWt.session);
expect(renamed?.display_name === "api probe", `the rename is not listed: ${JSON.stringify(renamed)}`);
await call({ type: "end_session", daemon, session: inWt.session });
say(`API: list_branches, create_worktree (${wt.location}), a clean worktree, create_session and rename_session in it`);

// Settings: read, flip one, read it back, put it back.
const before = (await call({ type: "get_settings", daemon })).settings;
const flipped = (await call({ type: "update_settings", daemon, notifications: !before.notifications })).settings;
expect(flipped.notifications === !before.notifications, `update_settings did not change notifications: ${JSON.stringify(flipped)}`);
expect((await call({ type: "get_settings", daemon })).settings.notifications === flipped.notifications, "get_settings does not show the change");
await call({ type: "update_settings", daemon, notifications: before.notifications });
say("API: get_settings, update_settings");

// Changes and review on the cloned root: one edited file, one untracked.
// #2657: from a clean README.md and no notes.txt: on a stack carried from the old layout the old probe left both.
inDaemon(`cd ${clonePath} && git checkout -q -- README.md && rm -f notes.txt && echo "an added line" >>README.md && echo new >notes.txt`);
const changes = await call({ type: "list_changes", daemon, project, location });
const byPath = Object.fromEntries(changes.files.map((f) => [f.path, f]));
expect(byPath["README.md"] && byPath["README.md"].added === 1 && !byPath["README.md"].untracked, `list_changes README.md: ${JSON.stringify(changes.files)}`);
expect(byPath["notes.txt"]?.untracked === true, `list_changes notes.txt: ${JSON.stringify(changes.files)}`);
const diff = await call({ type: "file_diff", daemon, project, location, path: "README.md" });
expect(diff.type === "file_diff" && JSON.stringify(diff.diff).includes("an added line"), `file_diff lacks the added line: ${JSON.stringify(diff)}`);
// #2657: counted from what the location had: a stack carried from the old layout keeps the old probe's review.
const reviewBefore = await call({ type: "get_review", daemon, project, location });
const commented = await call({ type: "edit_review", daemon, project, location, edit: { kind: "add", path: "README.md", side: "new", start: 2, end: 2, quote: ["an added line"], text: "api probe comment" } });
expect(commented.comments.some((c) => c.text === "api probe comment" && c.status === "draft"), `edit_review: ${JSON.stringify(commented)}`);
const marked = await call({ type: "set_reviewed", daemon, project, location, path: "README.md", reviewed: true });
expect(marked.marks.some((m) => m.path === "README.md" && m.current === true), `set_reviewed: ${JSON.stringify(marked)}`);
const review = await call({ type: "get_review", daemon, project, location });
expect(review.comments.length === reviewBefore.comments.length + 1 && review.marks.filter((m) => m.path === "README.md").length === 1, `get_review: ${JSON.stringify(review)}`);
const refused = await conn.ask({ type: "list_changes", daemon, project, location: `${project}#no-such-dir` });
expect(refused.type === "error", `list_changes of an unknown location answered ${JSON.stringify(refused)}`);
say("API: list_changes, file_diff, edit_review, set_reviewed, get_review, a refused location");

// ---- Structured sessions' permission modes (#2206, FR-016) ----
// The launched process's command line, read from the daemon container, and the row the API lists.
const argvFiles = () => inDaemon("ls /tmp/fake-claude-argv.* 2>/dev/null || true").split("\n").filter(Boolean);
const argvOf = (file) => inDaemon(`cat ${file}`).split("\n").slice(0, -1);
const modeFlag = (argv) => {
  const i = argv.indexOf("--permission-mode");
  expect(i === argv.lastIndexOf("--permission-mode"), `--permission-mode twice: ${argv.join(" ")}`);
  return i < 0 ? null : argv[i + 1];
};
const rowOf = async (id) => (await call({ type: "list_sessions" })).rows.find((s) => s.id === id);
/** Creates a session as a client does, and reads the command line of the process the daemon launched. */
const launch = async (body) => {
  const known = new Set(argvFiles());
  const made = await call({ type: "create_session", daemon, project, location, kind: { provider: "claude_code" }, ...body });
  const file = await until("the launched command line", async () => argvFiles().find((f) => !known.has(f)));
  return { session: made.session, file, argv: argvOf(file) };
};
const structured = { structured: true };

// Auto: the real CLI parses the flags and stays up, and its own report of the mode is the row's.
const auto = await launch({ ...structured, permission_mode: "auto" });
expect(modeFlag(auto.argv) === "auto", `an Auto session was launched with ${JSON.stringify(auto.argv)}, not --permission-mode auto`);
expect(auto.argv.includes("--permission-prompt-tool"), `the prompt tool is missing: ${auto.argv.join(" ")}`);
await sleep(3000);
const alive = inDaemon(`[ -d /proc/${auto.file.split(".").pop()} ] && echo alive || echo exited`).trim();
expect(alive === "alive", `the real claude exited at the launch of ${auto.argv.join(" ")}`);
const autoRow = await until("the Auto session's mode", async () => {
  const row = await rowOf(auto.session);
  const kept = row?.permission_mode === "auto" && !row.auto_unavailable;
  const fellBack = row?.permission_mode === "default" && row.auto_unavailable === true; // the CLI's own fallback
  return kept || fellBack ? row : undefined;
});
say(`API: an Auto session launched --permission-mode auto; shown ${autoRow.permission_mode}${autoRow.auto_unavailable ? " (the real CLI fell back: auto_unavailable)" : ""}`);

// A create that names no mode starts in Auto too (FR-005, FR-016, US5 s1): this fails on a build whose
// absent-mode default is still Default. The real CLI's own fallback is accepted as for the explicit Auto.
const none = await launch({ ...structured });
expect(modeFlag(none.argv) === "auto", `a create naming no mode was launched with ${JSON.stringify(none.argv)}, not --permission-mode auto`);
const noneRow = await until("the no-mode session's mode", async () => {
  const row = await rowOf(none.session);
  const kept = row?.permission_mode === "auto" && !row.auto_unavailable;
  const fellBack = row?.permission_mode === "default" && row.auto_unavailable === true;
  return kept || fellBack ? row : undefined;
});
say(`API: a create naming no mode launched --permission-mode auto; shown ${noneRow.permission_mode}${noneRow.auto_unavailable ? " (the real CLI fell back: auto_unavailable)" : ""}`);

const dflt = await launch({ ...structured, permission_mode: "default" });
expect(modeFlag(dflt.argv) === null, `a Default session was launched with ${JSON.stringify(dflt.argv)}`);
expect((await rowOf(dflt.session))?.permission_mode === "default", `the Default row: ${JSON.stringify(await rowOf(dflt.session))}`);
const plan = await launch({ ...structured, permission_mode: "plan" });
expect(modeFlag(plan.argv) === "plan", `a Plan session was launched with ${JSON.stringify(plan.argv)}`);
expect((await rowOf(plan.session))?.permission_mode === "plan", `the Plan row: ${JSON.stringify(await rowOf(plan.session))}`);
say("API: create_session in Default (no flag) and in Plan (--permission-mode plan)");

// A switch of the Auto session to Default reaches the real CLI, which answers it.
await until("set_permission_mode default", async () => {
  const r = await conn.ask({ type: "set_permission_mode", daemon, session: auto.session, mode: "default" });
  return r.type === "ok" ? r : undefined;
});
await until("the switched row", async () => ((await rowOf(auto.session))?.permission_mode === "default" ? true : undefined));
say("API: set_permission_mode default on the Auto session");

// A terminal session has no mode: no flag, and a mode on its create is refused.
const terminal = await launch({ structured: false }); // structured is the default (#2225)
expect(modeFlag(terminal.argv) === null, `a terminal session was launched with ${JSON.stringify(terminal.argv)}`);
const modeOnTerminal = await conn.ask({ type: "create_session", daemon, project, location, kind: { provider: "claude_code" }, structured: false, permission_mode: "plan" });
expect(modeOnTerminal.type === "error" && modeOnTerminal.reason === "not_structured", `a mode on a terminal create answered ${JSON.stringify(modeOnTerminal)}`);
say("API: a terminal create launches no --permission-mode and refuses a permission_mode");
for (const s of [auto, none, dflt, plan, terminal]) await call({ type: "end_session", daemon, session: s.session });

ok(await conn.ask({ type: "end_session", daemon, session }), "end_session");
conn.close();
say("ok");
process.exit(0);
JS
