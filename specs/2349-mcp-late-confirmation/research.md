# Research: MCP late confirmation and outcome reporting

**Feature**: 2349-mcp-late-confirmation | [plan.md](./plan.md) | [spec.md](./spec.md)

No item of the Technical Context was left `NEEDS CLARIFICATION`. The decisions below settle the
choices the spec leaves to the plan, from the code as it is on `main`
(`crates/micold-daemon/src/mcp/confirm.rs`, `state.rs` `DaemonState::confirm`, `mcp/tools.rs`
`ask_user`, `crates/micold-core/src/mcp/errors.rs`, `orchestrator/watch.rs`,
`apps/client/src/features/session/ConfirmationHost.tsx`).

## R1 — The follow-up argument

- **Decision**: An optional integer argument `confirmation_id` on the six tools that can ask for a
  confirmation: `delete_worktree`, `stop_session`, `delete_session`, `interrupt_session`,
  `send_session_input`, `send_parent_input`. It is parsed beside the `Operation`, not inside it:
  `parse_call` yields the `Operation` (unchanged) and an `Option<u64>` follow-up, so "same
  arguments" is `Operation` equality.
- **Rationale**: Spec Assumption: "the follow-up is the same tool call with the id added". A
  separate field keeps the `Operation` variants and their 40-odd match sites unchanged, and makes
  the argument match exact. `send_parent_input` also confirms (Confirm each send, spec 1945), so it
  is a confirming tool too. A non-integer, negative or zero value is `invalid_input` from the
  arguments alone (spec edge case *Empty input*); the existing unknown-argument check rejects it on
  every other tool.
- **Alternatives**: a `poll_confirmation` tool (rejected by D5: no polling tool, and it could not
  return the operation's result); a string id (no gain; ids are numbers on the wire already).

## R2 — Ids that are never reused, also across restarts

- **Decision**: `Registry::default()` seeds `next_id` with the wall-clock milliseconds since the
  Unix epoch times 1 000 (`SystemTime::now()`), then increments by one per prompt.
- **Rationale**: FR-011 needs ids unique across restarts without persisting anything (spec
  Assumption: prompts are in memory only). A later run's seed exceeds every id an earlier run
  issued unless that run opened more than 1 000 prompts per millisecond of its uptime. The value
  (≈1.8·10^15 in 2026) stays below 2^53, so the TypeScript client, which reads JSON numbers as
  doubles, sees it exactly. A clock set backwards between runs could collide; the id check then
  still requires the same caller and the same arguments, so a collision can at worst be refused,
  never applied to another request.
- **Alternatives**: a counter persisted under the daemon's state dir (a write per prompt, and
  stateless daemons have no durable dir); random 53-bit ids (no ordering, which the replay and the
  orchestrator's sort use).

## R3 — Registry states

- **Decision**: One map of live requests, each in a phase, plus a map of ended outcomes:
  `Waiting` (the first call waits, 60 s), `Retained` (no caller waits, or a follow-up waits; ends at
  `retained_until`), `Allowed` (answered allow, not used yet; ends at `retained_until`); ended:
  `Expired` (unanswered, used, or abandoned), `Declined`, `TargetGone`. Detail:
  [data-model.md](./data-model.md).
- **Rationale**: FR-012 needs ended outcomes until the daemon stops; FR-005/FR-006 need an allow
  that outlives the answer; FR-007 needs a follow-up waiter. An enum makes "an allowed answer with a
  waiter" unrepresentable (Principle V).
- **Alternatives**: keeping ended requests in the live map with a flag (every scan would have to
  skip them, and they would leak into `replay`).

## R4 — What "same arguments" compares

- **Decision**: The tool name plus a SHA-256 digest of a canonical encoding of the parsed
  `Operation` (`CallKey::of`, which feeds every field in a fixed order, including the full text
  inside `NonEmptyText`), stored as a 32-byte `CallKey` on the live and the ended entry. Not the
  `Debug` text: `NonEmptyText`'s `Debug` shows only the length (`crates/micold-core/src/mcp/tools.rs`),
  so two texts of equal length would share a key.
- **Rationale**: FR-011 compares the target and every flag. `Operation` holds `text` for
  `send_session_input`; storing a digest keeps the agent's text out of a map that lives until the
  daemon stops. The encoding is stable within one build, and ids never survive a restart, so the
  key never crosses builds. A follow-up that names the target differently (`stop_session` with the
  session omitted versus its own id) is a different call: the agent repeats the call it made.
  The key covers the arguments only. What they resolve to is checked later, at the confirmation
  step (R5): `send_parent_input` has no target argument and resolves its parent session on every
  call, and a target session may restart while the prompt is retained.
- **Alternatives**: hashing the `Operation`'s `Debug` text (hides `text` behind its length, so a
  changed text of equal length would pass); storing the `Operation` (keeps the text in memory for the daemon's life);
  comparing only target and flags (a changed `text` would be typed under an allow given for other
  text the user never saw either way, but the spec says the arguments must match).

## R5 — Where the follow-up enters the check order

- **Decision**: In `tools::call`, after `parse_call` and before the tool's own handler, a follow-up
  is looked up (`Registry::claim`): unknown, another caller's or other arguments → `invalid_input`
  ("no confirmation request <id> for this call"); ended → its outcome's failure. A live one is
  carried to the tool's handler as a `FollowUp` token. The handler runs scope, input, policy and
  conflicts as today; at the confirmation step `ask_user` takes the token and calls
  `DaemonState::follow_up` instead of opening a prompt. Before an allow is used, the newly resolved
  target and the binding (the pty or open turn the prompt was about; the worktree's loss) are
  compared with those stored when the prompt opened; a difference spends the allow and fails
  `conflict` (data-model *Target and binding re-check*). If the re-run policy no longer needs a
  confirmation (the user changed the cross-session setting to Auto), the call proceeds and the
  request ends as used (`Expired`) and is withdrawn, so one id never performs twice.
- **Rationale**: FR-005's order: arguments → id → the contract's order → answer. A withdrawn
  target answers `target_gone` from the id check because withdrawal moved it to the ended map.
- **Alternatives**: checking the id at the confirmation step only (a follow-up for a deleted
  target would then answer `not_found` from scope, not `target_gone` with the id, which FR-005
  rules out).

## R6 — Timers

- **Decision**: When the first call's 60 s passes, the registry moves the request to `Retained`
  and re-broadcasts `ConfirmationRequested` with `retained: true`, the same id and
  `expires_in_ms` = 600 000. `DaemonState` spawns one task per retained request
  (`tokio::time::sleep_until(retained_until)`, holding a `Weak<DaemonState>`) that then resolves it
  as `Expired` if it is still live, and broadcasts the withdrawal. A follow-up waits with
  `timeout_at(min(now + 60 s, retained_until))`. `ask_user` and `confirm` take `&Arc<DaemonState>`
  (every tool handler already holds one).
- **Rationale**: FR-003 withdraws at the end of the retained period from every window, which needs
  a timer independent of any call. Paused tokio time drives it in tests as it drives the 60 s
  today (`mcp_confirmations.rs`).
- **Alternatives**: expiring lazily on the next lookup (windows would keep showing an expired
  prompt); one sweeper task for all (needs its own wake-up bookkeeping for no gain at this scale).

## R7 — Error shape

- **Decision**: `OpError` gains `confirmation: Option<ConfirmationFailure { outcome, id }>`;
  `tool_failure` emits it inside the error object:
  `{"error":{"category":…,"message":…,"confirmation":{"outcome":"pending","id":17}}}` (`id` absent
  for `no_window`). Messages per outcome: [contracts/mcp-follow-up.md](./contracts/mcp-follow-up.md).
- **Rationale**: FR-009/SC-002: the outcome from the structured result alone. `OpError` is built
  only through its constructors (no struct literals in the workspace), so the new field defaults
  to `None` everywhere else. The text keeps `<category>: <message>`.
- **Alternatives**: a new category per outcome (FR-009 keeps the categories as they are).

## R8 — The wire

- **Decision**: `DaemonMsg::ConfirmationRequested` gains `#[serde(default)] retained: bool`;
  `expires_in_ms` means the time left of the current phase (the 60 s, or the 10 minutes).
  `PROTOCOL_VERSION` 109 → 110; `MIN_COMPATIBLE_PROTOCOL_VERSION` stays 97. The client API's
  `PendingConfirmation` gains `retained: bool` (`#[serde(default)]`), regenerated into
  `client-api.schema.json` and the TS types. The orchestrator's `apply_confirmation` already
  replaces a held prompt with the same id, so the re-announcement updates it in place.
- **Rationale**: Control frames are JSON, so a defaulted field is read by an older peer as absent.
  An older orchestrator shows a retained prompt as a normal one with a longer timer; a newer
  orchestrator reads an older daemon's prompts as not retained. Neither side breaks, so no
  capability is needed.
- **Alternatives**: a separate `ConfirmationRetained { id, expires_in_ms }` message (an older
  orchestrator would ignore it and drop the prompt at 60 s, losing the late answer).

## R9 — The dialog

- **Decision**: `ConfirmationHost` keeps one deadline per prompt (`Date.now() + expires_in_ms`
  when the list arrives) and, for `retained`, shows "The agent is no longer waiting. It will apply
  your answer when it asks again." and "Expires in {minutes}:{seconds}", refreshed with
  `useNow(1000)`. The Confirm button keeps its label; nothing claims the operation is done. Keys in
  `en.json` and `pl.json`.
- **Rationale**: FR-013 and US3. A deadline from the wall clock survives background-tab timer
  throttling (Principle VI); `useNow` is the existing shared hook (Principle VIII).
- **Alternatives**: a countdown that decrements per tick (drifts in a background tab).

## Plan decisions for the ledger

| # | Question | Answer | Evidence |
|---|---|---|---|
| P1 | Follow-up argument | `confirmation_id` (integer) on the six confirming tools, parsed beside `Operation` | R1; spec Assumption *follow-up* |
| P2 | Restart-unique ids | wall-clock ms × 1 000 seed, < 2^53 | R2; FR-011 |
| P3 | Retained announcement | re-send `ConfirmationRequested` with `retained: true`, protocol 110 | R8 |
