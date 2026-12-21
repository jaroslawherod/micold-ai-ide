# Implementation Plan: MCP confirmation follow-ups — late confirmation and outcome reporting

**Branch**: `fix/2349_web-client-mcp-confirmation-follow-ups-late` | **Date**: 2026-12-10 | **Spec**: [spec.md](./spec.md)

**Input**: Feature specification from `specs/2349-mcp-late-confirmation/spec.md`

## Summary

An agent's destructive MCP request still waits 60 s for the user. When that wait ends unanswered,
the prompt is no longer withdrawn: it is **retained** for 10 minutes and re-announced to every
window as one the agent no longer waits on. The tool call fails `needs_confirmation` with a
structured `confirmation: {id, outcome: "pending"}`. The agent repeats the same call with
`confirmation_id: <id>`; the daemon checks the id first (unknown, other caller, other arguments →
`invalid_input`; ended → that outcome), re-runs every check of the original call, then uses the
stored answer instead of opening a new prompt: an allow is spent once and the operation runs, an
unanswered prompt is waited on for up to 60 s more. Every confirmation failure carries an outcome
kind (`pending`, `declined`, `expired`, `no_window`, `target_gone`) with its own message. Ids are
seeded from the wall clock so they are not reused across restarts.

The work sits in three layers: the daemon's confirmation registry and the MCP tools
(`crates/micold-daemon/src/mcp/`), the wire (`DaemonMsg::ConfirmationRequested.retained`, protocol
109 → 110; client API `PendingConfirmation.retained`), and the client dialog
(`apps/client/src/features/session/ConfirmationHost.tsx`). Design detail: [research.md](./research.md),
[data-model.md](./data-model.md), [contracts/](./contracts/).

## Technical Context

**Language/Version**: Rust (workspace toolchain, edition 2021) for core and daemon; TypeScript +
React Native (Expo, react-native-web) for `apps/client`.

**Primary Dependencies**: tokio (timers, `oneshot`), serde/serde_json, schemars (client API schema),
sha2 (already a dependency of `micold-core` and `micold-daemon`); react-native-paper in the client.

**Storage**: In memory only (the confirmation registry inside `DaemonState`'s lock). Nothing persisted;
ids are made restart-unique by seeding, not by storage (research R2).

**Testing**: `cargo test` — unit tests in `crates/micold-daemon/src/mcp/confirm.rs` and
`crates/micold-core/src/mcp/{tools,errors}.rs`; integration tests in
`crates/micold-daemon/tests/mcp/mcp_confirmations.rs` and `tests/mcp_cross_session.rs` (paused tokio
time, fake window over the daemon wire, real MCP HTTP calls); orchestrator `watch.rs` tests; client
API round-trip tests in `client_api/messages.rs` and `tests/client_api_schema.rs`; Jest for
`ConfirmationHost.test.tsx`.

**Target Platform**: Linux daemon and orchestrator; client on web (Chromium, Firefox, Safari) and
native builds.

**Project Type**: Multi-crate Rust workspace plus a React Native client (existing layout).

**Performance Goals**: None new. Registry operations stay O(prompts) under the existing lock; one
tokio timer per retained prompt.

**Constraints**: The 60 s wait, the categories of each outcome and the contract's check order are
unchanged (spec FR-001, FR-009). Ids stay below 2^53 so the TypeScript client reads them exactly.
No operation is performed without an agent call (FR-008, SC-003).

**Scale/Scope**: A handful of prompts per daemon at a time; ended outcomes kept for the daemon's
run (a few bytes each).

## Constitution Check

*GATE: Must pass before Phase 0 research. Re-check after Phase 1 design.*

- [x] **I. Test-First (NON-NEGOTIABLE)**: PASS with one recorded deviation. Each behaviour gets a
  failing test first: the registry state machine (unit, paused time), the follow-up checks and
  outcome kinds over real MCP HTTP calls and the real daemon wire (integration), the protocol and
  client API round trips, and the dialog (Jest). The end-to-end test through a deployed stack
  (web client, orchestrator, daemon on kind) is #2354 by the user's decision D3: see Complexity
  Tracking.
- [x] **II. Multi-Session Support**: PASS. A request is bound to its calling session; a follow-up
  from another session with the same id fails `invalid_input` and reveals nothing (FR-011); two
  agents on the same target get two prompts.
- [x] **III. Worktree Integration**: PASS. No new worktree operation; `delete_worktree`'s follow-up
  re-reads the worktree's loss and refuses on change (FR-017); a changed target or process
  refuses too (FR-018).
- [x] **IV. Local-First Storage (NON-NEGOTIABLE)**: PASS. In-memory only; no new service.
- [x] **V. TypeScript + React Native Client, Rust Core**: PASS. The client reads the new field
  through the generated types (`scripts/api-types.sh`); registry states are an enum, so an allowed
  answer with a waiter, or a retained prompt without a deadline, cannot be represented.
- [x] **VI. Linux Daemons, Web Client Reach**: PASS. The countdown is computed from a wall-clock
  deadline (`Date.now()` + `expires_in_ms` at receipt) with the existing `useNow` hook, so a tab
  throttled in the background shows the right time when it returns; no browser-specific code.
- [x] **VII. Documentation First-Class**: PASS. `docs/user-guide/agent-tools.md` (*confirmation*
  section) and the feature-034 contract (FR-015) change in the same PR.
- [x] **VIII. Reusable UI Component Foundation**: PASS. The dialog stays on `AppDialog`; the time
  left reuses `platform/useNow.ts`; no new one-off component.

Post-design re-check: PASS, same deviation.

## Project Structure

### Documentation (this feature)

```text
specs/2349-mcp-late-confirmation/
├── plan.md              # This file
├── research.md          # Phase 0: decisions R1-R9
├── data-model.md        # Phase 1: registry states and transitions
├── quickstart.md        # Phase 1: validation scenarios
├── contracts/
│   ├── mcp-follow-up.md     # tool argument, error shape, messages, check order
│   └── protocol-delta.md    # DaemonMsg / client API field, protocol 109 → 110
└── tasks.md             # Phase 2 (speckit-tasks)
```

### Source Code (repository root)

```text
crates/micold-core/src/
├── mcp/errors.rs              # OpError.confirmation; tool_failure emits it
├── mcp/tools.rs               # confirmation_id property on the six confirming tools; parse into a
│                              #   ParsedCall { operation, follow_up }; descriptions
├── mcp/jsonrpc.rs             # server instructions: the follow-up
├── protocol/messages.rs       # DaemonMsg::ConfirmationRequested.retained
├── protocol/version.rs        # PROTOCOL_VERSION 109 → 110
└── client_api/messages.rs     # PendingConfirmation.retained

crates/micold-daemon/src/
├── mcp/confirm.rs             # Registry: id seed, phases, ended outcomes, follow-up lookup
├── mcp/tools.rs               # call(): id check first; ask_user() uses the follow-up; FR-017, FR-018;
│                              #   audit fields
├── state.rs                   # DaemonState::confirm / follow_up / expiry timer / answer
└── orchestrator/watch.rs      # HeldConfirmation.retained → PendingConfirmation.retained

crates/micold-daemon/tests/
├── mcp/mcp_confirmations.rs   # registry over the daemon wire
└── mcp_cross_session.rs       # send_session_input follow-up (updated 60 s test)

packages/protocol/
├── schema/client-api.schema.json   # regenerated
└── src/                            # regenerated types; mock gains `retained`

apps/client/src/
├── features/session/ConfirmationHost.tsx
└── i18n/{en,pl}.json
apps/client/tests/session/ConfirmationHost.test.tsx

docs/user-guide/agent-tools.md
specs/034-daemon-mcp-server/contracts/mcp-tools.md   # FR-015
```

**Structure Decision**: The existing workspace layout. The state machine lives in `confirm.rs`
(pure, testable with paused time); `state.rs` keeps only the locking, broadcasting and timer glue;
`tools.rs` keeps the check order.

## Complexity Tracking

| Violation | Why Needed | Simpler Alternative Rejected Because |
|-----------|------------|-------------------------------------|
| Principle I: no end-to-end test through a deployed stack (web client → orchestrator → daemon) in this feature | The user split it to #2354 (decision D3) | Doing it here is out of the user's scope. The real path is still covered piecewise: MCP over real HTTP and a window over the real daemon wire (integration), the orchestrator relay (`watch.rs`), and the dialog (Jest) |
