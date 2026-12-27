# Feature Specification: Coordinator Desk

**Feature Branch**: `claude/project-thread-y3jcu8`

**Created**: 2026-12-25

**Status**: Closed 2026-12-25 — shipped in PR #2990

**Input**: User description: "Coordinator desk: the app opens on a coordinator-first main screen (issue #2989)." Coordinators are the main way to give Micold work, but on the web main screen they sit below the waiting-sessions list. The user approved design "A: coordinator desk" on 2026-12-25. The mocks are in [design/Main.dc.html](design/Main.dc.html) (wide) and [design/Phone.dc.html](design/Phone.dc.html) (phone).

## Background: what exists today

- The web main screen is the Overview: waiting and working sessions first, beside a sidebar with the
  projects and worktrees tree. A "Coordinators" section in that sidebar lists coordinators.
- A coordinator has its own page (specs/2778-coordinator-web and later features) with a header, a
  chat, a board, its workers ("Children") and a "Needs you" inbox as four tabs.
- The queue (waiting tasks, with reorder and cancel) is shown on the board.

This feature rearranges what those already show. It changes nothing in what coordinators or workers do.

## Clarifications

### Session 2026-12-25

- Q: How does a phone reach Board, Queue and the coordinator actions? → A: The phone header gets the same overflow menu as the wide header, holding "Needs you", "Board", "Workers", "Queue" and the coordinator actions; each view has a way back. _(agent-resolved: design/Phone.dc.html has no tab row, so the menu keeps that column as drawn)_
- Q: Which coordinator states does the issue's "stopped" cover? → A: "not started" and "failed", the two that today offer a start action; there is no separate stopped state. _(agent-resolved: apps/client/src/features/coordination/coordinatorCauseKey.ts#composerState)_
- Q: With two windows, which coordinator does a reload show? → A: The window's own: the desk's address names the selected coordinator. Only the main address uses the one last shown in the browser. _(agent-resolved: issue #2989 "a reload keeps the choice"; apps/client/app/(app)/coordinator.tsx)_
- Q: In what order do waiting items appear, and what do the counts include? → A: Questions the user can answer, then overdue review items, each oldest first; these are counted. Questions whose asker has stopped follow and are not counted. _(agent-resolved: apps/client/src/features/coordination/child.ts#needsYouCounts)_
- Q: Which tasks are in "Queue"? → A: The coordinator's tasks still in To do, including on hold and blocked ones; run-first tasks come first. _(agent-resolved: specs/2956-hold-and-run-first/spec.md; apps/client/src/features/coordination/board.ts)_

## Terms

- **Desk**: the new main screen, built around one selected coordinator.
- **Selected coordinator**: the one whose header, chat, tabs, questions, workers and queue the desk shows.
- **All sessions**: the screen with today's Overview and projects and worktrees tree.
- **Waiting question**: a coordinator's pending question that only the user will answer now, as today's
  "Needs you" badge counts it.
- **Waiting item**: a waiting question, or a task overdue in review. The needs-you badge and the "Needs you"
  count are the number of waiting items.
- **Stopped coordinator** (the issue's wording): one whose state is "not started" or "failed". The screen uses
  today's state words.

## User Scenarios & Testing *(mandatory)*

### User Story 1 - Open the app on my coordinator (Priority: P1)

The user opens the app and lands on the coordinator used last: its name, state and projects, its chat
with a composer, and the list of all coordinators beside it.

**Why this priority**: it is the reason for the feature. With only this story, coordinators are the
main way in.

**Independent Test**: with two coordinators, open the app, pick the second, reload; the second is still
selected and its chat takes a goal.

**Acceptance Scenarios**:

1. **Given** the user last used coordinator `B`, **When** they open the app's main address, **Then** the
   desk shows `B` selected, with its name, state, projects, chat and composer.
2. **Given** the desk shows `A`, **When** the user picks `B` in the coordinator list, **Then** header,
   chat, tabs, "Needs you", "Workers" and "Queue" all show `B` and nothing of `A`.
3. **Given** `B` is selected, **When** the user reloads, **Then** `B` is still selected, also when another
   window has picked a different coordinator since.
4. **Given** the remembered coordinator was removed, or an address names one that does not exist, **When**
   it is opened, **Then** the desk selects the first coordinator in the list.
5. **Given** a list of coordinators, **Then** each row shows name, a state dot with the state in words,
   the number of its workers that are not finished, and a needs-you badge when it has waiting questions.
6. **Given** the user may change things, **When** they press "New coordinator" and create one, **Then**
   the new coordinator appears in the list and becomes selected.

---

### User Story 2 - Answer what needs me and watch the work (Priority: P1)

Beside the chat, the user sees the selected coordinator's waiting questions as cards they can answer in
one press, then its workers, then its queue.

**Why this priority**: questions block the work; seeing them without leaving the chat is what makes the
desk a desk.

**Independent Test**: with a coordinator that has a waiting question with options, answer it from the
desk; the card leaves and the badge count drops.

**Acceptance Scenarios**:

1. **Given** a waiting question with options, **When** the user presses an option, **Then** the answer is
   sent, the card leaves "Needs you" and both the row badge and the section count drop by one.
2. **Given** a waiting question, **When** the user picks "Answer in your own words", types and sends,
   **Then** that text is the answer. The action is offered wherever today's card takes text.
3. **Given** another window answered first, **When** the user presses an option, **Then** they are told it
   was already answered and by whom, and no second answer is stored.
4. **Given** a coordinator with workers, **Then** "Workers" lists each with title, state in words and, for
   each of its pull requests, a chip with number and CI state; workers needing the user come first. The title
   is that of the worker's task; a worker without a task shows its project's name.
5. **Given** a worker in the list, **When** the user opens it, **Then** its session is shown with a way
   back to the desk, on the same coordinator.
6. **Given** tasks not yet started, **Then** "Queue" lists their titles in the order they are to be taken,
   marking those that run first, are on hold or are blocked; an empty queue says so.
7. **Given** a user who may not change things, **Then** questions and workers are readable and no answer,
   start, edit, remove or create control is offered; the desk says it is read only.

---

### User Story 3 - Reach every session through "All sessions" (Priority: P1)

An entry at the bottom of the coordinator list leads to everything the old main screen showed.

**Why this priority**: sessions that no coordinator started must stay reachable; without this the desk
removes function.

**Independent Test**: from the desk, open "All sessions", open a session from the tree and one from the
Overview, and return to the desk.

**Acceptance Scenarios**:

1. **Given** the desk, **Then** the "All sessions" entry shows the total number of sessions and how many
   wait for the user, matching what the Overview's waiting group shows.
2. **Given** the desk, **When** the user opens "All sessions", **Then** today's Overview and projects and
   worktrees tree are shown, with New session, Add project, Changes, Runs and Settings working as before.
3. **Given** "All sessions", **Then** every session the old main screen could open can be opened.
4. **Given** "All sessions" or a session, **When** the user goes back to the desk, **Then** the same
   coordinator is selected.
5. **Given** a saved address of a session, a worktree's Changes or Runs, or a coordinator page, **When**
   it is opened, **Then** it shows that item (a coordinator address selects that coordinator on the desk).

---

### User Story 4 - Act on the selected coordinator: tabs and menu (Priority: P2)

The header has the tabs Chat, Board and Workers, and an overflow menu with Start, Edit projects and Remove.

**Why this priority**: these exist today on the coordinator page; the desk must not lose them.

**Independent Test**: open each tab, then edit the projects and remove a coordinator from the menu.

**Acceptance Scenarios**:

1. **Given** the desk, **When** the user picks Board or Workers, **Then** the centre shows that
   coordinator's board or full worker list, with every action those have today, including reorder and
   cancel of queued tasks on the board.
2. **Given** a user who may change things, **When** they open the overflow menu, **Then** it offers Edit
   projects, Remove, and Start or Start again when the coordinator's state allows it, each behaving as
   today (including Remove's confirmation and its warning about unsaved work).
3. **Given** a selected coordinator is removed, here or in another window, **Then** the desk selects
   another one, or shows the empty state when none is left.

---

### User Story 5 - Clear states when there is nothing to talk to (Priority: P2)

With no coordinator, or a stopped one, the desk says what the situation is and offers the next step.

**Why this priority**: it is the first screen a new user sees.

**Independent Test**: open the app with no coordinators and create one; then open a coordinator that is
failed (for example after its session ended) or not started, and start it from the centre.

**Acceptance Scenarios**:

1. **Given** no coordinators, **When** the app opens, **Then** the desk says so, offers "New coordinator"
   (to a user who may change things) and keeps "All sessions" reachable.
2. **Given** a coordinator that is not started or failed, **Then** the centre says its state and the cause
   when there is one, the composer is not offered, and Start (not started) or Start again (failed) is offered
   in place, not only in the menu, to a user who may change things.
3. **Given** a coordinator that is starting or recovering, **Then** the centre says so and the chat appears
   without a reload once it runs.
4. **Given** a coordinator that is being removed or in an unknown state, **Then** the centre says so with the
   cause when there is one, and offers neither composer nor start action.

---

### User Story 6 - The desk on a phone (Priority: P2)

On a narrow screen the desk is one column: a header with a menu, the needs-you badge and an overflow menu,
then the first waiting item, a workers summary row, the chat and the composer.

**Why this priority**: answering a question from a phone is a common case.

**Independent Test**: at phone width, open the app, answer the shown question, open the workers from the
summary row, switch coordinator through the menu and open "All sessions".

**Acceptance Scenarios**:

1. **Given** phone width, **Then** the header shows the menu button, the selected coordinator's name and
   state, the needs-you badge and the overflow button; the menu lists the coordinators, "New coordinator" and
   "All sessions".
2. **Given** two waiting items, **Then** only the first is shown, marked "1 of 2"; answering it shows the
   next, and no card is shown when none waits. Pressing the mark or the badge opens the whole "Needs you"
   list, with a way back, so every item is reachable without answering the ones before it.
3. **Given** workers, **Then** one row gives their number and how many are ready, waiting and working, and
   opens the worker list with a way back; with no workers the row is not shown.
4. **Given** phone width, **When** the user opens the overflow menu, **Then** it offers "Needs you",
   "Board", "Workers" and "Queue", each opening that view with a way back to the chat, and Edit projects,
   Remove and Start or Start again as on a wide screen.

---

### Edge Cases

- **Empty**: no coordinators; a coordinator with no workers, no questions, no queue or an empty chat (each
  section says so on a wide screen; "All sessions" with zero sessions shows zero and no waiting line); an
  answer of only whitespace is not sent.
- **Failure**: a refused answer, start, edit or removal shows its reason where it was asked; a lost
  connection shows the existing connection banner and keeps the last data with no false "empty" states;
  before the first data arrives the desk shows loading, not "no coordinators".
- **Concurrency (Principle II)**: two windows with different selected coordinators each keep their own,
  also across a reload; a later visit to the main address opens the one shown last in that browser; a question
  answered or a coordinator removed elsewhere updates the desk without a reload; a question arriving for an unselected coordinator
  raises that row's badge and does not change the selection; a half-typed message or answer for one
  coordinator is never sent to another after switching.
- **Items that wait without an answer on the card**: an overdue review item appears in "Needs you" and
  counts in the badge as today, and is decided on the Board; a question whose asker has stopped appears after
  the counted items with its Dismiss action and is not counted (on a phone with no counted item it is reached
  through "Needs you" in the overflow menu); answered questions are no longer shown as cards.
- **Long content**: many coordinators or a long list scroll on their own while "All sessions" and the
  composer stay in view; long names and titles are cut with the full text available.
- **Browser differences (Principle VI)**: the same behaviour in Chromium, Firefox and WebKit, by keyboard
  and with a screen reader (state is named in words, never by colour alone); right-to-left layout mirrors;
  with browser storage unavailable the desk still opens, on the first coordinator.
- **Widths between phone and wide**: nothing on the desk becomes unreachable or scrolls sideways at any
  width from 320 px up.

## Requirements *(mandatory)*

### Functional Requirements

**Main screen and selection**

- **FR-001**: The app's main address MUST open the desk.
- **FR-002**: The desk's address MUST name the selected coordinator, so that a reload keeps that window's
  choice. The main address MUST select the coordinator last shown in this browser (whether picked, created or
  opened by its address), and the first one in the list when there is no usable memory of one.
- **FR-003**: Picking a coordinator MUST change the header, chat, tabs' content, "Needs you", "Workers" and
  "Queue" together.
- **FR-004**: The coordinator list MUST show, per coordinator: name, state dot and state word, number of
  unfinished workers, and a needs-you badge when the count is above zero; the selected row is marked.
- **FR-005**: The list MUST offer "New coordinator" to users who may change things; a created coordinator
  becomes selected.

**Centre**

- **FR-006**: The header MUST show the selected coordinator's name, state and project names, the tabs Chat,
  Board and Workers, and an overflow menu with Start or Start again (when allowed by the state), Edit
  projects and Remove.
- **FR-007**: The Chat tab MUST show that coordinator's conversation, centred, with a composer, and MUST be
  the tab shown when nothing else was chosen for that coordinator.
- **FR-008**: On a wide screen each coordinator MUST reopen on the tab last used for it.

**Right side**

- **FR-009**: "Needs you" MUST list, for the selected coordinator, its waiting questions oldest first, then
  its overdue review items oldest first, with the number of both as its count, then questions whose asker has
  stopped. Question cards show who asked, when, the question, its option buttons and "Answer in your own
  words" where text answers are accepted. A question MUST NOT also be shown a second time above the chat.
- **FR-010**: "Workers" MUST list title, state in words and a chip per pull request (number and CI state),
  those needing the user first, finished ones collapsed; each opens its session with a way back.
- **FR-011**: "Queue" MUST list the coordinator's tasks that are still in To do, numbered in the order they
  are to be taken: run-first tasks in their run-first order, then the rest in queue order. On-hold, blocked
  and run-first tasks are marked as such. A task that has started is not listed, also when it is blocked.

**All sessions**

- **FR-012**: The coordinator list MUST end with an "All sessions" entry showing the number of sessions and
  the number waiting for the user.
- **FR-013**: "All sessions" MUST show the previous Overview and projects and worktrees tree with all their
  actions, have its own address, and offer a way back to the desk.
- **FR-014**: Existing addresses of sessions, Changes, Runs and coordinator pages MUST keep leading to the
  same content, existing keyboard shortcuts and the "Go to" switcher MUST keep working on the desk, and browser
  notifications for new questions MUST keep arriving on the desk and "All sessions", opening the desk on
  that coordinator.

**States**

- **FR-015**: With no coordinator the desk MUST show an empty state with the next step; with a coordinator
  that cannot take messages it MUST show the state and, when there is one, the cause; for a stopped
  coordinator (not started or failed) it MUST also offer Start or Start again in place to a user who may
  change things.
- **FR-016**: The desk's own texts and the coordinator's state and cause texts MUST NOT name a daemon, pod
  or node. The status bar, the worker texts in the Workers and Board views, the reasons shown for a refused
  action and "All sessions" keep today's wording.
- **FR-017**: A user who may not change things MUST get a read-only desk, stated as such.

**Phone**

- **FR-018**: Below the phone breakpoint the desk MUST be one column in this order: header (menu, name,
  state, needs-you badge, overflow), first item of "Needs you" in the order of FR-009 among the counted ones,
  with its position, workers summary row, chat, composer; the menu holds the coordinator list, "New
  coordinator" and "All sessions".
- **FR-019**: Every action the wide desk offers MUST be reachable on a phone: the overflow menu opens the
  whole "Needs you" list, "Board", "Workers" and "Queue", each with a way back, and holds Edit projects,
  Remove and Start or Start again.

**Cross-cutting**

- **FR-020**: Every user-visible string MUST be translatable, with English and Polish texts.
- **FR-021**: The desk MUST use only the product's theme values (colour, size, spacing, shape) and be
  correct in the dark and light themes.
- **FR-022**: Changes made elsewhere (questions, workers, queue, states) MUST appear without a reload.
- **FR-023**: An end-to-end test MUST cover: opening on the desk, switching coordinator and reloading,
  answering a question, and reaching a session through "All sessions", on wide and phone widths.
- **FR-024**: The user guide (coordinators and web client pages) MUST describe the desk, "All sessions", the
  phone layout and the changed names in the same change.

### Key Entities

- **Coordinator**: name, state (and cause), selected projects, chat, workers, queue, waiting items.
- **Waiting item**: a question (asker, time, text, options) or an overdue review item.
- **Worker**: title, state, pull requests, session.
- **Queued task**: title, position, run first, on hold, blocked.
- **Last-used coordinator**: remembered per browser.

## Success Criteria *(mandatory)*

### Measurable Outcomes

- **SC-001**: After opening the app, a returning user can type a message to their last coordinator with no
  further presses.
- **SC-002**: A waiting question of the selected coordinator is visible without scrolling or switching tabs
  at 1440x900 and 390x844, and one with options is answered in one press.
- **SC-003**: Any coordinator's chat, questions and workers are reachable in one press on a wide screen and
  in at most three on a phone (menu, coordinator, then the list wanted).
- **SC-004**: 100% of sessions openable from the previous main screen are openable from "All sessions",
  in two presses from the desk plus those needed before.
- **SC-005**: The desk passes the product's automated accessibility, translation-completeness,
  right-to-left and dark/light screenshot checks with no findings.

## Assumptions

- "Used last" is remembered per browser, not synced between devices.
- No coordinator or worker behaviour, stored data or server request changes; everything shown is already
  available to the web client (a worker's title comes from its task).
- The top bar (brand, "Go to", Settings, account) and the existing status information stay.
- Reorder and cancel of queued tasks stay on the Board; the right-side "Queue" is a read list.
- The separate coordinator page is replaced by the desk; its address stays valid (FR-014).
- "Children" is called "Workers" on screen, and the former "Needs you" tab is replaced by the right side. The
  questions today shown above the chat move there too.
- How the right side is arranged between phone and wide widths is a layout decision for planning, within
  the edge case above.

## Out of scope

- Changes to what coordinators or workers do.
- The card view of all coordinators at once (option B).
- The removed desktop app.
