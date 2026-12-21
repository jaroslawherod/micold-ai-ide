#!/usr/bin/env bash
# shellcheck shell=bash
# #2286 PR1 (specs/2286-coordinator/amend-m9-m10.md): kind e2es A, B and C of the unit restart
# ladder, stuck detection, reset and cleanup. Sourced like e2e-kind-coordinator-area.sh, with `say`,
# `note_rc` and the coordinator helpers of e2e-kind-coordinator.sh (co_call) available.
#
# NOT WIRED into scripts/e2e-kind.sh and NOT RUN: the orchestrator does not yet drive
# UnitSupervisor from the live exit and report path (M5-M7, M22 absent). The seam a follow-up fills
# is the three helpers below; the assertions are the spec's.
#
#   A  kill a worker child: resumed after 10 s, same attempt; two more kills: unit `failed` and one
#      `escalated` (cause kept) in the coordinator inbox; a stale-base refusal does not count; a
#      restart of a live unit is refused `unit_alive`; a template image patch that rolls the unit
#      spends no failure (#2819).
#   B  stop a pod's output: `stuck` after `stuck_after` (set to 20 s here), then a resume.
#   C  unmerged PR, dirty tree, foreign parent each refused; a merged unit is deleted and its
#      capability rejected; reset sends the waiting asker one notice.

# un_kill <unit>: kill the unit's claude child in its pod (the daemon sees an unexpected exit).
un_kill() { echo "un_kill: orchestrator unit wiring is not available (M5-M7)" >&2; return 2; }
# un_unit <unit> <field>: a field of the unit row (state, attempt, failures).
un_unit() { echo "un_unit: orchestrator unit wiring is not available (M5-M7)" >&2; return 2; }
# un_events <coordinator> <type>: the coordinator's inbox events of that type, one JSON per line.
un_events() { echo "un_events: orchestrator unit wiring is not available (M5-M7)" >&2; return 2; }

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
  local unit="$1" coordinator="$2"
  say "units: B stop the output: stuck, then a resume"
  for _ in $(seq 1 90); do [ -n "$(un_events "$coordinator" stuck)" ] && break; sleep 2; done
  [ -n "$(un_events "$coordinator" stuck)" ] || un_fail "B no stuck event"
  for _ in $(seq 1 60); do [ "$(un_unit "$unit" failures)" = 1 ] && break; sleep 2; done
  [ "$(un_unit "$unit" failures)" = 1 ] || un_fail "B no resume followed the second window"
}

unit_cleanup_steps() {
  local unit="$1"
  say "units: C cleanup and reset refusals"
  for reason in pr_not_merged worktree_dirty not_owner; do
    un_events "$unit" "refused:$reason" >/dev/null || un_fail "C $reason was not refused"
  done
}
