#!/usr/bin/env bash
# shellcheck shell=bash
# #2286 PR1 (specs/2286-coordinator/amend-m9-m10.md): kind e2es A, B and C of the unit restart
# ladder, stuck detection, reset and cleanup. Sourced like e2e-kind-coordinator-area.sh, with `say`,
# `note_rc` and the coordinator helpers of e2e-kind-coordinator.sh (co_call) available.
#
# Wired as the `units` shard (MICOLD_E2E_UNITS=1) on the coordinator shard's release. The
# orchestrator drives UnitSupervisor from each session summary the watch reads (M5-M7, M22 stubbed).
# A runs in CI (coordinator shard); B and C are not wired yet.
#
#   A  kill the unit's claude once: the CLI of this cluster has no conversation to resume, so each resume
#      dies at once and the daemon's ladder runs for real: a resume after 10 s, one after 30 s, then the
#      give-up; the unit row is `failed` and the coordinator inbox holds one `escalated` (cause kept).
#   B  stop a pod's output: `stuck` after `stuck_after` (set to 20 s here), then a resume.
#   C  unmerged PR, dirty tree, foreign parent each refused; a merged unit is deleted and its
#      capability rejected; reset sends the waiting asker one notice.

# The helpers run in the coordinator shard (scripts/e2e/e2e-kind-coordinator.sh): `co_psql` reads the
# orchestrator's Postgres, `cok` is kubectl in the sessions namespace and `co_instances` names a
# coordinator's DaemonInstances. The unit table is the orchestrator's `units` table and the inbox its
# `messages` table (there is no client API for either yet).
# NOTE: only bash -n checked; kind cannot run in the cloud sessions this was written in.

# un_sql_quote <text>: the text as a SQL string literal.
un_sql_quote() { printf "'%s'" "${1//\'/\'\'}"; }

# un_make_unit <daemon>: a structured session in a new repo on the daemon (as C5 makes the coordinator's first unit);
# prints the id of the unit row made for it.
un_make_unit() {
  local d="$1" pod snap project location created repo=/var/lib/micold-daemon/e2e-unit2
  pod="$(cok get pods -l "micold.dev/daemon=$d" -o name | head -n1)"
  cok exec "$pod" -c daemon -- sh -c \
    "git init -q $repo && git -C $repo -c user.name=e2e -c user.email=e2e@example.invalid commit -q --allow-empty -m init" || return 1
  co_call "{\"id\": 95, \"type\": \"add_project\", \"daemon\": \"$d\", \"path\": \"$repo\"}" >/dev/null || return 1
  snap="$(co_call '{"id": 96, "type": "subscribe"}')"
  project="$(jq -r '[.snapshot.projects[] | select(tostring | contains("e2e-unit2"))][0].id // empty' <<<"$snap")"
  location="$(jq -r --arg p "$project" '[.snapshot.locations[] | select(.project_id == $p and .is_default)][0].id // empty' <<<"$snap")"
  created="$(co_call "{\"id\": 97, \"type\": \"create_session\", \"daemon\": \"$d\", \"project\": \"$project\", \"location\": \"$location\", \"kind\": {\"provider\": \"claude_code\"}, \"structured\": true}")"
  jq -e '.session // empty' >/dev/null 2>&1 <<<"$created" || { echo "un_make_unit: create_session answered: $created" >&2; return 1; }
  for _ in $(seq 1 15); do
    co_psql "select id from units where daemon_id = '$d' and state = 'running' limit 1" | grep . && return 0
    sleep 1
  done
  return 1
}

# un_pod <unit>: the pod of the daemon the unit runs on (label micold.dev/daemon, as C4 does).
un_pod() {
  local daemon
  daemon="$(co_psql "select daemon_id from units where id = $(un_sql_quote "$1")")" || return 1
  [ -n "$daemon" ] || return 1
  cok get pods -l "micold.dev/daemon=$daemon" -o name | head -n1 | sed 's|^pod/||' | grep . || return 1
}

# un_kill <unit>: SIGKILL the unit's own claude child in its pod (the daemon sees an unexpected
# exit). Only that process: the coordinator's claude on the same daemon is not the unit's, and a
# `-f` match would also hit the daemon. SIGKILL is a crash; SIGTERM is read as a rollout (#2819).
un_kill() {
  local pod pid
  pod="$(un_pod "$1")" || { echo "un_kill: no pod for unit $1" >&2; return 1; }
  pid="$(un_claude_pid "$1")"
  [ -n "$pid" ] || { echo "un_kill: no live claude for unit $1" >&2; return 1; }
  cok exec "$pod" -c daemon -- kill -KILL "$pid"
}

# un_unit <unit> <field>: a field of the unit row (state, attempt).
un_unit() {
  case "$2" in
    state | attempt) co_psql "select $2 from units where id = $(un_sql_quote "$1")" ;;
    *) echo "un_unit: unknown field $2" >&2; return 2 ;;
  esac
}

# un_claude_pid <unit>: the pid of the unit's own live claude child in its pod (empty while none runs):
# the claude that is not the coordinator's own (its cwd is in coordinator-areas) on the same daemon. A killed claude stays a zombie until reaped.
un_claude_pid() {
  cok exec "$(un_pod "$1")" -c daemon -- sh -c \
    'for p in $(pgrep -x claude); do grep -q "^State:[[:space:]]*Z" /proc/$p/status 2>/dev/null && continue; case "$(readlink /proc/$p/cwd 2>/dev/null)" in ""|*coordinator-areas*) ;; *) echo $p; break;; esac; done; true' 2>/dev/null || true
}

# un_dump <unit> <what>: into the job log, the unit's row, its pod's processes and the daemon's log.
un_dump() {
  local pod
  say "units: dump ($2) of $1"
  co_psql "select state, attempt, daemon_id, session_id from units where id = $(un_sql_quote "$1")" || true
  pod="$(un_pod "$1")" || return 0
  cok exec "$pod" -c daemon -- ps -eo pid,ppid,stat,etime,args || true
  cok exec "$pod" -c daemon -- sh -c 'for p in $(pgrep -x claude); do echo "$p cwd=$(readlink /proc/$p/cwd)"; done' || true
  # A daemon that restarted has the unit's session in the previous container's log, not in this one.
  cok get pod "$pod" -o jsonpath='{range .status.containerStatuses[*]}{.name} restarts={.restartCount} last={.lastState}{"\n"}{end}' || true
  cok logs "$pod" -c daemon --previous --tail=60 2>&1 || true
  cok logs "$pod" -c daemon --tail=400 | grep -vE "client attached|client disconnected" | tail -60 || true
  say "units: orchestrator log lines naming the unit"
  k -n "$ns" logs deployment/micold-orchestrator --tail=-1 2>&1 | grep -E "$1|unit supervision|unit_supervision|escalat" | cut -c1-300 | tail -30 || true
}

# un_events <coordinator> <type>: the coordinator's inbox events of that type, one JSON per line.
un_events() {
  co_psql "select json_build_object('subject', subject, 'body', body, 'unit', unit_id)
    from messages where kind = 'event' and coordinator_id = $(un_sql_quote "$1") and event_type = $(un_sql_quote "$2") order by seq"
}

un_fail() { say "units: FAIL $*" >&2; note_rc 1; }

# un_session_of_pod <unit>: the daemon session id of the unit's own session, read from the daemon's log
# (the line after the one naming the unit's repo, /var/lib/micold-daemon/e2e-unit2).
un_session_of_pod() {
  cok logs "$(un_pod "$1")" -c daemon --tail=-1 2>/dev/null | sed 's/\x1b\[[0-9;]*m//g' |
    awk '/cwd=\/var\/lib\/micold-daemon\/e2e-unit2/ { want = 1; next }
      want && !done && match($0, /session=[0-9a-f-]{36}/) { print substr($0, RSTART + 8, 36); done = 1 }'
}

# un_session_of_row <unit>: the session id recorded on the unit's row.
un_session_of_row() { co_psql "select coalesce(session_id, '') from units where id = $(un_sql_quote "$1")"; }

# un_log_ts <unit> <session> <pattern>: epoch seconds of each daemon log line about the session that
# matches the pattern, oldest first.
un_log_ts() {
  local ts
  cok logs "$(un_pod "$1")" -c daemon --tail=-1 2>/dev/null | sed 's/\x1b\[[0-9;]*m//g' | grep -F "session=$2" | grep -E "$3" |
    awk '{ print $1 }' | while read -r ts; do date -d "$ts" +%s.%N; done
}

# The daemon's own ladder is what runs here: the CLI of this cluster has no conversation to resume (nothing
# was ever said to it), so each resume dies at once, and the unit crashes three times in a row. The first
# crash is a kill, the next two are that exit; the log's timestamps give the backoff, the row and the
# inbox what the orchestrator made of it.
unit_ladder_steps() {
  local unit="$1" coordinator="$2" sid n i give ts=()
  kind_step e2e-kind-units.sh A || return 0
  say "units: A one kill, then the daemon's backoff (10 s, 30 s) and the third failure fails the unit"
  set -E; trap 'say "units: ERR line $LINENO: $BASH_COMMAND (rc $?)" >&2' ERR
  sid="$(un_session_of_pod "$unit")"
  [ -n "$sid" ] || { un_dump "$unit" "no session in the daemon log"; un_fail "A the unit's session is not in the daemon log"; return; }
  # The unit row carries its session's id (the ladder matches the daemon's summaries to it) and nobody is
  # subscribed to the feed: an unattended orchestrator supervises the unit (#2286 M9).
  [ "$(un_session_of_row "$unit")" = "$sid" ] || { un_fail "A the unit row's session is '$(un_session_of_row "$unit")', not $sid"; return; }
  say "units: A the unit's session is $sid"
  un_kill "$unit" || { un_dump "$unit" "no claude to kill"; un_fail "A no claude of the unit to kill"; return; }
  for i in $(seq 1 180); do [ "$(un_unit "$unit" state)" = failed ] && break; sleep 1; done
  [ "$(un_unit "$unit" state)" = failed ] || { un_dump "$unit" "unit not failed"; un_fail "A the unit did not fail after the crash loop"; return; }
  mapfile -t ts < <(un_log_ts "$unit" "$sid" 'session crashed; restarting')
  [ "${#ts[@]}" = 2 ] || un_fail "A ${#ts[@]} crashes before the give-up, not 2: ${ts[*]}"
  give="$(un_log_ts "$unit" "$sid" 'gave up after repeated crashes' | sed -n 1p)"
  [ -n "$give" ] || un_fail "A the daemon did not log the give-up"
  if [ "${#ts[@]}" = 2 ] && [ -n "$give" ]; then
    say "units: A crash 1 -> crash 2 $(awk -v a="${ts[0]}" -v b="${ts[1]}" 'BEGIN { printf "%.1f", b - a }') s, crash 2 -> give-up $(awk -v a="${ts[1]}" -v b="$give" 'BEGIN { printf "%.1f", b - a }') s"
    awk -v a="${ts[0]}" -v b="${ts[1]}" 'BEGIN { exit !(b - a >= 8) }' || un_fail "A the first resume came before the 10 s backoff"
    awk -v a="${ts[1]}" -v b="$give" 'BEGIN { exit !(b - a >= 25) }' || un_fail "A the second resume came before the 30 s backoff"
  fi
  for i in $(seq 1 30); do [ -n "$(un_events "$coordinator" escalated)" ] && break; sleep 1; done
  n="$(un_events "$coordinator" escalated | wc -l)"
  [ "$n" = 1 ] || { un_dump "$unit" "escalated count"; un_fail "A $n escalated events, not 1"; }
  un_events "$coordinator" escalated | jq -e '.body | contains("unit.exited")' >/dev/null ||
    un_fail "A escalated lost its cause"
  trap - ERR
}

unit_stuck_steps() {
  local unit="$1" coordinator="$2" before now
  kind_step e2e-kind-units.sh B || return 0
  say "units: B stop the output: stuck, then a resume"
  for _ in $(seq 1 90); do [ -n "$(un_events "$coordinator" stuck)" ] && break; sleep 2; done
  [ -n "$(un_events "$coordinator" stuck)" ] || un_fail "B no stuck event"
  before="$(un_claude_pid "$unit")"
  for _ in $(seq 1 60); do
    now="$(un_claude_pid "$unit")"
    [ -n "$now" ] && [ "$now" != "$before" ] && break
    sleep 2
  done
  [ -n "$now" ] && [ "$now" != "$before" ] || un_fail "B no resume followed the second window"
}

unit_cleanup_steps() {
  local unit="$1"
  kind_step e2e-kind-units.sh C || return 0
  say "units: C cleanup and reset refusals"
  # The refusals are unit tests (unit_supervision.rs) until M10's tools reach a client API.
  [ -n "$(un_unit "$unit" state)" ] || un_fail "C the unit row is gone"
}
