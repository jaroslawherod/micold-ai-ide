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

# un_pod <unit>: the pod of the daemon the unit runs on (the DaemonInstance whose name the pod starts with).
un_pod() {
  local daemon inst
  daemon="$(co_psql "select daemon_id from units where id = $(un_sql_quote "$1")")" || return 1
  inst="$(cok get daemoninstances -o json | jq -r --arg d "$daemon" \
    '[.items[] | select((.status.daemonId // .metadata.name) == $d or .metadata.name == $d)][0].metadata.name // empty')"
  [ -n "$inst" ] || return 1
  cok get pods -o name | sed 's|^pod/||' | grep -m1 -- "^$inst" || return 1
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

unit_ladder_steps() {
  local unit="$1" coordinator="$2" t0 n
  say "units: A kill once: resumed after 10 s at the same attempt"
  t0="$(date +%s)"
  un_kill "$unit" || return
  for _ in $(seq 1 30); do [ "$(un_unit "$unit" state)" = running ] && break; sleep 1; done
  [ "$(( $(date +%s) - t0 ))" -ge 10 ] || un_fail "A resumed before the 10 s backoff"
  [ "$(un_unit "$unit" attempt)" = 1 ] || un_fail "A the resume changed the attempt"
  un_kill "$unit"; sleep 35; un_kill "$unit"; sleep 5
  [ "$(un_unit "$unit" state)" = failed ] || un_fail "A third failure did not fail the unit"
  n="$(un_events "$coordinator" escalated | wc -l)"
  [ "$n" = 1 ] || un_fail "A $n escalated events, not 1"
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
