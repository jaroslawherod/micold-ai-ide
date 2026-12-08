# Implementation Plan: MCP tools across daemons

**Branch**: `feat/1727_triage-mcp-across-daemons` | **Date**: 2026-12-08 | **Spec**: [spec.md](spec.md)

**Input**: Feature specification from `specs/1727-mcp-across-daemons/spec.md` (issue #1727, epic #1722; covers `specs/orchestrator/spec.md` FR-008 and FR-009)

## Summary

Each daemon's tool server (`crates/micold-daemon/src/mcp/`) answers only for the caller's project on
its own daemon. This feature adds a **peer path**: a tool call whose target is on another daemon of
the caller's project goes over the caller daemon's existing orchestrator link to the orchestrator,
which relays it to the target daemon the way `orchestrator/list.rs` already asks daemons for rows.

- **Caller daemon** (`mcp/peer.rs`, new): holds the policy decision and the user's confirmation. The
  cross-session setting of the caller's daemon (FR-010) runs through the unchanged
  `policy::decide`. A confirmable act is **two-phase**: `Prepare` on the target (scope, hidden,
  state conflicts, no-ops, loss summary; nothing changes), then the confirmation in the caller
  daemon's own windows with the target daemon named (FR-005), then `Commit`. A refused, conflicting
  or no-op request therefore never prompts, as today (tools.rs header).
- **Orchestrator** (`orchestrator/peer.rs`, new): receives a `PeerCall` from a daemon's link,
  resolves the daemons that serve the caller's project by `ProjectSnapshot.identity` (#1723), drops
  the ones that opted out (never naming them), asks the rest in parallel under a deadline, merges
  with the existing `merge_lists`, and answers with the rows plus a note per daemon it could not ask.
- **Target daemon** (`mcp/peer_serve.rs`, new): serves `PeerServe` on a conversation the
  orchestrator opens. It is authoritative for the opt-out (FR-007) and for the project match, and
  runs the same read and act functions as a local call with a remote `Caller`.
- **Core** (`micold-core::mcp::peer`, new, pure): the wire types, the qualified-ref text form, the
  scope and opt-out rules, the reason texts and the row/qualification shaping, so every rule is a
  table test.
- **Setting**: `[mcp] hide_from_other_daemons` (default `false`) in the daemon configuration (FR-008);
  announced on the link (`LinkAnnouncement.hidden_from_peers`, new optional field) and kept by the
  registry while the daemon is offline.

No new transport: the request rides the daemon's link as control frames (`link.rs::inbound` handles
known `ClientMsg` variants; the new variants are added there), the relay uses the orchestrator's existing conversation
mechanism (`orchestrator/list.rs`), and confirmations use the existing `ConfirmationRequested`
messages with one added optional field.

## Technical Context

**Language/Version**: Rust (workspace toolchain, edition 2021). Core is render-free.

**Primary Dependencies**: existing only: tokio, serde/serde_json, tokio-util, `micold-core`
(`protocol::{messages,routing,version}`, `orchestrator::{list_merge,announce,registry}`,
`mcp::{policy,tools,errors}`, `project_identity`, `daemon_config`), `micold-daemon`
(`mcp::{tools,confirm,server}`, `orchestrator::{link,hub,list}`, `orchestrator_link`). No new crate.

**Storage**: per daemon record in the orchestrator's registry (`orchestrator/registry.json`,
`record.rs`, `registry.rs`): `hidden_from_peers` and the project identities the daemon serves, so an
offline daemon's opt-out and its projects survive (the registry holds no catalogue today). No other state: peer requests are in
memory. Local mode needs no external service (Principle IV): with no orchestrator the peer path is
absent and the tools behave as today (FR-009).

**Testing**: `cargo test` through `mise run gate`. Core unit tests (`crates/micold-core`), daemon
integration tests that spawn a real orchestrator and real daemons (harness of
`crates/micold-daemon/tests/orchestrator_route/`), and the existing MCP suites
(`tests/mcp_cross_session.rs`, `tests/mcp/`) unchanged (SC-006).

**Target Platform**: Linux (#1897): orchestrator and daemons.

**Project Type**: Rust workspace (core + daemon crates); no client or UI code (the app renders the
existing confirmation dialog; the daemon name is part of the existing prompt text).

**Performance Goals**: a cross-daemon list within the orchestrator's existing list deadline
(`LIST_DEADLINE`, `orchestrator/list.rs`); `mcp_read_latency` budget unchanged for single-daemon calls.

**Constraints**: the 60 s confirmation bound and the first-prompt bound of `CONFIRM_TIMEOUT`
(`mcp/confirm.rs`) count from the request, not from the peer round trips; a daemon with no
orchestrator link must not wait on one (FR-009).

**Scale/Scope**: a project on a handful of daemons; lists bounded by the existing row limits.

## Constitution Check

*GATE: passes before Phase 0; re-checked after Phase 1 (unchanged).*

- [x] **I. Test-First**: the tasks stage orders a failing test before each code unit; every FR has a
  named test layer (table below). PASS.
- [x] **II. Multi-Session Support**: no new per-session state; refs stay session-addressable and gain
  a daemon part; no state leaks between sessions. PASS.
- [x] **III. Worktree Integration**: `start_session` on another daemon's worktree ref uses that
  daemon's own worktree code; no manual git step; cross-daemon `create_worktree` is out of scope
  (FR-011). PASS.
- [x] **IV. Local-First (NON-NEGOTIABLE)**: with no orchestrator the peer path is not built and the
  tools behave as today; the orchestrator is already opt-in (#1724). Nothing leaves the device. PASS.
- [x] **V. Client TS/RN, Rust core**: Rust only; no UI. The one wire change (optional `daemon` on
  the confirmation message, new peer messages) is in the Rust protocol types, from which the
  generated client types derive. PASS.
- [x] **VI. Linux daemons, web reach**: Linux only; the confirmation reaches the web client through
  the same messages it already renders (naming the daemon is text); web rendering is M2 to M4 of the
  epic. PASS.
- [x] **VII. Documentation**: `docs/user-guide/agent-tools.md` and
  `docs/user-guide/daemon-configuration.md` change in the same PR as the code (tasks gate it). PASS.
- [x] **VIII. Reusable UI**: no UI. PASS (N/A).

No violations: Complexity Tracking is empty.

## Requirement map

| FR | Where | Test layer |
|---|---|---|
| FR-001 | contracts/peer.md §5 tool matrix (incl. `list_resumable_sessions`, `rename_worktree`); `mcp/peer.rs` (caller), `mcp/peer_serve.rs` (target) | daemon integration (real orchestrator, two daemons) |
| FR-002 | `core::mcp::peer::{qualify_ref, split_ref}`, row shaping `qualify_rows` | core unit; integration |
| FR-003 | `PeerAnswer.unreachable` (`MissingDaemon`), `orchestrator/peer.rs` | core unit (`merge`); integration (offline daemon) |
| FR-004 | `core::mcp::peer::in_scope` (identity equality), target re-check | core unit table; integration (other project on other daemon) |
| FR-005 | `ConfirmRequest.target_daemon`, `ConfirmationRequested.target_daemon` (data-model E4) | daemon unit (`confirm.rs`); integration (two-phase act) |
| FR-006 | `Prepare`/`Commit` run the shared `tools.rs` checks via `Requester::Remote` | integration |
| FR-007 | `[mcp]` setting; `hidden_from_peers` announce; target answers `Hidden`; orchestrator drops | core unit; integration (online and offline hidden daemon) |
| FR-008 | `daemon_config::Mcp`, no effect on local tools | core config test; integration (own agents unchanged) |
| FR-009 | `PeerGateway` absent without link; `tools.rs` falls through to local code | existing suites unchanged; integration (no orchestrator) |
| FR-010 | caller's `policy::decide` with caller daemon's `CrossSessionAccess` | core table (existing); integration (Confirm/Auto/Off pairs) |
| FR-011 | `start_session` with a qualified worktree ref; `create_worktree` stays local | integration |

## Project Structure

### Documentation (this feature)

```text
specs/1727-mcp-across-daemons/
├── plan.md
├── research.md
├── data-model.md
├── quickstart.md
├── contracts/peer.md
└── tasks.md             # /speckit-tasks, not this stage
```

### Source Code (repository root)

```text
crates/micold-core/src/
├── mcp/peer.rs                       # NEW: PeerCall/PeerAnswer, ref text form, scope + opt-out rules, row qualification
├── protocol/messages.rs              # ClientMsg::PeerCall, DaemonMsg::PeerAnswer/PeerServed, ClientMsg::PeerServe, ConfirmationRequested.target_daemon
├── protocol/version.rs               # PROTOCOL_VERSION bump (110)
├── orchestrator/announce.rs          # LinkAnnouncement.hidden_from_peers, .project_identities (optional)
├── orchestrator/record.rs, registry.rs # DaemonRecord keeps both; refreshed from every Welcome catalogue the orchestrator reads
├── work_order.rs                     # ORCHESTRATOR_CAPABILITIES gains `mcp-peer/1`
└── daemon_config/mod.rs, validate.rs # [mcp] table
crates/micold-daemon/src/
├── mcp/peer.rs                       # NEW: caller side (gateway trait object in DaemonState, two-phase act)
├── mcp/peer_serve.rs                 # NEW: target side (opt-out, project match, shared tool functions)
├── mcp/tools.rs, confirm.rs          # route qualified refs and list merging to the gateway; ConfirmRequest.target_daemon
├── orchestrator/peer.rs              # NEW: resolve project daemons, fan out, relay, merge
├── orchestrator/link.rs              # inbound(): Inbound::Peer; answers on the link
└── orchestrator_link/mod.rs          # capability `mcp-peer/1`, announce flag, peer request/answer correlation
crates/micold-daemon/tests/
└── mcp_peer/                         # NEW: real orchestrator + daemons (wired in tests/main.rs rules)
docs/user-guide/{agent-tools.md,daemon-configuration.md}
```

**Structure Decision**: pure rules in core, one new module per side in the daemon crate, following
the 1726 split (core types, orchestrator relay, daemon serving). Tool functions in `tools.rs` are
reused, not forked: the target side calls the same `Context`/`ops` paths with a `Caller` whose
project is the target daemon's project of the caller's identity (research R5).

## Delivery slices (for the tasks stage)

1. Core types, wire, setting, announce flag (no behaviour).
2. Orchestrator relay and target serving for reads and lists (`list_sessions`, `list_worktrees`,
   `get_session`, `read_session_output`).
3. Caller gateway in the tools: qualified refs, merged lists, unreachable notes (US1, US3, US4).
4. Two-phase acts and confirmation naming the daemon (`send_session_input`, `start_session`, stop,
   interrupt, delete session, delete worktree; US2).
5. Docs, quickstart run, e2e.

## Complexity Tracking

None.
