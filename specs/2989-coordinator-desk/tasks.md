---
description: "Task list for #2989: coordinator desk"
---

# Tasks: Coordinator Desk (#2989)

**Input**: [plan.md](plan.md), [spec.md](spec.md), [research.md](research.md), [data-model.md](data-model.md),
[contracts/desk-ui.md](contracts/desk-ui.md), [quickstart.md](quickstart.md)

**Tests**: mandatory (Constitution I). Every test task comes before the code it covers and is seen red.
A component's tests cover its keyboard use, accessible names and read-only form.

**Format**: `[ID] [P?] [Story] Description`. `[P]`: touches files no other open task touches.

**Paths**: *client* = `apps/client/`, *coord* = `apps/client/src/features/coordination/`, *desk* =
`apps/client/src/features/coordination/desk/`, *shell* = `apps/client/src/features/platform/shell/`,
*ctests* = `apps/client/tests/features/coordination/`.

**Texts**: each task adds its `desk.*` keys to `src/i18n/en.json` and `src/i18n/pl.json` together (FR-020),
so tasks that add texts are not `[P]`. Colours, sizes and spacing come from the theme only (FR-021).

## Phase 1: Setup

- [X] T001 Merge `origin/main`; compare every client file, function and test id that plan.md and
      contracts/desk-ui.md name with `main`, and correct those documents and this file where they differ;
      load the `ui-design` skill with plan.md *UI rules* and keep its rule list for the reviews

## Phase 2: Foundational (pure rules, primitives, shell, `/sessions`)

- [X] T002 [P] Failing tests in *ctests* `desk/selection.test.ts`: `resolveSelection` for every row of
      data-model *Selection* (named, unknown, remembered, removed, first, empty); both browser keys are
      written when an existing coordinator is shown; the window's choice wins over the browser's; storage
      that is absent or throws reads as nothing; `windowDesk()` with and without a remembered id
- [X] T003 [P] Failing tests in *ctests* `desk/derive.test.ts` for data-model *Coordinator row*, *Waiting
      item*, *Workers summary*, *Queued task* and *Worker*: order and count of `needsYouItems` equal to
      `needsYouCounts` (questions, then overdue, each oldest first; `gone` after and not counted),
      `queueOf` (first by place, rest by position, marks, no started or blocked-and-started task), each
      worker counted once in the summary, `isUsers` pods as waiting, title from the task or the project
- [X] T004 Implement *desk* `selection.ts`, *desk* `address.ts` (`deskHref`, `openCoordinator`, `windowDesk`)
      and *desk* `derive.ts` until T002 and T003 are green; let `platform/overview/Overview.tsx` and *coord*
      `useQuestionNotifications.ts` import `openCoordinator` from there
- [X] T005 [P] Failing tests in `client/tests/ui/stateMark.test.tsx` and `client/tests/ui/emptyState.test.tsx`:
      `StateMark` shows glyph and word in the tone, pulses only when asked and not with reduced motion;
      `StateIndicator` keeps its output and test ids for all five session states; `EmptyState` shows title,
      text and at most one action; in *ctests* `coordinatorCauseKey.test.ts`: `coordinatorMark` for every
      state and an unknown one
- [X] T006 Extract `src/ui/StateMark.tsx` from `src/ui/StateIndicator.tsx`, add `src/ui/EmptyState.tsx`, export
      both in `src/ui/index.ts`, add `coordinatorMark` to *coord* `coordinatorCauseKey.ts` until T005 is green
- [X] T007 [P] Failing tests in `client/tests/features/platform/shell/` (`AppShell`, `NavigationDrawer`,
      `ModalDrawer`, `NavigationRail`): `ShellDrawer.footer` pinned under the scrolling body in both drawers;
      `maxWidth` limits the shown width and the drag and keys of the resize handle and leaves the
      remembered width unchanged; a rail destination's `badge` with its accessible name; the rail scrolls when its
      destinations do not fit and keeps the expand control; the home link opens `windowDesk()` and does nothing on the desk
- [X] T008 Implement T007 in *shell* `AppShell.tsx`, `NavigationDrawer.tsx`, `ModalDrawer.tsx`,
      `NavigationRail.tsx`, and add `DESK_MIN_PANE` (360), `DESK_SIDE_MIN_PANE` (800) and `DESK_SIDE_WIDTH`
      (340) to `src/theme/layout.ts`
- [X] T009 Failing tests: `client/tests/app/sessions.test.tsx` (new; `/sessions` shows the Overview and tree, a
      session, Changes, Runs, a file, each with its way back) and `client/tests/app/index.test.tsx` (new; `/` with
      `session`, `changes`, `runs` or `file` is replaced by `/sessions` with the same query, other
      parameters kept); point `tests/features/platform/navigation/home.test.tsx` at the new route
- [X] T010 Move `Home` from `app/(app)/index.tsx` to `app/(app)/sessions.tsx` with
      `useSessionHistory("/sessions")`; extract New session, its no-daemon toast, the quick switcher and
      Alt+Up/Down into *shell* `useSessionActions.tsx` and use it there; make `index.tsx` redirect as T009
      says (without a query it still goes to `/sessions` until T015)

## Phase 3: US1, open the app on my coordinator (P1)

**Goal**: the main address opens the desk on the last coordinator, with its chat and the list beside it.

**Independent test**: with two coordinators, pick the second, reload; it is still selected and its chat takes a goal.

- [X] T011 [US1] Failing scenarios in `client/e2e/desk.spec.ts` (new) at 1440x900: `/` opens the desk on the
      last coordinator with a usable composer (SC-001); pick another, reload, still selected, also after a second
      page of the same browser picked a different one (FR-001, FR-002); an unknown id opens the first; create one, it is selected; storage
      blocked: the first opens; Ctrl/Cmd+K, Alt+N, Alt+Up/Down and "?" work on the desk (FR-014). Add `signInToDesk` to `e2e/helpers.ts`, and let `signIn` open "All sessions" after it
- [X] T012 [US1] Failing tests in *ctests* `desk/coordinatorList.test.tsx` (US1 s5, FR-004, FR-005: name, dot and word,
      worker count, badge, selected row marked, "New coordinator" only for who may change, created one
      selected before the snapshot lists it; long coordinator and project names cut with the full text available, also in the header) and `desk/desk.test.tsx` (US1 s1 to s4, FR-003: loading before the first
      snapshot; switching changes every part; a draft does not cross over; both keys written); in
      `tests/app/index.test.tsx` `/` is replaced by `/coordinator?id=<resolved>`, and on the desk Alt+N (with the no-daemon toast), Ctrl/Cmd+K,
      Alt+Up/Down and "?" work, each session opening at `/sessions?session=` (FR-014)
- [X] T013 [US1] Failing tests in *ctests* `desk/deskChat.test.tsx`: a running coordinator shows `SessionContent` with
      the composer and the "recovered" line as today, and no question above the chat in the full layout (FR-007, FR-009)
- [X] T014 [US1] Implement *desk* `CoordinatorList.tsx` with rail destinations, `DeskHeader.tsx` (name, state,
      projects), `DeskChat.tsx` and `Desk.tsx` (full layout, selection, history, keyed centre) until T013 and T012's `desk/` cases are green
- [X] T015 [US1] Render the desk in `app/(app)/index.tsx` and `app/(app)/coordinator.tsx`, with
      `useSessionActions` (a session opens at `/sessions?session=`), `StatusBar` and the connection banner;
      T011 and T012 green, T011 in Chromium

## Phase 4: US2, answer what needs me and watch the work (P1)

**Goal**: Needs you, Workers and Queue at the side of the chat.

**Independent test**: answer a question with options from the desk; the card leaves and the badge drops.

- [X] T016 [US2] Failing scenarios in `client/e2e/desk.spec.ts`: answer in one press, the first waiting item inside the viewport at 1440x900 without scrolling, card gone, row badge and count
      down by one (SC-002); a question raised for an unselected coordinator raises only its badge; answered elsewhere
      first (mock feed): told by whom; a question, worker, queue and state change from the feed shows without a reload (FR-022); open a worker, reload, it is still open, the browser's Back and "back to" return to the
      desk; the right column scrolls alone at 1440x900 with a long question body
- [X] T017 [US2] Failing tests in *ctests* `desk/needsYou.test.tsx`, moving the cases of `childrenInbox.test.tsx`: order and
      count of FR-009, asker and time, option buttons, "Answer in your own words", whitespace not sent, Dismiss for a
      stopped asker, an overdue item leading to the Board, refusal shown on the card, "answered first" with `answered_by`,
      empty text, read only
- [X] T018 [US2] Failing tests in *ctests* `desk/workerList.test.tsx` and `desk/queueList.test.tsx`: FR-010 (title, state word, a
      chip per pull request, needing the user first, finished folded, opens the worker), FR-011 (numbers, order,
      marks, empty text); long task and worker titles cut with the full text available; in `desk/desk.test.tsx`: `&worker=<unit>` shows the transcript, a unit of another coordinator is
      ignored, picking a coordinator drops it, a worker without a session says so
- [X] T019 [US2] Implement *desk* `NeedsYou.tsx`, `WorkerList.tsx`, `QueueList.tsx`, move `QuestionCard.tsx` to the kit's
      primitives, add the right column and the worker transcript to `Desk.tsx`; T016 to T018 green

## Phase 5: US3, reach every session through "All sessions" (P1)

**Goal**: the old main screen, whole, one press away, with a way back.

**Independent test**: from the desk open "All sessions", open a session from the tree and one from the Overview, return.

- [X] T020 [US3] Failing scenarios in `client/e2e/desk.spec.ts`: "All sessions" shows total and waiting numbers equal to the
      Overview's; open a session from the tree and from the Overview (SC-004); return with "Coordinators" from a
      session, Changes, Runs and the Overview to the same coordinator, also when another window picked a different one; old
      `/?session=`, `/?changes=`, `/?runs=` and `/coordinator?id=` addresses land on their content
- [X] T021 [US3] Failing tests: `tests/features/platform/shell/useShellDrawer.test.tsx` (FR-013: "Coordinators" first in header and rail,
      opens `windowDesk()`), `SettingsRoute.test.tsx` (a session opens at `/sessions?session=`; back without a history opens
      `windowDesk()`, with one goes back; still no drawer), *ctests* `desk/coordinatorList.test.tsx` (FR-012: the entry's numbers, zero sessions,
      no waiting line at zero), `tests/features/platform/sidebar/Sidebar.test.tsx` (no coordinators in the tree), and a new *ctests*
      `questionNotifier.test.tsx` (mounted on the desk, sessions and Settings; one notification per question; a click opens that coordinator); move the `CoordinatorsSection` cases of
      `coordinatorFlows.test.tsx` and `decisionDialog.test.tsx` to `desk/coordinatorList.test.tsx`
- [X] T022 [US3] Implement: the "All sessions" footer in *desk* `CoordinatorList.tsx`, "Coordinators" in *shell*
      `useShellDrawer.tsx`, `app/(app)/settings.tsx`, *coord* `QuestionNotifier.tsx` (new) on the three screens; delete *coord*
      `CoordinatorsSection.tsx` and its use in `platform/sidebar/Sidebar.tsx`; T020 and T021 green
- [X] T023 [US3] Run the Playwright suite in Chromium and adapt the specs hit by the new route and sidebar (`shortcuts.spec.ts`,
      `topbar.spec.ts`, `smoke.spec.ts`, `phone.spec.ts`, `runs.spec.ts` and any other the run shows) without dropping a check; the specs
      that create or drive a coordinator are T032's

## Phase 6: US4, tabs and menu (P2)

**Goal**: everything the coordinator page could do, from the desk's header.

**Independent test**: open each tab, edit the projects and remove a coordinator from the menu.

- [X] T024 [US4] Failing scenarios in `client/e2e/desk.spec.ts`: each tab; reorder and cancel on the Board; edit projects; remove
      with its confirmation and with unsaved work; removed elsewhere (mock feed): the desk goes to the first, or to the empty state
- [X] T025 [US4] Failing tests in *ctests* `desk/deskHeader.test.tsx`, moving the cases of `coordinatorPage.test.tsx`,
      `coordinatorTabs.test.tsx` and `coordinatorFlows.test.tsx`, and moving `board.test.tsx`,
      `workerPod.test.tsx`, `decisionDialog.test.tsx` and `prChip.test.tsx` from `CoordinatorPage` to `Desk`: tabs Chat, Board, Workers remembered per coordinator (FR-008), a stored
      `inbox` reads as Chat; the menu's items per state and right (FR-006); refusals shown; the loss list and its "changed" notice;
      the Workers tab's "to question" focuses the card
- [X] T026 [US4] Implement tabs, `OverflowMenu`, dialogs and refusals in *desk* `DeskHeader.tsx` and `Desk.tsx`, drop `inbox` from
      *coord* `useCoordinatorTab.ts`, delete *coord* `CoordinatorPage.tsx` and `InboxPane.tsx`, and
      `inboxQuestions` with its cases in `child.test.ts` when nothing uses it, rename "Children" to "Workers" on screen; T024, T025 green

## Phase 7: US5, clear states (P2)

**Goal**: the desk says what the situation is and offers the next step.

**Independent test**: with no coordinators create one; start a failed one from the centre.

- [X] T027 [US5] Failing scenarios in `client/e2e/desk.spec.ts` (no coordinators; failed, Start again in place; starting, then running
      without a reload; connection lost: the banner and the last data, no empty state) and failing tests in *ctests*
      `desk/deskChat.test.tsx` and `desk/desk.test.tsx`: every runtime state of FR-015 and US5 s2 to s4 with and without a cause, a
      refused start, read only stated once (FR-017), no text with "daemon", "pod" or "node" (FR-016, both languages)
- [X] T028 [US5] Implement the state panel in *desk* `DeskChat.tsx` and the loading, empty and read-only forms in `Desk.tsx` until T027 is green

## Phase 8: US6, the desk on a phone, and between (P2)

**Goal**: one column with every action reachable, from 320 px up.

**Independent test**: at 390x844 answer the shown question, open the workers, switch coordinator, open "All sessions".

- [X] T029 [US6] Failing scenarios in `client/e2e/desk.spec.ts` at 390x844, 600x844 (remembered drawer 480) and 1024x800: the order of
      FR-018; the first waiting item inside the viewport at 390x844 without scrolling (SC-002); "1 of 2", the next after an answer, none when none waits; mark, badge, summary row and each menu entry open their view (FR-019), and
      its back control and the browser's Back return; coordinator to list within three presses (SC-003); with a long question body and
      many options the last option is reached by scrolling the item area and the composer stays in the viewport; the pane is at least 360 px
      at 600; the overflow menu holds Edit projects, Remove and Start
- [X] T030 [US6] Failing tests in *ctests* `desk/deskNarrow.test.tsx`: which layout at 320, 599 and 600, and just below and at a pane of 800
      with the drawer, the rail and the widest drawer; `ItemArea` (region name, focusable, 35 % of the height at most, mark outside the scrolled part); `WorkersSummary` numbers and
      absence; `view=` per layout, ignored in full; the phone drawer's entry replaced by a pick
- [X] T031 [US6] Implement *desk* `ItemArea.tsx`, `WorkersSummary.tsx`, the views and the phone and compact layouts in `Desk.tsx`, pass
      `maxWidth` to the drawer, delete *coord* `ChatQuestions.tsx`; T029 and T030 green
- [X] T032 [US6] Migrate the remaining specs to the desk's ids without dropping a check: `createCoordinator`, `seedChildren`, `openDecision`
      and `seedBoard` in `e2e/helpers.ts`, `coordinator-{approval,board,ci-loop,hold,workers}.spec.ts`, `issue-confirmation.spec.ts`,
      `rtl.spec.ts`, `pseudo.spec.ts` and `screenshots.spec.ts`; the whole Playwright suite green in Chromium

## Phase 9: Polish, real path and documentation

- [X] T033 Extend `client/e2e/screenshots.spec.ts` (desk at 320, 390, 600, 800, 1024 and 1440, light and dark, with axe and the no sideways
      scroll check; empty, failed and read only), `pseudo.spec.ts` and `rtl.spec.ts` with the desk; fix what they find (SC-005)
- [X] T034 Write row L26: *first* the row in `scripts/e2e/e2e-inventory.txt` and its checks in `scripts/tests/e2e-inventory.test.sh`, red; then
      `scripts/e2e/e2e-desk-browser.mjs` (steps of plan.md *Row L26*, no token in the log), the row in part a of
      `scripts/e2e/e2e-kind-local.sh`, the script in `scripts/ci/ci-e2e-map.txt`, pnpm install and `playwright-install.sh` on the `local-a`
      leg in `.github/workflows/ci.yml`
- [X] T035 [P] Update `docs/user-guide/coordinators.md` and `docs/user-guide/web-client.md` for US1 to US6 (the desk, "All sessions", the
      phone layout, "Workers" for "Children", "Needs you" at the side; FR-024)
- [X] T036 [P] Add the "Coordinator desk" section (persistent right column, item area, widths) to
      `docs/development/ui-design-rules.md` and correct the routes in `docs/development/client.md`
- [X] T037 Run the whole Playwright suite in Chromium, Firefox and WebKit, `tsc`, lint, the client's Jest suite and `mise run duplication`; do quickstart §B at
      its three sizes and put the screenshots in the PR; label the PR `run-e2e` so that L26 runs
      Closed on CI of PR #2990's head bc5bc5b7: Chromium, Firefox, WebKit, Jest, tsc, lint and row L26 green. Not done: `mise run duplication`
      (no `mise` in the cloud container) and a hand §B pass in Polish; the screenshots are the `client-e2e-chromium` artifact, not inline in the PR.

## Dependencies

- Phase 2 blocks every story: T002, T003 before T004; T005 before T006; T007 before T008; T009 before T010.
- US1 (T011 to T015) before the others: they fill its frame. US2 before US6 (the item area shows a `NeedsYou` card). US3
  needs only US1. US4 before US5 (Start is in both the menu and the centre) and before US6 (menu).
- T032 comes after US6; the coordinator specs stay red from T015 until it.
- T022 removes the sidebar's section only once the desk's list (T014) is in. T033 to T037 come last.

## Parallel Examples

- Phase 2: T002, T003, T005 and T007 are test files of their own.
- US1 to US6: within a story the e2e scenarios and the Jest tests are written side by side; the implementation tasks share `Desk.tsx` and the
  catalogs, so they run one after the other.
- Phase 9: T035 and T036.

## Implementation Strategy

One pull request. Commit after each phase with the unit tests green; the client is whole after each story, but only the end state ships.
A unit that runs out of context hands over at a phase boundary.

FR-023's end-to-end test is `client/e2e/desk.spec.ts` (T011, T016, T020 wide; T029 phone). The mock runs in the page, so a change
"made elsewhere" is pushed through its feed (`pushChange`); two pages of one browser share only the remembered ids.

## Milestones

Each milestone merges to `main` on its own, through one PR (speckit-autopilot).

### M1 — Coordinator desk 🎯 MVP

- **Tasks**: T001–T037
- **Deliverable**: the web client opens on the coordinator desk (chat, Needs you, Workers, Queue and the coordinator list on one screen, one
  column on a phone), and the former main screen is one press away at "All sessions".
- **Satisfies**: US1 to US6, all acceptance scenarios; FR-001 to FR-024; SC-001 to SC-005
- **Verify**: `pnpm --filter @micold/client web:export:mock && pnpm --filter @micold/client e2e desk.spec.ts`; quickstart §B; row L26 in the PR's
  `local-a` job
- **Depends on**: —
- **Tier**: full

M1 is above the split size (15 tasks, 800 lines) and is not split: a main screen that has moved in part is half-wired UI on `main` (rule 6),
and the user asked for fewer, larger pull requests (ledger D2).

## Phase 10: TDD remediation

From [tdd/verification.md](tdd/verification.md) (FAIL): the feature's TDD evidence is not complete until T038 to T040 are done. Paths under
`apps/client/`; prove each with `pnpm --filter @micold/client test <file>`, seeing it fail under the named change first.

- [X] T038 [US2] Finding 1: pick another coordinator while `worker=` is open, expect the address to hold `id` only, in `tests/features/coordination/desk/workerList.test.tsx:64`
- [X] T039 [US2] Finding 2: replace the `chat-questions` assertion with "no question card inside `coordinator-chat`" in `tests/features/coordination/desk/deskChat.test.tsx:46`
- [X] T040 [US2] Finding 3: expect `"App"` for a worker without a task in `tests/features/coordination/desk/derive.test.ts:97`
- [X] T041 [US3] Finding 4: run the real `openCoordinator` in `tests/features/coordination/questionNotifier.test.tsx:16` and expect the desk address. Done in `e2e/desk.spec.ts` instead: Jest cannot run the `import()` inside `openCoordinator`
- [X] T042 [US3] Finding 5: a session notification of another coordinator's session opens its desk, in `tests/features/coordination/desk/deskNotifiers.test.tsx`
- [X] T043 [US4] Findings 6 and 9 (W1, W2): restore the Workers tab's finished fold and repository count and the state-area transcript cases, in `tests/features/coordination/desk/`
- [X] T044 Finding 7: assert the refusal's text in `desk/deskHeader.test.tsx:73` and `desk/deskChat.test.tsx:78`
- [X] T045 [US1] Finding 8: check Needs you, Workers and Queue switch with the coordinator in `tests/features/coordination/desk/desk.test.tsx:64`
