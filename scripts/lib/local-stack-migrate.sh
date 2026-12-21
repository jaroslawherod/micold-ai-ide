# shellcheck shell=bash
# The carry-over of a sidecar-layout local stack into the pod topology (#2657 M2; FR-013, FR-020 to
# FR-027; contracts/data-layout-migration.md). Sourced by scripts/local-stack-kind.sh, which calls the
# phases in order: migrate_preflight (before any change), migrate_quiesce (before the cluster is made),
# migrate_cluster_phases (quiesced, copied, dumped: the new cluster only), migrate_restore (in place of
# the dump restore), migrate_enrolled and migrate_verified (inside the normal install).
# Every step that reads or writes data is a Job in the new cluster (scripts/lib/local-stack-migrate-jobs.yaml):
# old paths only through a readOnly mount; no container is run on the host. Old paths are never written,
# renamed or removed here. Any failure from `quiesced` on deletes the new cluster (migrate_on_exit), so
# the previous script can start the old stack again.

# Left out of the copy and of its checks (rsync patterns, anchored at a daemon directory; `*` stops at a
# `/` for rsync): build artifacts of the clones and of the worktrees under their .claude/worktrees,
# toolchains and caches in HOME, and Claude Code's pure caches (its settings, skills, plugins, and the
# history a session resumes from, projects/ and sessions/, are carried). Clones, their worktrees with
# uncommitted work, config and credentials are carried (FR-021, SC-005; the owner's decision on #2657 T036).
# The checks use these as `find -path`, where `*` crosses `/`: they prune a superset of what rsync leaves
# out, the same way on both sides, so a deeper dir named target or target-shared is copied but not verified.
# Carried worktrees and Claude's projects/ hold absolute paths: they stay valid only because the old
# sidecar and the new daemon pod both mount the daemon directory at /var/lib/micold-daemon.
MIG_EXCLUDES="/repos/*/*/target-shared /repos/*/*/target /repos/*/*/.claude/worktrees/*/target-shared /repos/*/*/.claude/worktrees/*/target /home/.rustup /home/.cargo /home/.cache /home/.npm /home/.local /home/.claude/cache /home/.claude/backups /home/.claude/shell-snapshots /home/.claude/session-env /home/.claude/usage-data"
MIG_PHASES="preflight quiesced copied dumped restored enrolled verified"
MIG_NS=micold-migrate
MIG_ARMED=0
MIG_SEQ=0
MIG_PHASE=""
MIG_FAILED=0
migrate_image() { sed -n 's/^  image: *//p' "$ROOT/deploy/helm/micold/values.yaml" | grep -m1 postgres; }

# migrate_classify <dir>: empty | new | old | both | foreign (a pure function of the listing).
migrate_classify() {
  local d="$1" entries old=0 partial=0 f
  entries="$(ls -A "$d" 2>/dev/null | grep -v '^\.probe\.' || true)"
  [ -n "$entries" ] || { echo empty; return; }
  if [ -d "$d/postgres/18/docker" ] || [ -e "$d/postgres/PG_VERSION" ] || [ -e "$d/postgres-password" ]; then old=1; fi
  for f in "$d"/daemon-[0-9]*; do
    migrate_has_daemon_toml "$f" && old=1
    [ -d "$f" ] && partial=1
  done
  [ -d "$d/orchestrator" ] && partial=1
  local layout=""; layout="$(cat "$d/layout" 2>/dev/null || true)"
  if [ "$layout" = pods-v1 ]; then
    if [ "$old" = 1 ] || [ "$partial" = 1 ]; then echo both; else echo new; fi
  elif [ "$old" = 1 ]; then echo old
  else echo foreign
  fi
}

# The old paths of a directory, relative (postgres, postgres-password, orchestrator, daemon-<i>).
migrate_old_paths() {
  local d="$1" p
  for p in postgres postgres-password orchestrator; do [ -e "$d/$p" ] && echo "$p"; done
  for p in "$d"/daemon-[0-9]*; do [ -d "$p" ] && basename "$p"; done
  true
}
# The PGDATA of the old database, relative. The postgres image keeps it 0700 and owned by its own UID,
# so a test of a file inside it fails for the invoking user: test only the directories themselves.
migrate_pgdata() { if [ -d "$1/postgres/18/docker" ]; then echo postgres/18/docker; else echo postgres; fi; }
# migrate_has_daemon_toml <daemon-dir>: it holds daemon.toml, or it is a directory the user cannot search
# (the daemon image keeps it under its own UID), so it counts as an old daemon (#2657 M6).
migrate_has_daemon_toml() { [ -e "$1/daemon.toml" ] || { [ -d "$1" ] && [ ! -x "$1" ]; }; }

# migrate_has_pgdata <dir>: an old database is there (PG_VERSION, or a PGDATA the user cannot search).
migrate_has_pgdata() {
  local pg; pg="$1/$(migrate_pgdata "$1")"
  [ -d "$pg" ] && { [ -e "$pg/PG_VERSION" ] || [ ! -x "$pg" ]; }
}

mig_state() { cat "$DATA/migration/state" 2>/dev/null || echo none; }
mig_rank() { local i=0 p; for p in $MIG_PHASES; do i=$((i + 1)); [ "$p" = "$1" ] && { echo "$i"; return; }; done; echo 0; }
# mig_done <phase>: the recorded phase is <phase> or later.
mig_done() { [ "$(mig_rank "$(mig_state)")" -ge "$(mig_rank "$1")" ]; }
# mig_record <phase>: written atomically after the phase's work and its check; the stop hook exits 75.
mig_record() {
  echo "$1" >"$DATA/migration/state.tmp" && mv "$DATA/migration/state.tmp" "$DATA/migration/state"
  say "migration: $1"
  if [ "${MICOLD_LOCAL_MIGRATE_STOP_AFTER:-}" = "$1" ]; then
    say "migration stopped after $1 (MICOLD_LOCAL_MIGRATE_STOP_AFTER); a rerun resumes"
    MIG_ARMED=0
    exit 75
  fi
}
# mig_fail <phase> <check> <detail> <what to do>: the failure of FR-026; the exit trap deletes the cluster.
mig_fail() {
  say "migration failed at $1: $2: $3" >&2
  say "what to do: $4" >&2
  MIG_FAILED=1
  exit 1
}

# migrate_on_exit <rc>: from the exit trap. A failure (or INT/TERM) after `quiesced` started and before
# `verified` deletes the new cluster; the data directory and every old path stay.
migrate_on_exit() {
  local rc="$1"
  [ "$MIG_ARMED" = 1 ] && [ "$rc" != 0 ] && [ "$rc" != 75 ] && [ "$(mig_state)" != verified ] || return 1
  [ "$MIG_FAILED" = 1 ] || say "migration failed at ${MIG_PHASE:-quiesced}: the script stopped (exit $rc); nothing was changed in the old directories" >&2
  if kind delete cluster --name "$CLUSTER" 9>&- >&2; then
    # The restored database lived only in that cluster: a rerun must restore it again from dump.sql.
    if mig_done restored; then
      echo dumped >"$DATA/migration/state.tmp" && mv "$DATA/migration/state.tmp" "$DATA/migration/state"
    fi
    say "deleted the new cluster $CLUSTER; the old data in $DATA is unchanged and the previous script can start it; rerun mise run local-stack to resume" >&2
  else
    say "could not delete the new cluster $CLUSTER: run 'kind delete cluster --name $CLUSTER' before the previous script" >&2
  fi
  return 0
}

# mig_job <job> <namespace> [KEY=VALUE...]: render the template, run it, wait; its logs in MIG_LOG.
# Returns 1 when it failed (logs and describe printed).
mig_job() {
  local job="$1" ns="$2" name doc kv st i stuck
  shift 2
  MIG_SEQ=$((MIG_SEQ + 1))
  name="mig-$job-$MIG_SEQ"
  doc="$(awk -v j="# job: $job" '$0 == j { on = 1 } on && /^---$/ { exit } on' "$ROOT/scripts/lib/local-stack-migrate-jobs.yaml")"
  doc="${doc//__NAME__/$name}"; doc="${doc//__NS__/$ns}"; doc="${doc//__IMAGE__/$(migrate_image)}"
  for kv in "$@"; do doc="${doc//__${kv%%=*}__/${kv#*=}}"; done
  kubectl --context "$CONTEXT" -n "$ns" delete job "$name" --ignore-not-found 9>&- >/dev/null 2>&1 || true
  printf '%s\n' "$doc" | kubectl --context "$CONTEXT" -n "$ns" apply -f - 9>&- >/dev/null || { MIG_LOG="cannot create Job $name"; return 1; }
  st=""
  for i in $(seq 1 "${MICOLD_LOCAL_MIGRATE_JOB_WAIT:-10000}"); do
    st="$(kubectl --context "$CONTEXT" -n "$ns" get job "$name" -o 'jsonpath={.status.succeeded} {.status.failed}' 9>&- 2>/dev/null || true)"
    case "$st" in 1\ *) break ;; *\ 1) break ;; esac
    # A pod that cannot start never fails the Job: stop at once with the pod's reason, not after
    # the whole wait (#2657 M6: a CreateContainerError hung the first real migration 30 minutes).
    stuck="$(kubectl --context "$CONTEXT" -n "$ns" get pod -l "job-name=$name" -o 'jsonpath={range .items[*].status.containerStatuses[*]}{.state.waiting.reason}: {.state.waiting.message}{"\n"}{end}' 9>&- 2>/dev/null \
      | grep -m1 -E '^(CreateContainerError|CreateContainerConfigError|ImagePullBackOff|InvalidImageName): ' || true)"
    if [ -n "$stuck" ]; then
      MIG_LOG="Job $name cannot start: $stuck"
      say "migration: $MIG_LOG" >&2
      kubectl --context "$CONTEXT" -n "$ns" describe pod -l "job-name=$name" 9>&- 2>&1 | tail -n 20 >&2 || true
      return 1
    fi
    sleep 2
  done
  MIG_LOG="$(kubectl --context "$CONTEXT" -n "$ns" logs "job/$name" --all-containers 9>&- 2>&1 | tail -n 30 || true)"
  case "$st" in 1\ *) return 0 ;; esac
  printf '%s\n' "$MIG_LOG" >&2
  kubectl --context "$CONTEXT" -n "$ns" describe "job/$name" 9>&- 2>&1 | tail -n 20 >&2 || true
  return 1
}

# --- preflight: before any change ---------------------------------------------------------------------
migrate_preflight() {
  local d="$1" img t
  MIG_DIR="$d"
  for t in kubectl kind helm openssl node; do
    command -v "$t" >/dev/null 2>&1 || { say "migration: $t is not installed" >&2; exit 1; }
  done
  migrate_has_pgdata "$d" || { say "migration: $d has no old database ($d/$(migrate_pgdata "$d")); nothing was changed. Run the previous commit's script on it, or choose another MICOLD_LOCAL_DATA_DIR." >&2; exit 1; }
  img="$(migrate_image)"
  if ! "$CONTAINER_RT" image inspect "$img" 9>&- >/dev/null 2>&1; then
    local why
    why="$("$CONTAINER_RT" pull "$img" 9>&- 2>&1)" || { say "migration: cannot get the helper image $img: $(printf '%s' "$why" | tail -n 1)" >&2; exit 1; }
  fi
  say "migration: $d holds a sidecar-layout local stack; carrying it over (the old directories are kept)"
  say "migration: free space: $(df -hP "$d" 2>/dev/null | awk 'NR == 2 { print $4 " of " $2 }')"
}
# Called once the directory is writable: migration/ (0700) and the `preflight` record.
migrate_begin() {
  # Mode only at creation: copy-pg later opens it to group 70 (0770), and a rerun that resumes at
  # `restored` must keep that, or the restore Job (UID 70) cannot read dump.sql (#2657 M6).
  [ -d "$DATA/migration" ] || { mkdir -p "$DATA/migration" && chmod 700 "$DATA/migration"; } 2>/dev/null || true
  mig_done preflight || mig_record preflight
}

# --- quiesced, part 1: the old workloads stopped and the old cluster deleted (before the new one) ------
migrate_quiesce() {
  mig_done quiesced && return 0
  MIG_PHASE=quiesced
  if kind get clusters 9>&- 2>/dev/null | grep -qx "$CLUSTER"; then
    if [ "$("$CONTAINER_RT" inspect -f '{{.State.Running}}' "$CLUSTER-control-plane" 9>&- 2>/dev/null || true)" = true ]; then
      say "migration: stopping the old stack's workloads"
      kubectl --context "$CONTEXT" -n "$NS" scale deployment --all --replicas=0 9>&- >/dev/null 2>&1 || true
      kubectl --context "$CONTEXT" -n "$NS" scale statefulset --all --replicas=0 9>&- >/dev/null 2>&1 || true
      kubectl --context "$CONTEXT" -n "$NS" wait pod --all --for=delete --timeout=300s 9>&- >/dev/null 2>&1 || true
    fi
    MIG_ARMED=1
    kind delete cluster --name "$CLUSTER" 9>&- || mig_fail quiesced "kind delete cluster" "the old cluster could not be deleted" "run 'kind delete cluster --name $CLUSTER', then rerun"
  fi
  MIG_ARMED=1
}

# --- quiesced (digest), copied, dumped: in the new cluster, before the release -------------------------
migrate_cluster_phases() {
  MIG_ARMED=1
  local i paths="" need have want_mib have_mib pg
  kubectl --context "$CONTEXT" create namespace "$MIG_NS" --dry-run=client -o yaml 9>&- | kubectl --context "$CONTEXT" apply -f - 9>&- >/dev/null
  # The helper image is not loaded with kind_load_image: `docker save` of a pulled multi-platform
  # image (containerd image store) writes an index whose other platforms' blobs are missing, and
  # the node's containerd then fails every Job with CreateContainerError (#2657 M6). The node pulls
  # it by digest itself, as it does for the database.
  if ! mig_done quiesced; then
    MIG_PHASE=quiesced
    mig_job digest "$MIG_NS" OUT=old.digest EXCL="$MIG_EXCLUDES" || mig_fail quiesced "digest of the old paths" "$(printf '%s' "$MIG_LOG" | tail -n 1)" "nothing was changed in the old directories; rerun, or fix the permissions of the path named above"
    mig_record quiesced
  fi
  if ! mig_done copied; then
    MIG_PHASE=copied
    : >"$DATA/migration/carried"
    for i in $(seq 0 $((DAEMONS - 1))); do [ -d "$DATA/daemon-$i" ] && paths="$paths daemon-$i"; done
    [ -d "$DATA/orchestrator" ] && paths="$paths orchestrator"
    paths="$paths $(migrate_pgdata "$DATA")"
    mig_job space "$MIG_NS" PATHS="$paths" EXCL="$MIG_EXCLUDES" || mig_fail copied "space" "$(printf '%s' "$MIG_LOG" | tail -n 1)" "rerun, or open an issue with the output above"
    need="$(printf '%s\n' "$MIG_LOG" | sed -n 's/.*need_kb=\([0-9]*\).*/\1/p' | tail -1)"
    have="$(printf '%s\n' "$MIG_LOG" | sed -n 's/.*have_kb=\([0-9]*\).*/\1/p' | tail -1)"
    want_mib=$(( (${need:-0} * 5 / 4 + 1023) / 1024 + 256 )); have_mib=$(( ${have:-0} / 1024 ))
    if [ "$have_mib" -lt "$want_mib" ]; then
      say "migration: not enough free space in $DATA: need $want_mib MiB, have $have_mib MiB" >&2
      mig_fail copied "free space" "need $want_mib MiB, have $have_mib MiB" "free $((want_mib - have_mib)) MiB on the disk of $DATA, then rerun"
    fi
    for i in $(seq 0 $((DAEMONS - 1))); do
      [ -d "$DATA/daemon-$i" ] || continue
      mig_job copy "$MIG_NS" SRC="daemon-$i" DST="daemon-pvc-$i" EXCL="$MIG_EXCLUDES" || mig_fail copied "copy of daemon-$i" "$(printf '%s' "$MIG_LOG" | grep -E 'MISMATCH|UNREADABLE' | head -1)" "nothing was changed in the old directories; an unreadable path: fix its permissions or run the previous commit's script; a digest mismatch: rerun, or open an issue with the digests above"
      echo "$i" >>"$DATA/migration/carried"
    done
    if [ -d "$DATA/orchestrator" ]; then
      mig_job copy "$MIG_NS" SRC=orchestrator DST=orchestrator-pvc EXCL="" || mig_fail copied "copy of orchestrator" "$(printf '%s' "$MIG_LOG" | grep -E 'MISMATCH|UNREADABLE' | head -1)" "nothing was changed in the old directories; rerun, or open an issue with the digests above"
    fi
    mig_record copied
  fi
  if ! mig_done dumped; then
    MIG_PHASE=dumped
    pg="$(migrate_pgdata "$DATA")"
    mig_job copy-pg "$MIG_NS" SRC="$pg" || mig_fail dumped "copy of $pg" "$(printf '%s' "$MIG_LOG" | tail -n 1)" "nothing was changed in the old directories; rerun"
    mig_job dump "$MIG_NS" || mig_fail dumped "dump of the old database" "$(printf '%s' "$MIG_LOG" | grep -E 'MISMATCH|ERROR|FATAL' | head -1)" "nothing was changed in the old directories; rerun, or open an issue with the digests above"
    mig_job clean-pg "$MIG_NS" || mig_fail dumped "removal of the database copy" "$(printf '%s' "$MIG_LOG" | tail -n 1)" "rerun"
    mig_record dumped
  fi
}

# --- restored: in place of the dump restore, the release installed with no daemons ---------------------
migrate_restore() {
  mig_done restored && return 0
  MIG_PHASE=restored
  kubectl --context "$CONTEXT" -n "$NS" wait "cluster.postgresql.cnpg.io/$RELEASE-db" --for=condition=Ready --timeout=10m 9>&- >/dev/null \
    || mig_fail restored "database" "CloudNativePG did not become Ready" "rerun"
  kubectl --context "$CONTEXT" -n "$NS" scale "deployment/$RELEASE-orchestrator" --replicas=0 9>&- >/dev/null
  kubectl --context "$CONTEXT" -n "$NS" delete job -l micold.dev/migrate --ignore-not-found 9>&- >/dev/null
  # The restored database knows no carried daemon yet; a certificate left on a daemon volume by an
  # earlier, deleted cluster (a rerun after a failure) would skip enrollment and never be accepted.
  mig_job remove "$NS" PATHS="daemon-pvc-*/enrollment" || mig_fail restored "removal of stale daemon enrollments" "$(printf '%s' "$MIG_LOG" | tail -n 1)" "rerun"
  mig_job restore "$NS" CLUSTER="$RELEASE-db" || mig_fail restored "restore of the dump as app" "$(printf '%s' "$MIG_LOG" | grep -E 'MISMATCH|FOREIGN|ERROR' | head -1)" "nothing was changed in the old directories; rerun, or open an issue with the digests above"
  kubectl --context "$CONTEXT" -n "$NS" scale "deployment/$RELEASE-orchestrator" --replicas=1 9>&- >/dev/null
  kubectl --context "$CONTEXT" -n "$NS" rollout status "deployment/$RELEASE-orchestrator" --timeout 5m 9>&- >/dev/null
  mig_record restored
}

# with_api <cmd...>: runs <cmd> with the client API forwarded to $API_PORT.
with_api() {
  local pf rc=0
  kubectl --context "$CONTEXT" -n "$NS" port-forward "deployment/$RELEASE-orchestrator" "$API_PORT:8730" 9>&- >/dev/null 2>&1 &
  pf=$!
  sleep 1
  "$@" 9>&- || rc=$?
  kill "$pf" 2>/dev/null || true; wait "$pf" 2>/dev/null || true
  return "$rc"
}

# --- enrolled: after the daemons are installed, every carried daemon online ----------------------------
migrate_enrolled() {
  mig_done enrolled && return 0
  MIG_PHASE=enrolled
  local names
  names="$(sed 's/^/local-/' "$DATA/migration/carried" 2>/dev/null | tr '\n' ' ')"
  if [ -n "$names" ]; then
    # shellcheck disable=SC2086
    with_api node "$ROOT/scripts/e2e-daemons-online.mjs" "$ROOT/scripts/local-stack-signin.mjs" "$API_PORT" 300 $names >&2 \
      || mig_fail enrolled "daemons online" "not every carried daemon ($names) came online" "rerun; the old directories are unchanged"
  fi
  mig_record enrolled
}

# --- verified: lists equal the old database's, old paths unchanged, helpers removed --------------------
migrate_verified() {
  mig_done verified && return 0
  MIG_PHASE=verified
  local online out
  online="$(sed 's/^/local-/' "$DATA/migration/carried" 2>/dev/null | tr '\n' ',' | sed 's/,$//')"
  out="$(with_api node "$ROOT/scripts/local-stack-verify.mjs" --api "$API_PORT" --expected "$DATA/migration/expected.json" --online "$online" 2>&1)" \
    || { printf '%s\n' "$out" >&2; mig_fail verified "the project, session and daemon lists" "$(printf '%s' "$out" | head -1)" "nothing was changed in the old directories; rerun, or open an issue with the lines above"; }
  mig_job digest "$MIG_NS" OUT=verify.digest EXCL="$MIG_EXCLUDES" || mig_fail verified "the old paths" "$(printf '%s' "$MIG_LOG" | head -1)" "open an issue with the digests above; the previous script still starts the old stack"
  kubectl --context "$CONTEXT" -n "$NS" delete job -l micold.dev/migrate --ignore-not-found 9>&- >/dev/null || true
  kubectl --context "$CONTEXT" delete namespace "$MIG_NS" --ignore-not-found --wait=false 9>&- >/dev/null || true
  mig_record verified
  MIG_ARMED=0
  say "migration: verified; the old directories are kept (mise run local-stack-remove-old-layout removes them)"
}

# migrate_late_daemons: after `verified`, an ordinal below the count with an old daemon-<i> not carried yet
# (FR-024): copied in the running cluster, recorded in migration/carried. Needs the cluster up.
migrate_late_daemons() {
  [ "$(mig_state)" = verified ] || return 0
  local i todo=""
  for i in $(seq 0 $((DAEMONS - 1))); do
    migrate_has_daemon_toml "$DATA/daemon-$i" && ! grep -qx "$i" "$DATA/migration/carried" 2>/dev/null && todo="$todo $i"
  done
  [ -n "$todo" ] || return 0
  kubectl --context "$CONTEXT" create namespace "$MIG_NS" --dry-run=client -o yaml 9>&- | kubectl --context "$CONTEXT" apply -f - 9>&- >/dev/null
  for i in $todo; do
    say "migration: carrying daemon-$i over (MICOLD_LOCAL_DAEMONS=$DAEMONS)"
    mig_job copy "$MIG_NS" SRC="daemon-$i" DST="daemon-pvc-$i" EXCL="$MIG_EXCLUDES" || { say "migration: daemon-$i could not be carried over: $(printf '%s' "$MIG_LOG" | tail -n 1); its old directory is unchanged; rerun" >&2; exit 1; }
    echo "$i" >>"$DATA/migration/carried"
  done
  kubectl --context "$CONTEXT" delete namespace "$MIG_NS" --ignore-not-found --wait=false 9>&- >/dev/null || true
}

# migrate_summary: the daemons the summary names (FR-024).
migrate_summary() {
  [ -e "$DATA/migration/state" ] || return 0
  local p i
  for p in "$DATA"/daemon-[0-9]*; do
    [ -d "$p" ] || continue
    i="${p##*/daemon-}"
    [ "$i" -ge "$DAEMONS" ] 2>/dev/null && say "old daemon-$i is not carried over (MICOLD_LOCAL_DAEMONS=$DAEMONS); its sessions are listed offline; raise MICOLD_LOCAL_DAEMONS to $((i + 1)) to bring it over"
  done
  for i in $(seq 0 $((DAEMONS - 1))); do
    [ -d "$DATA/daemon-$i" ] || say "local-$i has no old directory: it starts as a new daemon"
  done
  true
}

# migrate_remove_old <dir> [--yes]: FR-027. Only on a verified migration; only the old paths.
migrate_remove_old() {
  local d="$1" yes="${2:-}" paths left
  if [ "$(cat "$d/migration/state" 2>/dev/null)" != verified ]; then
    say "the migration in $d is not verified; nothing removed" >&2
    exit 1
  fi
  paths="$(migrate_old_paths "$d"; [ -e "$d/migration/pgdata-copy" ] && echo migration/pgdata-copy; true)"
  if [ -z "$paths" ]; then say "nothing to remove in $d"; exit 0; fi
  say "the old-layout paths in $d:"
  printf '  %s\n' $paths
  say "after removing them the previous script can no longer start the old stack; the new stack and its data are untouched"
  if [ "$yes" != --yes ]; then say "dry run: rerun with --yes to remove them"; exit 0; fi
  (cd "$d" && rm -rf $paths) 2>/dev/null || true
  left="$(cd "$d" && for p in $paths; do [ -e "$p" ] && echo "$p"; done; true)"
  if [ -n "$left" ]; then
    if kind get clusters 2>/dev/null | grep -qx "$CLUSTER"; then
      kubectl --context "$CONTEXT" create namespace "$MIG_NS" --dry-run=client -o yaml | kubectl --context "$CONTEXT" apply -f - >/dev/null
      # shellcheck disable=SC2086
      mig_job remove "$MIG_NS" PATHS="$(echo $left)" || { say "could not remove: $left" >&2; exit 1; }
      kubectl --context "$CONTEXT" delete namespace "$MIG_NS" --ignore-not-found --wait=false >/dev/null || true
    else
      say "could not remove (owned by the pods' users): $(echo $left); start the stack (mise run local-stack) and rerun" >&2
      exit 1
    fi
  fi
  say "removed the old layout from $d"
}
