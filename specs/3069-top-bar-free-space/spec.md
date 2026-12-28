# Feature Specification: Use the Free Space

**Feature Branch**: `claude/project-thread-kqxbdw`

**Created**: 2026-12-27

**Status**: Draft

**Input**: User description: "do another round of UI redesign to use as much of free space as possible, remove go to action" (issue #3069), with three follow-ups: the status "don't have to list all daemons. it would be better if that would appear only after click"; the stacked headers take "a lot of space it would be better to move as much as possible to top bar" "and change it based on context"; "suggest also other improvements".

## Background: what exists today

On a wide window the web client spends about a third of its height on stacked headers before a conversation starts: the top app bar, the coordinator's name and state, its projects, its model lines, the Chat / Board / Workers row, the session's path, and the session's title with state, raw-events switch and usage figures. The status under the coordinator list repeats every online daemon with its own plan reading. The chat, the board and the session list leave large parts of the window empty.

This feature follows the coordinator desk (#2989) and the bottom of the main screen (#3030).

## Parts and approval

| Part | Stories | Milestone | Standing |
|------|---------|-----------|----------|
| 1 | 1, 2, 3 | M1 | Asked for by the user |
| 2 | 4 to 9 | M2 | Approved by the user on 2026-12-27 ("Build all of it") |

Nothing in Part 1 depends on Part 2.

The visual reference for both parts is described in [design/approved.md](design/approved.md). Where it and this specification differ, this specification wins.

## Clarifications

### Session 2026-12-27

- Q: On a worker's session in the desk, whose name, state, details and menu does the bar show? → A: The way back to the coordinator and the worker's title; the state and details are the worker's; the menu holds the worker's session actions and the coordinator's, as the two headers do today. _(agent-resolved: apps/client/src/features/coordination/desk/Desk.tsx#Coordinator)_
- Q: With two terminals side by side, which one does the bar describe? → A: The open session, which follows the focused pane. _(agent-resolved: apps/client/src/features/sessions/TerminalPanes.tsx#onOpenSession)_
- Q: Is the raw-events choice kept? → A: As today: per shown conversation, off again after leaving it. _(agent-resolved: apps/client/src/features/sessions/transcript/TranscriptView.tsx#showRaw)_

## Terms

- **Top bar**: the one bar at the top of the window, present on every signed-in screen except Settings.
- **Desk**: the main screen, built around one coordinator.
- **All sessions**: the screen that lists every session, with the screens of one session opened from it.
- **Details**: the panel a press on the top bar's details control opens, holding what the removed header rows showed.
- **Wide / phone**: a window of at least 600 px / narrower than 600 px.

## User Scenarios & Testing *(mandatory)*

### User Story 1 - One top bar that follows the screen (Priority: P1) - Part 1

I open a coordinator, a session or All sessions and the top bar says where I am and holds what that screen needs. The content starts right under it; no second or third header row pushes it down.

**Why this priority**: It is the largest share of the wasted space and the user's direct request.

**Independent Test**: At 1920x1000 open a running coordinator and measure where the first message starts; then visit a session and All sessions and use every control of the former header rows from the bar.

**Acceptance Scenarios**:

1. **Given** a running coordinator at 1920x1000, **When** its chat shows, **Then** the bar holds its name, its state in words and Chat, Board and Workers, no header row lies between the bar and the conversation, and the first message starts within 80 px of the top of the window.
2. **Given** the desk, **When** I press Board or Workers in the bar, **Then** the content changes and the chosen view is marked in the bar.
3. **Given** a session, **When** it shows, **Then** the bar holds a way back, the path (project, worktree, session title) and the session's state.
4. **Given** All sessions, **When** it shows, **Then** the bar holds the title and the filters All, Needs you, Errors, Working and Idle, each with its count; **When** I press one, **Then** only the sessions in that state are listed, on their worktree cards.
5. **Given** a coordinator or a session, **When** I press the details control, **Then** I see its projects, the models and effort, the token counts, the cost, the tool calls and subagents, and the raw-events switch.
6. **Given** a coordinator or a session, **When** I open the bar's menu, **Then** it holds every action the removed headers offered for what is shown (for the desk: the coordinator's actions and its session's rename, restart and end, as far as each is offered today).
7. **Given** a phone, **When** any of these screens shows, **Then** the bar holds the menu button, the home mark, what the screen is (see FR-012) and the bar's menu, on one line, and a coordinator or a session also has the details control there.
8. **Given** Polish at 600 px, **When** any of these screens shows, **Then** the bar is one line and nothing overlaps.
9. **Given** a running coordinator or a structured session, **When** its conversation is shown, **Then** the bar's state is the run's state (Running, Idle, Needs your answer, Ended, Disconnected); **Given** a coordinator that is not running, or a terminal session, **Then** it is the coordinator's or the session's own state.

---

### User Story 2 - Status in one line, the rest on press (Priority: P1) - Part 1

Under the coordinator list I see one line that says whether I am connected, how many daemons are online and how much of the plan is used. A press shows the rest.

**Why this priority**: The user asked for it directly; the list of daemons grows with every daemon and takes the coordinator list's room.

**Independent Test**: With eight online daemons reporting the same plan, check the closed status is one line and the opened one shows the plan once.

**Acceptance Scenarios**:

1. **Given** eight of 27 daemons online with the same plan reading, **When** the list shows, **Then** the status is one line: connection, "8 of 27", the plan percentage.
2. **Given** that line, **When** I press it or activate it by keyboard, **Then** a panel opens with the connection, the daemons online, and the plan usage as one entry that says it covers 8 daemons, with every window and its reset time.
3. **Given** daemons with two different readings, **When** I open the status, **Then** there are two entries, each saying how many daemons and which it covers, and, neither at a warning level, the closed line shows the higher percentage.
4. **Given** a plan window at or over its warning level, **When** the status is closed, **Then** the line says so in words and in the error colour, naming that reading's percentage.
5. **Given** the connection is lost, **When** the status is closed, **Then** the line says so with its mark, and shows no counts or percentages.
6. **Given** the open panel, **When** I press Escape or outside it, **Then** it closes and focus returns to the line.
7. **Given** the collapsed list, or a phone's menu, **When** I press the status there, **Then** the same panel content opens.

---

### User Story 3 - No Go to (Priority: P1) - Part 1

The Go to button, its dialog and its shortcut are gone.

**Why this priority**: Asked for directly, and it frees room in the bar.

**Independent Test**: Search the interface, the shortcut sheet and the user guide for Go to; press Ctrl+K and see the browser act.

**Acceptance Scenarios**:

1. **Given** any signed-in screen, **When** I look at the top bar, **Then** there is no Go to control.
2. **Given** any signed-in screen, **When** I press Ctrl+K (Cmd+K on macOS), **Then** the app neither opens anything nor stops the browser's own action.
3. **Given** a terminal session with the focus in the terminal, **When** I press Ctrl+K, **Then** the terminal receives it.
4. **Given** the shortcut list, the user guide and the developer docs, **When** I read them, **Then** none offers Go to or its shortcut.

---

### User Story 4 - Wide content uses the pane (Priority: P3) - Part 2

Tables, code blocks and tool cards in a conversation take the pane's width; prose keeps a readable line.

**Why this priority**: It helps reading but hides nothing today.

**Independent Test**: Open a conversation with a long paragraph, a wide table and a tool card on a 1920 px window and compare their widths.

**Acceptance Scenarios**:

1. **Given** a wide window, **When** a conversation holds a table, a code block and a tool card, **Then** each is as wide as the pane's content area.
2. **Given** the same conversation, **Then** paragraphs and lists of prose are no wider than 720 px and start at the same left edge as the wide blocks.
3. **Given** a table or code line wider than the pane, **Then** it scrolls inside its own block and the page does not.

---

### User Story 5 - Hide the side column (Priority: P3) - Part 2

I can hide the desk's right column. On the board and the Workers view, which are as wide as the pane, it starts hidden.

**Why this priority**: It frees 340 px for the content.

**Independent Test**: Hide the column, see the centre widen, reload, and open a waiting question from the bar.

**Acceptance Scenarios**:

1. **Given** a desk wide enough for the column, **When** I press the column control in the bar, **Then** the column hides or shows, and the choice is kept after a reload.
2. **Given** the board or the Workers view, **When** I open it for the first time, **Then** the column is hidden, and the control shows it there. The two share one remembered choice, apart from the chat's.
3. **Given** the column is hidden and something needs me, **Then** the bar shows "Needs you" with the count, and one press shows the waiting items with their answers.
4. **Given** the column is hidden, **Then** workers and the queue are still reachable from the bar (the Workers view, and the bar's menu).

---

### User Story 6 - A board that fills the width (Priority: P3) - Part 2

Board columns share the available width; a card's actions sit in one menu.

**Why this priority**: Cards become short and more fit on screen.

**Independent Test**: Open the board at 1920 px and count the empty width; use each card action from its menu.

**Acceptance Scenarios**:

1. **Given** a wide window, **When** the board shows, **Then** its columns fill the width in equal shares, and below a smallest readable column width the board scrolls sideways as today.
2. **Given** a card, **When** I open its menu, **Then** every action the card offered is there, with unavailable ones disabled as today.
3. **Given** a card with a refusal, a block or an error, **Then** that still shows on the card without opening the menu.

---

### User Story 7 - All sessions without dead space (Priority: P3) - Part 2

Session cards are as tall as their content and stack without gaps in their columns; the bottom status bar is gone and the status is in the sidebar.

**Why this priority**: More sessions fit on one screen.

**Independent Test**: With cards of one to five sessions, check no card is stretched or leaves a row gap, and that nothing lies below the list.

**Acceptance Scenarios**:

1. **Given** cards of different sizes, **When** they show, **Then** each is as tall as its content and the next card in the column follows after the normal gap.
2. **Given** All sessions or a session opened from it, **Then** there is no bar at the foot of the window, and the status of User Story 2 is at the foot of the sidebar.
3. **Given** sessions waiting for me, **Then** they are still counted and openable from the sidebar and from the Needs you filter.

---

### User Story 8 - A short waiting list in the sidebar (Priority: P3) - Part 2

The sidebar's list of waiting sessions shows the first three and a way to show the rest.

**Why this priority**: With 32 waiting sessions the tree is pushed out of sight today.

**Independent Test**: With 32 waiting sessions, check three rows and "Show 29 more", then press it.

**Acceptance Scenarios**:

1. **Given** more than three sessions waiting, **When** the sidebar shows, **Then** three are listed, with the total and a control that says how many more there are.
2. **Given** that control, **When** I press it, **Then** all are listed and the same control shortens the list again.
3. **Given** three or fewer, **Then** all are listed and there is no control.

---

### User Story 9 - Workers as a table (Priority: P3) - Part 2

The Workers view is a table over the full width that names each worker's task.

**Why this priority**: Rows become comparable and each is identified by its work.

**Independent Test**: Open Workers with several workers of one project and tell them apart by task.

**Acceptance Scenarios**:

1. **Given** workers with tasks, **When** the Workers view shows on a wide window, **Then** a table fills the width with a row per worker: task, state, project, model and effort, last activity, pull requests.
2. **Given** a worker without a task, **Then** its row is named by its project.
3. **Given** a row, **Then** opening the worker, answering its question and everything else the old row offered still work. With the column hidden, "Go to its question" opens the Needs you view.
4. **Given** a phone, **Then** each worker shows as a stacked row that names its task.

### Edge Cases

- **Nothing to show**: no coordinator, coordinators not yet loaded, or no session: the bar shows the home mark and the global actions only, or the screen's title; the empty and loading states stay in the content.
- **Empty filter**: a filter that lists nothing (FR-004) is still selectable and shows a line saying there is nothing in it; a filter with a count of 0 that lists an offline daemon's session or a coordinator's question is not empty. When the last session of the selected group changes state, the list empties to that line and the filter stays.
- **Very long names**: coordinator, path and task names are cut with an ellipsis; the full text is available on hover and to screen readers. State words, views and filters are not cut.
- **Narrow but wide layout** (600 px to about 900 px), and Polish: the bar gives up room in the order of FR-011 and stays one line.
- **Little height**: with no header rows the composer and a notice still fit; nothing that was reachable in a low window becomes unreachable.
- **Failure**: a failed Start, restart, or a session's start failure shows as a banner above the content, not in the bar. A session whose daemon is offline or unreachable keeps its path and menu in the bar, marked as unreachable.
- **Viewer role**: the bar says the screen is read only and offers no action a viewer may not use.
- **No reading**: daemons that report no plan usage count as online and appear in no plan entry; with no reading at all the line shows no percentage.
- **Several sessions at once** (constitution II): with two terminal sessions side by side the bar describes the focused one and changes with focus. Switching coordinator or session closes an open details or status panel, or updates it to the newly shown one; it never shows another's figures or raw entries.
- **Changes elsewhere**: state, counts and figures in the bar and in open panels update without a reload.
- **Several windows**: each window keeps its own selected view and filter.
- **Keyboard and browsers** (constitution VI): bar controls, filters and both panels work by pointer, touch and keyboard in the supported browsers, mirror in right-to-left, and rely on no browser-specific shortcut.

## Requirements *(mandatory)*

### Functional Requirements

**Part 1: the top bar**

- **FR-001**: The desk, All sessions and the screens opened from it MUST have exactly one top bar, and the desk, a session and All sessions MUST have no header row of their own between it and their content. Settings has no top bar today and gains none.
- **FR-002**: On the desk the bar MUST show the coordinator's name, its state in words (FR-023), and the views Chat, Board and Workers with the shown one marked and the number of workers on Workers.
- **FR-003**: On a session the bar MUST show a way back, the path (project, worktree, session title) and the session's state in words (FR-023). The parts of the path that open something today MUST still open it.
- **FR-004**: On All sessions the bar MUST show the title and the filters All, Needs you, Errors, Working and Idle, each with its count. A filter MUST list only its group; All lists every group as today. A group's count MUST be today's: its sessions, without those of offline daemons; All's count is the sum of the four. A filter lists every session of its group, also an offline daemon's, which stays marked as today; the note that says how many sessions are offline stays. Coordinators' waiting questions are listed under All and Needs you and are not counted in either. A filter is empty when it lists neither a session nor a question. The chosen filter MUST still be chosen on coming back from a session.
- **FR-005**: Where the desk or the path shows something one level down (a worker's session, or a view such as Needs you or Queue in the chat's place), the bar MUST hold the way back and name what is shown.
- **FR-006**: A details control in the bar MUST open a panel with what the removed rows showed for the shown coordinator or session: projects, the models and effort of the coordinator and of its new workers (or the session's), token counts, cost, tool calls, subagents, names of environment variables received, and the raw-events switch. Where there is room the bar MUST also show cost and tool calls without a press. Token counts, cost, tool calls, subagents and the raw-events switch belong to a shown conversation: on a view without one (Board, Workers) and on a terminal session the panel holds the rest.
- **FR-007**: Every action and figure the removed rows held MUST be reachable by pointer and keyboard in at most one press from the bar: at most one press opens the details or the bar's menu, where it is shown and can be used directly.
- **FR-008**: The bar's menu MUST merge the actions of the removed headers for what is shown: the coordinator's (Start or Start again, Edit projects, Remove, the views the layout has no place for), the session's (rename, restart, end), and a terminal session's paste and side-by-side.
- **FR-009**: Where the desk has no right column and something needs the user, the bar MUST show the count and open the waiting items with one press, as today's badge does.
- **FR-010**: Messages that need the user's attention (read-only access, start and restart failures, binding notices, lost connection) MUST stay visible without a press: a short mark in the bar or a banner above the content.
- **FR-011**: When the bar lacks room it MUST give up, in this order: the product's name beside its mark; cost and tool calls (in the details); Settings and account (into the bar's menu); the leading parts of the path; cut the name; then the words beside the needs-you count; last, the views or filters become one control that names the chosen one and opens all of them (All sessions' is the filter control of FR-012). It MUST stay one line, without overlap, from 600 px up, in English and Polish, and keep the state in words and the views or filters. The needs-you count and the details control are never dropped.
- **FR-012**: On a phone the bar MUST show the menu button (with today's mark) and the home mark, then: on the desk the coordinator's name and state mark, the needs-you count, the details control and the menu; on a session the way back, the title, the state mark, the details control and the menu; on All sessions the title, one filter control naming the chosen filter and its count, which opens all five, and the menu. The state word MUST be in the accessible name. The views, Settings and account MUST be in the menu.
- **FR-013**: Screens outside this feature (Settings, Runs, a Changes view filling the pane) MUST keep their own content and headers. Where they have the top bar (Runs, Changes) it shows what it shows today, without Go to; Settings only loses the Go to dialog and shortcut.

**Part 1: the status**

- **FR-014**: The status under the coordinator list MUST be one line: connection in words with a mark, daemons online of all, and one plan percentage: the highest among the windows at or over their warning level, else the highest of all windows of the online daemons.
- **FR-015**: A press on the line, by pointer, touch or keyboard, MUST open a panel with the connection, the daemons online of all, and the plan usage. Daemons whose readings show the same windows, percentages, reset times and warning state MUST share one entry that says how many daemons it covers and, on hover and to screen readers, which.
- **FR-016**: A window at or over the warning level and a lost connection MUST show on the closed line in words as well as colour. While not connected, only that is shown.
- **FR-017**: The collapsed list's status mark and the phone's menu MUST open the same content.

**Part 1: Go to**

- **FR-018**: The Go to control, its dialog, the Ctrl+K / Cmd+K shortcut, its line in the shortcut list and its mentions in the user guide and developer docs MUST be removed, with their texts in every language.

**Across Part 1**

- **FR-023**: The bar MUST show one state. For a structured session, and for a coordinator that is running, it is the run's state of the shown conversation (Running, Idle, Needs your answer, Ended, Disconnected). For a coordinator that is not running it is the coordinator's state; for a terminal session, or with no conversation shown, the session's or coordinator's own state.

- **FR-019**: Every new or changed text MUST exist in English and Polish.
- **FR-020**: The changes MUST use only the product's theme values and be correct in the dark and light themes.
- **FR-021**: Each change MUST have a browser test that fails without it, wide and at phone width where the change shows there.
- **FR-022**: The UI design rules MUST be changed in the same change where they describe what changes: the toolbar rule, the Coordinator desk section (header, views, status, plan lines' scrolling) and the principle on slim chrome. The user guide and developer docs MUST describe the new bar and status.

**Part 2**

- **FR-201**: Tables, code blocks and tool cards in a conversation MUST use the pane's content width; prose MUST stay at most 720 px wide; a block wider than the pane scrolls on its own.
- **FR-202**: The user MUST be able to hide and show the desk's right column from the bar, with the choice remembered in the browser; on the board and the Workers view it MUST be hidden until shown there, with one choice for both.
- **FR-203**: With the column hidden, waiting items, workers and the queue MUST stay reachable from the bar.
- **FR-204**: Board columns MUST share the available width, down to a smallest readable width below which the board scrolls sideways.
- **FR-205**: A board card's actions MUST be in one menu; its states, refusals and errors MUST stay on the card.
- **FR-206**: All sessions' cards MUST be as tall as their content, with no row-aligned gaps, keeping today's group order.
- **FR-207**: All sessions MUST have no bar at the foot of the window; its sidebar MUST show the status of FR-014 to FR-017. What the removed bar offered MUST stay reachable: waiting sessions and waiting questions.
- **FR-208**: The sidebar's waiting list MUST show at most three sessions until asked for the rest.
- **FR-209**: The Workers view MUST be a full-width table on wide windows, one row per worker with task (or project when it has none), state, project, model and effort, last activity and pull requests, keeping every action of today's rows.
- **FR-210**: The design rules on transcript cards (column width), the desk's right column and cards MUST be changed with Part 2, and each Part 2 change MUST meet FR-019 to FR-021.

### What this replaces

- #2989: FR-006 (the desk's header) and the part of FR-014 that keeps Go to working.
- #3030: FR-008's plan lines, FR-009 and FR-010 (the status under the list and on the rail); FR-012's "nothing else is added to the header"; in Part 2 also FR-007's unchanged bar on All sessions and the 720 px limit for the whole transcript.
- The earlier top app bar contents (Go to; Settings and account always on the bar).

## Success Criteria *(mandatory)*

### Measurable Outcomes

- **SC-001**: At 1920x1000 with a running coordinator, the first message starts within 80 px of the top of the window.
- **SC-002**: At 600, 800, 1440 and 1920 px, in English and Polish, on the desk, a session and All sessions, the bar is one line with 0 overlapping elements.
- **SC-003**: 100 % of the actions and figures of the removed rows are reached by pointer and by keyboard with at most one opening press.
- **SC-004**: With 8 online daemons on the same plan, the closed status is 1 line and the opened one shows the plan 1 time with "8 daemons".
- **SC-005**: 0 Go to controls, dialogs, shortcuts or documentation mentions remain.
- **SC-006**: The changed screens pass the product's automated accessibility, translation-completeness, right-to-left and dark/light checks with no findings.
- **SC-201** (Part 2): At 1920 px a table in a conversation is as wide as the content area (within 1 px) and prose is at most 720 px.
- **SC-202** (Part 2): At 1920 px the board's columns leave no more than the normal padding unused.
- **SC-203** (Part 2): With 32 waiting sessions the sidebar lists 3 before asking, and the session tree's first row is in view at 1440x900.
- **SC-204** (Part 2): 0 elements lie below the content of All sessions at any width.

## Assumptions

- "First message starts within 80 px" is measured scrolled to the top, with no banner or notice, no subagent list and no earlier entries hidden.
- "At most one press" counts the press that opens the details or the menu, not the press that then uses a control inside.
- Go to gets no replacement. A session is found through All sessions, its filters and "Find a session"; a coordinator through the list.
- The bar's state filters filter All sessions' cards and sessions; they do not filter the sidebar's tree. Coordinators' waiting questions listed there show under All and Needs you.
- Settings and the account menu stay global actions on the bar on wide screens.
- Daemon readings are "the same" when they would be written the same.
- Everything shown is already available to the web client; no server, daemon, orchestrator or stored data changes. The column choice of Part 2 is a browser preference like the drawer's.

## Out of scope

- Phone layouts beyond what the shared bar and status need.
- The Settings page's own content (PR 3051), sign-in, Runs and Changes views.
- New data from daemons or the orchestrator.
- The message box's controls (#3030).
