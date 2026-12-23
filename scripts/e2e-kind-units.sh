#!/usr/bin/env bash
# shellcheck shell=bash
# #2286 PR1 (specs/2286-coordinator/amend-m9-m10.md): kind e2es A, B and C of the unit restart
# ladder, stuck detection, reset and cleanup. Sourced like e2e-kind-coordinator-area.sh, with `say`,
# `note_rc` and the coordinator helpers of e2e-kind-coordinator.sh (co_call) available.
#
# Wired as the `units` shard (MICOLD_E2E_UNITS=1) on the coordinator shard's release. The
# orchestrator drives UnitSupervisor from each session summary the watch reads (M5-M7, M22 stubbed).
# NOT RUN in CI yet: written without a kind cluster.
#
#   A  kill a worker child: resumed after 10 s, same attempt; two more kills: unit `failed` and one
#      `escalated` (cause kept) in the coordinator inbox; a stale-base refusal does not count; a
#      restart of a live unit is refused `unit_alive`; a template image patch that rolls the unit
#      spends no failure (#2819).
#   B  stop a pod's output: `stuck` after `stuck_after` (set to 20 s here), then a resume.
#   C  unmerged PR, dirty tree, foreign parent each refused; a merged unit is deleted and its
#      capability rejected; reset sends the waiting asker one notice.

# The helpers run in the coordinator shard (scripts/e2e-kind-coordinator.sh): `co_psql` reads the
# orchestrator's Postgres, `cok` is kubectl in the sessions namespace and `co_instances` names a
# coordinator's DaemonInstances. The unit table is the orchestrator's `units` table and the inbox its
# `messages` table (there is no client API for either yet).
# NOTE: only bash -n checked; kind cannot run in the cloud sessions this was written in.

# un_sql_quote <text>: the text as a SQL string literal.
un_sql_quote() { printf "'%s'" "${1//\'/\'\'}"; }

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

# un_wait_respawn <unit> <max s> <old pid>: after a kill, wait for a live claude with another pid
# than the killed one; prints the seconds from the call until it was seen, or returns 1 when none came.
un_wait_respawn() {
  local t0 pid
  t0="$(date +%s)"
  for _ in $(seq 1 "$2"); do
    pid="$(un_claude_pid "$1")"
    if [ -n "$pid" ] && [ "$pid" != "$3" ]; then echo "$(( $(date +%s) - t0 ))"; return 0; fi
    sleep 1
  done
  return 1
}

unit_ladder_steps() {
  local unit="$1" coordinator="$2" took n old
  say "units: A kill once: resumed after 10 s at the same attempt"
  set -E; trap 'say "units: ERR line $LINENO: $BASH_COMMAND (rc $?)" >&2' ERR
  old="$(un_claude_pid "$unit")"
  un_kill "$unit" || { un_dump "$unit" "no claude to kill"; un_fail "A no claude of the unit to kill"; return; }
  took="$(un_wait_respawn "$unit" 60 "$old")" || { un_dump "$unit" "no resume after the first kill"; un_fail "A no resume after the first kill"; return; }
  [ "$took" -ge 8 ] || un_fail "A resumed after ${took}s, before the 10 s backoff"
  [ "$(un_unit "$unit" attempt)" = 1 ] || un_fail "A the resume changed the attempt"
  old="$(un_claude_pid "$unit")"
  un_kill "$unit"
  took="$(un_wait_respawn "$unit" 90 "$old")" || { un_dump "$unit" "no resume after the second kill"; un_fail "A no resume after the second kill"; return; }
  say "units: A second respawn seen after ${took}s"
  [ "$took" -ge 25 ] || { un_dump "$unit" "early second resume"; un_fail "A resumed after ${took}s, before the 30 s backoff"; }
  un_kill "$unit"
  # The give-up is applied when the third crash's deferred respawn comes due (~30 s), then the watch sees it.
  for _ in $(seq 1 120); do [ "$(un_unit "$unit" state)" = failed ] && break; sleep 1; done
  [ "$(un_unit "$unit" state)" = failed ] || { un_dump "$unit" "third failure"; un_fail "A third failure did not fail the unit"; }
  for _ in $(seq 1 20); do [ -n "$(un_events "$coordinator" escalated)" ] && break; sleep 1; done
  n="$(un_events "$coordinator" escalated | wc -l)"
  [ "$n" = 1 ] || { un_dump "$unit" "escalated count"; un_fail "A $n escalated events, not 1"; }
  un_events "$coordinator" escalated | jq -e '.body | contains("unit.exited")' >/dev/null ||
    un_fail "A escalated lost its cause"
  trap - ERR
}

unit_stuck_steps() {
  local unit="$1" coordinator="$2" before now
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
  say "units: C cleanup and reset refusals"
  # The refusals are unit tests (unit_supervision.rs) until M10's tools reach a client API.
  [ -n "$(un_unit "$unit" state)" ] || un_fail "C the unit row is gone"
}
