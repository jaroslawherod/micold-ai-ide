# Data model: MCP late confirmation

**Feature**: 2349-mcp-late-confirmation | [plan.md](./plan.md) | [research.md](./research.md)

Extends feature 034's TM5 (`crates/micold-daemon/src/mcp/confirm.rs`). All in memory, inside the
daemon state's lock.

## Constants

| Name | Value | Meaning |
|---|---|---|
| `CONFIRM_TIMEOUT` | 60 s (unchanged) | The first call's wait, and each follow-up's longest wait (FR-001, FR-007) |
| `RETAIN_PERIOD` | 10 min | How long a prompt stays answerable after the first 60 s (FR-002) |

## Registry

| Field | Type | Notes |
|---|---|---|
| `next_id` | `u64` | Seeded from wall-clock ms × 1 000 (research R2); +1 per prompt; never reused |
| `live` | `BTreeMap<u64, Live>` | Open requests, oldest first (replay order) |
| `ended` | `HashMap<u64, Ended>` | Every request that ended this run (FR-012) |

### Live

| Field | Type | Notes |
|---|---|---|
| `request` | `ConfirmRequest` | Unchanged: project, caller, caller label, operation, target, target label, loss, self-targeted |
| `key` | `CallKey` | Tool name + SHA-256 of a canonical encoding of the parsed `Operation`, text included (research R4) |
| `phase` | `Phase` | Below |
| `binding` | `Binding` | What the allow is bound to beyond the arguments, read when the prompt opens (below) |

### Binding

| Variant | For | Compared at the follow-up |
|---|---|---|
| `Process(Weak<PtySession>)` | terminal `interrupt_session`, `send_session_input`, `send_parent_input` | `Weak::ptr_eq` with the target's current primary pty: a restart is another process |
| `Turn((u64, TurnId))` | structured `interrupt_session` | equal to `state.open_turn(session)` now |
| `Loss(LossSummary)` | `delete_worktree` | equal to a fresh `worktree_loss` (FR-017) |
| `None` | `stop_session`, `delete_session` | — |

`request.target` (the resolved `ConfirmTarget`) is compared too: `send_parent_input` resolves its
target session anew on each call (`parent_session`), so a follow-up can resolve another session
than the prompt named.

### Phase

| Variant | Holds | Shown to windows | Meaning |
|---|---|---|---|
| `Waiting { deadline, waiter }` | first call's `oneshot::Sender<Answer>`, `deadline` = opened + 60 s | yes, `retained: false` | The first call waits |
| `Retained { until, waiter: Option<Sender> }` | `until` = first deadline + 10 min; a follow-up's waiter while one waits | yes, `retained: true` | No answer yet; the agent's call returned `pending` |
| `Allowed { until }` | — | no (withdrawn on the answer) | The user allowed it; no call has used it yet |

### Ended

| Field | Type | Notes |
|---|---|---|
| `caller` | `SessionId` | For the other-caller check (FR-011) |
| `key` | `CallKey` | For the argument check (FR-011) |
| `outcome` | `EndedOutcome` | `Expired` \| `Declined` \| `TargetGone` |

`Expired` covers: unanswered at `until`, an allow already used, an allow left unused at `until`,
and a first call abandoned by its connection (FR-012: "expired when it expired unanswered or its
allow was already used"; an abandoned request's id was never given to the agent).

## Outcome kinds (wire)

`ConfirmOutcomeKind` in `micold-core::mcp::errors`, serialised snake_case:

| Kind | Category | Has id |
|---|---|---|
| `pending` | `needs_confirmation` | yes |
| `declined` | `refused_by_policy` | yes |
| `expired` | `needs_confirmation` | yes |
| `no_window` | `needs_confirmation` | no |
| `target_gone` | `not_found` | yes |

`OpError.confirmation: Option<ConfirmationFailure { outcome: ConfirmOutcomeKind, id: Option<u64> }>`.

## Transitions

```text
open ──(window connected)──▶ Waiting ──allow──▶ [first call performs] ──▶ Ended(Expired: used)
  │                            │  ├─decline──▶ Ended(Declined)
  │                            │  ├─target/caller gone──▶ Ended(TargetGone)
  │                            │  ├─connection closed──▶ Ended(Expired)          (withdrawn, unchanged)
  │                            │  └─60 s──▶ Retained{until}  (re-announced retained; call → pending)
  └─(no window)──▶ no entry; call → no_window

Retained ──allow, no waiter──▶ Allowed{until}             (withdrawn)
Retained ──allow, follow-up waits──▶ [follow-up performs] ──▶ Ended(Expired: used)
Retained ──decline──▶ Ended(Declined)                      (withdrawn; a waiting follow-up → declined)
Retained ──until──▶ Ended(Expired)                         (withdrawn; a waiting follow-up → expired)
Retained ──target/caller gone──▶ Ended(TargetGone)         (withdrawn; a waiting follow-up → target_gone)
Retained ──follow-up's 60 s──▶ Retained                    (waiter detached; follow-up → pending)
Retained ──follow-up's connection closed──▶ Retained       (waiter detached; nothing withdrawn)

Allowed ──follow-up reaches the confirmation step──▶ Ended(Expired: used); operation performed
Allowed ──follow-up, delete_worktree loss changed──▶ Ended(Expired: used); conflict (FR-017)
Allowed ──follow-up, resolved target or binding changed──▶ Ended(Expired: used); conflict (FR-018)
Live ──follow-up whose re-run policy needs no confirmation now──▶ Ended(Expired: used); withdrawn;
        operation performed
Allowed ──follow-up fails an earlier check──▶ Allowed      (unused, FR-005)
Allowed ──until──▶ Ended(Expired)
Allowed ──target/caller gone──▶ Ended(TargetGone)
```

The first transition wins: every one runs under the daemon state's lock, and a transition from a
phase the request is no longer in is a no-op (spec edge case *Concurrent answer and expiry*).
A second follow-up while one waits replaces the waiter; the earlier call returns `pending`.

## Follow-up lookup (`Registry::claim(id, caller, key)`)

| Found | Result |
|---|---|
| nothing, or `caller` differs, or `key` differs | `invalid_input`, same message for all three (no reveal, FR-011) |
| `Ended` | its outcome's failure with the id (FR-012) |
| `Live` | a `FollowUp { id }` token; the tool's checks run, then `DaemonState::follow_up` |

## Target and binding re-check (FR-018)

Before an allow is used by a follow-up, the resolved `ConfirmTarget` and the `Binding` are compared
with the stored ones. A difference spends the allow and fails `conflict` ("the target changed since
the prompt"; for a worktree, FR-017's message). This carries over today's rule that "a restart
while the prompt waits is another process, and the approval does not carry over to it"
(`tools.rs` `interrupt_session`, `deliver_input`) to the retained period.

## Loss re-check (FR-017)

`Binding::Loss` holds the summary the prompt listed. A `delete_worktree` follow-up reads
`worktree_loss` again before using the allow; when `files`, `files_more`, `commits` or
`commits_more` differ, the allow is spent and the call fails `conflict` ("the worktree changed
since the prompt"). `unreadable` on either side counts as differing only when the other side is
readable.
