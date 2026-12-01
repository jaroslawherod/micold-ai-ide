# Tasks: Web client replaces the desktop app (#2061)

**Input**: plan.md, research.md, data-model.md, contracts/terminal-ws.md, quickstart.md.
Tasks are detailed for US1 (milestones M1a, M1b, M1c and M2). US2-US4 are listed as one planning task each:
their specs are provisional and each gets its own spec/plan pass (plan.md *Milestones*).

Format: `[ID] [P?] [Story] Description`. [P] = different files, no dependency on an unfinished task.
Every implementation task is preceded by the failing test that covers it (Constitution I).

## Phase 1: Setup

- [X] T001 Confirm how the daemon creates a shell-primary ("Terminal") session (research R3): trace `SessionProcess::Primary` and the regular-terminal mode in `crates/micold-core/src/protocol/messages.rs` and `crates/micold-daemon/src/server.rs`; record the chosen `ClientMsg` sequence in research.md R3 (replace the "T001 confirms" sentence)

## Phase 2: US1 backend (M1a, M1b; tests only, no UI)

### M1a: daemon byte log, protocol, authz

- [X] T002 [P] Failing unit tests for `TerminalLog` in `crates/micold-core/src/terminal_log.rs`: append/read_from contiguity, ring eviction at `TERMINAL_LOG_BYTES`, gap when `r < start`, clamp when `r > end`, exactly-once replay+live (data-model invariant)
- [X] T003 Implement `TerminalLog` in `crates/micold-core/src/terminal_log.rs` and export it from `crates/micold-core/src/lib.rs`
- [X] T004 [P] Failing serde round-trip tests for the new daemon messages `TerminalLogOpen`, `TerminalLogClose`, `TerminalLogBytes`, `TerminalLogGap`, `TerminalLogReset` in `crates/micold-core/src/protocol/messages.rs` tests
- [X] T005 Add those variants to `ClientMsg`/`DaemonMsg` in `crates/micold-core/src/protocol/messages.rs` (schema hash moves)
- [X] T006 [P] Failing tests for the client API types in `crates/micold-core/src/client_api/messages.rs` (each JSON example of contracts/terminal-ws.md parses/serializes exactly) and `classify.rs` (new kinds are `Access::Write`, `list_providers` is `Read`)
- [X] T007 Add the request/server variants, `Session.display_name`, `Session.exit_status`, `refused.reason` to `crates/micold-core/src/client_api/messages.rs` and classify them in `classify.rs`; regenerate `packages/protocol/schema/client-api.schema.json` and `src/generated/client-api.ts` with `scripts/api-types.sh` (`tests/client_api_schema.rs` green)
- [X] T008 Failing daemon test `crates/micold-daemon/tests/sessions/terminal_log_stream.rs`: a PTY session's output is served by `TerminalLogOpen` from 0, from a mid position, with a gap past the ring, and with `TerminalLogReset` after a restart (new epoch)
- [X] T009 Tap the reader thread in `crates/micold-daemon/src/supervisor.rs` (append before `parser.advance`), keep the log and epoch on the supervised process, and serve `TerminalLogOpen/Close` per connection in `crates/micold-daemon/src/server.rs`
- [X] T010 [P] Failing unit tests for `authz::may_drive` (visible daemon true; unknown or invisible false) in `crates/micold-daemon/src/orchestrator/authz.rs`, plus a regression test that existing `Access::Write` requests (those already served on `/api/ws` before this feature) still succeed for a signed-in user once the check is in place (green before and after; it guards T011)
- [X] T011 Implement `crates/micold-daemon/src/orchestrator/authz.rs` (D1, research R8) and call it in `ws.rs` for every `Access::Write` request; refusal is `error {code: "refused"}`; T010's regression test stays green

### M1b: orchestrator control and terminal over WS

- [X] T012 Failing integration test `crates/micold-daemon/tests/orchestrator/ws_session_control.rs`: `list_providers`, `create_session` (terminal and a provider) gives `session_created` and a feed `upsert`; `end_session` gives `ok` and `remove`; ending twice gives `ok`; daemon refusal gives `refused` with `reason`; unauthorized gives `refused`
- [X] T013 Implement session control in `crates/micold-daemon/src/orchestrator/directory.rs` (translate to `AiCliAvailabilityRequest`, `SessionCreate`/T001 sequence, `SessionKill`+`SessionDelete`) and dispatch in `ws.rs`
- [X] T014 Failing integration test `crates/micold-daemon/tests/orchestrator/ws_terminal.rs`: `open_terminal` replays then streams live with contiguous `pos`; `from` resumes; old `from` gives `terminal_gap`; other epoch gives `terminal_reset`; `terminal_input` reaches the PTY (echo); `terminal_resize` changes `stty size`; `terminal_ended` with exit status; input after end gives `refused`/`session_ended`; >1 MiB unsent gives `terminal_gap`
- [X] T015 Implement `crates/micold-daemon/src/orchestrator/terminal.rs` (per-socket `OpenTerminal`, base64, 64 KiB chunks, 1 MiB cap to gap) and wire `open_terminal`/`close_terminal`/`terminal_input`/`terminal_resize` into `ws.rs` and `directory.rs`
- [X] T016 Amend `specs/1732-client-ws-api/contracts/ws-protocol.md` line 30 per contracts/terminal-ws.md *Amendment to 1732* (FR-012)

## Phase 3: US1 client (M1c, M2)

### M1c: client UI and e2e (start, type, resize, scrollback, end)

- [ ] T017 [P] Add `@xterm/xterm@6.0.0`, `@xterm/addon-fit@0.11.0`, `@xterm/addon-unicode11@0.9.0` to `apps/client/package.json` as exact pins (no `^`/`~`) and the lockfile. The pins are the reviewed versions (plan.md *Technical Context*): never auto-drift; changing a pin needs a note in the ledger *Decisions* (versions, `npm view` date, why) and the plan.md line updated in the same commit
- [ ] T018 [P] [US1] Failing Jest tests `apps/client/tests/terminal/stream.test.ts` for `apps/client/src/features/terminal/stream.ts`: trim overlap, gap marker, reset, `pos > next` reopens, input refused unless `live`, serial monotonic, reconnect reopens with `from = next`
- [ ] T019 [US1] Implement `apps/client/src/features/terminal/stream.ts`
- [ ] T020 [P] [US1] Failing protocol tests `packages/protocol/tests/` for the new `OrchestratorApi` methods (`listProviders`, `createSession`, `endSession`, `openTerminal` returning a handle with `write`, `resize`, `close`, `onOutput`) in the real client (fake socket) and the mock (echo terminal)
- [ ] T021 [US1] Extend `packages/protocol/src/api.ts`, `src/real/RealOrchestratorApi.ts`, `src/mock/` accordingly
- [ ] T022 [P] [US1] Failing tests `apps/client/tests/i18n/refusal-reasons.test.ts`: every daemon refusal `reason` code (the snake_case `ErrorKind` set listed in contracts/terminal-ws.md, plus `session_ended`, `not_authorized`, `no_daemon`) has a non-empty key in both `en.json` and `pl.json`, and an unknown code falls back to a translated generic refusal
- [ ] T023 [US1] Add the refusal-reason catalog keys (en + pl) and the `refusalMessage(reason)` helper used by every dialog and the terminal view
- [ ] T024 [P] [US1] Failing component tests `apps/client/tests/session/NewSessionDialog.test.tsx` (kinds from `listProviders` + Terminal; disabled with a reason when no daemon is online; daemon refusal shown translated via T023, form stays open) and `EndSessionDialog.test.tsx` (confirm ends, cancel keeps)
- [ ] T025 [US1] Implement `apps/client/src/features/session/NewSessionDialog.tsx`, `EndSessionDialog.tsx`, the "New session" and "End session" actions in `features/sidebar/Sidebar.tsx` and the session header, with en+pl strings in `src/i18n/en.json`, `pl.json`
- [ ] T026 [P] [US1] Failing component test `apps/client/tests/session/TerminalView.test.tsx` (xterm mocked: output written in order, onData writes, fit resizes, ended state blocks input and shows the exit status) and `TerminalView.native.test.tsx` (native build renders the translated "web only" note); the strings (ended state, exit status with a number, native web-only note) are asserted in en and pl
- [ ] T027 [US1] Implement `apps/client/src/features/terminal/TerminalView.web.tsx` (xterm + fit + unicode11, 10 000-line scrollback) and the native placeholder `TerminalView.tsx`, with the en+pl strings of T026 in `src/i18n/en.json`, `pl.json`. Not yet shown in `SessionContent.tsx`
- [ ] T028 [US1] Red e2e: write `apps/client/e2e/stack/terminal.spec.ts` for SC-001 (start terminal, `echo hello`, end, under 30 s), SC-003 (full-screen redraw after resize) and reload shows scrollback then live (US1-3), and extend `apps/client/e2e/pseudo.spec.ts` to walk the new-session dialog, terminal view and end dialog (SC-005 for this slice). Run both and record that they fail because `SessionContent.tsx` does not yet show the terminal (failing step)
- [ ] T029 [US1] Green: show `TerminalView` in `features/session/SessionContent.tsx` for terminal sessions; T028's specs pass in Chromium, Firefox and WebKit
- [ ] T030 [US1] Update `docs/user-guide/web-client.md`: starting, typing in and ending sessions; the 4 MiB / 10 000-line caps; `needs_update` daemons

### M2: rename, paste, several sessions, lost connection, resume proof

Each pair below is red then green: the test task is committed and run failing before its implementation task.

- [ ] T031 [US1] Red: test in `ws_session_control.rs`: `rename_session` sets/clears the display name via `WorktreeRename`, feed `upsert` carries `display_name`
- [ ] T032 [US1] Green: implement rename in `directory.rs`/`ws.rs`
- [ ] T033 [P] [US1] Red: component test `apps/client/tests/session/RenameDialog.test.tsx` and sidebar label precedence (display name, then label, then translated "Untitled session")
- [ ] T034 [US1] Green: implement `features/session/RenameDialog.tsx` and the sidebar label, en+pl strings
- [ ] T035 [P] [US1] Red: tests in `TerminalView.test.tsx` for paste (one write, bracketed when mode 2004 is on) and the clipboard-permission refusal message (en+pl)
- [ ] T036 [US1] Green: implement paste handling in `TerminalView.web.tsx`
- [ ] T037 [US1] Red: tests for switching sessions (only the shown session's stream is open; input goes to it only; switching back resumes from `next`) in `apps/client/tests/session/`
- [ ] T038 [US1] Green: implement switching in `SessionContent.tsx`
- [ ] T039 [US1] Red: tests for lost connection (terminal shows disconnected, typing refused, reconnect resumes or shows the gap marker, all translated)
- [ ] T040 [US1] Green: implement in `TerminalView.web.tsx` and `stream.ts` wiring
- [ ] T041 [US1] Stack e2e additions in `e2e/stack/terminal.spec.ts` (written failing against the unwired features if run before T032-T040, else asserting the finished behavior): SC-004 marker stream with mid-stream attach and forced reconnect; SC-002 200-keystroke echo latency p95 < 100 ms; two tabs on one session both see output and see "ended" (Edge *Concurrency*); rename and paste
- [ ] T042 [US1] Extend `e2e/pseudo.spec.ts` to the rename dialog and the disconnected/ended states (SC-005 for all US1 screens); update `docs/user-guide/web-client.md` for rename and lost connection
- [ ] T042a [US1] Red then green: after a supervised restart of the primary, the orchestrator reopens the log on the new epoch and the client gets `terminal_reset` (from M1b review)
- [ ] T042b [US1] Red then green: two sockets typing into one session share one input serial and neither goes stale (from M1b review)

## Phase 4+: Later stories (provisional)

- [ ] T043 [US2] Spec and plan pass for US2 (projects and worktrees, FR-020, FR-021); append its tasks here
- [ ] T044 [US3] Spec and plan pass for US3 (structured sessions, FR-030); append its tasks here
- [ ] T045 [US4] Spec and plan pass for US4 (review, navigation, settings, FR-040; SC-006 sign-offs); append its tasks here

## Dependencies

T001 gates T013. T002 to T003 to T008/T009. T004 to T005 to T009. T006 to T007 to T012-T015, T020-T021. T010 to T011 to T012. T009, T011 to T013-T015. M1b needs M1a; M1c needs M1b. T018 to T019; T020 to T021 to T025, T027; T022 to T023 to T024-T025; T026 to T027 to T028 to T029. M2 depends on M1c. T043-T045 depend on M2.

## Implementation Strategy

Three backend-first, test-only-UI-free milestones (M1a, M1b) keep each PR near 800 lines; M1c makes
the web client work end to end (the MVP: it can do work). M2 completes US1 (rename, paste,
multi-session, connection loss, the resume proof and latency budget). Each later story gets its own
planning pass before tasks.

## Milestones

Each milestone merges to `main` on its own, through one PR (speckit-autopilot). Size target: about 800 changed lines or fewer per PR.

### M1a: daemon byte log, protocol, authz

- **Tasks**: T001-T011
- **Deliverable**: the daemon keeps a byte-addressed output log per PTY process and serves it (`TerminalLog*` messages); the client API types and regenerated schema carry the new request kinds; `authz::may_drive` guards every write request. Tests only, no UI.
- **Satisfies**: FR-005, FR-006 (daemon side), FR-011, FR-012 (types); data-model invariants
- **Verify**: `mise run test-core`; `terminal_log_stream.rs`; `client_api_schema.rs`
- **Depends on**: none
- **Tier**: full

### M1b: orchestrator session control and terminal over WS

- **Tasks**: T012-T016
- **Deliverable**: over `/api/ws` a signed-in client can list providers, create and end sessions, and open, drive, resize and resume a terminal stream. Tests only, no UI.
- **Satisfies**: FR-001, FR-002, FR-003, FR-004, FR-007, FR-008 (server side), FR-012
- **Verify**: `ws_session_control.rs`, `ws_terminal.rs`
- **Depends on**: M1a
- **Tier**: full

### M1c: client UI and e2e (start, type, resize, scrollback, end) (MVP)

- **Tasks**: T017-T030
- **Deliverable**: in the web client a user starts a session (provider or Terminal) on a daemon, types into its live xterm terminal, resizes, reloads and sees scrollback then live output, and ends it after a confirmation, in en and pl, with translated daemon refusals.
- **Satisfies**: US1 acceptance scenarios 1, 2, 3, 4, 6, 8; FR-001 to FR-008, FR-010, FR-011; SC-001, SC-003
- **Verify**: quickstart §A, §B steps 1, 2, 4, 5 (End), 6; `mise run client-e2e-stack` (`terminal.spec.ts`)
- **Depends on**: M1b
- **Tier**: full

### M2: rename, paste, switching and lost connection

- **Tasks**: T031-T042b
- **Deliverable**: sessions can be renamed, pasted into, switched between with isolated input, and survive a dropped connection with no repeated or missing output (or a visible gap).
- **Satisfies**: US1 acceptance scenarios 5, 7, 8; FR-009, FR-013; SC-002, SC-004, SC-005; Edge *Connection lost*, *Concurrency*
- **Verify**: quickstart §B steps 3, 5 (rename), §C
- **Depends on**: M1c
- **Tier**: full

### M3: projects and worktrees (provisional)

- **Tasks**: T043 (expanded by its plan pass)
- **Deliverable**: per US2 after its spec pass.
- **Satisfies**: US2; FR-020, FR-021
- **Verify**: set by its plan pass
- **Depends on**: M2
- **Tier**: full

### M4: structured agent sessions (provisional)

- **Tasks**: T044 (expanded by its plan pass)
- **Deliverable**: per US3 after its spec pass.
- **Satisfies**: US3; FR-030
- **Verify**: set by its plan pass
- **Depends on**: M3
- **Tier**: full

### M5: review, navigation, settings (provisional)

- **Tasks**: T045 (expanded by its plan pass)
- **Deliverable**: per US4 after its spec pass; SC-006 inventory closed.
- **Satisfies**: US4; FR-040; SC-006
- **Verify**: set by its plan pass
- **Depends on**: M4
- **Tier**: full
