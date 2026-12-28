# Tasks: Use the Free Space

**Input**: [spec.md](spec.md), [plan.md](plan.md), [contracts/bar-slot.md](contracts/bar-slot.md), [research.md](research.md), [data-model.md](data-model.md)

Paths are under `apps/client/` unless they start with `docs/`. Tests first (Constitution I): each test task is run and
seen to fail before the task that makes it pass. UI rules: plan.md, *UI design rules* (tokens only).

## Phase 1: Foundational (the bar slot)

- [x] T001 [P] Test the slot store and `ContextBar` (publish, unmount removes, merge order with `details` = screen, session, run, no provider: nothing published and a development warning, publisher not re-rendered, publishing through a real route's `AppShell`) in `tests/features/platform/shell/barSlot.test.tsx`
- [x] T002 [P] Table tests for `barState()` (FR-023, `overridesRun`, a worker under a stopped coordinator) and `barFit()` (FR-011 order: product name, figures, globals, path lead, name, filters; needs-you and details never dropped) in `tests/features/platform/shell/barLogic.test.ts`
- [x] T003 Implement `src/features/platform/shell/{barSlot.tsx,ContextBar.tsx,barState.ts,barFit.ts}` per contracts/bar-slot.md, with widths from `onLayout` only, and render `ContextBar` in `AppShell.tsx`/`TopAppBar.tsx`
- [x] T004 [P] Test `AppPopover` (Escape and outside press close it, focus returns, `role="dialog"` with a label, a `subject` change closes it) in `tests/ui/AppPopover.test.tsx`, and add it to `tests/ui/kit.test.tsx`
- [x] T005 Implement `src/ui/AppPopover.tsx` on Paper `Menu` (plan.md, *Popover and status*), export it, width constant in `src/theme/layout.ts`

## Phase 2: User Story 1, one top bar (P1)

**Independent test**: at 1920x1000 the first message starts within 80 px; every former header control works from the bar.

- [x] T006 [US1] Browser test `e2e/contextbar.spec.ts`: US1 scenarios 1-9, SC-001, SC-002 (600/800/1440/1920, en and pl, no overlap), SC-003 by keyboard, phone bar, axe with the details panel open, dark and light (SC-006)
- [x] T007 [P] [US1] Jest: desk bar (name, state, views with worker count, needs-you, merged menu, level-down back, title and coordinator menu, also after a re-render of the child only, projects and models in details, banners for read-only and start failure) in `tests/features/coordination/desk/{deskHeader,desk,deskNarrow}.test.tsx`
- [x] T008 [P] [US1] Jest: session bar (back, path links, state, unreachable, menu, paste, side by side, the session's model and effort and env names in details (FR-006), restart/start-failure/binding banners, `inDesk` publishes no path) in `tests/features/sessions/{sessionHeader,SessionContent}.test.tsx`, with a shared harness in `tests/support/`
- [x] T009 [P] [US1] Jest: run state, usage, tool calls, subagents and raw-events switch published by the transcript and live in the open panel, in `tests/features/sessions/transcript/{TranscriptView,rawEvents,attachments,composerLayout}.test.tsx`
- [x] T010 [P] [US1] Jest: `filterTriage` (session-level, offline listed not counted, All = sum, questions under All and Needs you, empty line, a count of 0 with an offline session or question listed is not empty), filter kept after a session, phone's one filter control, in `tests/features/platform/overview/`
- [x] T011 [US1] Session and transcript publish their parts: `src/features/sessions/SessionContent.tsx` (`inDesk`), `transcript/TranscriptView.tsx`, `transcript/TranscriptHeader.tsx` (becomes the details content; `SubagentList` stays); notices become `AppBanner`s
- [x] T012 [US1] Desk publishes its part: `src/features/coordination/desk/{Desk,DeskHeader,DeskChat,DeskView,WorkerTranscript}.tsx` and `CoordinatorModels.tsx` (`useModelLines`, plain props for the popover)
- [x] T013 [US1] All sessions filters: `useSessionFilter` in `src/features/platform/sidebar/sidebarState.ts`, `filterTriage` in `overview/triage.ts`, `Overview.tsx` loses heading and count row and keeps the offline note, `selected` on `src/ui/AppChip.tsx`, part published from inside `AppShell`'s children (`Overview.tsx`), never from `app/(app)/sessions.tsx`'s own body
- [x] T014 [US1] Phone and narrow bar: menu entries (views, Settings, Sign out), single filter control, FR-011 drops, RTL, in `ContextBar.tsx` and `TopAppBar.tsx`
- [x] T015 [US1] Heights in `src/theme/layout.ts`: remove `SESSION_LOW_HEIGHT` and the transcript `HEADER_HEIGHT`, reduce `TRANSCRIPT_LOW_HEIGHT` and `DESK_CHAT_HEIGHT` to measured values; update the low-height tests
- [x] T016 [US1] New and changed strings in `src/i18n/{en,pl}.json`; drop the ones only the removed rows used
- [x] T017 [US1] Move the existing browser specs to the bar (plan.md, *Tests that change*) in `e2e/`, and the real-stack script `scripts/e2e/e2e-desk-browser.mjs` (repo root; run by `scripts/e2e/e2e-kind-local.sh`, L26): bar name and state, details panel, one-line status and its popover (Constitution I)

## Phase 3: User Story 2, status on press (P1)

**Independent test**: eight daemons on one plan give one closed line and one opened entry.

- [x] T018 [US2] Jest: `planEntries` grouping, `closedPercent` (warning first), disconnected shows only that, panel by press and keyboard, rail mark, no reading, in `tests/features/coordination/desk/deskStatus.test.tsx`
- [x] T019 [US2] Browser test: US2 scenarios 1-7 and SC-004, axe with the panel open in both themes (SC-006), in `e2e/desk-bottom.spec.ts` (and update `pseudo`, `rtl`, `visual/screens.ts`)
- [x] T020 [US2] One line and popover in `src/features/coordination/desk/{DeskStatus,CoordinatorList}.tsx`; remove `DESK_PLAN_MAX_HEIGHT`/`_SHARE`; strings in `src/i18n/{en,pl}.json`

## Phase 4: User Story 3, no Go to (P1)

**Independent test**: no Go to anywhere; Ctrl+K reaches the browser or the terminal.

- [x] T021 [US3] Tests: no control, no sheet line, Ctrl+K not prevented (also on Settings and in a terminal) in `tests/platform/shortcuts.test.ts`, `tests/features/platform/shell/AppShell.test.tsx`, `e2e/{shortcuts,topbar}.spec.ts`; delete `switcher.test.tsx` and move `home`, `index`, `dialogsEscape`, `useShellDrawer` tests, update `tests/ui/IconAction.test.tsx` (L67, the switcher shortcut) and the navigation `matches` tests (`filterEntries`, `switcherEntries`), and `sidebar`/`drawer`/`dialogs` specs off Go to
- [x] T022 [US3] Delete `src/features/platform/navigation/QuickSwitcher.tsx`, `filterEntries`, the `switcher` shortcut and its wiring (`platform/shortcuts.ts`, `AppShell.tsx`, `useSessionActions.tsx`, `app/(app)/settings.tsx`); rename `switcherEntries` to `sessionEntries`; drop `switcher.*`, `shell.goTo`, `shortcuts.switcher` in `src/i18n/{en,pl}.json`
- [x] T023 [US1] [US2] [US3] Docs: `docs/user-guide/web-client.md`, `docs/development/client.md`, `docs/user-guide/coordinators.md` ("The header" passages), `docs/user-guide/orchestrator-mode.md` ("under the header"), and `docs/development/ui-design-rules.md` (R-TOOL-1, R-PRIN-2 chrome, *Coordinator desk*, `AppPopover` in *Primitives kit*)
- [x] T024 M1 checks: jest, lint, typecheck, the changed Playwright specs, `ui-review`, screenshots at the four variants for the PR

## Phase 5: User Story 4, wide content (P3, M2)

- [x] T025 [US4] Browser test SC-201 (table and tool card at content width, prose at most 720 px, start-aligned, long code scrolls) in `e2e/markdown.spec.ts`
- [x] T026 [US4] Per-block width in `src/features/sessions/transcript/TranscriptView.tsx` and the markdown blocks

## Phase 6: User Story 5, hide the side column (P3, M2)

- [x] T027 [US5] Tests (persisted choices `sideHidden` and `wideSideShown`, both after a reload, hidden on the board and Workers until shown, Needs you one press, Workers and Queue reachable) in `tests/features/coordination/desk/desk.test.tsx` and `e2e/desk.spec.ts`
- [x] T028 [US5] `sideHidden` and `wideSideShown` (default false) in `src/platform/preferences.ts`, bar toggle and hidden layout in `desk/Desk.tsx`

## Phase 7: User Story 6, fluid board (P3, M2)

- [x] T029 [US6] Tests (equal columns, minimum width scrolls, every action in the card menu, errors on the card, SC-202) in `tests/features/coordination/board.test.tsx` and `e2e/coordinator-board.spec.ts`
- [x] T030 [US6] Flexing columns and card `OverflowMenu` in `src/features/coordination/{BoardPane,BoardColumn,BoardItem}.tsx`

## Phase 8: User Story 7, All sessions without dead space (P3, M2)

- [x] T031 [US7] Tests (`masonry()` table test, group and DOM order, focus kept on group change, no foot bar, sidebar status, SC-204) in `tests/features/platform/overview/` and `e2e/overview.spec.ts`; delete `statusBar.test.tsx` and move the status-bar assertions of the `navigation` and `pseudo` browser specs
- [x] T032 [US7] `masonry()` in `overview/Overview.tsx`; delete `navigation/StatusBar.tsx`; `DeskStatus` as `footer` and `DeskStatusMark` as `railFoot` (collapsed sidebar, tested) in `shell/useShellDrawer.tsx`

## Phase 9: User Story 8, short waiting list (P3, M2)

- [x] T033 [US8] Tests (3 rows, total, "Show N more" both ways, none at 3 or fewer, SC-203) in `tests/features/sessions/attention/` and `e2e/sidebar.spec.ts`
- [x] T034 [US8] Limit in `src/features/sessions/attention/AttentionList.tsx`, strings in `src/i18n/{en,pl}.json`

## Phase 10: User Story 9, Workers table (P3, M2)

- [x] T035 [US9] Tests (columns, project name without a task, every old action, phone rows) in `tests/ui/AppTable.test.tsx`, `tests/features/coordination/` and `e2e/coordinator-workers.spec.ts`
- [x] T036 [US9] `src/ui/AppTable.tsx`; use it in `src/features/coordination/ChildrenPane.tsx`
- [x] T037 [US4] [US5] [US6] [US7] [US8] [US9] Docs and design rules for Part 2 (R-TCARD-1, R-PRIN-2 width, right column, cards, kit), strings in `en`/`pl`
- [x] T038 M2 checks: as T024, and extend `scripts/e2e/e2e-desk-browser.mjs` (real stack): hide the side column and reload, the Workers table, All sessions' sidebar status and no foot bar. That stack starts no worker, so the Workers view is checked empty there, and its table by the browser tests alone

## Dependencies and parallel work

Phase 1, then US1. US2 needs only T005. US3 can go after T003. M2 needs M1; within it US4 to US9 are independent
except `Desk.tsx` (US5 before others that touch it). [P] tasks touch different files.

## Implementation Strategy

M1 first (Part 1), one PR with spec and plan. Then M2 (Part 2, approved by the user).

## Milestones

Each milestone merges to `main` on its own, through one PR (speckit-autopilot).

### M1 — One bar, status on press, no Go to 🎯 MVP

- **Tasks**: T001–T024
- **Deliverable**: one top bar that follows the screen, a one-line status that opens on press, and no Go to.
- **Satisfies**: US1–US3; FR-001–FR-023; SC-001–SC-006
- **Verify**: quickstart.md; `e2e/contextbar.spec.ts`; `scripts/e2e/e2e-kind-local.sh` (L26)
- **Depends on**: —
- **Tier**: full
- **Size**: over the one-day task-size gate and kept whole on purpose: the user asked for fewer, larger PRs, the three
  stories share the bar's files, and a half-moved header is not shippable. A unit hands over between phases.

### M2 — Content uses the space

- **Tasks**: T025–T038
- **Deliverable**: wide blocks, a hideable side column, a fluid board, packed All sessions cards, a short waiting list and a Workers table.
- **Satisfies**: US4–US9; FR-201–FR-210; SC-201–SC-204
- **Verify**: the specs named in T025–T035; `scripts/e2e/e2e-desk-browser.mjs` through `scripts/e2e/e2e-kind-local.sh`
- **Depends on**: M1
- **Tier**: full
