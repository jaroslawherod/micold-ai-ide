# Feature Specification: Bottom of the Main Screen

**Feature Branch**: `claude/project-thread-ejvzl2`

**Created**: 2026-12-25

**Status**: Closed 2026-12-26 — shipped in PR #3039

**Input**: User description: "Redesign the bottom of the main screen: one message box, status moved to the coordinator list" (issue #3030). The user approved the mock's "Both, as mocked" on 2026-12-25; it is described in [design/approved.md](design/approved.md).

## Background: what exists today

- The main screen is the coordinator desk ([specs/2989-coordinator-desk](../2989-coordinator-desk/spec.md)).
- Its message box is a bar (a "+" menu, a rounded field with three icons, a send button) with a second row
  under it (model, and mode and effort once opened, the send-keys hint, messages).
- Below that runs the status strip: connection, daemons online, number of sessions, "Need you: N" (opens the
  first session that needs the user), "Questions: N" (over all coordinators) and plan usage per daemon.
- Each coordinator's row has a badge with what waits there; "All sessions" says how many sessions wait.

This feature rearranges those. It changes nothing in what the controls do.

## Clarifications

### Session 2026-12-25

- Q: Should the phone's menu button carry a mark while something waits outside the selected coordinator? → A: Yes, a small mark and nothing else new in the header: the strip said so without a press, and what waits must still be seen on a phone. _(agent-resolved: issue #3030#Acceptance)_
- Q: Which counts set that mark? → A: The counts the menu itself shows: another coordinator's row, and "All sessions", which counts every waiting session as the strip did. The selected coordinator's row does not, since the header's needs-you badge already shows it. _(agent-resolved: specs/2989-coordinator-desk/spec.md#FR-018; apps/client/src/features/coordination/desk/CoordinatorList.tsx)_
- Q: What gives way when a low window or many daemons leave too little height for the status? → A: The plan usage lines, which scroll in an area of limited height; the connection and the daemon count stay in view. _(agent-resolved: spec review round 1)_
- Q: How does a touch user read the status while the list is collapsed? → A: Pressing the mark shows the same words as hover and focus. _(agent-resolved: spec review round 1; .specify/memory/constitution.md#VI. Linux Daemons, Web Client Reach)_
- Q: At which sizes do the press counts to another coordinator's question hold? → A: At 1440x900 and 390x844; a wide screen without the right column may take 2. _(agent-resolved: spec review round 1; docs/development/ui-design-rules.md#Coordinator desk)_
- Q: How wide is the message box on a wide screen? → A: "make the input wider to fill the whole space": it spans its pane, less the pane's own padding, instead of the transcript's column. _(user, 2026-12-25)_
- Q: Does the transcript's text get wider too? → A: No, it keeps its centred reading width: the user asked for the input only, and long lines are hard to read. _(agent-resolved: docs/development/ui-design-rules.md#Transcript cards)_

## Terms

- **Main screen**: the coordinator desk in every view it has: chat, board, workers, needs you, queue, a
  worker's transcript, and its empty and loading states.
- **Message box**: the one bordered box in which the user writes to a session and finds its controls.
- **Status**: connection state, daemons online and plan usage.
- **Coordinator list**: the list beside the main screen; on a phone, the menu that holds it. On a wide
  screen the user can collapse it to a narrow bar of icons.

## User Scenarios & Testing *(mandatory)*

### User Story 1 - Write in one message box (Priority: P1)

The user sees one box at the foot of the chat, with the text on top and the controls in a row inside it.

**Why this priority**: it is the part of the cluttered panel used all the time.

**Independent Test**: open a coordinator's chat, use each control by pointer and by keyboard, and send a
message; then open a session from All sessions and find the same box.

**Acceptance Scenarios**:

1. **Given** a chat on a wide screen, **Then** one bordered box holds the text field and, under the text, a
   row with attach, commands, permission mode, effort and model at the start, and expand and send at the end.
2. **Given** a chat on a phone, **Then** the row shows "+", the model and send; "+" offers attach, commands,
   permission mode, effort and expand.
3. **Given** either, **When** the user attaches a picture, opens the commands, changes mode, effort or
   model, expands the editor or sends, by pointer or by keyboard alone, **Then** the result is today's.
4. **Given** something the box has to say (attached pictures, matching commands, the send-keys hint, a
   refused file, a failed send, no connection), **Then** it shows inside the box or above it, never below.
5. **Given** a session opened from All sessions, or a worker's transcript, **Then** its message box looks and
   works the same.
6. **Given** a coordinator's chat, **Then** the empty field's prompt names the coordinator; in any other
   session it keeps today's text.
7. **Given** a wide screen, **Then** the message box fills the width of its pane, on the main screen (between the
   coordinator list and the right column, where there is one) and in a session opened from All sessions, while
   the transcript's text keeps its reading width; **When** the window or the list changes width, **Then** the box
   follows.

---

### User Story 2 - See the status under the coordinator list (Priority: P1)

The status is out of the way of the chat, at the foot of the coordinator list.

**Why this priority**: the strip can only go when what it says has another place.

**Independent Test**: with one of two daemons offline and plan usage over its warning level, open the main
screen wide and on a phone (in the menu) and read the status there; no strip is on the screen.

**Acceptance Scenarios**:

1. **Given** the main screen in any of its views, wide or on a phone, **Then** no status strip is shown, and
   nothing is below the message box where the view has one.
2. **Given** a connected client on a wide screen, **Then** under "All sessions" the list shows that it is
   connected, how many of the daemons are online, and each online daemon's plan usage with its reset time;
   with several online daemons each usage names its daemon.
3. **Given** a plan usage at or over its warning level, **Then** it shows in the warning colour and says so in
   words, as in today's strip.
4. **Given** a phone, **When** the user opens the menu, **Then** the same status is at its foot, in view
   without scrolling the list.
5. **Given** the connection is lost, **Then** the status says "Not connected" and shows neither daemon counts
   nor plan usage; they return with the connection, without a reload.
6. **Given** the list is collapsed on a wide screen, **Then** a mark at its foot tells connected, not
   connected and plan warning apart by more than colour, and gives the whole status in words on hover, on
   keyboard focus, when pressed (also by touch) and to a screen reader.

---

### User Story 3 - Still see and open what waits (Priority: P1)

Without the strip, the user still finds every waiting session and every coordinator's question.

**Why this priority**: a missed question blocks work; losing it would make the redesign a regression.

**Independent Test**: with a question waiting at coordinator B and a session waiting outside any coordinator,
select coordinator A and open both, on a wide screen (list open and collapsed) and on a phone.

**Acceptance Scenarios**:

1. **Given** coordinator A is selected and B has a question, **When** the user looks at the list, **Then** B's
   row shows how many items wait, and picking B leads to the question.
2. **Given** sessions that wait for the user, **Then** "All sessions" shows how many, also when the list is
   collapsed, and leads to them.
3. **Given** a phone with A selected, **When** the user opens the menu, **Then** the counts of scenarios 1
   and 2 are there and lead to the same places.
4. **Given** a phone with A selected and the menu closed, **When** B has a question or a session waits as
   counted on "All sessions", **Then** the menu button carries a mark, also said to a screen reader; **When**
   neither is left, **Then** the mark goes without a reload.

---

### Edge Cases

- **Empty**: with no text, send is unavailable, as today; with no coordinators, or before the first data
  arrives, the list still shows the connection state; with no daemon the count says 0 of 0; a daemon without a
  plan usage reading shows no usage line.
- **Failure**: a failed send keeps the text and pictures and says why in the box; a plan usage that cannot be
  read disappears instead of showing an old value; while disconnected the text can still be written.
- **Concurrency (Principle II)**: a half-written message, its pictures and a send in progress stay with their
  session when the user switches coordinator or session; a mode, effort or model changed in another window
  shows in the box without a reload; plan usage and counts update on their own.
- **Long content**: a long message scrolls inside the field and the control row stays in view; long
  coordinator, model and daemon names are cut, with the full text available; with many daemons or a low window
  the coordinators stay reachable, the status never pushes "All sessions" out of view, and the plan usage
  lines scroll within the status (FR-008).
- **Widths**: the box follows its own width, not the window's: from 320 px up, controls that do not fit move
  into "+", and neither the row nor the page scrolls sideways, also with the longer Polish texts.
- **Phone with something waiting**: the first waiting item and the whole message box are both in view at
  390x844, as before this change. A failed send, a refused file, attached pictures or the command list are then
  in view too, scrolling in their own area if they are long; the conversation above gives them the room (FR-005).
- **Read only**: a user who may not change things has no message box, as today, and sees the same status.
- **Browser differences (Principle VI)**: the same in Chromium, Firefox and WebKit, by keyboard and with a
  screen reader; right-to-left mirrors the box and the status.

## Requirements *(mandatory)*

### Functional Requirements

**Message box**

- **FR-001**: The message box MUST be one bordered box holding the text field and, under the text, one row of
  controls. Where the field has the focus the box MUST show it.
- **FR-002**: With room for them the row MUST show attach, commands, permission mode, effort, model, expand
  and send. Without it, model and send MUST stay in the row and the others MUST be in a "+" menu in the
  row, so that each control, or its list of choices, opens within two presses.
- **FR-003**: Mode, effort and model MUST each name their current choice where the user opens them: in the row
  or on their entry in the "+" menu.
- **FR-004**: Every control MUST do what it does today, by pointer, touch and keyboard, including the send,
  new-line and message-history keys, dropping a picture, and the states in which a control is unavailable.
- **FR-005**: Everything the message box shows for a message (pictures, command list, hint, notices, errors)
  MUST be inside or above the box, and MUST stay readable in a low window and on a phone with an item waiting:
  at least one whole notice, row of pictures or command is in view, and the rest is reached by scrolling.
- **FR-006**: The same message box MUST be used for every session that has one, on the main screen and from
  All sessions. In a coordinator's chat the empty field's prompt MUST name the coordinator.
- **FR-017**: The message box, with what it shows above itself, MUST span the full width of its pane, less the
  pane's own padding, at every window width, on the main screen and in a session opened from All sessions. The
  transcript's text MUST keep its reading width.

**Status**

- **FR-007**: The main screen MUST NOT show the status strip in any view or width. All sessions MUST keep it
  unchanged.
- **FR-008**: The coordinator list MUST show the status at its foot, under "All sessions" and set apart from
  it; on a phone at the foot of the menu. It MUST stay in view while the coordinators scroll.
  Where the height is short, the connection and the daemon count MUST stay in view and the plan usage lines
  MUST scroll, by pointer, touch and keyboard, in an area of limited height.
- **FR-009**: The status MUST show the connection in words and with a mark, the number of daemons online out of
  all, and per online daemon its plan usage: window, percentage, reset time, and the warning in colour and
  words at or over the warning level. Every plan window MUST stay available as today (hover and screen
  reader). While not connected it MUST show only that.
- **FR-010**: With the list collapsed on a wide screen, a mark at its foot MUST stand for the status, as in
  User Story 2, scenario 6.

**What waits**

- **FR-011**: What waits for the user MUST be countable and openable from the coordinator list: per
  coordinator on its row, and for sessions on "All sessions", with the list open, collapsed, and in the phone's
  menu.
- **FR-012**: On a phone the menu button MUST carry a small mark while the menu shows a count on another
  coordinator's row or on "All sessions", and its name for a screen reader MUST say that something waits. The
  count on the selected coordinator's own row MUST NOT set it; the header's needs-you badge shows that. Nothing
  else is added to the header.

**Cross-cutting**

- **FR-013**: Every new or changed text MUST exist in English and Polish.
- **FR-014**: The message box and the status MUST use only the product's theme values and be correct in the
  dark and light themes.
- **FR-015**: End-to-end tests MUST cover, wide and at phone width: nothing below the message box, each
  control of FR-002 used from the box, the status in the list and in the phone's menu including the plan
  warning, opening another coordinator's question, the mark on the phone's menu button, the width of the message
  box (FR-017), and on a phone with a question waiting what the box has to say (FR-005).
- **FR-016**: The user guide (web client and coordinators pages) and the project's UI design rules for the
  message box and the main screen MUST describe the new layout in the same change.

## Success Criteria *(mandatory)*

### Measurable Outcomes

- **SC-001**: At 1440x900 and 390x844 the message box is the last thing on the main screen's chat: 0 elements
  with content below it.
- **SC-002**: 7 of 7 controls (attach, commands, mode, effort, model, expand, send) work by pointer and by
  keyboard alone at both sizes; each acts, or opens its choices, within two presses.
- **SC-003**: The status is readable with 0 presses on a wide screen with the list open, and with 1 on a phone.
- **SC-004**: Another coordinator's first waiting question is on screen within 1 press at 1440x900 and 2 at
  390x844; on a wide screen without the right column, within 2. The list of waiting sessions is on screen
  within 1 press at 1440x900 and 2 at 390x844.
- **SC-005**: The changed screens pass the product's automated accessibility, translation-completeness,
  right-to-left and dark/light screenshot checks with no findings.
- **SC-006**: At 1440x900, 1920x1080 and 390x844, on the main screen and in a session from All sessions, the message
  box is as wide as its pane's content area (within 1 px), and the transcript's text column is at most 720 px wide.
- **SC-007**: At 375x667 and 390x844 with a question waiting, each of a failed send, a refused file, an attached
  picture and the selected command is wholly in view together with the whole message box.

## Assumptions

- The mock draws no mode and effort controls. On a wide screen they sit in the row beside the model, since the
  design rules treat them as the same kind of control; in the phone's row only the drawn ones show.
- The strip's session count is not repeated in the status: "All sessions" already says it. "Need you: N", which
  opened the first waiting session, is replaced by the count on "All sessions", which leads to the group of
  waiting sessions; "Questions: N" by the coordinators' badges.
- The mock's short wording is used for the status in the list; the strip on All sessions keeps its own.
- The existing banner for a lost connection stays where it is.
- Everything shown is already available to the web client; no server, daemon or stored data changes.

## Out of scope

- The status strip on All sessions.
- Any change to what the controls do.
- The header (except the mark of FR-012) and the right column.
