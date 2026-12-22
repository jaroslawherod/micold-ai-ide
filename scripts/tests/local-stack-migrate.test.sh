#!/usr/bin/env bash
# The carry-over of a sidecar-layout local stack (#2657 M2, row S5; contracts/data-layout-migration.md),
# with stub docker, kind, kubectl, helm and node on PATH recording their argv and every Job manifest
# applied: the helper Job templates (read-only /old, writes only through subPath, restore and row-delete
# as UID 70 and `app` in namespace micold with the Secret of that namespace, copy-pg handing the copy to
# UID 70), classification, the phase order, resume after a stop at each phase, the failure at each phase
# from `quiesced` on (the new cluster deleted, none deleted for a `preflight` failure), the space check,
# daemon-<i> at or above the count, a verified rerun, remove-old-layout, and the previous-release fixture.
# No cluster is needed; the live run is CI's `kube-prod-e2e` shard `upgrade`.

set -uo pipefail
ROOT="$(git -C "$(dirname "$0")" rev-parse --show-toplevel)"
SCRIPT="$ROOT/scripts/local-stack.sh"
JOBS="$ROOT/scripts/lib/local-stack-migrate-jobs.yaml"

failures=0
fail() { printf 'FAIL  %s\n' "$1"; failures=$((failures + 1)); }
pass() { printf 'ok    %s\n' "$1"; }
check() { local d="$1"; shift; if "$@"; then pass "$d"; else fail "$d"; fi; }

tmp="$(mktemp -d)"
chmod g-s "$tmp"
trap 'chmod -R u+rwx "$tmp" 2>/dev/null; rm -rf "$tmp"' EXIT
tmp="$(cd "$tmp" && pwd -P)"

# --- The Job templates (T021) ---------------------------------------------------------------------
# doc <job>: the template of one Job.
doc() { awk -v j="# job: $1" '$0 == j { on = 1 } on && /^---$/ { exit } on' "$JOBS"; }
for j in digest space copy copy-pg dump clean-pg restore row-delete remove; do
  [ -n "$(doc "$j")" ] || fail "no template for the $j Job"
done
for j in digest space copy copy-pg dump clean-pg; do
  t="$(doc "$j")"
  ro_ok=1
  # /old is the only whole-directory mount and it is readOnly; every other mount writes through a subPath.
  if printf '%s\n' "$t" | grep -q 'mountPath: /old' && ! printf '%s\n' "$t" | grep -q 'mountPath: /old, readOnly: true'; then ro_ok=0; fi
  printf '%s\n' "$t" | grep -E 'mountPath: /new' | grep -vq 'subPath:' && ro_ok=0
  printf '%s\n' "$t" | grep -qE 'mountPath: /(data|var)' && ro_ok=0
  check "the $j Job reads old paths only through the readOnly /old mount and writes only through subPath" [ "$ro_ok" = 1 ]
  printf '%s\n' "$t" | grep -q 'backoffLimit: 0' || fail "the $j Job retries"
done
for j in restore row-delete; do
  t="$(doc "$j")"
  check "the $j Job mounts only migration/ readOnly, no /old" bash -c '! grep -q "mountPath: /old" <<<"$1" && grep -q "mountPath: /new/migration, subPath: migration, readOnly: true" <<<"$1" && [ "$(grep -c "mountPath:" <<<"$1")" = 2 ]' _ "$t"
  check "the $j Job runs as UID 70 and connects as app with the Secret __CLUSTER__-app of its own namespace" bash -c 'grep -q "runAsUser: 70" <<<"$1" && grep -q "{name: PGUSER, value: app}" <<<"$1" && grep -q "secretName: __CLUSTER__-app" <<<"$1" && grep -q "namespace: __NS__" <<<"$1"' _ "$t"
  check "the $j Job takes no password from argv or env" bash -c '! grep -qiE "PGPASSWORD|password=" <<<"$1"' _ "$t"
done
t="$(doc restore)"
check "restore drops and recreates schema public, restores in one transaction and checks digests and ownership" bash -c 'grep -q "DROP SCHEMA public CASCADE" <<<"$1" && grep -q -- "--single-transaction -f /new/migration/dump.sql" <<<"$1" && grep -q "cmp -s /new/migration/digests.old" <<<"$1" && grep -q "pg_get_userbyid(c.relowner) <> .app." <<<"$1"' _ "$t"
t="$(doc copy-pg)"
check "copy-pg leaves pgdata-copy and migration/ writable by UID 70" bash -c 'grep -q "chown -R 70:70 /new/migration/pgdata-copy" <<<"$1" && grep -q "chgrp 70 /new/migration" <<<"$1" && grep -q "chmod 0770 /new/migration" <<<"$1"' _ "$t"
t="$(doc dump)"
check "dump runs as UID 70 on the copy, socket only, and writes dump.sql only after it loads with equal digests" bash -c 'grep -q "runAsUser: 70" <<<"$1" && grep -q "listen_addresses= " <<<"$1" && grep -q "pg_dump -d micold --no-owner --no-privileges" <<<"$1" && grep -q "cmp -s digests.old digests.check" <<<"$1" && grep -q "mv dump.sql.tmp dump.sql" <<<"$1"' _ "$t"
check "dump records project_registry's identities and names in expected.json (FR-021: the old orchestrator's projects)" bash -c 'grep -q "to_regclass(.public.project_registry.)" <<<"$1" && grep -q "json_build_object(.identity., identity, .name., name) ORDER BY identity), .\[\].) FROM project_registry" <<<"$1" && grep -q "'"'"'registry'"'"', \$registry" <<<"$1"' _ "$t"
t="$(doc copy)"
check "copy rejects a file its owner cannot read, per file, though it runs as root" bash -c 'grep -q "find \"\$src\" ! -type l ! -perm -u=r" <<<"$1" && grep -q "printf .%s\\\\n. \"\$bad\" | sed .s/^/UNREADABLE /." <<<"$1"' _ "$t"
check "the templates substitute names only (no placeholder for a secret)" bash -c '! grep -oE "__[A-Z]+__" "$1" | sort -u | grep -vxE "__(NAME|NS|IMAGE|SRC|DST|OUT|EXCL|PATHS|CLUSTER|DAEMON)__"' _ "$JOBS"

# --- Stubs ------------------------------------------------------------------------------------------
mkdir "$tmp/bin" "$tmp/run"
for tool in docker kind kubectl helm node; do
  cat >"$tmp/bin/$tool" <<STUB
#!/usr/bin/env bash
echo "$tool \$*" >>"\$STUB_LOG"
case "$tool \$*" in
  "kind get clusters") [ -e "\$STUB_LOG.cluster" ] && echo micold-local; true ;;
  "kind create cluster"*) touch "\$STUB_LOG.cluster" ;;
  "kind delete cluster"*) rm -f "\$STUB_LOG.cluster" ;;
  # A Job manifest: kept in order, so the test reads what was applied.
  "kubectl"*"apply -f -") f="\$(mktemp "\$STUB_LOG.apply.XXXXXX")"; cat >"\$f"; n=\$(ls "\$STUB_LOG".m.* 2>/dev/null | wc -l); mv "\$f" "\$STUB_LOG.m.\$(printf %03d "\$n")" ;;
  kubectl*"get job "*) name="\$(printf '%s\n' "\$*" | sed 's/.*get job \([^ ]*\).*/\1/')"
    case "\$name" in *"\${STUB_JOB_FAIL:-none}"*) echo "0 1" ;; *"\${STUB_POD_STUCK:-none}"*) echo " " ;; *) echo "1 0" ;; esac ;;
  kubectl*"get pod -l job-name="*) name="\$(printf '%s\n' "\$*" | sed 's/.*job-name=\([^ ]*\).*/\1/')"
    case "\$name" in *"\${STUB_POD_STUCK:-none}"*) echo "CreateContainerError: failed to create containerd container: content digest sha256:abc: not found" ;; esac ;;
  kubectl*"logs job/"*space*) echo "SPACE \${STUB_SPACE:-need_kb=100 have_kb=99999999}" ;;
  kubectl*"logs "*) echo "stub log" ;;
  "kubectl"*"get pod -l cnpg.io/cluster=micold-db"*) echo pod/micold-db-1 ;;
  "kubectl"*"create secret"*) echo "kind: Secret" ;;
  "node "*local-stack-verify*) [ -z "\${STUB_VERIFY_FAIL:-}" ] || { echo "\${STUB_VERIFY_MSG:-missing session s2}"; exit 1; } ;;
  "node "*) echo '{"kind":"Secret"}' ;;
  # A forward that ends at once ends the stack after its summary.
  kubectl*port-forward*) exit 0 ;;
  kubectl*"auth local-link"*) echo stub-link-token ;;
  "docker inspect -f {{.State.Running}}"*) printf '%s\n' "\${STUB_RUNNING:-true}" ;;
  "docker inspect"*) printf '/var/micold-local=%s\n' "\$STUB_DATA" ;;
  "docker image inspect"*|"docker pull"*) [ -z "\${STUB_NO_IMAGE:-}" ] || exit 1 ;;
  *"crictl images") printf 'docker.io/library/micold-orchestrator  local  1  1MB\ndocker.io/library/micold-web  local  2  1MB\ndocker.io/library/micold-daemon  local  3  1MB\n' ;;
esac
exit 0
STUB
  chmod +x "$tmp/bin/$tool"
done
base="$tmp/base"; mkdir "$base"
for t in bash env awk seq sleep cat grep mkdir mktemp rm kill dirname git setsid printf pkill timeout flock sed chmod cp od tr stat head ls unlink ln openssl date mv find sort touch wc basename tail id uname cmp df du diff; do
  p="$(type -P "$t")" && ln -s "$p" "$base/$t"
done
mkdir "$tmp/manifests"; echo "kind: Namespace" >"$tmp/manifests/cloudnative-pg.yaml"
api=28730; web=28731
# run <log> <data> [env...] [-- args]: one foreground run that TERMs itself once the stack is up.
run() {
  local log="$1" data="$2"; shift 2
  local args=()
  : >"$log"; rm -f "$log".m.*
  [ -e "$tmp/cluster.$(basename "$data")" ] && touch "$log.cluster"
  env -i PATH="$tmp/bin:$base" HOME="$tmp" XDG_RUNTIME_DIR="$tmp/run" STUB_LOG="$log" MICOLD_LOCAL_DAEMONS=2 STUB_DATA="$data" \
    KUBE_MANIFESTS_DEST="$tmp/manifests" MICOLD_LOCAL_API_PORT=$api MICOLD_LOCAL_WEB_PORT=$web MICOLD_LOCAL_DATA_DIR="$data" \
    "$@" timeout 60 "$SCRIPT" ${RUN_ARGS:-} >"$log.out" 2>&1
  local rc=$?
  if [ -e "$log.cluster" ]; then touch "$tmp/cluster.$(basename "$data")"; else rm -f "$tmp/cluster.$(basename "$data")"; fi
  return $rc
}
# mk_old <dir> [daemons]: a sidecar-layout data directory as the previous script leaves it.
mk_old() {
  rm -rf "$1"; rm -f "$tmp/cluster.$(basename "$1")"
  mkdir -p "$1/postgres/18/docker" "$1/orchestrator"; echo 18 >"$1/postgres/18/docker/PG_VERSION"
  echo pw >"$1/postgres-password"; chmod 600 "$1/postgres-password"
  local i
  for i in $(seq 0 $((${2:-2} - 1))); do mkdir -p "$1/daemon-$i/home"; echo "id = 'local-$i'" >"$1/daemon-$i/daemon.toml"; echo signed >"$1/daemon-$i/home/.claude.json"; done
  chmod 700 "$1"
}
snapshot_old() { (cd "$1" && find postgres postgres-password orchestrator daemon-[0-9]* -printf '%p %m %s %T@\n' 2>/dev/null | sort); }
jobs_of() { cat "$1".m.* 2>/dev/null | sed -n 's/^metadata: {name: \(mig-[a-z-]*[a-z]\)-[0-9]*,.*/\1/p'; }
manifest() { grep -l "micold.dev/migrate: $2}" "$1".m.* 2>/dev/null | head -1; }
state() { cat "$1/migration/state" 2>/dev/null || echo none; }
export -f jobs_of manifest state snapshot_old

# --- Classification (a pure function of the listing) -------------------------------------------------
# shellcheck source=../lib/local-stack-migrate.sh
. "$ROOT/scripts/lib/local-stack-migrate.sh"
c="$tmp/class"
mkdir -p "$c/empty" "$c/new" "$c/pw" "$c/dm/daemon-0" "$c/pg/postgres/18/docker" "$c/both/postgres/18/docker" "$c/foreign" "$c/partial/orchestrator"
touch "$c/empty/.probe.x"; echo pods-v1 >"$c/new/layout"; echo x >"$c/pw/postgres-password"; echo x >"$c/dm/daemon-0/daemon.toml"
echo 18 >"$c/pg/postgres/18/docker/PG_VERSION"; echo 18 >"$c/both/postgres/18/docker/PG_VERSION"; echo pods-v1 >"$c/both/layout"; echo hi >"$c/foreign/notes"
for pair in empty:empty new:new pw:old dm:old pg:old both:both foreign:foreign partial:foreign; do
  check "classify ${pair%%:*} is ${pair#*:}" [ "$(migrate_classify "$c/${pair%%:*}")" = "${pair#*:}" ]
done

# The postgres image keeps PGDATA 0700 under its own UID: the invoking user cannot see PG_VERSION (#2657 M6).
# pglocked_ok: the sourced helpers run in this shell (a `bash -c` child would not see them).
pglocked_ok() { [ "$(migrate_pgdata "$c/pglocked")" = postgres/18/docker ] && migrate_has_pgdata "$c/pglocked"; }
if [ "$(id -u)" != 0 ]; then
  mkdir -p "$c/pglocked/postgres/18/docker"; echo 18 >"$c/pglocked/postgres/18/docker/PG_VERSION"; chmod 000 "$c/pglocked/postgres/18/docker"
  check "classify pglocked (unsearchable postgres/18/docker) is old" [ "$(migrate_classify "$c/pglocked")" = old ]
  check "an unsearchable postgres/18/docker is the PGDATA and holds a database" pglocked_ok
  mkdir -p "$c/dmlocked/daemon-0"; echo x >"$c/dmlocked/daemon-0/daemon.toml"; chmod 000 "$c/dmlocked/daemon-0"
  check "classify dmlocked (unsearchable daemon-0) is old" [ "$(migrate_classify "$c/dmlocked")" = old ]
  check "an unsearchable daemon-0 counts as holding daemon.toml" migrate_has_daemon_toml "$c/dmlocked/daemon-0"
  d="$tmp/pglocked"; mk_old "$d"; chmod 000 "$d/postgres/18/docker"
  run "$tmp/pglocked.log" "$d"; rc=$?
  check "a carry-over with an unsearchable postgres/18/docker passes preflight and copies postgres/18/docker" \
    bash -c '[ "$1" = 0 ] && cat "$2".m.* | grep -q "postgres/18/docker"' _ "$rc" "$tmp/pglocked.log"
  [ "$rc" = 0 ] || cat "$tmp/pglocked.log.out"
  chmod 700 "$d/postgres/18/docker" "$c/pglocked/postgres/18/docker"
fi

# --- A full carry-over from a running old cluster ----------------------------------------------------
d="$tmp/full"; mk_old "$d"; touch "$tmp/cluster.full"
before="$(snapshot_old "$d")"
run "$tmp/full.log" "$d"; rc=$?
l="$tmp/full.log"
check "the carry-over ends at the summary (exit 0, state verified)" [ "$rc" = 0 ] && [ "$(state "$d")" = verified ]
[ "$rc" = 0 ] || cat "$l.out"
check "the old workloads are scaled to zero before the old cluster is deleted" bash -c 'a=$(grep -n "scale deployment --all --replicas=0" "$1" | head -1 | cut -d: -f1); b=$(grep -n "kind delete cluster --name micold-local" "$1" | head -1 | cut -d: -f1); [ -n "$a" ] && [ -n "$b" ] && [ "$a" -lt "$b" ]' _ "$l"
order="$(jobs_of "$l" | tr '\n' ' ')"
check "the Jobs run in phase order (digest, space, copies, copy-pg, dump, clean-pg, remove stale enrollments, restore, digest): $order" \
  bash -c '[[ "$1" =~ ^mig-digest\ mig-space\ mig-copy\ mig-copy\ mig-copy\ mig-copy-pg\ mig-dump\ mig-clean-pg\ mig-remove\ mig-restore\ mig-digest\ $ ]]' _ "$order"
# The image smoke test of M1 runs the daemon image; nothing runs the helper image or mounts the data.
check "no migration step runs a container on the host" bash -c '! grep "^docker run" "$1" | grep -qE "postgres|$2"' _ "$l" "$d"
check "the old paths are unchanged" [ "$(snapshot_old "$d")" = "$before" ]
m="$(manifest "$l" restore)"
check "the restore Job runs in namespace micold against micold-db" bash -c 'grep -q "namespace: micold," "$1" && grep -q "secretName: micold-db-app" "$1"' _ "$m"
check "prior restore and row-delete Jobs are deleted by label before the restore and at verified" \
  [ "$(grep -c 'kubectl --context kind-micold-local -n micold delete job -l micold.dev/migrate' "$l")" -ge 2 ]
check "the namespace micold-migrate is deleted at verified" grep -q "delete namespace micold-migrate" "$l"
check "the copies go to daemon-pvc-0, daemon-pvc-1 and orchestrator-pvc" bash -c 'cat "$1".m.* | grep -q "subPath: daemon-pvc-0" && cat "$1".m.* | grep -q "subPath: daemon-pvc-1" && cat "$1".m.* | grep -q "subPath: orchestrator-pvc"' _ "$l"
check "the release is installed with no daemons before the restore, then with two" bash -c 'grep -q "daemons.count=0" "$1" && grep -q "daemons.count=2" "$1"' _ "$l"

# A verified rerun: no Job, no copy, the old paths unchanged; the old cluster is never deleted again.
run "$tmp/again.log" "$d"; rc=$?
check "a rerun after verified runs no migration Job and changes nothing old" bash -c '[ "$1" = 0 ] && [ -z "$(jobs_of "$2")" ] && ! grep -q "kind delete cluster" "$2"' _ "$rc" "$tmp/again.log"
check "a verified rerun keeps the old paths" [ "$(snapshot_old "$d")" = "$before" ]

# --- Stop after each phase, then rerun: the same end state, no earlier phase repeated -------------------
for ph in preflight quiesced copied dumped restored enrolled; do
  d="$tmp/stop-$ph"; mk_old "$d"
  run "$tmp/stop-$ph.log" "$d" MICOLD_LOCAL_MIGRATE_STOP_AFTER="$ph"; rc=$?
  check "a stop after $ph exits 75 with the phase recorded and the cluster kept" bash -c '[ "$1" = 75 ] && [ "$2" = "$3" ] && ! grep -q "^kind delete cluster" <(sed -n "/kind create cluster/,\$p" "$4")' _ "$rc" "$(state "$d")" "$ph" "$tmp/stop-$ph.log"
  run "$tmp/resume-$ph.log" "$d"; rc=$?
  r="$(jobs_of "$tmp/resume-$ph.log" | tr '\n' ' ')"
  case "$ph" in
    preflight) want='^mig-digest mig-space mig-copy mig-copy mig-copy mig-copy-pg mig-dump mig-clean-pg mig-remove mig-restore mig-digest $' ;;
    quiesced) want='^mig-space mig-copy mig-copy mig-copy mig-copy-pg mig-dump mig-clean-pg mig-remove mig-restore mig-digest $' ;;
    copied) want='^mig-copy-pg mig-dump mig-clean-pg mig-remove mig-restore mig-digest $' ;;
    dumped) want='^mig-remove mig-restore mig-digest $' ;;
    *) want='^mig-digest $' ;;
  esac
  check "a rerun after a stop at $ph resumes at the next phase and ends verified ($r)" bash -c '[ "$1" = 0 ] && [ "$2" = verified ] && [[ "$3" =~ $4 ]]' _ "$rc" "$(state "$d")" "$r" "$want"
done

# --- A failure at each phase from quiesced on deletes the new cluster; preflight deletes nothing --------
for pair in digest:quiesced space:copied copy:copied copy-pg:dumped dump:dumped restore:restored; do
  job="${pair%%:*}" ph="${pair#*:}"
  d="$tmp/fail-$job"; mk_old "$d"; before="$(snapshot_old "$d")"
  run "$tmp/fail-$job.log" "$d" STUB_JOB_FAIL="mig-$job-"; rc=$?
  l="$tmp/fail-$job.log"
  check "a failed $job Job: exit 1, 'migration failed at $ph', what to do, the new cluster deleted last, old paths unchanged" \
    bash -c '[ "$1" = 1 ] && grep -q "local-stack: migration failed at $2: " "$3.out" && grep -q "what to do: " "$3.out" && [ "$(grep "^kind " "$3" | tail -1)" = "kind delete cluster --name micold-local" ] && [ "$4" = "$5" ]' \
    _ "$rc" "$ph" "$l" "$before" "$(snapshot_old "$d")"
  check "a failed $job Job records no later phase" bash -c '[ "$1" != "$2" ] && [ "$1" != verified ]' _ "$(state "$d")" "$ph"
done
d="$tmp/fail-stuck"; mk_old "$d"; before="$(snapshot_old "$d")"
run "$tmp/fail-stuck.log" "$d" STUB_POD_STUCK=mig-digest- MICOLD_LOCAL_MIGRATE_JOB_WAIT=900; rc=$?
check "a Job whose pod cannot start (CreateContainerError) fails at once with the pod's reason, not after the wait" \
  bash -c '[ "$1" = 1 ] && grep -q "migration failed at quiesced: digest of the old paths: Job mig-digest-1 cannot start: CreateContainerError: failed to create containerd container" "$2.out" && [ "$(grep -c "get job mig-digest-1" "$2")" -le 2 ] && [ "$3" = "$4" ]' \
  _ "$rc" "$tmp/fail-stuck.log" "$before" "$(snapshot_old "$d")"
check "the helper (postgres) image is not loaded with kind load: the node pulls it by digest (#2657 M6)" \
  bash -c '! grep -E "^docker save .*postgres" "$1"' _ "$tmp/fail-stuck.log"
d="$tmp/fail-verify"; mk_old "$d"
run "$tmp/fail-verify.log" "$d" STUB_VERIFY_FAIL=1; rc=$?
check "a failed verification (M8): exit 1, the problem printed, the new cluster deleted, state rolled back to dumped" \
  bash -c '[ "$1" = 1 ] && grep -q "migration failed at verified" "$2.out" && grep -q "missing session s2" "$2.out" && [ "$(grep "^kind " "$2" | tail -1)" = "kind delete cluster --name micold-local" ] && [ "$3" = dumped ]' _ "$rc" "$tmp/fail-verify.log" "$(state "$d")"
run "$tmp/fail-verify-again.log" "$d"; rc=$?
check "a rerun after a failed verification restores again and ends verified" \
  bash -c '[ "$1" = 0 ] && [ "$2" = verified ] && [[ "$3" =~ ^mig-remove\ mig-restore\ mig-digest\ $ ]]' _ "$rc" "$(state "$d")" "$(jobs_of "$tmp/fail-verify-again.log" | tr '\n' ' ')"
d="$tmp/fail-lost"; mk_old "$d"
run "$tmp/fail-lost.log" "$d" STUB_VERIFY_FAIL=1 "STUB_VERIFY_MSG=missing project github.com/o/r (r)"; rc=$?
check "a project_registry row lost in the new stack fails verification and rolls back to dumped" \
  bash -c '[ "$1" = 1 ] && grep -q "migration failed at verified" "$2.out" && grep -q "missing project github.com/o/r" "$2.out" && [ "$3" = dumped ]' _ "$rc" "$tmp/fail-lost.log" "$(state "$d")"
d="$tmp/fail-pre"; mk_old "$d"; touch "$tmp/cluster.fail-pre"; before="$(snapshot_old "$d")"
run "$tmp/fail-pre.log" "$d" STUB_NO_IMAGE=1; rc=$?
check "a preflight failure (no helper image): exit 1, named, no cluster deleted, nothing written" \
  bash -c '[ "$1" = 1 ] && grep -q "migration: cannot get the helper image" "$2.out" && ! grep -q "kind delete" "$2" && [ ! -e "$3/migration" ] && [ ! -e "$3/layout" ]' _ "$rc" "$tmp/fail-pre.log" "$d"

# --- The space check -------------------------------------------------------------------------------------
d="$tmp/space"; mk_old "$d"
run "$tmp/space.log" "$d" STUB_SPACE="need_kb=1048576 have_kb=1024"; rc=$?
check "too little free space: exit 1, need and have in MiB, the cluster deleted, no copy Job" \
  bash -c '[ "$1" = 1 ] && grep -q "migration: not enough free space in $3: need 1536 MiB, have 1 MiB" "$2.out" && ! grep -q "micold.dev/migrate: copy}" "$2".m.* && grep -q "kind delete cluster" "$2"' _ "$rc" "$tmp/space.log" "$d"

# --- daemon-<i> at or above the count; fewer old directories than the count -------------------------------
d="$tmp/three"; mk_old "$d" 3
run "$tmp/three.log" "$d"; rc=$?
check "daemon-2 with MICOLD_LOCAL_DAEMONS=2 is not copied and the summary names it" \
  bash -c '[ "$1" = 0 ] && ! cat "$2".m.* | grep -q "/old/daemon-2" && grep -q "daemon-2 is not carried over" "$2.out"' _ "$rc" "$tmp/three.log"
run "$tmp/raise.log" "$d" MICOLD_LOCAL_DAEMONS=3; rc=$?
check "the count raised to 3 after verified carries daemon-2 only, state stays verified" \
  bash -c '[ "$1" = 0 ] && [ "$(jobs_of "$2" | tr "\n" " ")" = "mig-copy " ] && grep -q "subPath: daemon-pvc-2" "$2".m.* && [ "$3" = verified ] && grep -qx 2 "$4/migration/carried"' _ "$rc" "$tmp/raise.log" "$(state "$d")" "$d"
d="$tmp/one"; mk_old "$d" 1
run "$tmp/one.log" "$d"; rc=$?
check "fewer old directories than the count: local-1 starts new and the summary says so" \
  bash -c '[ "$1" = 0 ] && grep -q "local-1 has no old directory: it starts as a new daemon" "$2.out" && ! grep -q "subPath: daemon-pvc-1" "$2".m.*' _ "$rc" "$tmp/one.log"

# --- What the copy leaves out (FR-021, SC-005; #2657 T036) ---------------------------------------------
# A clone's worktree (with its uncommitted file) and Claude's session history are carried; build dirs
# inside the clone and its worktrees are not. The list is run through the same `find -prune` the Jobs
# use for the digests and the copy's check, and through rsync when it is installed.
x="$tmp/excl"; rm -rf "$x"
for f in repos/octo/repo/.git/HEAD repos/octo/repo/src/lib.rs repos/octo/repo/.claude/worktrees/issue-1/e2e-uncommitted.txt \
  repos/octo/repo/.claude/worktrees/issue-1/.git repos/octo/repo/.claude/worktrees/issue-1/src/main.rs \
  home/.claude/projects/-repos-octo-repo/s.jsonl home/.claude/sessions/s.json home/.claude/settings.json \
  repos/octo/repo/target/x.o repos/octo/repo/target-shared/x.o repos/octo/repo/.claude/worktrees/issue-1/target/x.o \
  repos/octo/repo/.claude/worktrees/issue-1/target-shared/x.o home/.cache/c home/.claude/cache/c home/.claude/usage-data/u; do
  mkdir -p "$x/daemon-0/$(dirname "$f")"; echo "$f" >"$x/daemon-0/$f"
done
mig_kept_by_find() { local e pr=""; set -f; for e in $MIG_EXCLUDES; do pr="$pr -path */${e#/} -o"; done
  (cd "$1" && find daemon-0 \( $pr -false \) -prune -o -type f -print | sort); set +f; }
kept="$(mig_kept_by_find "$x")"
carried_ok=1; for f in repos/octo/repo/.claude/worktrees/issue-1/e2e-uncommitted.txt repos/octo/repo/.claude/worktrees/issue-1/.git \
  repos/octo/repo/src/lib.rs home/.claude/projects/-repos-octo-repo/s.jsonl home/.claude/sessions/s.json home/.claude/settings.json; do
  printf '%s\n' "$kept" | grep -qxF "daemon-0/$f" || { carried_ok=0; echo "not carried: $f"; }
done
check "the digests and the copy's check cover a worktree's files and the session history" [ "$carried_ok" = 1 ]
check "the digests and the copy's check skip build dirs of the clone and of its worktrees, and caches" bash -c '! grep -qE "/(target|target-shared|\.cache|cache|usage-data)/" <<<"$1"' _ "$kept"
if command -v rsync >/dev/null; then
  rm -rf "$tmp/excl-dst"; mkdir "$tmp/excl-dst"; ex=""; set -f; for e in $MIG_EXCLUDES; do ex="$ex --exclude=$e"; done
  rsync -aHc $ex "$x/daemon-0/" "$tmp/excl-dst/"; set +f
  check "rsync carries a worktree's files and the session history, and leaves build dirs and caches" bash -c 'cd "$1" && [ -s repos/octo/repo/.claude/worktrees/issue-1/e2e-uncommitted.txt ] && [ -s home/.claude/projects/-repos-octo-repo/s.jsonl ] && [ -s home/.claude/sessions/s.json ] && [ -z "$(find . -type d \( -name target -o -name target-shared -o -name cache -o -name usage-data -o -name .cache \))" ]' _ "$tmp/excl-dst"
else
  echo "skip  rsync is not installed: the copy's patterns are checked through find only"
fi

# --- remove-old-layout (T024, FR-027) -----------------------------------------------------------------------
d="$tmp/rm-unverified"; mk_old "$d"; mkdir -p "$d/migration"; echo copied >"$d/migration/state"; before="$(snapshot_old "$d")"
RUN_ARGS=remove-old-layout run "$tmp/rm1.log" "$d"; rc=$?
RUN_ARGS="remove-old-layout --yes" run "$tmp/rm2.log" "$d"; rc2=$?
check "remove-old-layout on an unverified migration refuses and removes nothing" bash -c '[ "$1" = 1 ] && [ "$2" = 1 ] && grep -q "not verified" "$3.out" && [ "$4" = "$5" ]' _ "$rc" "$rc2" "$tmp/rm2.log" "$before" "$(snapshot_old "$d")"
d="$tmp/full"; before="$(snapshot_old "$d")"
RUN_ARGS=remove-old-layout run "$tmp/rm3.log" "$d"; rc=$?
check "remove-old-layout without --yes lists the old paths, warns the previous script cannot start them after, removes nothing" \
  bash -c '[ "$1" = 0 ] && grep -q "postgres-password" "$2.out" && grep -q "daemon-1" "$2.out" && grep -q "previous script can no longer start the old stack" "$2.out" && [ "$3" = "$4" ]' _ "$rc" "$tmp/rm3.log" "$before" "$(snapshot_old "$d")"
RUN_ARGS="remove-old-layout --yes" run "$tmp/rm4.log" "$d"; rc=$?
check "remove-old-layout --yes removes only the old paths and keeps the new layout" \
  bash -c '[ "$1" = 0 ] && [ -z "$(snapshot_old "$2")" ] && [ -d "$2/daemon-pvc-0" ] && [ -d "$2/secrets" ] && [ "$(cat "$2/layout")" = pods-v1 ] && [ "$(cat "$2/migration/state")" = verified ]' _ "$rc" "$d"
RUN_ARGS="remove-old-layout --yes" run "$tmp/rm5.log" "$d"; rc=$?
check "a second remove-old-layout finds nothing and exits 0" bash -c '[ "$1" = 0 ] && grep -q "nothing to remove" "$2.out"' _ "$rc" "$tmp/rm5.log"
check "after removal the directory classifies as new" [ "$(migrate_classify "$d")" = new ]

# --- The previous-release fixture (T025) ----------------------------------------------------------------------
pin="$(sed -n 's/^Pin: *//p' "$ROOT/deploy/e2e/previous-local-stack/README.md" 2>/dev/null)"
fixture="$ROOT/deploy/e2e/previous-local-stack/local-stack-kind.sh"
if [ -z "$pin" ] || ! git -C "$ROOT" cat-file -e "$pin^{commit}" 2>/dev/null; then
  fail "the fixture README names no pin this clone has (CI needs fetch-depth: 0): '$pin'"
else
  check "the fixture is the pinned script byte for byte but ROOT= and ci/local-sidecar.yaml" bash -c \
    'diff <(git -C "$1" show "$2:scripts/local-stack-kind.sh" | sed "s|^ROOT=.*|ROOT=|; s|ci/local.yaml|ci/local-sidecar.yaml|g") <(sed "s|^ROOT=.*|ROOT=|" "$3")' _ "$ROOT" "$pin" "$fixture"
  check "the fixture's ROOT is the repository root" grep -qxF 'ROOT="$(cd "$(dirname "$0")/../../.." && pwd)"' "$fixture"
fi

echo
[ "$failures" = 0 ] && echo "local-stack-migrate: all ok" || { echo "local-stack-migrate: $failures failed"; exit 1; }
