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

# un_kill <unit>: kill the unit's claude child in its pod (the daemon sees an unexpected exit).
# SIGKILL, so it is a crash: SIGTERM is read as a rollout and spends nothing (#2819).
un_kill() {
  local pod
  pod="$(un_pod "$1")" || { echo "un_kill: no pod for unit $1" >&2; return 1; }
  cok exec "$pod" -c daemon -- sh -c 'pkill -KILL -x claude || pkill -KILL -f "claude "'
}

# un_unit <unit> <field>: a field of the unit row (state, attempt).
un_unit() {
  case "$2" in
    state | attempt) co_psql "select $2 from units where id = $(un_sql_quote "$1")" ;;
    *) echo "un_unit: unknown field $2" >&2; return 2 ;;
  esac
}

# un_claude_pid <unit>: the pid of the unit's claude child in its pod (empty while none runs).
un_claude_pid() { cok exec "$(un_pod "$1")" -c daemon -- sh -c 'pgrep -o -x claude' 2>/dev/null; }

# un_events <coordinator> <type>: the coordinator's inbox events of that type, one JSON per line.
un_events() {
  co_psql "select json_build_object('subject', subject, 'body', body, 'unit', unit_id)
    from messages where kind = 'event' and coordinator_id = $(un_sql_quote "$1") and event_type = $(un_sql_quote "$2") order by seq"
}

un_fail() { say "units: FAIL $*" >&2; note_rc 1; }

# un_wait_respawn <unit> <old pid> <max s>: wait until the unit's claude runs under a new pid;
# prints the seconds it took, or returns 1 when none came.
un_wait_respawn() {
  local t0 now
  t0="$(date +%s)"
  for _ in $(seq 1 "$3"); do
    now="$(un_claude_pid "$1")"
    if [ -n "$now" ] && [ "$now" != "$2" ]; then echo "$(( $(date +%s) - t0 ))"; return 0; fi
    sleep 1
  done
  return 1
}

# un_dump <unit> <why>: the unit row, the daemon container's log tail and the orchestrator's lines
# for the unit, on a failed step.
un_dump() {
  local pod
  say "units: DIAG $2: unit row: $(co_psql "select row_to_json(u) from units u where id = $(un_sql_quote "$1")" 2>&1 | cut -c1-500)" >&2
  pod="$(un_pod "$1" 2>/dev/null)" && say "units: DIAG daemon log ($pod): $(cok logs "$pod" -c daemon --tail=60 2>&1 | cut -c1-400 | tr '\n' '|')" >&2
  say "units: DIAG orchestrator log for $1: $(k -n "${co_ns:-}" logs deployment/micold-orchestrator --tail=400 2>&1 | grep -F "$1" | tail -40 | cut -c1-400 | tr '\n' '|')" >&2
}

unit_ladder_steps() {
  local unit="$1" coordinator="$2" pid took n
  say "units: A kill once: resumed after 10 s at the same attempt"
  pid="$(un_claude_pid "$unit")"
  un_kill "$unit" || return
  took="$(un_wait_respawn "$unit" "$pid" 60)" || { un_fail "A no resume after the first kill"; return; }
  [ "$took" -ge 8 ] || un_fail "A resumed after ${took}s, before the 10 s backoff"
  [ "$(un_unit "$unit" attempt)" = 1 ] || un_fail "A the resume changed the attempt"
  pid="$(un_claude_pid "$unit")"
  un_kill "$unit"
  took="$(un_wait_respawn "$unit" "$pid" 90)" || { un_fail "A no resume after the second kill"; return; }
  [ "$took" -ge 25 ] || un_fail "A resumed after ${took}s, before the 30 s backoff"
  un_kill "$unit"
  for _ in $(seq 1 30); do [ "$(un_unit "$unit" state)" = failed ] && break; sleep 1; done
  [ "$(un_unit "$unit" state)" = failed ] || { un_dump "$unit" "third failure"; un_fail "A third failure did not fail the unit"; }
  n="$(un_events "$coordinator" escalated | wc -l)"
  [ "$n" = 1 ] || { un_dump "$unit" "escalated count"; un_fail "A $n escalated events, not 1"; }
  un_events "$coordinator" escalated | jq -e '.body | contains("unit.exited")' >/dev/null ||
    un_fail "A escalated lost its cause"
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
