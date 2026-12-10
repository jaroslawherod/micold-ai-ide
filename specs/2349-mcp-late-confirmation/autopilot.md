# Autopilot ledger — #2349 mcp-late-confirmation

Kept by the `speckit-autopilot` skill. Records what this flow owns and how far it got. `resume`
finds this file by its **Worktree branch** line. Keep it true.

- **Input**: Issue #2349 "Web client: MCP confirmation follow-ups (late confirm, denied/expired reporting, kind e2e)" (switched from the bug flow: new behaviour past the bug cap; old ledger specs/quick/2026-12-10-2349-mcp-confirmation-follow-ups.autopilot.md); labels: bug (now flow:feature)
- **Kind**: feature
- **Effort**: default
- **Supervised**: no
- **Issue**: #2349
- **Worktree branch**: fix/2349_web-client-mcp-confirmation-follow-ups-late
- **Started**: 2026-12-10
- **Phase**: milestone M1
- **Next step**: implement M1 (T001–T015); see *Handover*

## Pull requests

| PR | Purpose | Status | Merge SHA |
|---|---|---|---|
| #2355 | design (spec, plan, tasks) | merged | 5d4ed3adecdafa04b20e00995f4a2fd28d3373ca |

## Milestones

| ID | Tasks | Tier | Deliverable | PR | Status |
|---|---|---|---|---|---|
| M1 | T001–T015 | full | Late confirmation by follow-up call: `pending` with id, 10 min retained prompt, `confirmation_id` follow-up performs once after all re-checks | — | in progress |
| M2 | T016–T024 | full | Named confirmation outcomes with id and own message; retained prompts withdrawn on target/caller gone; audit; 034 contract | — | planned |
| M3 | T025–T035 | full | Retained prompt in the client: `retained` on the wire (protocol 110), dialog wording and countdown | — | planned |

## Decisions

| # | Phase | Question | Answer | By | Evidence |
|---|---|---|---|---|---|
| D1 | bug | Late confirmation | Option B: timeout reply carries the request id; prompt stays confirmable for a retained period after the unchanged 60 s timeout; agent polls once | decided by user | orchestrator prompt; specs/quick/2026-12-10-2349-mcp-confirmation-follow-ups.autopilot.md |
| D2 | bug | Denied/expired reporting | Yes: distinct error text per outcome, request id and outcome kind in the structured result | decided by user | same |
| D3 | bug | Kind e2e | Split to #2354, out of scope | decided by user | same |
| D4 | spec | Who performs a late-allowed operation | The agent's follow-up call with the id, after all checks re-run; a late Allow alone changes nothing | agent-resolved | specs/034-daemon-mcp-server/contracts/mcp-tools.md (check order, Results); crates/micold-daemon/src/state.rs DaemonState::confirm; confirmed in clarify: contracts/mcp-tools.md "abandoned: nothing changes" when no caller waits |
| D5 | spec | Retained period and follow-up shape | 10 min after the 60 s wait; same tool call with the id added, follow-up waits up to 60 s | agent-resolved | spec.md#Assumptions; confirmed in clarify: 10 min expiry precedent specs/1733 FR-005, specs/1951 FR-010; no polling tool in specs/034 contracts/mcp-tools.md |
| D6 | plan | Follow-up argument | `confirmation_id` (integer >= 1) on the six confirming tools incl. send_parent_input, parsed beside `Operation` | agent-resolved | research.md R1 |
| D7 | plan | Restart-unique ids | seed next_id with wall-clock ms x 1000 (< 2^53), no persistence | agent-resolved | research.md R2 |
| D8 | plan | Retained announcement | re-send ConfirmationRequested with `retained: true`, protocol 109 -> 110, client API PendingConfirmation.retained | agent-resolved | research.md R8 |
| D9 | plan | Follow-up target/process binding | resolved target, pty/turn or loss compared at follow-up; mismatch -> conflict, allow spent (extends FR-017 to all tools) | agent-resolved | plan review round 1 F1/F2; data-model.md *Target and binding re-check* |
| D10 | tasks | M1 has 15 tasks (> ~10): split US1? | Kept whole: scenarios 5-7 (re-checks, binding, loss) guard the allow itself; shipping the allow without them would let a late allow act on a restarted process or a changed worktree. Wire `retained` flag moved to M3 with the dialog (M1 re-announces with the existing message and a 10 min `expires_in_ms`) | agent-resolved | milestones.md rule 3; data-model.md *Target and binding re-check* |

## Review rounds

| Review | Round | Scope | Head | Snapshot | Verdict |
| --- | --- | --- | --- | --- | --- |
| Spec | 1 | design | 539e88e1da2410ec7da9f5f3ba8881108ef61eaa | cd2c3d96b4e066105385aede47b422e6fc762d74:1fc4d963c3f0d68e42c8413419773e0634a24164 | CHANGES: 3 MAJOR 3 MINOR, all fixed (FR-011 arg match, unique ids, id check order FR-005, FR-017, follow-up connection close) |
| Spec | 2 | design | 0d39560a9c50391cf7435de5e96e6691ac64bb1f | 9b1cf7ccdb4caad9262f58fb46e199d6c9a48909:539e88e1da2410ec7da9f5f3ba8881108ef61eaa | CLEAN: 2 MINOR fixed, prose only (FR-004 wording, failed re-check leaves allow unused) |
| Plan | 1 | design | fc508800e58c1849c6b65d9646a292d63859c1b6 | 7b11bdafd9504f95522e2949d55279c954f1c085:915837a8e965351e43bc9beae9c21d7cc050bf67 | CHANGES: 2 MAJOR 2 MINOR, all fixed (target re-check for send_parent_input, pty/turn binding across retention, policy-no-longer-confirms ends request, FR-016 audit test) |
| Plan | 2 | design | fc508800e58c1849c6b65d9646a292d63859c1b6 | 145c22272373bd7b301911e4be283b71f0ec44d0:fc508800e58c1849c6b65d9646a292d63859c1b6 | CLEAN |
| Tasks | 1 | design | 9c144c3c52119949e5fec7752b471f21c00ab356 | 00e11d7d7e5c6b770128b8b2ce675bbb46f3ed85:922f765d0a06b61c45d2c31a4ef3f2b8a128ad05 | CLEAN: 3 MINOR fixed, prose only (M3 Verify, M1 checkpoint wording, T014 test-first, T017 s3 dedupe); analyze: 0 CRITICAL/HIGH, 3 MEDIUM 6 LOW fixed in 922f765d0 |
| Design PR | 1 | 2355 | b3ba9692af8a0e0aa5b049f021ac4937d62474c6 | 955cedd4ad4c8353d1167e2c315945d6b3954349:6a93d51b539fb87feda1f68eba45acad61faad2e | CHANGES: 2 MAJOR 3 MINOR, all fixed in b3ba9692a (CallKey hashes full text not Debug; FR-018 + US1 s8 target/binding re-check spends allow; T030 version pins; pending message; M1 Verify whole mcp_cross_session) |
| Design PR | 2 | 2355 | b3ba9692af8a0e0aa5b049f021ac4937d62474c6 | 71f62125186639f3e18420b061f42847f274820a:b3ba9692af8a0e0aa5b049f021ac4937d62474c6 | CLEAN |

## Declined review findings

| Milestone | Review | Finding | Why declined |
|---|---|---|---|

## Handover

**Done**: branch-start on origin/main (5d4ed3ade, #2355 merged); ledger records the merge. No code yet:
the unit spent its context reading the code paths and fixing the design below. No PR.

**Next step**: implement M1 T001–T015 (speckit-implement with `Feature directory:
specs/2349-mcp-late-confirmation`; the tdd.run hook: there is no `tdd/test-list.md`, follow the
2327 convention, i.e. tasks.md is test-first and each story's cycle goes in `tdd/cycle-log.md`).
Then verify.md (review A high, review B, full gate) and pr.md.

**Code map** (read these ranges, not whole files): `crates/micold-daemon/src/mcp/confirm.rs` (209
lines, whole registry); `crates/micold-core/src/mcp/errors.rs` (113); core `mcp/tools.rs` TOOLS 836-1020,
`parse_call`/`parse_operation` 1072-1177 (30+ test call sites in `crates/micold-core/tests/mcp_tools_catalog.rs`
use `parse_call` -> `Operation`); daemon `mcp/tools.rs` `call()` 68-163, `ask_user` 744-779,
`confirm_session_op` 811-836, `session_lifecycle` 866-930, `interrupt_session` 952-1008,
`delete_worktree` 1038-1151 (`worktree_loss` 1155), `deliver_input`/`deliver_structured`/`send_parent_input`
2059-2221; `state.rs` `confirm` 5431-5490, `answer_confirmation`..`resolve_confirmation` 6526-6582,
replay at 3987, `open_turn` 10802 (`Option<(u64, TurnId)>`), `primary_pty` 10864 (`Option<Arc<PtySession>>`).
`sha2` is already a daemon dependency. Test harness: `tests/mcp/mcp_confirmations.rs` (helpers 32-110,
paused-time registry tests, `mod through_the_tool_server` 411+ over real MCP HTTP).

**Design worked out (follow unless the code disagrees)**:
- core: keep `parse_call -> Result<Operation>` for its callers; add `parse_tool_call -> Result<ParsedCall
  { operation, follow_up: Option<u64> }>` used by daemon `call()`. `confirmation_id` goes in the six tools'
  properties (so `parse_operation`'s unknown-key check passes it there and rejects it elsewhere) and is
  read in `parse_tool_call` (integer >= 1 else `invalid_input`).
- `ConfirmOutcome`: `TimedOut` becomes `Pending(u64)`; add `Expired(u64)`; `into_result` maps them to
  `OpError::pending(id)` / `OpError::expired(id)`; Declined/TargetGone keep today's text (M2 adds ids).
- Registry methods take `now: Instant`: `open(request, key, binding, now)`, `retain(id) -> Option<(prompt,
  until)>` (Waiting -> Retained{until = deadline + RETAIN_PERIOD}), `answer(id, allow)`, `expire(id, now)`
  (no-op unless until <= now), `abandon(id)` (Waiting only: the Drop guard in `confirm` must not withdraw
  a Retained prompt), `claim(id, caller, &key)`, `follow(id, now) -> Use{target,binding} | Wait{rx, until,
  target, binding} | Pending | Ended(OpError)` (a new waiter replaces the old, which gets `Pending(id)`),
  `detach(id, now)` on a follow-up's timeout (expire if past until, else waiter None -> pending),
  `spend(id)` when the re-run policy no longer confirms, `session_gone`/`caller_stopped`/`worktree_gone`
  (TargetGone; no withdrawal broadcast for an Allowed entry, it is not shown), `replay`.
- `CallKey::of(tool, &Operation)`: explicit encoding for the six confirming variants (full `text`),
  `Debug` for the rest (none hides data except `NonEmptyText`).
- `Binding::{Process(Weak<PtySession>), Turn((u64, TurnId)), Loss(LossSummary), None}` plus a recheck fn
  (target equality, `Weak::ptr_eq`, turn equality, loss fields with the `unreadable` rule) giving the two
  contract `conflict` messages. Structured `send_session_input` binds `None`.
- daemon tools: replace the `hangup: &CancellationToken` parameter threading with an `Asking { hangup,
  key: CallKey, follow_up: Option<FollowUp> }` built in `call()` after `claim`; `ask_user` takes
  `Option<ConfirmedOp>` and the binding: `None` + follow-up -> `state.spend`; follow-up -> `state.follow_up`
  (select with hangup); else `state.confirm(request, key, binding)`. `confirm`/`ask_user`/`confirm_session_op`
  take `&Arc<DaemonState>` (the expiry task holds a `Weak`). Compute `worktree_loss` only when confirming.
- `DaemonState::follow_up` checks `rx.try_recv()` before `detach` on timeout (allow at the same instant).

## Open escalation

None.

## Follow-ups not done

- Kind e2e of the confirmation flow: #2354.
