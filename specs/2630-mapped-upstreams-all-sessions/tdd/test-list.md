---
feature: 2630-mapped-upstreams-all-sessions
loop: outside-in
profile: .specify/memory/tdd-profile.md
spec_criteria: 21
planned_at: 10e109d6e
updated_at: 10e109d6e
suite_baseline: unknown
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
