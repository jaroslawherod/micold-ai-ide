#!/usr/bin/env bash
# Shards `upgrade-a`, `upgrade-b` and `upgrade-c` of CI's `kube-prod-e2e` (#2657 M2, FR-020..FR-027, contracts/e2e-inventory.md): a real sidecar-layout local
# stack, started by the previous release's script (deploy/e2e/previous-local-stack/, kept as a fixture), carried over in place
# by the new `up` (scripts/local-stack.sh, scripts/lib/local-stack-migrate.sh). Rows (scripts/e2e-inventory.txt):
#   S5  the migration's script suite (stub tools, no cluster)
#   M1  the old stack is real: a sidecar release, postgres/, orchestrator/ and daemon-<i>/ in the data directory (3 daemons, for M7)
#   M2  the old stack is given state: the demo project and sessions, a scripted session that pushes, an uncommitted change,
#       a sign-in marker in each daemon's HOME, a marker row; the project, session and daemon lists recorded
#   M3  the new `up` runs on (a) the cluster running; M3b: (b) the cluster kept with its node stopped, (c) only the data directory
#   M4  the carried state equals the recorded one; a session starts in the carried stack and pushes
#   M5  the old paths' digests are unchanged and nothing old is removed
#   M6  stopped after each phase (MICOLD_LOCAL_MIGRATE_STOP_AFTER) and rerun; a further run changes nothing
#   M7  MICOLD_LOCAL_DAEMONS=2 on 3 old daemons: daemon-2 named in the summary and kept; 3 brings it over
#   M8  a failed verification (the carried lists altered, an unreadable daemon file, too little space): non-zero exit, the
#       check named, the new cluster deleted, the digests unchanged, and the previous script starts the old stack again
#   M9  remove-old-layout: refused on an unverified directory; after a verified one it removes only the old paths
# Split in three parts, one CI shard each, so that each stays within SC-008's 25 minutes (T037; measured on a recent main run:
# S5+M1+M2 4 min, M6..M9 and M3 (a) 8+1+1+2 min, M3 (b)+(c) 9 min, M8 9 min; the old stack with its state costs 4 min):
#   part a (shard upgrade-a): S5, M1, M2, M6, M3 (a), M4, M5, M7, M9: one chain on one data directory (M6 stops the carry-over
#     after each phase, M3 (a) finishes it, M4, M5 and M7 check what it carried, M9 removes the old layout), about 14 min
#   part b (shard upgrade-b): M3b, (b) and (c) of M3 on copies of the old stack's data; about 14 min
#   part c (shard upgrade-c): M8, the three seeded faults on copies of the old stack's data; about 14 min
# Parts b and c need the old stack with its state (M1, M2) as their start: they run the same steps, without a row of their own
# (the rows are part a's), instead of sharing the cluster, since each shard is its own runner; a data copy is taken the same way.
# MICOLD_E2E_PART=a|b|c runs one part (what CI does); unset runs a, b, then c, each as its own process on a new cluster.
# Each prints `check: <ID> ok|skip|FAILED`; the end compares them with the registry rows of the part. Needs what e2e-kind-local.sh needs, and
# passwordless sudo (the data directories hold files of the pods' users: copies, digests, the tmpfs of M8).
#   MICOLD_E2E_LOG_DIR  failure logs (target/e2e-logs/micold-local)

set -uo pipefail
ROOT="$(cd "$(dirname "$0")/.." && pwd)"
export MICOLD_LOCAL_DAEMONS="${MICOLD_LOCAL_DAEMONS:-2}" # the default is zero (#2809); the upgrade cases carry two daemons
PART="${MICOLD_E2E_PART:-all}"
case "$PART" in
  a | b | c) ;;
  all) rc=0; for PART in a b c; do MICOLD_E2E_PART="$PART" "$0" || rc=1; done; exit "$rc" ;;
  *) echo "e2e-kind-upgrade: MICOLD_E2E_PART must be a, b, c or unset, not '$PART'" >&2; exit 2 ;;
esac
SCRIPT_NAME=e2e-kind-upgrade
CLUSTER=micold-local
NS=micold
LOG_DIR="${MICOLD_E2E_LOG_DIR:-$ROOT/target/e2e-logs/$CLUSTER}"
OLD="$ROOT/deploy/e2e/previous-local-stack/local-stack-kind.sh"
# #2449: the start gate refuses a start while the runner load is above its limit (default `warn` until M5 of #2286 makes it `block`); the
# session probe must start sessions on a busy CI runner, so the carried stack keeps the `warn` pin.
export MICOLD_LOCAL_START_GATE=warn
# shellcheck source=e2e-kind-common.sh
. "$ROOT/scripts/e2e-kind-common.sh"
require_environment openssl node sudo

# row <part> <ID> <command...>: run_check when this run is that part; another part's row is not this run's business.
row() { local p="$1"; shift; [ "$PART" = "$p" ] || return 0; run_check "$@"; }

row a S5 env PATH="/usr/bin:/bin:$PATH" bash "$ROOT/scripts/tests/local-stack-migrate.test.sh" || exit 1

export MICOLD_LOCAL_FAKES=1 MICOLD_LOCAL_DEMO=1
API_PORT="${MICOLD_LOCAL_API_PORT:-8730}"
WORK="$(mktemp -d)"
DATA="$WORK/data"
LOG="$WORK/up.log"
REC="$WORK/recorded.json"
stack=""
rc=0
started=$SECONDS
note_rc() { [ "$rc" -ne 0 ] || rc="$1"; }
stop_stack() {
  [ -z "$stack" ] || { kill -TERM "-$stack" 2>/dev/null || kill -TERM "$stack" 2>/dev/null || true; wait "$stack" 2>/dev/null || true; }
  stack=""
}
trap 'e=$?; stop_stack; [ "$e" -eq 0 ] || collect_logs; kind delete cluster --name "$CLUSTER" >/dev/null 2>&1; sudo rm -rf "$WORK"; [ "$e" -eq 0 ] || e=1; finish_run "$e"' EXIT
kind delete cluster --name "$CLUSTER" >/dev/null 2>&1 || true

# start <script> <data> [env...]: a stack in its own session until its summary line (900 s); stays running.
start() {
  local script="$1" data="$2" t=$SECONDS
  shift 2
  : >"$LOG"
  env MICOLD_LOCAL_DATA_DIR="$data" "$@" setsid "$script" >"$LOG" 2>&1 </dev/null &
  stack=$!
  until grep -q "local-stack: orchestrator ws://" "$LOG"; do
    kill -0 "$stack" 2>/dev/null || { tail -n 40 "$LOG"; say "the stack exited"; stack=""; return 1; }
    [ $((SECONDS - t)) -lt 900 ] || { tail -n 40 "$LOG"; say "no summary in 900 s" >&2; stop_stack; return 1; }
    sleep 2
  done
  say "phase $(basename "$script") $((SECONDS - t))s"
}
# run_to_end <data> [env...]: the new `up` run to its exit (a stop point or a failure); sets up_rc.
run_to_end() {
  local data="$1"
  shift
  : >"$LOG"
  env MICOLD_LOCAL_DATA_DIR="$data" "$@" "$ROOT/scripts/local-stack.sh" >"$LOG" 2>&1 </dev/null
  up_rc=$?
  # A failed registry pull is not the stage's verdict: once more (the failed run deleted its cluster and rolled its state back).
  if [ "$up_rc" != 0 ] && [ "$up_rc" != 75 ] && image_pull_failed "$LOG"; then
    say "an image pull failed; running the stage again" >&2
    cp "$LOG" "$LOG.pull-failed"
    env MICOLD_LOCAL_DATA_DIR="$data" "$@" "$ROOT/scripts/local-stack.sh" >"$LOG" 2>&1 </dev/null
    up_rc=$?
  fi
}
new_up() { start "$ROOT/scripts/local-stack.sh" "$@"; }
old_up() { start "$OLD" "$@"; }

# digest <data>: one hash over the old paths (names, modes, owners, sizes, contents); sudo, the files are the pods' users'.
digest() {
  sudo sh -c 'cd "$1" && for p in postgres postgres-password orchestrator daemon-[0-9]*; do [ -e "$p" ] || continue;
    find "$p" -printf "%p %m %U %s\n"; find "$p" -type f -exec sha256sum {} +; done | LC_ALL=C sort | sha256sum' sh "$1" | cut -d' ' -f1
}
copy_data() { sudo cp -a "$1" "$2"; }
state() { sudo cat "$1/migration/state" 2>/dev/null || echo none; }

oldpsql() { k -n "$NS" exec "$NS-postgres-0" -c postgres -- psql -U micold -d micold -tAc "$1"; }
newpsql() {
  k -n "$NS" exec "$(k -n "$NS" get pod -l cnpg.io/cluster=micold-db,cnpg.io/instanceRole=primary -o name | head -1)" -c postgres -- psql -d app -tAc "$1"
}
LISTS="SELECT json_build_object(
  'projects', (SELECT coalesce(json_agg(json_build_object('id', id, 'name', name) ORDER BY id), '[]') FROM projects),
  'sessions', (SELECT coalesce(json_agg(json_build_object('id', id, 'daemon_id', daemon_id, 'project_id', project_id) ORDER BY id), '[]') FROM sessions),
  'daemons', (SELECT coalesce(json_agg(json_build_object('id', id, 'name', name) ORDER BY id), '[]') FROM daemons))"
# carried <online>: the client API's lists hold every recorded row (scripts/local-stack-verify.mjs) and the marker row is there.
carried() {
  node "$ROOT/scripts/local-stack-verify.mjs" --api "$API_PORT" --expected "$REC" --online "$1" \
    && [ "$(newpsql "SELECT v FROM e2e_marker")" = kept ]
}

# --- M1, M2: the old stack, with state ---------------------------------------------------------------------
m1() {
  old_up "$DATA" MICOLD_LOCAL_DAEMONS=3 || return 1
  k -n "$NS" get deployment "$NS-orchestrator" -o jsonpath='{.spec.template.spec.containers[*].name}' | grep -qw daemon-2 || { say "not a sidecar release" >&2; return 1; }
  local p
  for p in postgres orchestrator daemon-0 daemon-1 daemon-2; do sudo test -d "$DATA/$p" || { say "no $p/ in $DATA" >&2; return 1; }; done
}
# Parts b and c run M1 and M2 as their start, with no row of their own.
if [ "$PART" = a ]; then run_check M1 m1 || exit 1; else m1 || exit 1; fi
# The old orchestrator (the pin) writes only `daemons` of the dump's lists: its projects live in `project_registry`
# (keyed by identity) and its sessions in each daemon's catalog on the daemon's data volume, so the dump's `projects`
# and `sessions` may be empty. The probe's project is what M2 records of them, by identity.
PROBE_PROJECT="remote:github.com/octo/repo"
REGISTRY="SELECT coalesce(string_agg(identity, ',' ORDER BY identity), '') FROM project_registry"
m2() {
  local i out
  # The old stack's daemon-0 is a container of the orchestrator pod, not a pod of its own.
  env MICOLD_PROBE_TIMEOUT=180 MICOLD_PROBE_LAYOUT=sidecar "$ROOT/scripts/local-stack-session-probe.sh" || { say "the session probe failed on the old stack" >&2; return 1; }
  # M4 diagnostics (#2657): the old daemon's git env and its clones' origins, beside the new stack's.
  k -n "$NS" exec "deployment/$NS-orchestrator" -c daemon-0 -- sh -c 'env | grep -E "^(GIT_|MICOLD_GITHUB)" ; for g in $(find / -xdev -maxdepth 6 -name .git -path "*octo/repo*" 2>/dev/null); do echo "$g origin=$(git -C "$(dirname "$g")" config --get remote.origin.url)"; done' >&2 || true
  for i in 0 1 2; do
    k -n "$NS" exec "deployment/$NS-orchestrator" -c "daemon-$i" -- sh -c 'echo signed-in >"$HOME/.e2e-signin"' || { say "cannot write the sign-in marker in daemon-$i" >&2; return 1; }
  done
  # The uncommitted change: a file in a writable git worktree of daemon-0 on its data volume (the parent of its
  # HOME, $dir/home, which is what carries over). The old daemon clones under its catalog's clone_root there.
  # The path is kept relative to that volume, so M4 finds it whatever the new pod mounts it at.
  k -n "$NS" exec "deployment/$NS-orchestrator" -c daemon-0 -- sh -c \
    'v="$(dirname "$HOME")"; w=""; for g in $(find "$v" -maxdepth 8 -name .git 2>/dev/null); do
       d="${g%/.git}"; [ -w "$d" ] && { w="$d"; break; }; done
     [ -n "$w" ] || { echo "e2e-kind-upgrade: no writable git worktree under $v in daemon-0" >&2; exit 1; }
     echo uncommitted >"$w/e2e-uncommitted.txt" || { echo "e2e-kind-upgrade: cannot write in $w" >&2; exit 1; }
     printf %s "${w#"$v"/}" >"$HOME/.e2e-worktree" && echo "e2e-kind-upgrade: uncommitted change in $w"' || return 1
  # An uncommitted file in the old probe's session worktree, under the clone's .claude/worktrees (FR-021: the worktrees
  # of the clones are carried, not only the daemon's own; #2657 T036). Its name is kept for M4.
  k -n "$NS" exec "deployment/$NS-orchestrator" -c daemon-0 -- sh -c \
    'v="$(dirname "$HOME")"; w="$(find "$v/repos/octo/repo/.claude/worktrees" -maxdepth 1 -name "issue-probe-*" 2>/dev/null | head -n 1)"
     [ -n "$w" ] || { echo "e2e-kind-upgrade: no issue-probe-* worktree under $v/repos/octo/repo/.claude/worktrees" >&2; exit 1; }
     echo uncommitted >"$w/e2e-uncommitted-claude-worktree.txt" && basename "$w" >"$HOME/.e2e-probe-worktree"' || { say "cannot write in the old probe's .claude/worktrees worktree" >&2; return 1; }
  oldpsql "CREATE TABLE IF NOT EXISTS e2e_marker (v text); INSERT INTO e2e_marker VALUES ('kept')" >/dev/null || { say "cannot write the marker row in the old database" >&2; return 1; }
  oldpsql "$LISTS" >"$REC" || { say "cannot read the lists from the old database" >&2; return 1; }
  out="$(oldpsql "$REGISTRY")" || { say "cannot read project_registry from the old database" >&2; return 1; }
  printf '%s\n' "$out" >"$WORK/registry"
  case ",$out," in *",$PROBE_PROJECT,"*) ;; *) say "the old project_registry lacks $PROBE_PROJECT: [$out]" >&2; return 1 ;; esac
  node -e 'const r = JSON.parse(require("fs").readFileSync(process.argv[1])); const n = r.daemons.length; if (n < 3) { console.error(`e2e-kind-upgrade: the old database lists ${n} daemons, not 3: ${JSON.stringify(r.daemons)}`); process.exit(1); }' "$REC"
}
if [ "$PART" = a ]; then run_check M2 m2 || exit 1; else m2 || exit 1; fi
stop_stack # Ctrl+C keeps the old cluster running: case (a)

# The copies for (b), (c) and M8 are taken now; the old stack is quiet (its forwards stopped, its pods still up).
# Part a keeps one, the unverified directory M9's refusal uses.
case "$PART" in a) copies="m8-lists" ;; b) copies="b c" ;; c) copies="m8-lists m8-unreadable m8-space" ;; esac
for c in $copies; do copy_data "$DATA" "$WORK/$c"; done

# --- M3 (a), M5, M6, M7: the cluster running; stopped after each phase ---------------------------------------
digest_quiet=""
m6() {
  local p
  run_to_end "$DATA" MICOLD_LOCAL_DAEMONS=2 MICOLD_LOCAL_MIGRATE_STOP_AFTER=quiesced
  [ "$up_rc" = 75 ] && [ "$(state "$DATA")" = quiesced ] || { tail -n 30 "$LOG"; return 1; }
  digest_quiet="$(digest "$DATA")" # M5: at the quiesce boundary
  for p in copied dumped restored enrolled; do
    run_to_end "$DATA" MICOLD_LOCAL_DAEMONS=2 MICOLD_LOCAL_MIGRATE_STOP_AFTER="$p"
    [ "$up_rc" = 75 ] && [ "$(state "$DATA")" = "$p" ] || { tail -n 30 "$LOG"; say "stop after $p: exit $up_rc, state $(state "$DATA")" >&2; return 1; }
  done
}
row a M6 m6 || exit 1
m3a() { new_up "$DATA" MICOLD_LOCAL_DAEMONS=2 && [ "$(state "$DATA")" = verified ] && carried local-0,local-1 || { say "case (a): state $(state "$DATA")" >&2; return 1; }; }
row a M3 m3a || note_rc 1
m4() {
  local i
  carried local-0,local-1 || return 1
  for i in 0 1; do k -n "$NS" exec "micold-daemon-$i" -c daemon -- sh -c 'test -s "$HOME/.e2e-signin"' || { say "no sign-in marker in local-$i" >&2; return 1; }; done
  k -n "$NS" exec micold-daemon-0 -c daemon -- sh -c 'w="$(dirname "$HOME")/$(cat "$HOME/.e2e-worktree")"; test -s "$w/e2e-uncommitted.txt" || { echo "e2e-kind-upgrade: no e2e-uncommitted.txt in $w" >&2; exit 1; }' || { say "the uncommitted change is gone" >&2; return 1; }
  k -n "$NS" exec micold-daemon-0 -c daemon -- sh -c 'w="$(dirname "$HOME")/repos/octo/repo/.claude/worktrees/$(cat "$HOME/.e2e-probe-worktree")"; test -s "$w/e2e-uncommitted-claude-worktree.txt" || { echo "e2e-kind-upgrade: no uncommitted file in $w" >&2; exit 1; }' || { say "the uncommitted file of the old probe's .claude/worktrees worktree is gone" >&2; return 1; }
  [ "$(newpsql "$REGISTRY")" = "$(cat "$WORK/registry")" ] || { say "the new project_registry is [$(newpsql "$REGISTRY")], not the old [$(cat "$WORK/registry")]" >&2; return 1; }
  # The old orchestrator's token value files are all in the new one (a start on the empty database
  # before the restore deleted them, #2657 M4).
  local old_ids new_ids
  old_ids="$(sudo ls "$DATA/orchestrator/github-tokens" 2>/dev/null | sort)"
  new_ids="$(sudo ls "$DATA/orchestrator-pvc/github-tokens" 2>/dev/null | sort)"
  [ -n "$old_ids" ] && [ "$old_ids" = "$new_ids" ] || { say "token value files: old [$old_ids], new [$new_ids]" >&2; m4_diag; return 1; }
  # #2657 T036: the old probe's session, carried over (its worktree and Claude history are, FR-021) and resumed by the new
  # daemon pod, got its project's task (MICOLD_TASK_*), as a session restored by any restart does: its gh and git read the
  # token from the task socket.
  m4_carried_session_has_task || { say "the carried session was not resumed with its task env (MICOLD_TASK_*)" >&2; m4_diag; return 1; }
  # The probe ran once on the old stack (M2): its MCP worktree from issue #7 has a fixed branch, so that one
  # is removed here, after the carried state was checked above, for the probe to create it again.
  k -n "$NS" exec micold-daemon-0 -c daemon -- sh -c 'r=/var/lib/micold-daemon/repos/octo/repo; w="$(git -C "$r" worktree list --porcelain | awk "/^worktree /{p=substr(\$0,10)} /^branch refs\/heads\/fix\/7_slow-start\$/{print p}")"
    [ -z "$w" ] || git -C "$r" worktree remove --force "$w"; git -C "$r" branch -D fix/7_slow-start >/dev/null 2>&1 || true' || { say "cannot remove the old probe's fix/7_slow-start worktree" >&2; return 1; }
  env MICOLD_PROBE_TIMEOUT=180 "$ROOT/scripts/local-stack-session-probe.sh" || { say "the session probe failed on the carried stack" >&2; m4_diag; return 1; }
}
# m4_carried_session_has_task: a resumed session process (stream-json with --resume) runs in the old probe's worktree of daemon-0
# and its environment names the task socket. The daemon resumes a running carried session by itself; one it left idle gets a
# prompt through the client API, as the probe does (BUG-2216), which resumes it the same way.
m4_carried_session_has_task() {
  local round i
  for round in 1 2; do
    for i in $(seq 1 30); do
      k -n "$NS" exec micold-daemon-0 -c daemon -- sh -c 'for p in /proc/[0-9]*; do
        case "$(readlink $p/cwd 2>/dev/null)" in */.claude/worktrees/issue-probe-*) ;; *) continue ;; esac
        tr "\0" "\n" <$p/cmdline 2>/dev/null | grep -qx -e stream-json || continue
        tr "\0" "\n" <$p/cmdline | grep -qx -e --resume || continue
        tr "\0" "\n" <$p/environ 2>/dev/null | grep -q "^MICOLD_TASK_SOCK=." && exit 0
        echo "pid ${p#/proc/}: resumed with no MICOLD_TASK_SOCK" >&2; exit 3
      done; exit 1' && return 0
      [ $? -ne 3 ] || return 1
      sleep 2
    done
    [ "$round" = 1 ] && m4_prompt_carried_sessions
  done
  say "no resumed session process in the old probe's worktree within 120 s" >&2
  return 1
}
# m4_prompt_carried_sessions: a prompt to every carried structured session (the others refuse it).
m4_prompt_carried_sessions() {
  node --input-type=module - "$ROOT/scripts/local-stack-signin.mjs" "$API_PORT" <<'JS' || true
const [file, api] = process.argv.slice(2);
const { signIn, authFrame } = await import(file);
const ws = new WebSocket(`ws://127.0.0.1:${api}/api/ws`);
const waiting = new Map(); let next = 1;
await new Promise((res, rej) => { ws.onerror = () => rej(new Error("no websocket")); ws.onmessage = (m) => { const x = JSON.parse(m.data); const w = x.id !== undefined ? waiting.get(x.id) : undefined; if (w) { waiting.delete(x.id); w(x); } }; ws.onopen = async () => { ws.send(authFrame(await signIn(api))); res(); }; });
const ask = (body) => new Promise((res, rej) => { const id = next++; const t = setTimeout(() => rej(new Error(`no answer to ${body.type}`)), 30000); waiting.set(id, (m) => { clearTimeout(t); res(m); }); ws.send(JSON.stringify({ id, ...body })); });
// Session rows carry no daemon: the carried sessions are local-0's (daemon-0's volume).
const daemon = ((await ask({ type: "list_daemons" })).rows ?? []).find((d) => (d.name ?? d.id) === "local-0")?.id;
if (!daemon) console.error("e2e-kind-upgrade: no daemon local-0 to prompt the carried sessions on");
for (const r of daemon ? (await ask({ type: "list_sessions" })).rows ?? [] : []) {
  const a = await ask({ type: "send_prompt", daemon, session: r.id, text: "Reply with the single word OK." }).catch((e) => ({ type: "error", message: e.message }));
  console.error(`e2e-kind-upgrade: prompt to ${r.id}: ${a.type}${a.type === "error" ? ` ${a.code ?? ""} ${a.message ?? ""}` : ""}`);
}
ws.close();
JS
}
# What M4 needs to name a token gap in the job log (the uploaded logs are not always reachable).
m4_diag() {
  sudo ls -lnR "$DATA/orchestrator-pvc/github-tokens" "$DATA/orchestrator/github-tokens" >&2 || true
  newpsql "SELECT id, name, owner FROM github_tokens" >&2 || true
  newpsql "SELECT * FROM project_registry" >&2 || true
  newpsql "SELECT at, actor, action, target, detail FROM audit_log ORDER BY at DESC LIMIT 15" >&2 || true
  k -n "$NS" logs deployment/micold-orchestrator --all-containers --tail 600 2>&1 | grep -iE "token|task|hold|order|warn|error" | tail -60 >&2 || true
  # Each session process: its cwd, task host and socket, PATH head and its worktree's origin.
  k -n "$NS" exec micold-daemon-0 -c daemon -- sh -c 'for p in /proc/[0-9]*; do e="$(tr "\0" "\n" <$p/environ 2>/dev/null)"; printf "%s" "$e" | grep -q "^MICOLD_" || continue; c="$(readlink $p/cwd)"; echo "pid ${p#/proc/} cwd $c $(printf "%s\n" "$e" | grep -E "^(MICOLD_TASK_HOST|MICOLD_TASK_SOCK|GH_TOKEN|GH_HOST)=" | sed "s/^\(GH_TOKEN\)=.*/\1=<set>/" | tr "\n" " ") PATH=$(printf "%s\n" "$e" | sed -n "s/^PATH=//p" | cut -d: -f1-2) origin=$(git -C "$c" config --get remote.origin.url 2>&1)"; done' >&2 || true
  k -n "$NS" logs micold-daemon-0 -c daemon --tail 400 2>&1 | grep -iE "token|task|order|warn|error" | tail -40 >&2 || true
}
row a M4 m4 || note_rc 1
m5() {
  [ "$(digest "$DATA")" = "$digest_quiet" ] || { say "an old path changed" >&2; return 1; }
  sudo test ! -e "$DATA/$(sudo test -d "$DATA/postgres/18/docker" && echo postgres/18/docker || echo postgres)/postmaster.pid" || { say "a Postgres ran on the old postgres/" >&2; return 1; }
  ! k get pods -A -o jsonpath='{range .items[*]}{.spec.volumes[*].hostPath.path}{"\n"}{end}' | grep -q '/var/micold-local/postgres' || { say "a pod mounts the old postgres/" >&2; return 1; }
}
row a M5 m5 || note_rc 1
m7() {
  grep -q "old daemon-2 is not carried over" "$LOG" || { say "the summary does not name daemon-2" >&2; return 1; }
  [ "$(digest "$DATA")" = "$digest_quiet" ] || { say "an old path changed under the 2-daemon run" >&2; return 1; }
  # M6's last part too: a rerun with the same count changes nothing.
  local before; before="$(sudo cat "$DATA/migration/carried")"
  stop_stack; new_up "$DATA" MICOLD_LOCAL_DAEMONS=2 || return 1
  [ "$(sudo cat "$DATA/migration/carried")" = "$before" ] && ! grep -q "migration: carrying" "$LOG" || { say "a rerun carried something again" >&2; return 1; }
  stop_stack; new_up "$DATA" MICOLD_LOCAL_DAEMONS=3 || return 1
  grep -q "migration: carrying daemon-2 over" "$LOG" || { say "the 3-daemon run did not carry daemon-2 over" >&2; return 1; }
  carried local-0,local-1,local-2 || { say "daemon-2 is not carried" >&2; return 1; }
}
row a M7 m7 || note_rc 1

# --- M9: the removal (refused on an unverified copy first, then on the verified directory) ---------------------
m9() {
  local before
  # The removal takes the stack lock: the stack M7 left running is stopped first, and restarted at the end.
  stop_stack
  before="$(digest "$WORK/m8-lists")"
  ! MICOLD_LOCAL_DATA_DIR="$WORK/m8-lists" "$ROOT/scripts/local-stack.sh" remove-old-layout --yes </dev/null || { say "removed on an unverified directory" >&2; return 1; }
  [ "$(digest "$WORK/m8-lists")" = "$before" ] || { say "a refused removal changed the unverified directory" >&2; return 1; }
  # up and down never call the removal; only the remove-old-layout subcommand does.
  [ "$(grep -c 'migrate_remove_old' "$ROOT/scripts/local-stack-kind.sh")" = 1 ] || { say "migrate_remove_old is called outside remove-old-layout" >&2; return 1; }
  MICOLD_LOCAL_DATA_DIR="$DATA" "$ROOT/scripts/local-stack.sh" remove-old-layout </dev/null | grep -q 'dry run' || { say "remove-old-layout without --yes is not a dry run" >&2; return 1; }
  MICOLD_LOCAL_DATA_DIR="$DATA" "$ROOT/scripts/local-stack.sh" remove-old-layout --yes </dev/null || { say "remove-old-layout --yes failed on the verified directory" >&2; return 1; }
  local p
  for p in postgres postgres-password orchestrator daemon-0 daemon-1 daemon-2; do sudo test ! -e "$DATA/$p" || { say "$p is still there" >&2; return 1; }; done
  sudo test -e "$DATA/layout" || { say "the removal took the new layout" >&2; return 1; }
  new_up "$DATA" MICOLD_LOCAL_DAEMONS=3 && [ "$(state "$DATA")" = verified ] && carried local-0,local-1,local-2
}
row a M9 m9 || note_rc 1
stop_stack

# --- M3 (b) and (c): their own copies ---------------------------------------------------------------------------
m3bc() {
  "$ROOT/scripts/local-stack.sh" down </dev/null >/dev/null 2>&1 || true
  # Part b starts on the old stack's cluster (its data directory is $DATA, not the copies): it goes.
  kind delete cluster --name "$CLUSTER" >/dev/null 2>&1 || true
  # (b): the old stack on its copy, then its node stopped.
  old_up "$WORK/b" MICOLD_LOCAL_DAEMONS=3 || return 1
  stop_stack
  "${MICOLD_CONTAINER_RUNTIME:-docker}" stop "$CLUSTER-control-plane" >/dev/null || return 1
  new_up "$WORK/b" MICOLD_LOCAL_DAEMONS=2 && [ "$(state "$WORK/b")" = verified ] && carried local-0,local-1 || { say "case (b)" >&2; return 1; }
  stop_stack
  # (c): no cluster at all.
  kind delete cluster --name "$CLUSTER" >/dev/null 2>&1
  new_up "$WORK/c" MICOLD_LOCAL_DAEMONS=2 && [ "$(state "$WORK/c")" = verified ] && carried local-0,local-1 || { say "case (c)" >&2; return 1; }
  stop_stack
}
row b M3b m3bc || note_rc 1

# --- M8: three seeded faults; each fails, names its check, deletes the new cluster, leaves the old paths --------
# failed <data> <pattern>: the last run exited non-zero naming <pattern>, no cluster is left, the digest is $2's.
failed() {
  [ "$up_rc" != 0 ] && [ "$up_rc" != 75 ] && grep -q "migration failed at .*$2" "$LOG" && grep -q 'what to do:' "$LOG" || { tail -n 30 "$LOG"; say "no failure naming $2" >&2; return 1; }
  ! kind get clusters 2>/dev/null | grep -qx "$CLUSTER" || { say "the new cluster was left" >&2; return 1; }
  [ "$(digest "$1")" = "$3" ] || { say "an old path of $1 changed" >&2; return 1; }
}
m8() {
  local d sum used
  kind delete cluster --name "$CLUSTER" >/dev/null 2>&1
  # The carried lists altered: a project in the expectation the old database never held.
  d="$WORK/m8-lists"; sum="$(digest "$d")"
  run_to_end "$d" MICOLD_LOCAL_DAEMONS=2 MICOLD_LOCAL_MIGRATE_STOP_AFTER=dumped
  # The run to the dump must reach it: without this, the next line fails on a missing expected.json and the log is lost.
  [ "$up_rc" = 75 ] && [ "$(state "$d")" = dumped ] || { tail -n 40 "$LOG"; say "the run to the dump: exit $up_rc, state $(state "$d")" >&2; return 1; }
  sudo cp "$d/migration/expected.json" "$d/migration/expected.json.orig" || return 1
  sudo node -e 'const f = process.argv[1], fs = require("fs"); const r = JSON.parse(fs.readFileSync(f)); r.projects.push({ id: "00000000-0000-0000-0000-0000000e2e08", name: "e2e-altered" }); fs.writeFileSync(f, JSON.stringify(r))' "$d/migration/expected.json" || return 1
  run_to_end "$d" MICOLD_LOCAL_DAEMONS=2
  failed "$d" "verified" "$sum" || return 1
  [ "$(state "$d")" = dumped ] || { say "the state was not rolled back to dumped after the cluster went" >&2; return 1; }
  # Rerun after the failure (expectation restored): it restores again and ends verified.
  sudo cp "$d/migration/expected.json.orig" "$d/migration/expected.json" || return 1
  new_up "$d" MICOLD_LOCAL_DAEMONS=2 && [ "$(state "$d")" = verified ] && grep -q "migration: restored" "$LOG" || { tail -n 30 "$LOG"; say "a rerun after a failure at verified did not restore again and end verified" >&2; return 1; }
  stop_stack
  kind delete cluster --name "$CLUSTER" >/dev/null 2>&1
  # A daemon file unreadable.
  d="$WORK/m8-unreadable"
  sudo sh -c 'echo x >"$1/daemon-1/e2e-unreadable" && chmod 000 "$1/daemon-1/e2e-unreadable"' sh "$d"
  sum="$(digest "$d")"
  run_to_end "$d" MICOLD_LOCAL_DAEMONS=2
  failed "$d" "copy of daemon-1" "$sum" || return 1
  grep -q "UNREADABLE .*e2e-unreadable" "$LOG" || { say "the unreadable file is not named" >&2; return 1; }
  # Free space below the need: the directory on a tmpfs barely larger than it.
  d="$WORK/m8-space"
  used="$(sudo du -sm "$d" | cut -f1)"
  sudo mv "$d" "$d.src" && mkdir "$d" && sudo mount -t tmpfs -o "size=$((used + 64))m" tmpfs "$d" && sudo cp -a "$d.src/." "$d/" || return 1
  sum="$(digest "$d")"
  run_to_end "$d" MICOLD_LOCAL_DAEMONS=2
  failed "$d" "free space" "$sum" || { sudo umount "$d"; return 1; }
  sudo umount "$d"
  # The previous script starts the old stack on the old data, with the recorded lists.
  d="$WORK/m8-lists"
  old_up "$d" MICOLD_LOCAL_DAEMONS=3 || return 1
  node -e 'const [a, b] = process.argv.slice(1).map((s) => JSON.parse(s)); const ids = (r) => JSON.stringify([r.projects.map((p) => p.id), r.sessions.map((s) => s.id)]); process.exit(ids(a) === ids(b) ? 0 : 1)' \
    "$(cat "$REC")" "$(oldpsql "$LISTS")" || { say "the old stack lists other projects or sessions" >&2; return 1; }
  [ "$(oldpsql "$REGISTRY")" = "$(cat "$WORK/registry")" ] || { say "the old stack's project_registry changed" >&2; return 1; }
  stop_stack
}
row c M8 m8 || note_rc 1

compare_registry "upgrade-$PART" || note_rc 1
say "ok in $((SECONDS - started)) s"
exit "$rc"
