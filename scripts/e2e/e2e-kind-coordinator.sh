# shellcheck shell=bash
# The `coordinator` shard of scripts/e2e/e2e-kind.sh (#2460; specs/2460-coordinator-pods/quickstart.md):
# coordinators' dedicated daemon pods on the crd backend. Sourced by scripts/e2e/e2e-kind.sh with
# MICOLD_E2E_COORDINATOR=1, after the other suites; uses its cluster, ns, DAEMON_IMAGE,
# install_chart, note_rc and the scripts/e2e/e2e-kind-common.sh helpers. The
# release is deploy/environments/e2e/listener.yaml plus deploy/environments/e2e/coordinator.yaml (enrol bound 30 s, research R11). Every miss
# is a `coord_fail`; the run goes on. On a pull request (MICOLD_E2E_SET=pr, #2852) they run after the listener's steps, on
# that release, and C6, C8 and the unit steps are left out: `kind_step` asks scripts/ci/ci-kind-checks.txt.
#
#   C4  create_coordinator {c2,[P]}: one provisioned daemon owned by c2, its DaemonInstance role
#       coordinator with the template's coordinator resources; `running` within 180 s with a session;
#       P added on that daemon by URL. notes/old.md is written in c2's area (C7); from M4 its commit
#       is in the orchestrator's backup within 30 s (get_coordinator_runtime.backup.head is the
#       area's `git rev-parse state`).
#   C5  a structured session started on c2's daemon: no new instance, one unit row of c2.
#   C7  c2's pod and claim deleted together: within the relink bound (150 s, deploy/environments/e2e/coordinator.yaml)
#       plus a start, c2 `running` on a new instance, the old one gone, one instance; the briefing
#       names P and the C5 unit and no daemon, and says the area was restored; from M5 the area is
#       restored from C4's backup: notes/old.md and its commit are there, `state` at or after the
#       backup head.
#   W1  a worker of c2 on a provisioned daemon of its own (#2823), shown `working`: the pod and claim
#       deleted together before C7. After C7, so past the relink bound, it still shows `working` while
#       its daemon is offline (15 minutes may pass); once the daemon is removed and forgotten the
#       unit ends `stopped` within a minute and c2's children list shows it stopped.
#   C8  the orchestrator restarted while c2 runs, c2's instances counted every 2 s: never more
#       than one; `running` again.
#   C6  (after C8, c2 running) the template image patched to a tag that does not exist, which rolls c2's
#       instance too (#2820); create_coordinator {c3,[]}: exactly 3 instances over time, then `failed`
#       (attempts 3); nothing of c3 left within 60 s. Held past the relink bound, c2 is still `running`
#       on its daemon; with the image back its pod runs it again and it takes a session, with no attempt
#       used and no manual start.
#   C9  remove_coordinator c2: within 60 s no instance, pod, Secret or claim of c2; `removed`.
#       Then the leak check.

co_ns="${MICOLD_E2E_COORDINATOR_NAMESPACE:-$ns-sessions}"
cok() { e2e_ns_kubectl "$co_ns" "$@"; }
coord_failed=0
coord_fail() {
  say "coordinator: FAIL $*" >&2
  note_rc 1
  coord_failed=1
}
trap 'say "coordinator: ERR exit $? at line $LINENO: $BASH_COMMAND" >&2' ERR
# P: a small public repository, added on the coordinator's daemon by URL (FR-002).
co_project="remote:github.com/octocat/hello-world"
# co_call <json>: one client API request as the owner; prints the answer.
co_call() { e2e_client_call "$1"; }

# co_runtime <coordinator> <field>: a field of get_coordinator_runtime.
co_runtime() {
  co_call "{\"id\": 60, \"type\": \"get_coordinator_runtime\", \"coordinator\": \"$1\"}" |
    jq -r --arg f "$2" '.runtime[$f] // empty | tostring'
}

# co_wait_runtime <coordinator> <state> <tries>: the runtime reaches the state within ~tries*5 s
# (each request waits PROV_CALL_WAIT, 3 s, for its answer).
co_wait_runtime() {
  local i
  for i in $(seq 1 "$3"); do
    [ "$(co_runtime "$1" state)" = "$2" ] && return 0
    sleep 2
  done
  return 1
}

# co_daemon_of <coordinator>: the id of the provisioned daemon the coordinator owns (FR-015).
co_daemon_of() {
  co_call '{"id": 61, "type": "list_provisioned_daemons"}' |
    jq -r --arg c "$1" '[.rows[]? | select(.coordinator.id == $c) | .id][0] // empty'
}

# co_instances <coordinator name>: the DaemonInstances made for it, one name per line.
co_instances() {
  cok get daemoninstances -o json 2>/dev/null |
    jq -r --arg n "coordinator $1 " '.items[] | select(.spec.displayName | startswith($n)) | .metadata.name'
}

# co_in_area <pod> <coordinator> <shell>: run <shell> in the coordinator's area in the daemon pod,
# with the area's directory in $a; fails when the area is not there.
co_in_area() {
  cok exec "$1" -c daemon -- sh -c \
    "a=\$(find / \\( -path /proc -o -path /sys \\) -prune -o -type d -path '*/coordinator-areas/$2/.claude/worktrees/state' -print 2>/dev/null | head -n1); [ -n \"\$a\" ] && { $3; }"
}

# co_backup_head <coordinator>: the head of the coordinator's stored area backup (#2460 M4).
co_backup_head() {
  co_call "{\"id\": 69, \"type\": \"get_coordinator_runtime\", \"coordinator\": \"$1\"}" |
    jq -r '.runtime.backup.head // empty'
}

# co_psql <sql>: one query against the release's Postgres.
co_psql() { k -n "$ns" exec micold-postgres-0 -c postgres -- psql -U micold -d micold -tAc "$1"; }

co_setup() {
  # #2852: after the listener's steps, whose template edits another field owner made: the environment forces conflicts.
  install_chart e2e-coordinator --state-values-set "sessionsNamespace=$co_ns" || return 1
  k -n "$ns" rollout status deployment/micold-listener --timeout=180s >/dev/null || return 1
  k -n "$ns" rollout status deployment/micold-orchestrator --timeout=180s >/dev/null || return 1
  e2e_owner_signin "$ns"
}

# co_create <name> <projects json>: the new coordinator's id.
co_create() {
  co_call "{\"id\": 62, \"type\": \"create_coordinator\", \"name\": \"$1\", \"projects\": $2}" |
    jq -r '.coordinator.id // empty'
}

# co_worker <coordinator>: a structured session on a new provisioned daemon, its unit made the
# coordinator's worker, as create_worktree records one (the coordinator's tools on a lost worker are
# in crates/micold-e2e/tests/coordinator/lost.rs). Sets wd (the daemon) and
# ws (the session).
co_worker() {
  local i pod snap project location repo=/var/lib/micold-daemon/e2e-worker
  wd="$(co_call "{\"id\": 80, \"type\": \"add_provisioned_daemon\", \"name\": \"e2e-w\", \"settings\": {\"kind\": \"kubernetes\", \"image\": \"$DAEMON_IMAGE\", \"storage_size\": \"1Gi\", \"cpu_milli\": 250, \"memory_bytes\": 268435456}}" | jq -r '.row.id // empty')"
  [ -n "$wd" ] || return 1
  co_call "{\"id\": 81, \"type\": \"start_provisioned_daemon\", \"daemon\": \"$wd\"}" >/dev/null || return 1
  for i in $(seq 1 60); do
    co_call '{"id": 82, "type": "list_daemons"}' |
      jq -e --arg d "$wd" '[.rows[]? | select(.id == $d and .status == "online")] | length == 1' >/dev/null && break
    sleep 2
  done
  pod="$(cok get pods -l "micold.dev/daemon=$wd" -o name | sed -n 1p)"
  cok exec "$pod" -c daemon -- sh -c \
    "git init -q $repo && git -C $repo -c user.name=e2e -c user.email=e2e@example.invalid commit -q --allow-empty -m init" || return 1
  co_call "{\"id\": 83, \"type\": \"add_project\", \"daemon\": \"$wd\", \"path\": \"$repo\"}" >/dev/null || return 1
  snap="$(co_call '{"id": 84, "type": "subscribe"}')"
  project="$(jq -r '[.snapshot.projects[] | select(tostring | contains("e2e-worker"))][0].id // empty' <<<"$snap")"
  location="$(jq -r --arg p "$project" '[.snapshot.locations[] | select(.project_id == $p and .is_default)][0].id // empty' <<<"$snap")"
  ws="$(co_call "{\"id\": 85, \"type\": \"create_session\", \"daemon\": \"$wd\", \"project\": \"$project\", \"location\": \"$location\", \"kind\": {\"provider\": \"claude_code\"}, \"structured\": true}" | jq -r '.session // empty')"
  [ -n "$ws" ] || return 1
  co_psql "update units set coordinator_id = '$1', session_id = '$ws' where daemon_id = '$wd'" >/dev/null || return 1
  [ "$(co_psql "select state || ' ' || coalesce(session_id, '') from units where daemon_id = '$wd'")" = "running $ws" ]
}

# co_daemon_status <daemon>: its status in the daemon list, empty when it is not listed.
co_daemon_status() {
  co_call '{"id": 82, "type": "list_daemons"}' |
    jq -r --arg d "$1" '[.rows[]? | select(.id == $d) | .status][0] // empty'
}

# co_child_state <coordinator> <session>: the child's state on the coordinator page.
co_child_state() {
  co_call "{\"id\": 86, \"type\": \"list_children\", \"coordinator\": \"$1\"}" |
    jq -r --arg s "$2" '[.children[]? | select(.session == $s) | .state][0] // empty'
}

coordinator_steps() {
  local c2 d2 inst pod lim snap repo project location created units c3 seen name i d reply leak
  local attempts patched back d7 briefing most count head backup committed note unit before before_log wd="" ws=""

  say "coordinator: C4 create c2 with P; its own daemon runs it"
  co_call "{\"id\": 63, \"type\": \"update_project\", \"project\": \"$co_project\", \"patch\": {\"default_branch\": \"master\"}}" >/dev/null ||
    coord_fail "C4 registering P"
  c2="$(co_create e2e-c2 "[\"$co_project\"]")"
  [ -n "$c2" ] || { coord_fail "C4 create_coordinator"; return; }
  for i in $(seq 1 30); do
    d2="$(co_daemon_of "$c2")"
    [ -n "$d2" ] && break
    sleep 2
  done
  [ -n "$d2" ] || { coord_fail "C4 no provisioned daemon owned by $c2"; return; }
  co_wait_runtime "$c2" running 36 || coord_fail "C4 $c2 is $(co_runtime "$c2" state) ($(co_runtime "$c2" cause)), not running within 180 s"
  [ -n "$(co_runtime "$c2" session)" ] || coord_fail "C4 $c2 has no session"
  inst="micold-$d2"
  [ "$(cok get daemoninstance "$inst" -o jsonpath='{.spec.role}' 2>/dev/null)" = coordinator ] ||
    coord_fail "C4 $inst is not a coordinator instance"
  lim="$(cok get pods -l "micold.dev/daemon=$d2" -o jsonpath='{.items[*].spec.containers[0].resources.requests.cpu} {.items[*].spec.containers[0].resources.limits.memory}')"
  [ "$lim" = "250m 536870912" ] || coord_fail "C4 pod resources '$lim', not the template's coordinator entry"
  [ "$(co_instances e2e-c2 | wc -l)" = 1 ] || coord_fail "C4 c2 has $(co_instances e2e-c2 | wc -l) instances"
  snap="$(co_call '{"id": 64, "type": "subscribe"}')"
  jq -e --arg d "$d2" '[.snapshot.projects[] | select(.daemon_id == $d and (tostring | contains("octocat/hello-world")))] | length > 0' >/dev/null <<<"$snap" ||
    coord_fail "C4 P is not on c2's daemon"
  pod="$(cok get pods -l "micold.dev/daemon=$d2" -o name | sed -n 1p)"
  cok exec "$pod" -c daemon -- sh -c \
    "a=\$(find / \\( -path /proc -o -path /sys \\) -prune -o -type d -path '*/coordinator-areas/$c2/.claude/worktrees/state' -print 2>/dev/null | head -n1); [ -n \"\$a\" ] && printf 'old\n' > \"\$a/notes/old.md\"" ||
    coord_fail "C4 notes/old.md not written in c2's area"
  # From M4 (FR-022, FR-023, SC-008 backup half): once the watcher commits the note, the backup's
  # head is the area's `state` head within 30 s.
  committed=""
  for i in $(seq 1 30); do
    head="$(co_in_area "$pod" "$c2" 'h=$(git -C "$a" log -1 --format=%H -- notes/old.md) && [ -n "$h" ] && git -C "$a" rev-parse state' 2>/dev/null)" || head=""
    if [ -n "$head" ]; then
      [ -n "$committed" ] || committed="$(date +%s)"
      backup="$(co_backup_head "$c2")"
      [ "$backup" = "$head" ] && break
    fi
    [ -n "$committed" ] && [ $(($(date +%s) - committed)) -gt 30 ] && break
    sleep 1
  done
  if [ -z "$committed" ]; then
    coord_fail "C4 notes/old.md not committed in c2's area"
  elif [ "$backup" != "$head" ] || [ $(($(date +%s) - committed)) -gt 30 ]; then
    coord_fail "C4 backup head '$backup' is not the area's state head $head within 30 s of the commit"
  fi
  # The note's commit, looked for again in the restored area (C7).
  note="$(co_in_area "$pod" "$c2" 'git -C "$a" log -1 --format=%H -- notes/old.md' 2>/dev/null)" || note=""
  say "coordinator: C4 done (c2=$c2 on $d2, backup $backup)"

  say "coordinator: C5 a structured session on c2's daemon is c2's unit"
  repo=/var/lib/micold-daemon/e2e-unit
  cok exec "$pod" -c daemon -- sh -c \
    "git init -q $repo && git -C $repo -c user.name=e2e -c user.email=e2e@example.invalid commit -q --allow-empty -m init" ||
    coord_fail "C5 git init on $d2"
  co_call "{\"id\": 65, \"type\": \"add_project\", \"daemon\": \"$d2\", \"path\": \"$repo\"}" >/dev/null || coord_fail "C5 add_project"
  snap="$(co_call '{"id": 66, "type": "subscribe"}')"
  project="$(jq -r '[.snapshot.projects[] | select(tostring | contains("e2e-unit"))][0].id // empty' <<<"$snap")"
  location="$(jq -r --arg p "$project" '[.snapshot.locations[] | select(.project_id == $p and .is_default)][0].id // empty' <<<"$snap")"
  created="$(co_call "{\"id\": 67, \"type\": \"create_session\", \"daemon\": \"$d2\", \"project\": \"$project\", \"location\": \"$location\", \"kind\": {\"provider\": \"claude_code\"}, \"structured\": true}")"
  jq -e '.session // empty' >/dev/null 2>&1 <<<"$created" || coord_fail "C5 create_session answered: $created"
  units="$(co_psql "select coordinator_id from units where daemon_id = '$d2'")"
  [ "$units" = "$c2" ] || coord_fail "C5 the units on $d2 are '$units', not one of $c2"
  [ "$(co_instances e2e-c2 | wc -l)" = 1 ] || coord_fail "C5 a new instance of c2"
  say "coordinator: C7 c2's pod and claim deleted: a new instance, briefed from the records"
  # #2873: c2 as it was before the delete (attempts used, a restarted or OOM-killed daemon), printed on
  # a miss, when the pod is gone.
  before="runtime $(co_call "{\"id\": 60, \"type\": \"get_coordinator_runtime\", \"coordinator\": \"$c2\"}" | jq -c '.runtime | {state, attempts, session}')" || true
  before="$before containers $(cok get pods -l "micold.dev/daemon=$d2" -o json | jq -c '[.items[].status.containerStatuses[]? | {name, restartCount, lastState}]')" || true
  pod="$(cok get pods -l "micold.dev/daemon=$d2" -o name | sed -n 1p)" || true
  before="$before cgroup $(cok exec "$pod" -c daemon -- sh -c 'grep . /sys/fs/cgroup/memory.peak /sys/fs/cgroup/memory.events' 2>&1 | tr '\n' ' ')" || true
  before_log="$(cok logs "$pod" -c daemon --tail=80 2>&1 | sed 's/\x1b\[[0-9;]*m//g' | cut -c1-240 | tr '\n' '|')" || true
  before_log="$before_log previous container: $(cok logs "$pod" -c daemon --previous --tail=40 2>&1 | sed 's/\x1b\[[0-9;]*m//g' | cut -c1-240 | tr '\n' '|')" || true
  cok delete pod,pvc -l "micold.dev/daemon=$d2" --wait=false >/dev/null || coord_fail "C7 delete c2's pod and claim"
  d7=""
  c7_start=$SECONDS
  for i in $(seq 1 90); do
    d="$(co_daemon_of "$c2")"
    if [ -n "$d" ] && [ "$d" != "$d2" ] && [ "$(co_runtime "$c2" state)" = running ]; then
      d7="$d"
      break
    fi
    sleep 2
  done
  if [ -z "$d7" ]; then
    say "coordinator: C7 diagnostics: coordinator log $(k -n "$ns" logs deployment/micold-orchestrator --tail=-1 2>&1 | sed 's/\x1b\[[0-9;]*m//g' | grep -E 'coordinator_pods|provisioning|listener_api|coordinator_hooks' | grep -v 'volume was replaced' | cut -c12-260 | tail -60 | tr '\n' '|')" >&2
    say "coordinator: C7 diagnostics: before the delete $before" >&2
    say "coordinator: C7 diagnostics: c2's daemon log before the delete $before_log" >&2
    # Every replica: `logs deployment/` picks one, which may be the standby.
    for name in $(k -n "$ns" get pods -o name | grep micold-listener); do
      say "coordinator: C7 diagnostics: listener log $name $(k -n "$ns" logs "$name" --tail=60 2>&1 | sed 's/\x1b\[[0-9;]*m//g' | cut -c1-240 | tr '\n' '|')" >&2
    done
    say "coordinator: C7 diagnostics: runtime $(co_call "{\"id\": 60, \"type\": \"get_coordinator_runtime\", \"coordinator\": \"$c2\"}" | jq -c .runtime)" >&2
    say "coordinator: C7 diagnostics: instances $(cok get daemoninstances -o json | jq -c '[.items[]|{n:.metadata.name,s:.status}]')" >&2
    say "coordinator: C7 diagnostics: orchestrator log $(k -n "$ns" logs deployment/micold-orchestrator --tail=200 2>&1 | cut -c1-700 | tr '\n' '|')" >&2
    coord_fail "C7 $c2 is $(co_runtime "$c2" state) on '$(co_daemon_of "$c2")', not running on a new instance within ~450 s"
  else
    # The replaced volume cannot enrol again: the orchestrator is told at once and replaces the
    # daemon, not after the 180 s relink bound (#2806).
    [ $((SECONDS - c7_start)) -le 120 ] || coord_fail "C7 the new instance took $((SECONDS - c7_start)) s, not under 120 s"
    [ "$(co_instances e2e-c2 | wc -l)" = 1 ] || coord_fail "C7 c2 has instances: $(co_instances e2e-c2 | tr '\n' ' ')"
    e2e_wait_gone "$co_ns" daemoninstance "micold.dev/daemon=$d2" 30 || coord_fail "C7 the lost instance of $d2 is left"
    briefing="$(co_runtime "$c2" briefing)"
    grep -q 'octocat/hello-world' <<<"$briefing" || coord_fail "C7 the briefing does not name P: $briefing"
    grep -q 'e2e-unit' <<<"$briefing" || coord_fail "C7 the briefing does not name the C5 unit: $briefing"
    ! grep -qF "$d2" <<<"$briefing" || coord_fail "C7 the briefing names the lost daemon: $briefing"
    ! grep -qF "$d7" <<<"$briefing" || coord_fail "C7 the briefing names the new daemon: $briefing"
    # From M5 (FR-024, SC-008): the area is restored from C4's backup, so notes/old.md and its
    # commit are there and `state` is at or after the backup's head.
    grep -q 'restored from its last backup' <<<"$briefing" || coord_fail "C7 the briefing does not say the area was restored: $briefing"
    pod="$(cok get pods -l "micold.dev/daemon=$d7" -o name | sed -n 1p)"
    co_in_area "$pod" "$c2" '[ -e "$a/notes/old.md" ]' || coord_fail "C7 no notes/old.md in c2's area on $d7"
    [ -n "$note" ] && co_in_area "$pod" "$c2" "git -C \"\$a\" merge-base --is-ancestor $note state" ||
      coord_fail "C7 the commit of notes/old.md '$note' is not in the restored area's git log"
    [ -n "$backup" ] && co_in_area "$pod" "$c2" "git -C \"\$a\" merge-base --is-ancestor $backup state" ||
      coord_fail "C7 the restored area's state is not at or after the backup head '$backup'"
  fi
  say "coordinator: C7 done (c2 on ${d7:-none})"

  if [ "${MICOLD_E2E_UNITS:-0}" = 1 ] && [ -n "$d7" ]; then
    # #2286 M9, M10 (scripts/e2e/e2e-kind-units.sh): the unit ladder on a unit of its own on c2's new daemon, after C7's
    # briefing check (a failed unit is not in a briefing).
    # shellcheck source=e2e-kind-units.sh
    . "$ROOT/scripts/e2e/e2e-kind-units.sh"
    unit="$(un_make_unit "$d7")" || unit=""
    if [ -n "$unit" ]; then
      unit_ladder_steps "$unit" "$c2"
    else
      coord_fail "units: no unit made on $d7"
    fi
  fi

  # No check here that a worker of an offline daemon still shows working: the pod comes back on an empty claim, so the daemon is
  # online for a moment and the worker's session is rightly lost. A daemon that is only offline keeps its workers for 15 minutes:
  # in-process (messages::service), where no pod comes back.
  if [ -n "$wd" ]; then
    # Room for C6's instances; a stop names the sessions it asks to confirm.
    reply="$(co_call "{\"id\": 87, \"type\": \"stop_provisioned_daemon\", \"daemon\": \"$wd\", \"confirm_sessions\": []}")" || reply='{}'
    reply="$(jq -c '.sessions // empty' <<<"$reply")"
    [ -z "$reply" ] || co_call "{\"id\": 88, \"type\": \"stop_provisioned_daemon\", \"daemon\": \"$wd\", \"confirm_sessions\": $reply}" >/dev/null || true
    # The orchestrator refuses a remove while the row is still stopping (#3279).
    e2e_wait_state "$wd" stopped || coord_fail "W1 the daemon '$wd' is not stopped after stop"
    e2e_remove_daemon "$wd" || coord_fail "W1 the remove of '$wd' was not done"
    # Its record goes too, once its link counts as offline.
    for i in $(seq 1 60); do
      co_call "{\"id\": 90, \"type\": \"forget_daemon\", \"daemon\": \"$wd\"}" >/dev/null || true
      [ -z "$(co_daemon_status "$wd")" ] && break
      sleep 2
    done
    [ -z "$(co_daemon_status "$wd")" ] || coord_fail "W1 the daemon '$wd' is still listed '$(co_daemon_status "$wd")'"
  fi
  if [ -n "$ws" ]; then
    # Two looks of the exit watch.
    for i in $(seq 1 30); do
      [ "$(co_child_state "$c2" "$ws")" = stopped ] && break
      sleep 2
    done
    [ "$(co_child_state "$c2" "$ws")" = stopped ] || coord_fail "W1 the lost worker shows '$(co_child_state "$c2" "$ws")', not stopped"
    [ "$(co_psql "select state from units where daemon_id = '$wd'")" = stopped ] || coord_fail "W1 the lost worker's unit is not stopped"
  fi
  say "coordinator: W1 done"

  if kind_step e2e-kind-coordinator.sh C8; then
  say "coordinator: C8 the orchestrator restarted while c2 runs: never two instances"
  most=0
  k -n "$ns" rollout restart deployment/micold-orchestrator >/dev/null || coord_fail "C8 restart the orchestrator"
  for i in $(seq 1 45); do
    count="$(co_instances e2e-c2 | wc -l)"
    [ "$count" -gt "$most" ] && most="$count"
    sleep 2
  done
  k -n "$ns" rollout status deployment/micold-orchestrator --timeout=180s >/dev/null || coord_fail "C8 the orchestrator is not back"
  e2e_owner_signin "$ns" || coord_fail "C8 sign in again"
  for i in $(seq 1 30); do
    count="$(co_instances e2e-c2 | wc -l)"
    [ "$count" -gt "$most" ] && most="$count"
    [ "$(co_runtime "$c2" state)" = running ] && break
    sleep 2
  done
  [ "$most" -le 1 ] || coord_fail "C8 c2 had $most instances at once"
  [ "$(co_runtime "$c2" state)" = running ] || coord_fail "C8 c2 is $(co_runtime "$c2" state), not running"
  fi

  if kind_step e2e-kind-coordinator.sh C6; then
  say "coordinator: C6 a template image that never enrols: three instances, then failed; c2 is kept"
  # #2820: the patch rolls c2's instance too.
  d2="$(co_daemon_of "$c2")"
  attempts="$(co_runtime "$c2" attempts)"
  patched=$SECONDS
  cok patch daemontemplate default --type merge -p '{"spec":{"image":"micold-daemon:does-not-exist"}}' >/dev/null ||
    coord_fail "C6 patch the template image"
  c3="$(co_create e2e-c3 '[]')"
  if [ -z "$c3" ]; then
    coord_fail "C6 create_coordinator"
  else
    seen=""
    for i in $(seq 1 150); do
      for name in $(co_instances e2e-c3); do
        case " $seen " in *" $name "*) ;; *) seen="$seen $name" ;; esac
      done
      [ "$(co_runtime "$c3" state)" = failed ] && break
      sleep 1
    done
    reply="$(co_call "{\"id\": 68, \"type\": \"get_coordinator_runtime\", \"coordinator\": \"$c3\"}")"
    jq -e '.runtime.state == "failed" and .runtime.attempts == 3' >/dev/null <<<"$reply" ||
      coord_fail "C6 c3 runtime: $reply"
    # The enrol bound (coordinator.pod.not_enrolled) or the listener's image-pull failure
    # (coordinator.pod.failed), whichever ends an attempt first.
    jq -e '.runtime.cause | IN("coordinator.pod.not_enrolled", "coordinator.pod.failed")' >/dev/null <<<"$reply" ||
      coord_fail "C6 c3 cause: $reply"
    [ "$(wc -w <<<"$seen")" = 3 ] || coord_fail "C6 c3 had instances '$seen', not exactly 3"
    sleep 10
    [ -z "$(co_instances e2e-c3)" ] || coord_fail "C6 a fourth instance of c3: $(co_instances e2e-c3)"
    for name in $seen; do
      d="${name#micold-}"
      for kind in pod pvc secret daemoninstance; do
        e2e_wait_gone "$co_ns" "$kind" "micold.dev/daemon=$d" 30 || coord_fail "C6 a $kind of $d is left"
      done
    done
  fi
  # Past the relink bound (150 s, deploy/environments/e2e/coordinator.yaml), when an unlinked daemon
  # would have been taken for lost.
  while [ $((SECONDS - patched)) -lt 210 ]; do sleep 5; done
  [ "$(co_runtime "$c2" state)" = running ] && [ "$(co_daemon_of "$c2")" = "$d2" ] ||
    coord_fail "C6 during the rollout c2 is $(co_runtime "$c2" state) on '$(co_daemon_of "$c2")', not running on $d2"
  [ "$(co_runtime "$c2" cause)" = coordinator.pod.rollout ] ||
    coord_fail "C6 during the rollout c2's cause is '$(co_runtime "$c2" cause)'"
  cok patch daemontemplate default --type merge -p "{\"spec\":{\"image\":\"$DAEMON_IMAGE\"}}" >/dev/null ||
    coord_fail "C6 restore the template image"
  # Its pod runs the image again, its daemon is back, and the rollout's mark is gone: the session is
  # there or was started again.
  back=""
  for i in $(seq 1 90); do
    if [ "$(cok get pods -l "micold.dev/daemon=$d2" -o jsonpath='{.items[*].status.containerStatuses[?(@.name=="daemon")].ready}' 2>/dev/null)" = true ] &&
      [ "$(co_daemon_status "$d2")" = online ] && [ "$(co_runtime "$c2" state)" = running ] &&
      [ -z "$(co_runtime "$c2" cause)" ]; then
      back=1
      break
    fi
    sleep 2
  done
  [ -n "$back" ] ||
    coord_fail "C6 c2 is $(co_runtime "$c2" state) ($(co_runtime "$c2" cause)), not running again after the image was restored"
  [ "$(co_daemon_of "$c2")" = "$d2" ] || coord_fail "C6 c2 moved to '$(co_daemon_of "$c2")' from $d2"
  [ "$(co_runtime "$c2" attempts)" = "$attempts" ] ||
    coord_fail "C6 the rollout used an attempt of c2: $(co_runtime "$c2" attempts), was $attempts"
  [ -n "$(co_runtime "$c2" session)" ] || coord_fail "C6 c2 has no session after the rollout"
  fi

  d2="$(co_daemon_of "$c2")"
  reply="$(co_call "{\"id\": 69, \"type\": \"stop_provisioned_daemon\", \"daemon\": \"$d2\", \"confirm_sessions\": []}")"
  jq -e '.reason == "coordinator_owned"' >/dev/null <<<"$reply" || coord_fail "C9 stop of c2's daemon answered: $reply"
  reply="$(co_call "{\"id\": 70, \"type\": \"remove_provisioned_daemon\", \"daemon\": \"$d2\", \"confirm\": true}")"
  jq -e '.reason == "coordinator_owned"' >/dev/null <<<"$reply" || coord_fail "C9 remove of c2's daemon answered: $reply"

  say "coordinator: C9 remove c2: nothing of it left within 60 s"
  d="$(co_daemon_of "$c2")"
  reply="$(co_call "{\"id\": 71, \"type\": \"remove_coordinator\", \"coordinator\": \"$c2\"}")"
  jq -e '.runtime.state == "removed"' >/dev/null <<<"$reply" || coord_fail "C9 remove_coordinator answered: $reply"
  for kind in daemoninstance pod secret pvc; do
    e2e_wait_gone "$co_ns" "$kind" "micold.dev/daemon=${d:-none}" 30 || coord_fail "C9 a $kind of ${d:-none} is left"
  done
  [ -z "$(co_instances e2e-c2)" ] || coord_fail "C9 instances of c2 left: $(co_instances e2e-c2 | tr '\n' ' ')"
  [ "$(co_runtime "$c2" state)" = removed ] || coord_fail "C9 c2 is $(co_runtime "$c2" state), not removed"

  leak="$(
    cok get daemoninstances,events -o yaml 2>/dev/null || true
    k -n "$ns" logs -l app.kubernetes.io/instance=micold --all-containers --tail=-1 2>/dev/null || true
  )"
  ! grep -q 'mce_' <<<"$leak" || coord_fail "leak: a token (mce_) in the objects, events or logs"
}

if ! command -v websocat >/dev/null 2>&1 || ! command -v jq >/dev/null 2>&1; then
  coord_fail "needs websocat and jq on PATH (scripts/dev/install-kube-tools.sh websocat)"
elif ! co_setup; then
  coord_fail "setup (CRDs, release, owner sign-in)"
else
  coordinator_steps
fi
if [ "$coord_failed" = 1 ]; then
  mkdir -p "$log_dir"
  cok get daemontemplates,daemoninstances -o yaml >"$log_dir/coordinator-objects.yaml" 2>&1 || true
  cok get pods,pvc,secrets -o wide >"$log_dir/coordinator-sessions.txt" 2>&1 || true
  k -n "$ns" logs deployment/micold-orchestrator --all-containers --tail=300 >"$log_dir/coordinator-orchestrator.log" 2>&1 || true
fi
[ -z "${E2E_PF_PID:-}" ] || kill "$E2E_PF_PID" 2>/dev/null || true
trap - ERR
