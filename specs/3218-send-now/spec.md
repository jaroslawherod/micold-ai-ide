# Feature Specification: "Send now" for messages waiting for a busy worker

**Feature Branch**: `task-9fd9bc69` (spec number = issue number)

**Created**: 2026-12-29

**Status**: Closed 2026-12-31 — shipped in PRs #3222, #3241, #3256, #3278 and the close PR

**Input**: Issue #3218 '"Send now" for messages pending to a busy worker'. "A message sent to a worker that is
busy with another activity stays pending and often is not received for a long time. Messages pile up. Wanted: a
'Send now' action on a pending message that delivers it to the worker at once. Acceptance: A pending message can
be sent now from the worker's view, and the worker receives it without waiting for its current activity to end.
The message is delivered once and leaves the pending list. A test covers a worker in a long tool call."

**Decided by the user** (2026-12-29):

- "Send now" delivers at the worker's next pause between commands, without interrupting.
- Each waiting message gets "Send now", and there is one way to send all of them at once.
- Each waiting message also gets "Interrupt and send now", marked as separate, with a warning that the running
  command or subagent is cancelled.
- Structured sessions only. The coordinator's own option to send now (#3219) and merging identical messages
  (#3220) are not in this feature.

## Background: what exists today

A message sent to a structured session while its agent works waits in the session's queue
(specs/941-structured-prompt-input, specs/3001-web-stop-turn-queue). When the turn ends, the first waiting
message is sent and starts the next turn, one message per turn. A worker's turn can last hours: it runs builds
and subagents one after another. Until it ends, nothing the user or the coordinator wrote reaches the worker. The
only way to be heard earlier is **Stop**, which cancels the running command and puts the queue on hold.

This feature departs from specs/941-structured-prompt-input, and only for messages the user explicitly sends now:

- 941 FR-018 and FR-019 give the agent nothing during a turn, and one waiting message per turn. Messages sent now are
  given to it during a turn, and several can be received in one turn.
- 941 FR-021 delivers in the queue's order. A message sent now goes ahead of the messages that keep waiting.
- 941 FR-022 and its clarification Q2 deliver nothing after an interrupt until **Send queued**. A message that was
  handed over before the interrupt is still received, because the agent already has it (941 research P-6). The
  waiting messages go on hold as before.

## Clarifications

### Session 2026-12-29

- Q: When the queue was already on hold, does "Interrupt and send now" on one of its messages release the others? → A: No; they stay on hold until **Send queued**. _(agent-resolved: specs/941-structured-prompt-input/spec.md#FR-022)_
- Q: After a confirmed "Interrupt and send now", do the other waiting messages go on hold or keep going out one per turn? → A: They go on hold, as after **Stop**, until **Send queued**. _(decided by user)_
- Q: What does a handed-over message show and offer when a turn has just started for it and the agent has not yet shown that it received it? → A: It reads "The worker receives this next." and offers no "Interrupt and send now"; a request to interrupt and send it succeeds without interrupting. _(decided by user)_

## Terms

- **Session**, **turn**, **queue**, **on hold**, **Send queued**, **Stop**: as specs/3001-web-stop-turn-queue
  uses them. "Worker" means the agent of any structured session, a coordinator's own session included.
- **Command**: one step the agent runs in its own turn and waits for, such as a shell command, a build or a
  subagent. A long build is one command.
- **Next pause**: the moment the command that runs now returns and before the agent goes on. When the agent waits
  for several commands it started together, it is when the last of them returns. When no command runs, because the
  agent is thinking, writing or waiting for a permission, it is when the next command of the turn returns. A turn
  that ends without another command has no next pause.
- **Waiting message**: a message in the queue that was not sent. It can be edited, removed and taken back.
- **Handed-over message**: a message sent now that the worker has not received yet, because no
  pause came yet. It cannot be edited, removed or taken back.
- **Received**: the worker has the message in its conversation and can act on it. Only then does the message appear
  in the transcript.

## User Scenarios & Testing *(mandatory)*

### User Story 1 - Send one waiting message now (Priority: P1)

A worker is in the middle of a long turn, building and testing. The user sees their message waiting above the
composer and presses **Send now** on it. The build is not disturbed. When it returns, the worker reads the message
before it does anything else, and acts on it in the same turn.

**Why this priority**: It is the issue. Alone, it already lets a user be heard by a worker that stays busy for
hours.

**Independent Test**: With a stand-in agent whose turn holds one long command followed by a second command, queue a
message during the first, press **Send now**, and check that the first command ran to its end, that the agent
received the message once after it and before the second command, and that the message left the queue and is in the
transcript once.

**Acceptance Scenarios**:

1. **Given** a session whose turn runs a long command and whose queue holds a message, **When** the user presses
   **Send now** on it, **Then** the command keeps running, and the message shows as handed over, saying that the
   worker receives it when its current command finishes.
2. **Given** a handed-over message, **When** the running command returns, **Then** the worker receives the message
   before it starts another command, in the same turn, and the message leaves the list above the composer and
   appears in the transcript at that point, once.
3. **Given** three waiting messages, **When** the user sends the third one now, **Then** only the third is received
   in this turn, and the first two keep waiting in their order and are sent after the turn as before.
4. **Given** a queue on hold and a turn in progress, **When** the user sends one of its messages now, **Then** that
   message is received at the next pause and the others stay on hold.
5. **Given** a queue on hold and a running agent with no turn in progress, **When** the user sends one of its
   messages now, **Then** it starts a turn at once and the others stay on hold.
6. **Given** a handed-over message, **When** the turn ends without another pause, **Then** the message starts the
   next turn by itself, before any waiting message, and is received once.
7. **Given** a turn in progress in which no command runs, **When** the user sends a message now, **Then** the message
   shows as handed over and is received when the next command of the turn returns, or after the turn when none comes.

---

### User Story 2 - Send all waiting messages now (Priority: P1)

Several messages have piled up for a busy worker. The user presses **Send all now** once, and the worker receives
all of them, in order, at its next pause.

**Why this priority**: The issue's complaint is that messages pile up; pressing one control per message does not
solve that. The user asked for it.

**Independent Test**: With the same stand-in agent, queue three messages during the long command, press **Send all
now**, and check that all three were received in queue order, each once and as separate messages, before the second
command.

**Acceptance Scenarios**:

1. **Given** a turn in progress and two or more waiting messages, **When** the user presses **Send all now**,
   **Then** all of them are handed over and the worker receives them at its next pause, in the queue's order, each
   as its own message.
2. **Given** a queue on hold and a turn in progress, **When** the user presses **Send all now**, **Then** all its
   messages are handed over and the hold ends with the empty queue.
3. **Given** no turn in progress, or fewer than two waiting messages, **When** the card is shown, **Then** **Send
   all now** is not offered; **Send queued** stays the way to release a queue on hold.
4. **Given** a message that cannot be sent during a turn (FR-008) among the waiting ones, **When** the user presses
   **Send all now**, **Then** the others are handed over in order, and that one keeps waiting and says why.
5. **Given** all waiting messages were handed over, **When** another message is sent to the busy session, **Then**
   it waits in the queue as before; it is not sent now by itself.
6. **Given** two or more handed-over messages, **When** the turn ends without another pause, **Then** the worker
   receives all of them after the turn, in the order they were handed over, each once and all before any waiting
   message.

---

### User Story 3 - Interrupt the worker and send now (Priority: P2)

A build has an hour to go and the message cannot wait. The user chooses **Interrupt and send now**, reads that the
running command or subagent is cancelled and its unfinished work may be lost, and confirms. The worker stops and
answers the message.

**Why this priority**: It covers the case "Send now" cannot: one command that itself takes too long. **Stop**
followed by writing the message again is a workaround today.

**Independent Test**: With a stand-in agent held in a long command, choose **Interrupt and send now** on a waiting
message, confirm, and check that the command was cancelled, that the same agent process received the message once,
and that the turn is marked as interrupted. Choose it again on another message, cancel the warning, and check that
nothing changed.

**Acceptance Scenarios**:

1. **Given** a turn in progress and a waiting message, **When** the user chooses **Interrupt and send now**,
   **Then** a warning says that the command or subagent that runs now is cancelled and that its unfinished work may
   be lost, and nothing happens until the user confirms.
2. **Given** that warning, **When** the user confirms, **Then** the turn is interrupted and marked as interrupted,
   the session keeps running, and the worker receives that message next, once, before any waiting message.
3. **Given** that warning, **When** the user cancels it, **Then** the turn goes on and the message keeps waiting.
4. **Given** a handed-over message whose command still runs, **When** the user looks at it, **Then** **Interrupt and
   send now** is still offered on it, and confirming it interrupts the turn and the message is received once.
5. **Given** the turn ends by itself while the warning is open, **When** the user confirms, **Then** nothing is
   interrupted, not even a turn that began meanwhile, and the user is told that the turn had already ended; a
   message that still waits keeps waiting.
6. **Given** other waiting messages, **When** the interrupt has been confirmed, **Then** they are kept, in their
   order, and go on hold as after **Stop**: none of them is sent until the user presses **Send queued** or sends it
   with a control of this feature.

---

### User Story 4 - A message sent now is never lost and never repeated (Priority: P2)

A worker stops or restarts while a message is handed over. The user finds the message again above the composer,
on hold, with a note that the worker may not have received it, and decides whether to send it again.

**Why this priority**: The seen problem came with worker restarts. A handed-over message that vanished, or that
was repeated by itself, would be worse than one that waits.

**Independent Test**: Hand over a message while the stand-in agent runs a long command, end the agent's process
before the command returns, start it again, and check that the message is back in the queue, on hold and noted, and
that the agent receives nothing until the user acts.

**Acceptance Scenarios**:

1. **Given** a handed-over message, **When** the agent's process ends before the worker received it, **Then** the
   message is a waiting message again, ahead of the others, on hold, with a note that the worker may not have
   received it. It can be edited, removed and sent again.
2. **Given** such a message, **When** the session runs again, **Then** it is not sent until the user sends it.
3. **Given** two windows on one session, **When** both press **Send now** on the same message, **Then** the worker
   receives it once and neither window shows an error.
4. **Given** a message that was already sent, removed or taken back in another window, **When** the user presses
   **Send now**, **Then** nothing is sent and the user is told so, as for an edit today.
5. **Given** a handed-over message and waiting ones, **When** the user presses **Stop**, **Then** the turn is
   interrupted, the handed-over message says that the worker receives it next, the worker receives it once, after the
   interrupted turn or at a pause that comes before the interrupt takes effect, and the waiting messages go on hold.

---

### Edge Cases

- **Empty input**: with no waiting message none of the controls is shown. A waiting message with pictures only can
  be sent now, with its pictures.
- **A very long single command or subagent**: a message sent now waits until it returns. The text on the message
  says so, and **Interrupt and send now** stays offered on it.
- **Pressed just as the turn ends**: the message is received once, in the ending turn or as the start of the next
  one; no other message is sent at the same time.
- **A permission request or question waits for an answer**: sending a message now does not answer it. The message is
  received after the answer and the command that follows. **Interrupt and send now** withdraws the request, as
  **Stop** does, and the warning says so when one waits.
- **Stop pressed while a message is handed over**: the worker still receives it, as FR-028 says.
  A second **Stop** interrupts the turn it started.
- **The interrupt takes no effect within 10 seconds**: the notice that **Stop** shows today appears, with the same
  choices. The message stays handed over and is not lost.
- **An edit of the message is open**, here or in another window: in the same window the edit must be closed first;
  in another one the save is refused as for a message already sent, and the typed text stays available.
- **The message is a command of the agent** (such as `/compact`), which the agent can only take between turns: it
  is not offered **Send now** and says why. **Interrupt and send now** is offered.
- **Several sessions side by side** (Principle II): sending now in one changes nothing in another.
- **Connection lost**: the controls are unavailable. A press whose answer never came is not repeated by itself; once
  connected again the list shows where the message is.
- **Background service restarts or is replaced**: handed-over messages that the worker did not receive come back
  as in User Story 4, when waiting messages are kept over a restart today.
- **A background service that does not know this action** (an older version): the controls are not offered.
- **The session is kept from working** (a start-up script runs, or the service holds its messages back): nothing is
  handed over, the message keeps waiting and the user is told.
- **A session that is not running, or a terminal session**: no control of this feature is shown.
- **Many or long messages, phone width**: the controls stay reachable and the list scrolls inside its card.
- **Browser differences** (Principle VI): the controls and the warning work the same in Chromium, Firefox and
  Safari's engine, by pointer, touch and keyboard.

## Requirements *(mandatory)*

### Functional Requirements

**Send now**

- **FR-001**: While a structured session's agent runs, each waiting message MUST offer **Send now**, when a turn is
  in progress or the queue is on hold, except while it is being edited in that window and except as FR-008 says.
- **FR-002**: **Send now** during a turn MUST make the worker receive the message at its next pause, in the same
  turn. When a command runs at the press, that is before the worker starts another one. It MUST NOT cancel, pause or
  shorten the command that runs.
- **FR-003**: When the turn ends before such a pause, the worker MUST receive the handed-over messages right after it,
  without a further press, in the order they were handed over and all before any waiting message; the first of them
  starts the next turn. The others are received in that turn or in turns that follow it. When no turn is in
  progress, **Send now** MUST start a turn with the message at once.
- **FR-004**: A message sent now MUST reach the worker with its text and pictures unchanged, as its own message.
- **FR-005**: **Send now** MUST act only on its message: the others keep their order, and stay on hold when they
  were.
- **FR-006**: From the press until the worker received it, the message MUST be shown apart from the waiting ones, in
  words that say when the worker receives it: when its current command finishes, or, when none runs, at its next pause.
  It MUST NOT offer edit, remove or
  take back. Messages handed over one after another MUST be received in the order they were sent now.
- **FR-007**: Once received, the message MUST leave the list above the composer and MUST appear in the transcript
  once, at the point where the worker received it, in every window and after a reload.
- **FR-008**: A waiting message that the agent can take only between turns MUST NOT offer **Send now** during a turn,
  MUST say why, and MUST NOT be received as plain text.

**Send all now**

- **FR-009**: While a turn is in progress and two or more messages wait, the list MUST offer **Send all now**. It MUST
  do for every waiting message what **Send now** does, in the queue's order, except those of FR-008, which keep
  waiting.
- **FR-010**: **Send all now** MUST act on the messages that wait when it is pressed; a message sent later waits as
  before.

**Interrupt and send now**

- **FR-011**: While a turn is in progress, each waiting and each handed-over message MUST offer **Interrupt and send
  now**, set apart from **Send now** so that one is not pressed for the other, and in words that say that it
  interrupts. One exception: a handed-over message for which the turn in progress was started, and which is not yet
  known to be received, MUST NOT offer it and MUST say that the worker receives it next. A request to interrupt and
  send that message, naming that turn, MUST succeed, MUST interrupt nothing and MUST NOT change the hold.
- **FR-012**: Before it acts, it MUST warn that the command or subagent that runs now is cancelled and that its
  unfinished work may be lost, and, when a permission request or question waits, that it is withdrawn. It MUST act
  only when the user confirms.
- **FR-013**: When confirmed, it MUST interrupt the turn as **Stop** does, keep the session and its agent running, and
  make the worker receive the message next, before any waiting message. Messages handed over earlier MUST be
  received before it.
- **FR-014**: It MUST interrupt only the turn the warning was shown for. When that turn has ended, it MUST interrupt
  nothing and MUST tell the user. One exception: when the agent has ended that turn by itself and has already gone on with a
  handed-over message, but its report has not arrived yet, the interrupt can reach that message's turn. That turn is then
  shown as interrupted, with the message in the transcript; no message is lost or repeated. The same holds for **Stop**.
- **FR-015**: The other waiting messages MUST be kept in their order and MUST go on hold as after **Stop**, or stay
  on hold when they were. None of them may be sent until the user releases the queue or sends it with a control of this
  feature. When FR-014 interrupted nothing, the hold MUST NOT change.

**Never lost, never twice**

- **FR-016**: A message MUST be given to the worker at most once for each time the user, or the queue, sends it,
  whatever ends the turn and however many windows press.
- **FR-017**: When the agent's process ends before it is known that the worker received a handed-over message, the
  message MUST return to the queue, ahead of the waiting ones and in order, on hold, with a note that the worker may
  not have received it. It MUST NOT be sent again unless the user sends it.
- **FR-018**: A handed-over message MUST be kept over a restart of the background service in the cases in which a
  waiting message is, and comes back as FR-017 says.
- **FR-028**: **Stop** MUST NOT drop a handed-over message: the worker MUST receive it once, after the interrupted turn
  and without a further press, or at a pause that comes before the interrupt takes effect. From the press of **Stop** the message MUST say that the worker receives it next. The
  waiting messages MUST go on hold as after any stop.
- **FR-019**: When an action of this feature cannot be done, the user MUST be told why, and the message MUST stay
  where it was. A second press for a message that is already handed over is not an error.

**Across the feature**

- **FR-020**: Every window on a session MUST show which messages wait and which are handed over, following every
  change without a reload.
- **FR-021**: A reader MUST see handed-over messages and MUST NOT be offered these controls; such a request made for a
  reader MUST be refused.
- **FR-022**: While disconnected, and with a background service that does not know these actions, the controls MUST NOT
  be usable. Everything the queue does today MUST keep working there.
- **FR-023**: Every action MUST affect only the session it was made in. Terminal sessions MUST be unchanged.
- **FR-024**: Unless the user acts with these controls, the queue MUST behave as before: one message per turn, held
  after a stop and after the agent stopped.
- **FR-025**: The controls MUST be usable by keyboard and by a screen reader, readable in the light and dark themes
  without relying on colour alone, available in every language the client offers, and reachable at phone width.
- **FR-026**: The user guide's web client page MUST describe the three controls, when a message sent now is received,
  and what becomes of it when the worker stops, in the same change.
- **FR-027**: Automated tests MUST cover a worker in a long command for each of: **Send now**, **Send all now**,
  **Interrupt and send now**, and the agent ending with a message handed over. At least **Send now** MUST be covered
  end to end, from the press in the web client to the message in the transcript.

### Key Entities

- **Waiting message**: an entry of the queue: text, pictures, place, and whether an earlier hand-over may have failed.
- **Handed-over message**: a message sent now and not yet received: its text and pictures, and its order among the
  handed-over ones. It becomes part of the transcript when received, or a waiting message again when the agent ends.
- **Queue**: a session's waiting messages in order, and whether they are on hold.

## Success Criteria *(mandatory)*

### Measurable Outcomes

- **SC-001**: In every test run with a worker in a long command, a message sent now is received after that command
  returns and before the next one starts, and the command runs to its end.
- **SC-002**: With several commands left in a turn, the user waits for at most the one that runs now or, when none
  runs, the next one, not for the turn.
- **SC-003**: Across all test cases, with races at the turn's end, two windows, stops and restarts, no message sent now
  is lost, and none is received twice without a second press. A restart of the background service where waiting
  messages are not kept either (FR-018) is the one exception to the first.
- **SC-004**: Any number of waiting messages is sent to a busy worker with one press.
- **SC-005**: Every window shows a message as handed over within 1 second of the press, and as received within 1 second
  of the worker receiving it.
- **SC-006**: No turn is ever interrupted by this feature without a confirmed warning.
- **SC-007**: All acceptance scenarios pass on Chromium, Firefox and Safari's engine.

## Assumptions

- The acceptance's "without waiting for its current activity to end" means the worker's turn, not the single command
  that runs: the user decided that **Send now** does not interrupt.
- The agent takes a message given to it during a turn when a command of the turn returns, in the same turn, and tells
  when it did (probed on Claude Code 2.1.358). When an agent's version does neither, the message is received after
  the turn, as FR-003 says, and is still delivered once. From an agent that does not tell, a handed-over message counts as
  received when the agent begins to answer it; other messages count as today.
- A message once handed over cannot be reliably called back, so it cannot be edited or removed. The user can still
  write another message.
- Messages sent now arrive as separate messages in order; how the agent answers them, together or one by one, is the
  agent's.
- **Send now** on a queue on hold without a turn in progress is offered because sending one message of several is
  otherwise not possible there. With no turn and no hold, nothing waits.
- Whoever may press **Stop** and **Send queued** in a session today may use these controls.
- The queue holds messages from the user and from the coordinator alike; both can be sent now by the user.

## Out of Scope

- An option for the coordinator, or for any agent tool, to send its own message now (#3219).
- Merging or dropping identical waiting messages (#3220).
- Workers reported stuck and restarted while they work (#3157).
- Terminal sessions.
- Sending every new message now by default, or a setting for it.
- Calling back a handed-over message, and reordering waiting messages.
- Giving a message to a subagent, or stopping only a subagent.
