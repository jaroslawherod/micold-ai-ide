# Amendment: M9 restart ladder and M10 cleanup (drift check, 2026-12-21)

Amends `plan.md` M9, M10, M20 and M22. Checked against main after #2460 (coordinator pods) and #2778
(coordinator web).

## Built vs gap

| Piece | Built | Gap |
| --- | --- | --- |
| Exit detection, restart policy | `supervisor.rs` (PTY exit), `supervision.rs::supervise_exit` -> core `Session::on_unexpected_exit`: `MAX_RESTART_ATTEMPTS = 3`, `claude --resume`, `RESTART_STABLE_AFTER` 10 s clears the counter | No backoff between restarts, no per-unit (epic) ladder, no `escalated` message, no stale-base exemption |
| Coordinator pod recovery (#2460) | `core/orchestrator/coordinator_pod.rs` (`Recovering`, `PodCause::Lost`, `Bounds`, `failed_attempt`), `coordinator_pods.rs` task | Covers the coordinator's own pod only, not worker units |
| Daemon liveness | `core/orchestrator/liveness.rs` heartbeat (daemon up/down), `idle.rs`, `activity.rs` (local turn signal) | Nothing reports context size or last activity to the orchestrator, so a wedged-but-up pod is invisible |
| Unit table, `done`, fencing, reset, cleanup | Not built (M5, M6, M7, M22 still plan) | M9 and M10 depend on them |
| Shell supervisor | `scripts/autopilot/supervisor*.sh`, `coordinator` skill "Wake and recover" (`SKILL.md` l.272, `resume.md` l.49: 1 restart then escalate) | Still the only ladder for units |

Drift rule: M9 must reuse the core FSM (`on_unexpected_exit`) and the pod `Bounds` pattern, not add a
second crash counter. The plan text "3-failure breaker" equals the existing constant; the new work is
the backoff, the unit-level wiring and the events.

## M9 design

1. **Ladder state** on the orchestrator unit row: `failures` (u8), `next_retry_at`, `attempt`
   (unchanged by resume). Pure function `ladder_step(failures, cause, now) -> Resume{at} | Fail`
   in core beside `coordinator_pod.rs`; table-tested.
2. **Backoff** 10, 30, 90, 270, 600 s (capped at the last value) before the k-th resume; failure 3
   opens the breaker: unit `failed`, one `escalated` message to the coordinator inbox (M7). Because
   the breaker is 3 the 270 and 600 s steps are reachable only through the stuck path below and a
   configurable breaker; keep them in the table so raising the limit needs no code.
3. **Resume** = one `--resume` of the same conversation, same worktree, same daemon, same attempt
   (Q4); it is failure 1. A stale-base refusal does not increment `failures`. A daemon loss goes to
   M19 (new attempt), not here.
4. **Stability reset**: `failures` clears after the 10 s `RESTART_STABLE_AFTER`, as today.
5. **Escalation while alive** (a coordinator asking to restart a worker whose process is up) is
   ignored with a refusal code (M23).
6. **Reset action**: preconditions (unit owned, no unmerged unpushed work, no pending answer
   unsent, caller is the coordinator); bumps mailbox `generation` (M22), re-injects the preamble,
   and sends the asker of any open question one notice.
7. **Where**: core ladder fn; daemon `supervision.rs` takes the delay from the orchestrator unit row
   via the existing link (`ops.rs`); orchestrator persists `failures`.

### Stuck and idle detection (wedged but up)

A live process that does nothing never trips the exit path. Add to the daemon's session report
(heartbeat or `SessionChanged`): `context_tokens` (from the CLI's transcript/statusline usage) and
`last_activity_at` (from `activity.rs`/`idle.rs`, last output or tool event). Orchestrator rule:
`now - last_activity_at > stuck_after` (default 15 min, per-template) and no open question
-> emit an `event` `stuck` to the coordinator; after a second `stuck_after` with no change the
orchestrator counts a failure on the ladder and kills then resumes (fenced per M22: never assume
dead without proof of exit). `context_tokens` over 90% of the window emits `context_full` (the
coordinator decides reset). Wire change: bump `PROTOCOL_VERSION`.

## M10 design

`cleanup(unit)` runs after `done` and the PR merged event (M8): checks (1) PR merged on GitHub, (2)
`done` received with `outcome=succeeded`, (3) unit owned by this coordinator's epic, (4) worktree
clean and pushed. Any miss returns a refusal code and changes nothing; a `failed` unit is never
cleaned as merged. Then `delete_worktree`, release the unit, revoke the per-attempt capability and
git credential (M22). Reuses the daemon's existing safe-remove checks; the orchestrator calls it,
nothing shell-side.

## PR split

- **PR1 (M9 + M10, large)**: core ladder and cleanup preconditions, orchestrator unit-row fields,
  daemon stuck/idle report, protocol bump, `escalated`/`stuck`/`context_full` events, reset and
  cleanup actions. Label `run-e2e`.
  - Kind e2e A (ladder): kill a worker child; it resumes after 10 s with the same attempt; kill
    twice more: the unit is `failed` and one `escalated` reaches the coordinator; a stale-base
    refusal does not count; an escalation while alive is refused.
  - Kind e2e B (stuck): stop a pod's output; `stuck` arrives after `stuck_after` (set small in the
    test) and a resume follows.
  - Kind e2e C (cleanup/reset): unmerged PR, dirty tree and foreign parent each refused; merged
    unit deleted and its capability rejected; reset sends the waiting asker one notice.
- **PR2 (retire shell)**: delete `scripts/autopilot/supervisor*.sh`, `supervised.sh` callers,
  `runs-of-parent.sh`/`safe-to-remove.sh` duplicates, and the coordinator skill "Wake and recover"
  section plus `resume.md` row 3; update `docs/SUMMARY.md` links. M20 only the skill shrink of those
  two parts (small); the full preamble work stays its own later PR. Kind e2e: the PR1 suite re-run
  with the scripts removed (guard test: no script references remain).

Order: M5, M6, M7, M22 before PR1 (M22 fencing is needed for reset and revocation); if M22 is not
yet built PR1 ships reset without generation bump and M22 adds it.

## Parked units

A unit can be parked: idle on purpose (for example waiting on CI), neither exited nor stuck.

- `UnitSupervisor::park(unit)`, `unpark(unit, now) -> UnitAction`, `set_parked(unit, bool, now)`.
- Parked: `on_report` yields no `stuck`, `context_full` or restart (`ActivityVerdict::Parked`,
  `ActivityReport.parked`); `on_exit` is recorded but spends no attempt and starts no resume.
- Unpark restarts the idle clock (earlier activity does not count as silence). An exit seen while
  parked is laddered then, and `unpark` returns that action.

## Decisions for the human

1. Breaker stays 3 (matches the built constant) with 270/600 s reachable only via config: ok?
2. `stuck_after` default 15 min and `context_full` at 90%: ok?
3. PR1 before M22 (reset without fencing) or after?
