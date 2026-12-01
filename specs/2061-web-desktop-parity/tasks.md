# Tasks: Web client replaces the desktop app (#2061)

**Input**: plan.md, research.md, data-model.md, contracts/terminal-ws.md, quickstart.md.
Tasks are detailed for US1 (milestones M1 and M2). US2-US4 are listed as one planning task each:
their specs are provisional and each gets its own spec/plan pass (plan.md *Milestones*).

Format: `[ID] [P?] [Story] Description`. [P] = different files, no dependency on an unfinished task.
Every implementation task is preceded by the failing test that covers it (Constitution I).

## Phase 1: Setup

- [ ] T001 Confirm how the daemon creates a shell-primary ("Terminal") session (research R3): trace `SessionProcess::Primary` and the regular-terminal mode in `crates/micold-core/src/protocol/messages.rs` and `crates/micold-daemon/src/server.rs`; record the chosen `ClientMsg` sequence in research.md R3 (replace the "T001 confirms" sentence)
- [ ] T002 [P] Add `@xterm/xterm@6.0.0`, `@xterm/addon-fit@0.11.0`, `@xterm/addon-unicode11@0.9.0` to `apps/client/package.json` (re-check `npm view <pkg> version` first; update plan.md if newer) and the lockfile

## Phase 2: Foundational (blocks US1)

- [ ] T003 [P] Failing unit tests for `TerminalLog` in `crates/micold-core/src/terminal_log.rs`: append/read_from contiguity, ring eviction at `TERMINAL_LOG_BYTES`, gap when `r < start`, clamp when `r > end`, exactly-once replay+live (data-model invariant)
- [ ] T004 Implement `TerminalLog` in `crates/micold-core/src/terminal_log.rs` and export it from `crates/micold-core/src/lib.rs`
- [ ] T005 [P] Failing serde round-trip tests for the new daemon messages `TerminalLogOpen`, `TerminalLogClose`, `TerminalLogBytes`, `TerminalLogGap`, `TerminalLogReset` in `crates/micold-core/src/protocol/messages.rs` tests
- [ ] T006 Add those variants to `ClientMsg`/`DaemonMsg` in `crates/micold-core/src/protocol/messages.rs` (schema hash moves)
- [ ] T007 [P] Failing tests for the client API types in `crates/micold-core/src/client_api/messages.rs` (each JSON example of contracts/terminal-ws.md parses/serializes exactly) and `classify.rs` (new kinds are `Access::Write`, `list_providers` is `Read`)
- [ ] T008 Add the request/server variants, `Session.display_name`, `Session.exit_status`, `refused.reason` to `crates/micold-core/src/client_api/messages.rs` and classify them in `classify.rs`; regenerate `packages/protocol/schema/client-api.schema.json` and `src/generated/client-api.ts` with `scripts/api-types.sh` (`tests/client_api_schema.rs` green)
- [ ] T009 Failing daemon test `crates/micold-daemon/tests/sessions/terminal_log_stream.rs`: a PTY session's output is served by `TerminalLogOpen` from 0, from a mid position, with a gap past the ring, and with `TerminalLogReset` after a restart (new epoch)
- [ ] T010 Tap the reader thread in `crates/micold-daemon/src/supervisor.rs` (append before `parser.advance`), keep the log and epoch on the supervised process, and serve `TerminalLogOpen/Close` per connection in `crates/micold-daemon/src/server.rs`
- [ ] T011 [P] Failing unit tests for `authz::may_drive` (visible daemon → true; unknown/invisible → false) in `crates/micold-daemon/src/orchestrator/authz.rs`
- [ ] T012 Implement `crates/micold-daemon/src/orchestrator/authz.rs` (D1, research R8) and call it in `ws.rs` for every `Access::Write` request; refusal is `error {code: "refused"}`

## Phase 3: User Story 1 — start, drive and end a session (P1)

### M1 slice: start, type, resize, scrollback on attach, end

- [ ] T013 [US1] Failing integration test `crates/micold-daemon/tests/orchestrator/ws_session_control.rs`: `list_providers`, `create_session` (terminal and a provider) → `session_created` and a feed `upsert`; `end_session` → `ok` and `remove`; ending twice → `ok`; daemon refusal → `refused` with `reason`; unauthorized → `refused`
- [ ] T014 [US1] Implement session control in `crates/micold-daemon/src/orchestrator/directory.rs` (translate to `AiCliAvailabilityRequest`, `SessionCreate`/T001 sequence, `SessionKill`+`SessionDelete`) and dispatch in `ws.rs`
- [ ] T015 [US1] Failing integration test `crates/micold-daemon/tests/orchestrator/ws_terminal.rs`: `open_terminal` replays then streams live with contiguous `pos`; `from` resumes; old `from` → `terminal_gap`; other epoch → `terminal_reset`; `terminal_input` reaches the PTY (echo); `terminal_resize` changes `stty size`; `terminal_ended` with exit status; input after end → `refused`/`session_ended`; >1 MiB unsent → `terminal_gap`
- [ ] T016 [US1] Implement `crates/micold-daemon/src/orchestrator/terminal.rs` (per-socket `OpenTerminal`, base64, 64 KiB chunks, 1 MiB cap → gap) and wire `open_terminal`/`close_terminal`/`terminal_input`/`terminal_resize` into `ws.rs` and `directory.rs`
- [ ] T017 [US1] Amend `specs/1732-client-ws-api/contracts/ws-protocol.md` line 30 per contracts/terminal-ws.md *Amendment to 1732* (FR-012)
- [ ] T018 [P] [US1] Failing Jest tests `apps/client/tests/terminal/stream.test.ts` for `apps/client/src/features/terminal/stream.ts`: trim overlap, gap marker, reset, `pos > next` → reopen, input refused unless `live`, serial monotonic, reconnect reopens with `from = next`
- [ ] T019 [US1] Implement `apps/client/src/features/terminal/stream.ts`
- [ ] T020 [P] [US1] Failing protocol tests `packages/protocol/tests/` for the new `OrchestratorApi` methods (`listProviders`, `createSession`, `endSession`, `openTerminal` returning a handle with `write`, `resize`, `close`, `onOutput`) in the real client (fake socket) and the mock (echo terminal)
- [ ] T021 [US1] Extend `packages/protocol/src/api.ts`, `src/real/RealOrchestratorApi.ts`, `src/mock/` accordingly
- [ ] T022 [P] [US1] Failing component tests `apps/client/tests/session/NewSessionDialog.test.tsx` (kinds from `listProviders` + Terminal; disabled with a reason when no daemon is online; daemon refusal shown translated, form stays open) and `EndSessionDialog.test.tsx` (confirm ends, cancel keeps)
- [ ] T023 [US1] Implement `apps/client/src/features/session/NewSessionDialog.tsx`, `EndSessionDialog.tsx`, the "New session" and "End session" actions in `features/sidebar/Sidebar.tsx` and the session header, with en+pl strings in `src/i18n/en.json`, `pl.json`
- [ ] T024 [P] [US1] Failing component test `apps/client/tests/session/TerminalView.test.tsx` (xterm mocked: output written in order, onData → write, fit → resize, ended state blocks input and shows exit status)
- [ ] T025 [US1] Implement `apps/client/src/features/terminal/TerminalView.web.tsx` (xterm + fit + unicode11, 10 000-line scrollback) and the native placeholder `TerminalView.tsx`; show it in `features/session/SessionContent.tsx` for terminal sessions
- [ ] T026 [US1] Failing then passing stack e2e `apps/client/e2e/stack/terminal.spec.ts`: SC-001 (start terminal, `echo hello`, end, under 30 s), SC-003 (`htop`-style full-screen redraw after resize), reload shows scrollback then live (US1-3), in Chromium, Firefox, WebKit
- [ ] T027 [US1] Extend `apps/client/e2e/pseudo.spec.ts` to walk the new-session dialog, terminal view and end dialog (SC-005 for this slice)
- [ ] T028 [US1] Update `docs/user-guide/web-client.md`: starting, typing in and ending sessions; the 4 MiB / 10 000-line caps; `needs_update` daemons

### M2 slice: rename, paste, several sessions, lost connection, resume proof

- [ ] T029 [US1] Failing test in `ws_session_control.rs`: `rename_session` sets/clears the display name via `WorktreeRename`, feed `upsert` carries `display_name`; then implement in `directory.rs`/`ws.rs`
- [ ] T030 [P] [US1] Failing component test `apps/client/tests/session/RenameDialog.test.tsx` and sidebar label precedence (display name → label → translated "Untitled session"); then implement `features/session/RenameDialog.tsx` and the sidebar label
- [ ] T031 [P] [US1] Failing tests in `TerminalView.test.tsx` for paste (one write, bracketed when mode 2004 is on) and clipboard-permission refusal message; then implement
- [ ] T032 [US1] Failing tests for switching sessions (only the shown session's stream is open; input goes to it only; switching back resumes from `next`) in `apps/client/tests/session/`; then implement in `SessionContent.tsx`
- [ ] T033 [US1] Failing tests for lost connection (terminal shows disconnected, typing refused, reconnect resumes or shows the gap marker, translated); then implement in `TerminalView.web.tsx` and `stream.ts` wiring
- [ ] T034 [US1] Stack e2e additions in `e2e/stack/terminal.spec.ts`: SC-004 marker stream with mid-stream attach and forced reconnect; SC-002 200-keystroke echo latency p95 < 100 ms; two tabs on one session both see output and see "ended" (Edge *Concurrency*); rename and paste
- [ ] T035 [US1] Extend `e2e/pseudo.spec.ts` to the rename dialog and the disconnected/ended states (SC-005 for all M1 screens); update `docs/user-guide/web-client.md` for rename and lost connection

## Phase 4+: Later stories (provisional)

- [ ] T036 [US2] Spec and plan pass for US2 (projects and worktrees, FR-020, FR-021); append its tasks here
- [ ] T037 [US3] Spec and plan pass for US3 (structured sessions, FR-030); append its tasks here
- [ ] T038 [US4] Spec and plan pass for US4 (review, navigation, settings, FR-040; SC-006 sign-offs); append its tasks here

## Dependencies

T001 → T014. T003 → T004 → T009/T010. T005 → T006 → T010. T007 → T008 → T013-T016, T020-T021.
T011 → T012 → T013. T010, T012 → T014-T016. T018 → T019; T020 → T021 → T023, T025. T023-T025 →
T026-T028. M2 slice depends on all of M1. T036-T038 depend on M2.

## Implementation Strategy

M1 ships a working terminal session lifecycle end to end (the MVP: the web client can do work).
M2 completes US1 (rename, paste, multi-session, connection loss, the resume proof and latency
budget). Each later story gets its own planning pass before tasks.

## Milestones

Each milestone merges to `main` on its own, through one PR (speckit-autopilot).

### M1 — start, type, resize and end a terminal session 🎯 MVP

- **Tasks**: T001–T028
- **Deliverable**: in the web client a user starts a session (provider or Terminal) on a daemon, types into its live xterm terminal, resizes, reloads and sees scrollback then live output, and ends it after a confirmation, in en and pl.
- **Satisfies**: US1 acceptance scenarios 1, 2, 3, 4, 6, 8; FR-001, FR-002, FR-003, FR-004, FR-005, FR-006, FR-007, FR-008, FR-010, FR-011, FR-012; SC-001, SC-003
- **Verify**: quickstart §A, §B steps 1, 2, 4, 5 (End), 6; `mise run client-e2e-stack` (`terminal.spec.ts`)
- **Depends on**: —
- **Tier**: full

### M2 — rename, paste, switching and lost connection

- **Tasks**: T029–T035
- **Deliverable**: sessions can be renamed, pasted into, switched between with isolated input, and survive a dropped connection with no repeated or missing output (or a visible gap).
- **Satisfies**: US1 acceptance scenarios 5, 7, 8; FR-009, FR-013; SC-002, SC-004, SC-005; Edge *Connection lost*, *Concurrency*
- **Verify**: quickstart §B steps 3, 5 (rename), §C
- **Depends on**: M1
- **Tier**: full

### M3 — projects and worktrees (provisional)

- **Tasks**: T036 (expanded by its plan pass)
- **Deliverable**: per US2 after its spec pass.
- **Satisfies**: US2; FR-020, FR-021
- **Verify**: set by its plan pass
- **Depends on**: M2
- **Tier**: full

### M4 — structured agent sessions (provisional)

- **Tasks**: T037 (expanded by its plan pass)
- **Deliverable**: per US3 after its spec pass.
- **Satisfies**: US3; FR-030
- **Verify**: set by its plan pass
- **Depends on**: M3
- **Tier**: full

### M5 — review, navigation, settings (provisional)

- **Tasks**: T038 (expanded by its plan pass)
- **Deliverable**: per US4 after its spec pass; SC-006 inventory closed.
- **Satisfies**: US4; FR-040; SC-006
- **Verify**: set by its plan pass
- **Depends on**: M4
- **Tier**: full
