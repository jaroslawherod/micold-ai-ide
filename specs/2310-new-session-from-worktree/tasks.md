# Tasks: New Session From a Worktree, and a Redesigned Worktree Picker

**Input**: `/specs/2310-new-session-from-worktree/` (spec.md, plan.md, research.md, data-model.md, contracts/client-ui.md, quickstart.md)

**Tests**: mandatory (Constitution I). Each test task precedes the code it covers and must fail first. All paths are under `apps/client/` unless they start with `docs/`.

**Documentation**: the user-guide task sits in the milestone that ships the behaviour (Constitution VII).

## Format: `[ID] [P?] [Story] Description`

## Phase 1: Foundational (blocks US1 and US2)

- [ ] T001 [P] Write failing jest test for `SegmentedChoice` (selection, arrow keys, disabled, `radiogroup` role, RTL) in tests/components/SegmentedChoice.test.tsx
- [ ] T002 [P] Write failing jest test for `SelectField` (menu open/close, Escape through `dialogStack`, hint under the value, disabled) in tests/components/SelectField.test.tsx
- [ ] T003 [P] Write failing jest test for the live / usable / session-count part of `worktreeChoices` (live vs stale vs offline daemon; usable vs missing, prunable, locked) in tests/session/worktreeChoices.test.ts
- [ ] T004 [P] Implement `SegmentedChoice` per contracts/client-ui.md in src/components/SegmentedChoice.tsx
- [ ] T005 [P] Implement `SelectField` per contracts/client-ui.md in src/components/SelectField.tsx
- [ ] T006 Implement `worktreeChoices` choices / usable / live per data-model.md in src/features/session/worktreeChoices.ts

## Phase 2: User Story 1 - Start a session from a worktree row (P1) 🎯 MVP

**Independent test**: activate (+) on the second worktree's row, press Start: a session opens in that worktree.

- [ ] T007 [US1] Write failing Playwright mock spec `start from a worktree row` (click `location-new-session` "New session in feature-2", Details names project-11 / feature-2, Start, `session-header` and session row under feature-2), the keyboard route (focus row, Shift+F10, Enter) and "no (+) after `pushChange` marks the daemon offline"; confirm it fails on main, in e2e/new-session-row.spec.ts
- [ ] T008 [P] [US1] Write failing jest tests: `location-new-session` present on live usable, locked and Default rows, absent on stale / offline / missing / prunable; press opens the dialog on Details; Shift+F10 then Enter and the ContextMenu key reach it before Changes, in tests/sidebar/Sidebar.test.tsx and tests/sidebar/components.test.tsx
- [ ] T009 [US1] Add `onNewSession` prop and `IconAction` `location-new-session` (label `session.new.rowAction`, rendered before `location-changes`, `tabbable={false}`) in src/components/LocationRow.tsx
- [ ] T010 [US1] Pass `onNewSession` from the sidebar when `liveOf(row.key)` and `isUsable(location)`; open the dialog with `locationId` in src/features/sidebar/Sidebar.tsx

## Phase 3: User Story 2 - Details step that fits without scrolling (P1)

**Independent test**: at 1280x720 every control is visible without scrolling; the agent row selects one agent; the mode dropdown shows the chosen mode's hint.

- [ ] T011 [US2] Rewrite the jest test for the two-step dialog (opens on Details with `locationId`, on Picker without; Next, Enter, Change round trip keeping the pick; waiting message then Details; start in each kind, mode, prompt sent, blank prompt not sent; refusal keeps form; Start disabled until providers and settings answered; busy disables Cancel / Change / close; Bypass accepted and declined; daemon offline on Details, showing `session.new.locationGone`, and on Picker; daemon offers no providers: the agent row holds Terminal only) in tests/session/NewSessionDialog.test.tsx
- [ ] T012 [US2] Extend T007's spec with Details fits 1280x720 (`scrollHeight <= clientHeight`, every control and Start in the viewport), axe light and dark, and phone width, in e2e/new-session-row.spec.ts
- [ ] T013 [P] [US2] Create `NewSessionDetails` (header with Change, `SegmentedChoice` agent row, `SelectField` permission mode with hint, Bypass confirm kept, First prompt for every non-Terminal agent, failure message) in src/features/session/NewSessionDetails.tsx
- [ ] T014 [P] [US2] Create `NewSessionPicker` as today's flat list plus a Next button, moved out of the dialog, in src/features/session/NewSessionPicker.tsx
- [ ] T015 [US2] Make `NewSessionDialog` the step owner (`Step` union, providers / settings load, `start()`, initial step `locationId ? details : picker`, pending-worktree waiting kept) in src/features/session/NewSessionDialog.tsx
- [ ] T016 [P] [US2] Add the M1 catalog keys (`session.new.rowAction`, `header`, `change`, `next`, `agent`) to src/i18n/en.json and src/i18n/pl.json
- [ ] T017 [P] [US2] Update the jest tests that open the dialog for the extra Next press in tests/projects/promptPrefill.test.tsx, tests/projects/projects.test.tsx, tests/projects/issues.test.tsx, tests/shell/AppShell.test.tsx, tests/session/dialogsEscape.test.tsx
- [ ] T018 [US2] Add the shared `startNewSession(page)` helper (picker, Next, Start) to e2e/helpers.ts and use it in e2e/transcript-state.spec.ts, e2e/background-subagent.spec.ts, e2e/drawer.spec.ts, e2e/pseudo.spec.ts, e2e/phone.spec.ts, e2e/worktree-session.spec.ts, e2e/shortcuts.spec.ts, e2e/md3.spec.ts, e2e/dialogs.spec.ts, e2e/terminal.spec.ts
- [ ] T019 [P] [US2] Update the kind stack specs for the Next step and the agent row (`stack/projects.spec.ts` asserts the Details header names `e2e-wt`) in e2e/stack/projects.spec.ts, e2e/stack/terminal.spec.ts, e2e/stack/structured.spec.ts, e2e/stack/structured-default.spec.ts
- [ ] T020 [US1] Rewrite the user-guide Start sections (row action, Details step, two-step dialog) and the tutorial step in docs/user-guide/web-client.md

## Phase 4: User Story 3 - Pick a worktree from New session (P2)

**Independent test**: open New session from the drawer, type part of a branch, Down, Enter: Details shows the matching worktree.

- [ ] T021 [US3] Write failing jest tests for Recent, fallback chain, grouping and daemon name, no repeat, filter (project, worktree, branch, case, `Default`, no match, selected kept listed), pinned (offline daemon, deleted, wins over filter) and `moveSelection` (skip pinned and unusable, wrap or clamp, empty) in tests/session/worktreeChoices.test.ts
- [ ] T022 [P] [US3] Write failing jest tests for the redesigned picker (search, groups, Recent, rows with count and status, arrows, Enter, Enter ignored when pinned, "+ New worktree…" calls `onNewWorktree` and is hidden without the prop, no-live-daemon message) in tests/session/NewSessionPicker.test.tsx
- [ ] T023 [P] [US3] Write failing Playwright mock spec `start from the picker` (drawer New session, type a branch fragment, ArrowDown, Enter, Details of that worktree, Start), Recent first and preselected, offline daemon's worktree hidden, pinned row on `pushChange` remove, "+ New worktree…" from `index.tsx` and from Settings landing on Details; confirm it fails on main, in e2e/new-session-picker.spec.ts
- [ ] T024 [US3] Extend `worktreeChoices` with `pickerModel`, `filterChoices`, `moveSelection`, recent and pinning per data-model.md in src/features/session/worktreeChoices.ts
- [ ] T025 [P] [US3] Create `PickerRow` (worktree title, branch, session count, status; `selectable=false` for unusable; accessible label with the full text) in src/components/PickerRow.tsx
- [ ] T026 [US3] Redesign `NewSessionPicker` (Searchbar, Recent, project groups with daemon name, `PickerRow`, pinned row, keyboard, Next, scrolling list with fixed search and footer) in src/features/session/NewSessionPicker.tsx
- [ ] T027 [US3] Add the optional `onNewWorktree(project)` prop to the dialog and have the three hosts open `NewWorktreeDialog` from it in src/features/session/NewSessionDialog.tsx, app/(app)/index.tsx, app/(app)/settings.tsx, src/features/sidebar/Sidebar.tsx
- [ ] T028 [P] [US3] Add the M2 catalog keys (`session.new.recent`, `newWorktree`, `pickerRow`, `unavailable` for the pinned Picker row, `sessionCount` ICU plural; remove `location`, `locationOption` when unused) to src/i18n/en.json and src/i18n/pl.json
- [ ] T029 [US3] Update e2e/dialogs.spec.ts (location search, "No location matches.", checked-listed-first cases, lines 79-93) and e2e/worktree-session.spec.ts for the grouped picker
- [ ] T030 [P] [US3] Add screenshots of both steps in light and dark and the hovered row action in e2e/screenshots.spec.ts
- [ ] T031 [US3] Document the redesigned picker (search, Recent, groups, "+ New worktree…") in docs/user-guide/web-client.md

## Dependencies and order

- T016 (M1 catalog keys) first in M1, before T011 and T017 (the number order is not the run order). T004-T006 before T009-T015. Tests (T001-T003, T007-T008, T011-T012, T021-T023) precede the code they cover.
- T013 and T014 before T015. The dialog tests that read the new strings (T011, T017) follow T016.
- T018, T019 depend on T015. T020 last in M1.
- T024 before T026; T025 before T026; T027 after T026.

## Implementation Strategy

Ship M1 first: the row action and Details step work with today's flat list kept as the Picker step. M2 then swaps the Picker's content only.

## Milestones

Each milestone merges to `main` on its own, through one PR (speckit-autopilot).

### M1 — Row action and Details step 🎯 MVP

- **Tasks**: T001–T020
- **Deliverable**: a worktree row in the sidebar has a "New session" (+) action that opens the dialog on a Details step (segmented agent row, mode dropdown, first prompt for every agent) that fits 1280x720 without scrolling; the drawer's New session opens the two-step dialog with the current list as its Picker step.
- **Satisfies**: US1 acceptance scenarios 1–5; US2 acceptance scenarios 1–6; FR-001, FR-002, FR-003, FR-004, FR-011, FR-012, FR-013, FR-014, FR-015, FR-016, FR-017 (M1 keys); SC-001, SC-002, SC-004
- **Verify**: `pnpm test tests/session tests/components tests/sidebar tests/projects tests/shell` and `pnpm web:export:mock && pnpm e2e e2e/new-session-row.spec.ts` from `apps/client`; quickstart §B steps 1–3 and 5
- **Depends on**: —
- **Tier**: full

### M2 — Redesigned worktree picker

- **Tasks**: T021–T031
- **Deliverable**: New session from the drawer opens a Picker with search, a Recent group, project groups with daemon names, rows with branch, session count and status, a pinned unavailable row, arrow and Enter navigation, and a "+ New worktree…" link.
- **Satisfies**: US3 acceptance scenarios 1–8; FR-005, FR-006, FR-007, FR-008, FR-009, FR-010, FR-017 (M2 keys); SC-003
- **Verify**: `pnpm test tests/session` and `pnpm web:export:mock && pnpm e2e e2e/new-session-picker.spec.ts e2e/dialogs.spec.ts e2e/worktree-session.spec.ts` from `apps/client`; quickstart §B step 4
- **Depends on**: M1
- **Tier**: full
