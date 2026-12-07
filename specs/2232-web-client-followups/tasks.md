# Tasks: Finish web client follow-ups: background subagent edge cases and e2e gaps

**Input**: `specs/2232-web-client-followups/` (spec.md, plan.md, research.md, data-model.md, contracts/client-api.md, quickstart.md)
**Tests**: mandatory (Constitution I, FR-009). Each milestone starts with its failing tests (Rust unit, Jest, e2e that fail without the fix; pins fail when the behaviour is removed), then the code.
**Docs**: `docs/user-guide/web-client.md` is updated in the milestone that ships the behaviour (Constitution VII).
**i18n**: every new string goes into `apps/client/src/i18n/en.json` and `pl.json` (FR-012). Paths are under `apps/client/` unless they start with `crates/`, `docs/`, `packages/` or `specs/`.
**Cloud**: Firefox and WebKit cannot run in the cloud container; their results come from CI.

Format: `[ID] [P?] [Story] Description`. `[P]` = disjoint files.

## Phase 1: User Story 1 - Background subagent ends when it is not running (P1) 🎯 MVP

**Independent test**: `e2e/background-subagent.spec.ts` on chromium, firefox and webkit; `cargo test -p micold-core`; daemon `structured_session` tests.

### Tests first

- [x] T001 [US1] Rust unit tests (fail before): `crates/micold-core/src/structured/turn.rs` (idle exit returns `TurnEndedWithoutResult`; replace the pinned `an_exit_mid_turn_ends_it_with_a_note_and_an_idle_exit_adds_none` at ~321-330 deliberately), `crates/micold-core/src/client_api/content.rs` (`ContentEntry.is_error` set from a `ToolResult` error, false otherwise, `task_ended` false), `crates/micold-core/src/structured/insights/usage.rs` (`ended_without_result` counts only an open turn, no phantom left-out turn after an idle note)
- [x] T002 [US1] Daemon integration tests in `crates/micold-daemon/tests/structured_session.rs` (fail before): CLI exit while idle appends the `cli_exited` note; a daemon-requested stop or shutdown kill appends none; a turn-end for a turn never opened is a no-op for `state.rs` `turn_ends.end` (R1 d)
- [x] T003 [P] [US1] Jest `tests/transcript/spawnTree.test.tsx` (extend): background call with an error result ends `error`; idle `cli_exited` ends running runs as `exited`; successful result still running; a second session's tree unaffected
- [x] T004 [US1] Mock case for the idle CLI exit in `packages/protocol/src/mock/index.ts` (the refused-call case with `is_error` is added in T008, once the generated type has the field) and `e2e/background-subagent.spec.ts` (new, fails before): scenarios 1-4, SC-001

### Implementation

- [x] T005 [US1] `crates/micold-core/src/structured/turn.rs` `on_exit`: return `TurnEndedWithoutResult` when idle too, for an exit the daemon did not request (R1)
- [x] T006 [US1] `crates/micold-core/src/structured/insights/usage.rs`: track an open turn since the last `Result`; `ended_without_result` counts only then
- [x] T007 [US1] `crates/micold-daemon/src/structured.rs` `read_events` and `crates/micold-daemon/src/state.rs`: mark requested stops and shutdown kills so no idle note is emitted for them; keep the `turn_ends` withdraw a no-op for a turn never opened
- [x] T008 [US1] `crates/micold-core/src/client_api/content.rs` + `messages.rs`: add `is_error` (serde default, skip if false) to `ContentEntry`, carried from `block()` to the `ToolResult` push; regenerate `packages/protocol/src/generated/client-api.ts` (never hand-edit); then add the refused-background-call mock case that carries `is_error` to `packages/protocol/src/mock/index.ts` and run its e2e
- [x] T009 [US1] `src/features/transcript/spawnTree.ts` and `TranscriptView.tsx`: error result ends a background run `error`; `cli_exited` while idle ends running runs `exited`; labels `spawn.error` and `spawn.exited` (beside `spawn.show`/`spawn.hide`) in `src/i18n/en.json` and `pl.json`
- [x] T010 [US1] User guide: `docs/user-guide/web-client.md` (subagent end states, error and exited)
- [x] T011 [US1] Run T001-T004 green; `pnpm --filter @micold/client e2e e2e/background-subagent.spec.ts` (chromium; Firefox/WebKit from CI)

**Checkpoint**: M1 ships.

## Phase 2: User Stories 2, 3, 5 - Terminal input, phone pick, Settings drawer (P1/P2)

**Independent test**: `e2e/terminal-opening.spec.ts`, the 390 px case in `e2e/phone.spec.ts`, `e2e/settings-drawer.spec.ts`.

### Tests first

- [x] T012 [US2] `e2e/terminal-opening.spec.ts` (new, fails before): type in a returning terminal held in `opening`; keys delivered in order after open, or the `terminal.inputUnsent` note; failed open shows both the failure and the note (SC-002)
- [x] T013 [P] [US2] Jest `tests/terminal/stream.test.ts`: queue while `opening`, flush in order, cap 64 KiB drops with note, discard with note on `disconnected` or `ended`
- [x] T014 [US3] Extend `e2e/phone.spec.ts` at 390 px (fails before, or recorded as a pin if it passes, R4): pick a worktree, close by pick, Escape and backdrop; row stays highlighted and the New session dialog shows the picked worktree; above 600 px unchanged (SC-003)
- [x] T015 [US5] `e2e/settings-drawer.spec.ts` (new, fails before): drawer shown on Settings at desktop and 390 px, a session click opens it home with `?session=`; both menu affordances on a phone (`shell.nav.open`, `settings.sections.open`)
- [x] T016 [P] [US5] Jest `tests/shell/useShellDrawer.test.tsx` (new): builder output for home and Settings inputs

### Implementation

- [x] T017 [US2] `src/features/terminal/TerminalView.web.tsx` `send` and `src/features/terminal/stream.ts`: pending-input queue (the existing open-failure text is reused; only the unsent note is new) in a ref, flush through `takeSerial`/`handle.write`, discard with note; add `terminal.inputUnsent` to en and pl
- [x] T018 [US3] Find the root cause with T014 and reuse the existing failure UI for FR-003 (T017 adds only the note). Fix in place in `src/features/sidebar/Sidebar.tsx` `onActivate`, `src/features/sidebar/sidebarState.ts` or `app/(app)/index.tsx`; the pick stays in the module store; record the cause in the ledger's milestone notes
- [x] T019 [US5] Extract the drawer builder from `app/(app)/index.tsx` (~191-217) into `src/features/shell/useShellDrawer.tsx`; `index.tsx` uses it unchanged in behaviour; `app/(app)/settings.tsx` passes the drawer to `AppShell`
- [x] T020 [US2,US3,US5] User guide: `docs/user-guide/web-client.md` (unsent input note, phone pick, Settings drawer)
- [x] T021 Run T012-T016 green; `pnpm --filter @micold/client e2e e2e/terminal-opening.spec.ts e2e/phone.spec.ts e2e/settings-drawer.spec.ts e2e/drawer.spec.ts`

**Checkpoint**: M2 ships.

## Phase 3: User Story 4 - Pins for shortcuts and RTL (P2)

**Independent test**: `e2e/shortcuts.spec.ts`, `e2e/terminal.spec.ts`, `e2e/rtl.spec.ts`.

### Tests first

- [x] T022 [US4] `e2e/shortcuts.spec.ts`: Alt+N with no daemon shows the no-daemon toast and creates no session (pin; note the mutation: remove the guard and it fails; FR-006)
- [x] T023 [US4] `e2e/terminal.spec.ts`: `?` and Alt+N typed in xterm reach the terminal, no shortcut sheet, no New session (pin, FR-007); if Firefox or WebKit CI shows the keys leak, fix `shortcuts.ts` with this test
- [x] T024 [US4] `e2e/rtl.spec.ts` (new, fails before): `dir=rtl` set before load; bounding-box positions of drawer (right of centre), rail (right), FAB (left), resize handle (drawer start edge), breadcrumb order, rail expand icon orientation (FR-008)
- [x] T025 [P] [US4] Jest `tests/platform/direction.test.ts` (new): `isRtl()` from `document.documentElement.dir` and RTL locale; the style-level pin if a position cannot be asserted in react-native-web (reason into the close-out)

### Implementation

- [x] T026 [US4] `src/platform/direction.ts` (new, guarded like `colorScheme.ts`); replace the `I18nManager.isRTL` defaults in `src/components/ModalDrawer.tsx`, `NavigationRail.tsx`, `ResizeHandle.tsx`, `TreeView.tsx`, evaluated at render; check `IconAction.tsx` `mirrored` for a double flip
- [x] T027 [US4] User guide: `docs/user-guide/web-client.md` (shortcuts in the terminal, RTL)
- [x] T028 Run T022-T025 green; `pnpm --filter @micold/client e2e e2e/shortcuts.spec.ts e2e/terminal.spec.ts e2e/rtl.spec.ts`

**Checkpoint**: M3 ships.

## Phase 4: User Stories 6, 7 - Test debt and SC-002 steps (P3)

**Independent test**: md3 spec 3 runs, latency test 10 runs `--runInBand`, `grep` of the #2206 quickstart section B.

- [ ] T029 [US6] T125: run the M4a C6 and M4b C7 tests in `git worktree`s at `40c0eec` and `4e241b2`; record the failures (or why they cannot run) in `specs/2174-web-client-usability/tdd/cycle-log.md`
- [x] T030 [P] [US6] (#2174 T126) `e2e/md3.spec.ts`: replace `waitForTimeout(300)` with a wait on the rendered view; 3 consecutive runs
- [x] T031 [P] [US6] (#2174 T127) Value assertions in place of `toBeTruthy` in `tests/shell/AppShell.test.tsx`, `tests/session/sessionHeader.test.tsx`, `tests/settings/SettingsPage.test.tsx`; each proven to fail on a wrong target
- [x] T032 [P] [US6] (#2174 T128) `tests/sidebar/latency.test.tsx`: render counts or fake timers, no 100 ms wall bound; 10 runs `--runInBand`
- [ ] T033 [US6] M4a conformance record: a fresh reviewer checks #2174's M4a against its tasks and files; verdict via `scripts/autopilot/record-verdict.sh` in `specs/2174-web-client-usability/autopilot.md`
- [ ] T034 [US6] T129: after M4's PR CI has run, record its Firefox and WebKit links for #2174 SC-004 and SC-008 in the PR body and `specs/2174-web-client-usability/tdd/cycle-log.md`
- [x] T035 [US7] Grep `specs/2206-structured-auto-permission-mode/contracts/e2e.md` for the stand-in hand-over case (1 card handed over, 0 routine); add only the missing e2e, and confirm in the PR that it runs in CI with no account (confirmed: PR #2244 CI `build + test` green)
- [x] T036 [US7] `specs/2206-structured-auto-permission-mode/quickstart.md` section B: numbered manual SC-002 steps (account, launch, routine task, handed-over task, expected 0 and 1 cards, where to record), under 15 minutes

**Checkpoint**: M4 ships.

## Dependencies and Execution Order

M1 first (P1 MVP, Rust + protocol). M3 follows M2 (shared `e2e` helpers); M2 is independent of M1. M4 is independent of M1-M3 code. Within a milestone: tests, then implementation, then docs and run task.

## Implementation Strategy

MVP is M1. Each milestone is one PR with its failing tests first; the close unit records Firefox/WebKit CI links.

## Milestones

Each milestone merges to `main` on its own, through one PR (speckit-autopilot).

### M1 — Background subagent end states 🎯 MVP

- **Tasks**: T001–T011
- **Deliverable**: a background subagent ends as `exited` on an idle CLI exit (not on a requested stop) and as `error` on an error result; a successful one stays running.
- **Satisfies**: US1 acceptance scenarios 1–4; FR-001, FR-002, FR-009, FR-012; SC-001, SC-004
- **Verify**: `cargo test -p micold-core`, daemon `structured_session` tests, `e2e/background-subagent.spec.ts`
- **Depends on**: —
- **Tier**: full

### M2 — Terminal input, phone pick, Settings drawer

- **Tasks**: T012–T021
- **Deliverable**: typed keys in an opening terminal are delivered or reported unsent; the phone drawer pick survives close; Settings shows the navigation drawer.
- **Satisfies**: US2 scenarios 1–2, US3 scenarios 1–3, US5 scenarios 1–2; FR-003, FR-004, FR-005, FR-009, FR-012; SC-002, SC-003, SC-004
- **Verify**: `e2e/terminal-opening.spec.ts`, `e2e/phone.spec.ts`, `e2e/settings-drawer.spec.ts`
- **Depends on**: —
- **Tier**: full

### M3 — Shortcut and RTL pins

- **Tasks**: T022–T028
- **Deliverable**: e2e pins Alt+N with no daemon and `?`/Alt+N in xterm; the layout mirrors under `dir=rtl` through `direction.ts`.
- **Satisfies**: US4 scenarios 1–3; FR-006, FR-007, FR-008, FR-009; SC-004
- **Verify**: `e2e/shortcuts.spec.ts`, `e2e/terminal.spec.ts`, `e2e/rtl.spec.ts`
- **Depends on**: M2
- **Tier**: full

### M4 — Test debt and SC-002 steps

- **Tasks**: T029–T036
- **Deliverable**: #2174 T125-T129 closed with evidence, md3 and latency tests deterministic, #2206 SC-002 manual steps in its quickstart section B.
- **Satisfies**: US6 scenarios 1–5, US7 scenarios 1–2; FR-010, FR-011; SC-005, SC-006
- **Verify**: md3 spec 3 runs; latency test 10 runs `--runInBand`; `specs/2206-structured-auto-permission-mode/quickstart.md` section B has a numbered SC-002 step list expecting "0 cards" (routine task) and "1 card" (handed-over task); `specs/2174-web-client-usability/tdd/cycle-log.md` has a T125 entry; `specs/2174-web-client-usability/autopilot.md` has an M4a conformance verdict row
- **Depends on**: —
- **Tier**: full
