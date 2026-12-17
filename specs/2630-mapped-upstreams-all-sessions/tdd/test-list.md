---
feature: 2630-mapped-upstreams-all-sessions
loop: outside-in
profile: .specify/memory/tdd-profile.md
spec_criteria: 21
planned_at: 10e109d6e
updated_at: 31ae9f4b7
suite_baseline: CI run 50052707269 on #2655 green
---

# Test list: #2630, milestone M1

Derived at the milestone unit (no tasks-unit list was written). Scope: M1 (T001-T013). M2
(T014-T023) adds its own behaviors under its own heading. Unit rules override the loop's full-suite
step: only targeted tests run locally, CI runs the suite.

| ID | Behavior | Test (file) | Traces to | Task | State |
|---|---|---|---|---|---|
| A1 | A session created from the client in a project with a mapped upstream gets `micold-<name>` in `<data_dir>/mcp/<id>.json` (relay URL, token, no secret); a call through the relay reaches the upstream with the credential's header; the audit holds `upstream.handed` (actor `orchestrator`, no value) | `tests/orchestrator/ws_session_token.rs` | US1 AS1-2, FR-001, FR-002, FR-004, SC-001, SC-003 | T001 | DONE |
| A2 | Map after create re-orders the location task: the session's location holds the new upstream | `tests/orchestrator/ws_upstreams.rs` | FR-006 | T002, T003 | DONE |
| A3 | Unmap makes the old relay token refused | `tests/orchestrator/ws_upstreams.rs` | FR-009 | T002, T003 | DONE |
| A4 | A project with nothing mapped gets no upstream entries (`micold` only) | `tests/orchestrator/ws_upstreams.rs` | US1 AS3 | T002 | DONE |
| A5 | A work-order session keeps one `micold-<name>` per name (no duplicate) | `tests/orchestrator/ws_upstreams.rs` | US1 AS4, FR-005 | T002 | DONE |
| A6 | Lease lapse on a location task: relay call fails with a named reason, works again after the link returns | `tests/orchestrator/ws_session_token.rs` | FR-014, SC-006 | T004 | DONE |
| U1 | `restart_session {daemon, session}` parses, is answered `ok`, classifies with `end_session` | `micold-core` `client_api/messages.rs`, `classify.rs` | contracts/client-api.md | T005, T007 | DONE |
| A7 | `restart_session` on an untasked location begins a task; the binding file lists `micold-<name>` | `tests/orchestrator/ws_session_token.rs` | FR-001, FR-007, FR-008 | T006, T009 | DONE |
| A8 | Restart of a live session resumes (`--resume`) with the new entry | `tests/orchestrator/ws_session_token.rs` | US2 AS1, SC-002 | T006, T009 | DONE |
| A9 | Unmap then restart removes the entry; the old token is refused | `tests/orchestrator/ws_session_token.rs` | US2 AS2, FR-009 | T006, T009 | DONE |
| A10 | Restart in a work-order location keeps one entry per name (hold skipped) | `tests/orchestrator/ws_session_token.rs` | FR-005 | T006, T008, T009 | DONE |
| A11 | Unknown daemon is `not_permitted` (D8), unknown session `not_found`; daemon without `mcp-relay/1` and a mapped project is `upstream_unsupported` | `tests/orchestrator/ws_session_token.rs` | contracts/client-api.md | T006, T009 | DONE |
| A12 | Tool server off at start, then on: `restart_session` binds `micold` and `micold-<name>` | `tests/orchestrator/ws_session_token.rs` | US2 AS3, FR-008 | T006, T009 | DONE |
| A13 | Crash respawn keeps the start-time binding state: a session unbound at start (tool server off) stays unbound after the tool server is turned on (D7) | `tests/orchestrator/ws_session_token.rs` | US2 AS4 | T006 | DONE |
| A14 | A refused or failed hold fails `restart_session`; the session is neither stopped nor restarted | `tests/orchestrator/ws_session_token.rs` | FR-007 | T006, T009 | DONE |
| A15 | A daemon-side start makes no orchestrator request; no credential value in files or logs | `tests/orchestrator/ws_session_token.rs` | FR-013, SC-003 | T006 | DONE |
| U2 | `TaskBook::work_order_at(daemon, identity, dir)` returns the non-location task booked for that worktree dir, none for a location task or another dir | `src/orchestrator/task_book.rs` unit tests | FR-005 | T008 | DONE |
| C1 | Session menu *Restart and refresh configuration* sends `restart_session`; en and pl strings exist | `apps/client/tests/session/SessionContent.test.tsx` | US2, Principles V, VIII | T010, T011 | DONE |
| E1 | E2E: map while a session runs, click *Restart and refresh configuration*: history keeps the earlier message, MCP config names `micold-<name>`, menu item visible | `crates/micold-e2e/tests/tokens/restart_refresh.rs`, `e2e/ui/session-restart-refresh.spec.ts` | quickstart §B 1-4, SC-002 | T012 | DONE (compiles, lint clean; runs in CI: kind tokens suite, client-e2e) |

T013 (user guide) is documentation, not a behavior.

## Milestone M2 (T014-T023)

Added at the M2 unit. The daemon's skip behaviors are tested where the skip reasons already are
(`tests/mcp_binding_spawn.rs`, the session summary of the catalog snapshot), not as private
`state.rs` unit tests: same behaviors as T015, observed through the public summary.

| ID | Behavior | Test (file) | Traces to | Task | State |
|---|---|---|---|---|---|
| A16 | A session in a mapped project on a daemon without a relay lists `binding_notice` `relay_unavailable` with the upstream names only (no value) in the client's session row | `tests/orchestrator/ws_upstreams.rs` | US3 AS1, FR-010, FR-011, SC-003, SC-004 | T015, T017, T018 | DONE |
| U3 | `BindingNotice::from(&SkipReason)` maps every variant, carries names and files only; serde round trip with `kind` tag | `micold-core` `mcp/binding.rs` unit tests | FR-010, FR-011 | T014, T016 | DONE |
| U4 | `SessionSummary.binding_notice` absent on an older frame reads as `None` | `micold-core` `protocol/messages.rs` tests | contracts/client-api.md | T017 | DONE |
| U5 | Each skip reason at start sets the session summary's notice (disabled, unsupported, name taken, server unavailable, write failed) | `tests/mcp_binding_spawn.rs` | US3 AS2, FR-010 | T015, T018 | DONE (test after, no red recorded: verification F3) |
| U6 | A crash respawn of a session unbound at start shows `unbound_at_start` | `tests/mcp_binding_spawn.rs` | US3 AS3 | T015, T018 | DONE (test after, no red recorded: verification F3) |
| U7 | A fully bound start shows no notice, and clears an earlier one | `tests/mcp_binding_spawn.rs` | US3 AS4, FR-010, D4 | T015, T018 | DONE (test after, no red recorded: verification F3) |
| A17 | Delete clean-up: two sessions in one location, delete one (file gone, other token works), delete last (token refused, file gone); last session of a work-order location ends its task | `tests/orchestrator/ws_session_token.rs` | US4 AS1-3, FR-012, SC-005 | T022 | DONE |
| C2 | The session view renders the notice line for each kind through `session.bindingNotice.*` | `apps/client/tests/session/SessionContent.test.tsx` | US3, FR-010, Principle V | T019, T020 | DONE (test after, no red recorded: verification F3) |
| E2 | E2E: relay-unavailable notice visible under the session header on three engines, names only | `apps/client/e2e/session-restart-refresh.spec.ts` | quickstart §B 5, SC-004 | T021 | DONE (test after, no red recorded: verification F3; green in CI web client e2e, run 50052707269) |

T023 (user guide) is documentation, not a behavior.
