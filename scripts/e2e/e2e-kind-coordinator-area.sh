#!/usr/bin/env bash
# shellcheck shell=bash
# #2460 M1 steps C1 to C3 (specs/2460-coordinator-pods/quickstart.md): a coordinator's state area on
# a provisioned daemon. Sourced by scripts/e2e/e2e-kind.sh in the `provisioner` shard, after the
# orchestrator-restart step and before the daemon is stopped and removed, with `did` (the running
# provisioned daemon), `sel` (its pod label), `prov_call`, `provk`, `prov_fail`, `prov_back` and `say`.
# The release uses backend `pod`, so a created coordinator gets no dedicated pod (US1.4).
#
#   C1  create_coordinator with no project; start_coordinator_session on the daemon: the session is
#       running, briefed that it has no projects, and the area on the daemon has the FR-017 layout.
#   C2  notes/a.md and decisions.md written in the area are committed; after a stop (which asks to
#       confirm the coordinator session) and a start of the daemon (the stop keeps the claim) they
#       are still there and committed, the coordinator can be started again or is still running,
#       and a further start is refused `occupied`.
#   C3  remove_coordinator: the runtime is `removed`, the area is gone from the daemon, the daemon stays.

# ca_pod: the provisioned daemon's pod name.
ca_pod() { provk get pod -l "$sel" -o jsonpath='{.items[0].metadata.name}' 2>/dev/null; }

# ca_exec <command>: run `sh -c <command>` in the daemon container of the provisioned pod.
ca_exec() { provk exec "$(ca_pod)" -- sh -c "$1"; }

# ca_area <coordinator>: the area's worktree on the daemon, or nothing when there is none.
ca_area() {
  ca_exec "find / \\( -path /proc -o -path /sys -o -path /dev \\) -prune -o -type d -path '*/coordinator-areas/$1/.claude/worktrees/state' -print 2>/dev/null | head -n1"
}

# ca_start <id> <coordinator>: the start_coordinator_session answer.
ca_start() {
  prov_call "{\"id\": $1, \"type\": \"start_coordinator_session\", \"coordinator\": \"$2\", \"daemon\": \"$did\"}"
}

coordinator_area_steps() {
  local made c1 started area f log before reply session
  say "coordinator area: C1 create a coordinator with no project and start its session on $did"
  made="$(prov_call '{"id": 40, "type": "create_coordinator", "name": "e2e-area", "projects": []}')"
  c1="$(jq -r '.coordinator.id // empty' <<<"$made")"
  [ -n "$c1" ] || { prov_fail "C1: create_coordinator answered: $made"; return; }
  started="$(ca_start 41 "$c1")"
  jq -e '.type == "coordinator_runtime" and .runtime.state == "running" and (.runtime.session | type == "string")' <<<"$started" >/dev/null ||
    { prov_fail "C1: start_coordinator_session answered: $started"; return; }
  jq -e '.runtime.briefing | contains("no projects")' <<<"$started" >/dev/null ||
    prov_fail "C1: the briefing does not say the coordinator has no projects: $started"
  ! grep -q "$did" <<<"$started" || prov_fail "C1: the answer names the daemon: $started"
  area="$(ca_area "$c1")"
  [ -n "$area" ] || { prov_fail "C1: no state area of $c1 on the daemon"; return; }
  for f in memory.md decisions.md notes coordinator.toml ledger.md; do
    ca_exec "test -e '$area/$f'" || prov_fail "C1: $f is missing from the area"
  done

  say "coordinator area: C2 write in the area, restart the daemon, start again"
  ca_exec "printf 'a note\n' > '$area/notes/a.md'" || prov_fail "C2: notes/a.md not written"
  sleep 4
  ca_exec "printf '# Decisions\nkeep it\n' > '$area/decisions.md'" || prov_fail "C2: decisions.md not written"
  sleep 5
  for f in notes/a.md decisions.md; do
    log="$(ca_exec "git -C '$area' log --oneline -- '$f'" 2>/dev/null | wc -l)"
    [ "${log:-0}" -ge 1 ] || prov_fail "C2: $f is not committed before the restart"
  done
  before="$(ca_exec "git -C '$area' rev-list --count HEAD" 2>/dev/null)"
  # The stop names the running coordinator session for confirmation (the session probe counts the
  # area's session since #2460 M3), so it is confirmed like any other session.
  session="$(jq -r '.runtime.session' <<<"$started")"
  reply="$(prov_call "{\"id\": 42, \"type\": \"stop_provisioned_daemon\", \"daemon\": \"$did\", \"confirm_sessions\": []}")" ||
    prov_fail "C2: stop request failed"
  jq -e --arg s "$session" '.sessions // [] | index($s)' <<<"$reply" >/dev/null ||
    prov_fail "C2: the stop does not ask to confirm the coordinator session $session: $reply"
  prov_call "{\"id\": 42, \"type\": \"stop_provisioned_daemon\", \"daemon\": \"$did\", \"confirm_sessions\": $(jq -c '.sessions // []' <<<"$reply")}" >/dev/null ||
    prov_fail "C2: confirmed stop request failed"
  prov_wait_gone pod "$sel" || prov_fail "C2: the pod of $did is still there after stop"
  prov_call "{\"id\": 43, \"type\": \"start_provisioned_daemon\", \"daemon\": \"$did\"}" >/dev/null ||
    prov_fail "C2: start request failed"
  prov_back || { prov_fail "C2: the daemon $did did not come back after the stop and start"; return; }
  area="$(ca_area "$c1")"
  [ -n "$area" ] || { prov_fail "C2: the state area of $c1 is gone after the restart"; return; }
  ca_exec "grep -q 'a note' '$area/notes/a.md' && grep -q 'keep it' '$area/decisions.md'" ||
    prov_fail "C2: the note or the decision is gone after the restart"
  [ "$(ca_exec "git -C '$area' rev-list --count HEAD" 2>/dev/null)" -ge "${before:-1}" ] ||
    prov_fail "C2: the area's history is shorter after the restart (was $before commits)"
  # The restored session may still hold the area (Principle II): then the start is `occupied`.
  reply="$(ca_start 44 "$c1")"
  jq -e '(.type == "coordinator_runtime" and .runtime.state == "running") or .reason == "occupied"' <<<"$reply" >/dev/null ||
    prov_fail "C2: start after the restart answered: $reply"
  reply="$(ca_start 45 "$c1")"
  jq -e '.reason == "occupied"' <<<"$reply" >/dev/null || prov_fail "C2: a second session in the area was not refused occupied: $reply"

  say "coordinator area: C3 remove the coordinator; its area goes, the daemon stays"
  reply="$(prov_call "{\"id\": 46, \"type\": \"remove_coordinator\", \"coordinator\": \"$c1\"}")"
  jq -e '.runtime.state == "removed"' <<<"$reply" >/dev/null || prov_fail "C3: remove_coordinator answered: $reply"
  [ -z "$(ca_area "$c1")" ] || prov_fail "C3: the state area of $c1 is still on the daemon"
  prov_online || prov_fail "C3: the daemon $did is not online after the removal"
}

coordinator_area_steps
