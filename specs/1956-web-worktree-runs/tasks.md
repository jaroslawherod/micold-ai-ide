---

description: "Task list for web client worktree runs"
---

# Tasks: Web client worktree runs

**Input**: Design documents from `specs/1956-web-worktree-runs/` (spec.md, plan.md, research.md, data-model.md, contracts/ui-contract.md, quickstart.md)

**Tests**: Test-first (Constitution I). In every story the test tasks come first and must fail before the implementation task they cover.

**Documentation**: each story's user-guide task is in the story's milestone (Constitution VII, CI user-guide gate).

**Platform**: client only, `apps/client`; current Chromium, Firefox, Safari (Constitution VI). No daemon, orchestrator or protocol change (FR-010).

## Format: `[ID] [P?] [Story] Description`

- **[P]**: can run in parallel (different files, no dependency)
- Paths are relative to the repository root; `apps/client/` is the client.

## Phase 1: Setup

- [ ] T001 Extend the mock fixture `packages/protocol/src/mock/fixture.ts` with one worktree holding two working, one waiting, one idle, one error and one stopped session (mock only; list and fix the existing tests that count fixture sessions)

## Phase 2: Foundational (blocks all stories)

- [ ] T002 [P] Test (red): `apps/client/tests/i18n/catalog.test.ts` new case, every `runs.*` id exists in both `en.json` and `pl.json`, with at least 14 ids (FR-009)
- [ ] T003 [P] Test (red): `apps/client/tests/navigation/history.test.ts`, `?runs=<location>` parse and open, up goes to the list, exclusive with `session` and `changes`, unknown location falls back to the list
- [ ] T004 [P] Test (red): `apps/client/tests/runs/runs.test.ts`, `worktreeRuns` grouping for every `SessionState`, unavailable (offline daemon or `reachable === false`) never counted, `parallelCount` threshold of 2, in-group order follows Overview urgency, SC-004 (every session in exactly one group over every state x reachable combination)
- [ ] T005 Implement the `runs` key (`HomeView.runs`, `?runs=`, parent = list) in `apps/client/src/features/navigation/history.ts`
- [ ] T006 Implement `worktreeRuns()` and `parallelCount()` in `apps/client/src/features/runs/runs.ts` (pure; exhaustive `switch` with `assertNever`)
- [ ] T007 [P] Add the `runs.*` messages (title, scope, group.running, group.notRunning, empty, newSession, kind.structured, kind.terminal, effort, unavailable, end, badge.open, row label) to `apps/client/src/i18n/en.json` and `apps/client/src/i18n/pl.json`

**Checkpoint**: T002 to T004 pass.

## Phase 3: User Story 1 - See a worktree's runs at a glance (P1) 🎯 MVP

**Goal**: the Runs screen lists a worktree's sessions in two groups with name, kind, state and effort, and opens a session.

**Independent Test**: open `?runs=<location>` on the mock fixture; check the six sessions sit in the right groups with their details (quickstart §B steps 3 to 4).

- [ ] T008 [P] [US1] Test (red): `apps/client/tests/runs/RunsView.test.tsx`, groups for working/waiting versus idle/error/stopped, error row distinct (word and icon), empty state with a New session action, live move on snapshot change, vanishing session leaves without error, scope note always shown (FR-008), no `runs.*` text mentions sandbox state or provider history (SC-005), narrow-width single column (FR-011), about 50 sessions render and scroll, the Default location shows the same view without the word worktree
- [ ] T009 [P] [US1] Test (red): `apps/client/tests/runs/RunRow.test.tsx`, name via `sessionLabel`, kind, state, effort when present (none for terminal), attention marker as on the Overview, unavailable row disabled, pressing the row calls open, Enter and Space on the row open it (FR-011)
- [ ] T010 [P] [US1] Test (red): `apps/client/tests/app/runs.test.tsx`, the home screen renders `RunsView` for `?runs=<location>`, an unknown location falls back to the list
- [ ] T011 [US1] Implement `apps/client/src/components/RunRow.tsx` (name, kind, `StateIndicator`, effort, open; typed props object)
- [ ] T012 [US1] Implement `apps/client/src/features/runs/RunsView.tsx` (header with back, scope note, two groups with counts and empty lines, empty-worktree state with `NewSessionDialog`, scrolling list)
- [ ] T013 [US1] Wire `apps/client/app/(app)/index.tsx`: `runsOf` branch rendering `RunsView`, `openRuns`, level `runs:<id>`
- [ ] T014 [US1] User guide: Runs section in `docs/user-guide/web-client.md` (the two groups, row details, the scope note)
- [ ] T015 [P] [US1] E2E: `apps/client/e2e/runs.spec.ts`, open `?runs=` on the mock fixture, check both groups and the error row

**Checkpoint**: M1 deliverable. The screen is reached by its URL only until M2 adds the count (plan.md, FR-007).

## Phase 4: User Story 3 - Parallel count on the worktree (P3)

**Goal**: the card and the sidebar row show the parallel count at two or more, and pressing it opens the Runs screen.

**Independent Test**: quickstart §B steps 2 to 4 (badge `3`, press, count follows state changes, gone below two).

- [ ] T016 [P] [US3] Test (red): `apps/client/tests/components/RunCountBadge.test.tsx`, renders nothing below 2, role `button` with `runs.badge.open` label, press calls `onPress`
- [ ] T017 [P] [US3] Test (red): `apps/client/tests/overview/Overview.test.tsx` extended, card badge shown at 2+ running, pressing it opens Runs and not Changes, pressing the rest of the card still opens Changes
- [ ] T018 [P] [US3] Test (red): `apps/client/tests/overview/layout.test.tsx` extended, card height and session line height 32 equal with and without the badge
- [ ] T019 [P] [US3] Test (red): `apps/client/tests/sidebar/Sidebar.test.tsx` extended, row badge at 2+, hidden at one or none, pressing it opens Runs without selecting the row, offline sessions not counted, the Default location row gets the badge too
- [ ] T020 [US3] Implement `apps/client/src/components/RunCountBadge.tsx`
- [ ] T021 [US3] Edit `apps/client/src/components/OverviewCard.tsx` (badge in the header corner, `onOpenRuns`) and `apps/client/src/features/overview/Overview.tsx` (pass `onOpenRuns`)
- [ ] T022 [US3] Edit `apps/client/src/components/LocationRow.tsx` (badge in `WorktreeRowContent`, `onOpenRuns`) and `apps/client/src/features/sidebar/Sidebar.tsx` (pass the count and `onOpenRuns`)
- [ ] T023 [US3] Wire `apps/client/app/(app)/index.tsx`: pass `openRuns` to `Overview` and `Sidebar`
- [ ] T024 [US3] User guide: how to open the Runs screen from the count, in `docs/user-guide/web-client.md`
- [ ] T025 [P] [US3] E2E: `apps/client/e2e/runs.spec.ts` extended, badge shown on card and row, press opens `?runs=`

**Checkpoint**: M2 deliverable.

## Phase 5: User Story 2 - Act on a run from the view (P2)

**Goal**: end a running session from the Runs screen with the sidebar's confirmation.

**Independent Test**: quickstart §B step 5.

- [ ] T026 [P] [US2] Test (red): `apps/client/tests/runs/RunsView.test.tsx` extended, End opens `EndSessionDialog`, confirming moves the row to the second group, End only on running available rows, ending an already stopped session shows it stopped without error, a removed session closes its open dialog
- [ ] T027 [P] [US2] Test (red): `apps/client/tests/runs/RunRow.test.tsx` extended, End action shown only on running available rows and disabled/absent otherwise, keyboard activation
- [ ] T028 [US2] Add the End action to `apps/client/src/components/RunRow.tsx`
- [ ] T029 [US2] Wire `EndSessionDialog` (`daemon = project.daemonId`) into `apps/client/src/features/runs/RunsView.tsx`
- [ ] T030 [US2] User guide: ending a run from the Runs screen, in `docs/user-guide/web-client.md`
- [ ] T031 [P] [US2] E2E: `apps/client/e2e/runs.spec.ts` extended, end a running session, row moves to the second group

**Checkpoint**: M3 deliverable.

## Phase 6: Polish

- [ ] T032 Run quickstart §B (three engines, phone width, keyboard, Polish) and record the results in `specs/1956-web-worktree-runs/quickstart.md`; tick tasks (docs only; done by the close unit; it also records SC-001 to SC-003 as checked in quickstart §B)

## Dependencies and Order

- Phase 2 blocks all stories; T005 needs T003, T006 needs T004, T007 needs T002.
- US1 first (MVP). US3 needs US1's screen and `index.tsx` wiring. US2 needs `RunRow` and `RunsView` from US1.
- Within a story: tests, then implementation, then the guide, then e2e.

## Implementation Strategy

MVP is M1: foundation plus the Runs screen. Then M2 makes it reachable from the worktree, then M3 adds End.

## Milestones

Each milestone merges to `main` on its own, through one PR (speckit-autopilot).

### M1 — Runs screen 🎯 MVP

- **Tasks**: T001–T015
- **Deliverable**: opening `?runs=<location>` shows a worktree's sessions in "Running in parallel" and "Not running" groups with name, kind, state and effort, the scope note, and opens a session; the screen is reached by URL only until M2.
- **Satisfies**: US1 acceptance scenarios 1–4; US2 acceptance scenario 1; FR-001, FR-002, FR-003, FR-004, FR-006, FR-008, FR-009, FR-010, FR-011, SC-002, SC-004, SC-005
- **Verify**: `mise run client-test` (tests/runs, tests/navigation, tests/i18n, tests/app); manually open `?runs=<location>` on the mock fixture: 3 rows per group, error row marked, finish a working session and its row moves within 2 s
- **Depends on**: —
- **Tier**: full

### M2 — Parallel count opens the screen

US3 ships before US2: the count is the only entry point (FR-007), so the screen must be reachable before End is added.

- **Tasks**: T016–T025
- **Deliverable**: the Overview card and the sidebar row show a count badge at two or more parallel runs, and pressing it opens the Runs screen; card geometry is unchanged.
- **Satisfies**: US3 acceptance scenarios 1–3; FR-007; SC-001
- **Verify**: `mise run client-test` (tests/overview, tests/sidebar, tests/components) and quickstart §B steps 2, 3, 4 and 6
- **Depends on**: M1
- **Tier**: full

### M3 — End a run from the screen

- **Tasks**: T026–T031
- **Deliverable**: a running, reachable session has an End action on the Runs screen that asks the sidebar's confirmation and moves the row to "Not running".
- **Satisfies**: US2 acceptance scenario 2; FR-005 (end; open is in M1); SC-003
- **Verify**: `mise run client-test` (tests/runs) and quickstart §B step 5
- **Depends on**: M2 (shares only `apps/client/e2e/runs.spec.ts`; M1 is the functional dependency)
- **Tier**: light

T032 (Polish: quickstart results and task ticks) changes no code and is done by the close unit, so it is not a milestone. M1 holds 15 tasks, over the 10-task guide: its story has 8, the other 7 are Setup and Foundational, which M1 must carry (milestones.md rule 1).
