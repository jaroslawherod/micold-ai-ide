# Feature Specification: Stop a Running Turn and Edit Queued Messages from the Web Client

**Feature Branch**: `claude/project-thread-42w8e0`

**Created**: 2026-12-25

**Status**: Draft

**Input**: Issue #3001: "In the web client a user cannot stop an agent that is going the wrong way, or correct a message that is waiting its turn. They must wait or end the session. The daemon already supports both, since the desktop app offered them."

## Background: what exists today

- A message sent from the web client while the agent works is accepted and waits in the session's
  queue. The web client shows nothing of that queue: the message leaves the composer and appears in the
  transcript only when its turn comes.
- The background service already keeps the queue and already defines what stopping, holding, editing,
  removing and taking back do (specs/941-structured-prompt-input). This feature keeps those rules and
  makes them usable in the web client.
- Stopping a turn puts a non-empty queue on hold, so does a restart of the session. The web client
  neither says so nor offers a way to release it.
- A permission request shows its input as a preview. When the input is longer than the preview, the web
  client shows "…" and no way to read the rest, so the user answers without seeing all of it.

## Clarifications

### Session 2026-12-25

- Q: Does choosing to stop the session, after an overdue stop, ask for a further confirmation? → A: No; choosing it is enough, and the session and its waiting messages are kept. _(agent-resolved: specs/941-structured-prompt-input/spec.md#FR-015)_
- Q: Must releasing a queue that is on hold be covered end to end? → A: Yes, as delivered behaviour. _(agent-resolved: .specify/memory/constitution.md#I. Test-First Development)_

## Terms

- **Structured session**: a session shown as a transcript with a composer. The chat of a coordinator is one.
- **Turn**: the agent's work on one message, from its delivery until the agent finishes or is stopped.
- **Queue**: the messages of one session waiting to be delivered, in order, one per turn. All windows
  that show the session share it.
- **On hold**: the state of a queue that delivers nothing until the user releases it.
- **Take back**: move a waiting message out of the queue and into the composer as the draft.
- **Reader**: a user who may read a session but not change it (the Viewer role).
- **User**, in the requirements: a person who may change the session, unless a reader is named.

## User Scenarios & Testing *(mandatory)*

### User Story 1 - Stop a running turn (Priority: P1)

The agent goes the wrong way. The user presses **Stop** in the session. The turn ends, the transcript
says it was interrupted, and the user writes the next message in the same session.

**Why this priority**: Today the only ways out are to wait or to end the session, which loses its
running agent. It is the most costly gap and is useful alone.

**Independent Test**: Start a turn that stays open, press **Stop**, check the transcript says the turn
was interrupted, send another message and check it is answered in the same session.

**Acceptance Scenarios**:

1. **Given** a structured session with a turn in progress, **When** the user opens it, **Then** a
   **Stop** control is shown, also when the turn started before the session was opened.
2. **Given** a turn in progress, **When** the user presses **Stop**, **Then** the control shows at once
   that stopping was asked for, the turn ends, and the transcript shows a notice that it was interrupted.
3. **Given** a turn was stopped, **When** the user sends a message, **Then** it is answered in the same
   session, with the earlier conversation still there.
4. **Given** no turn in progress, **When** the user looks at the session, **Then** no **Stop** control
   is offered.
5. **Given** the user pressed **Stop**, **When** the turn has not ended after 10 seconds, **Then** the
   session says the stop has not taken effect yet and offers to stop again or to stop the session; it
   never stops the session on its own. In a coordinator's own session it offers only to stop again.
6. **Given** two windows showing the same turn, **When** both press **Stop**, **Then** the turn is
   interrupted once, both windows show it, and neither shows an error.
7. **Given** a turn waiting for a permission answer, **When** the user presses **Stop**, **Then** the
   turn ends as above and the request can no longer be answered and says so.
8. **Given** a turn that was stopped, **When** the page is reloaded, **Then** the transcript still shows
   that the turn was interrupted.

---

### User Story 2 - See and correct the messages that wait (Priority: P1)

While the agent works the user sent two more messages. They see both in a list by the composer. They fix
a mistake in the first, remove the second, and only the corrected one is sent.

**Why this priority**: A wrong message that waits is sent whatever the user does today, and it is not
even visible. It shares P1 because stopping a turn holds the queue, which must then be visible.

**Independent Test**: With a turn in progress send two messages, edit the first, remove the second, let
the turn end, and check the agent received the new text once and never the removed message.

**Acceptance Scenarios**:

1. **Given** a turn in progress, **When** the user sends a message, **Then** it appears at the end of the
   session's queue in every window that shows the session, and not yet in the transcript.
2. **Given** a waiting message, **When** the user edits it and saves before its turn, **Then** it keeps
   its place and the agent receives the new text, never the old one.
3. **Given** a waiting message, **When** the user removes it, **Then** it leaves the queue in every
   window and is never sent.
4. **Given** a waiting message and an empty composer, **When** the user takes it back, **Then** it leaves
   the queue and its text and pictures are the draft.
5. **Given** a composer that holds text or a picture, **When** the user looks at a waiting message,
   **Then** taking it back is unavailable and the reason is stated, so no draft is overwritten.
6. **Given** a user editing a waiting message, **When** it is sent before they save, **Then** they are
   told that it was already sent or removed and can no longer be edited, and the text they typed is not
   lost.
7. **Given** a waiting message that was already sent or removed elsewhere, **When** the user removes it
   or takes it back, **Then** they are told so and nothing else changes.
8. **Given** a waiting message with pictures, **When** the user edits it, **Then** they see the pictures'
   names and can drop any of them; those they keep are sent with it.
9. **Given** an edit that would leave no text and no picture, **When** the user tries to save, **Then**
   it is not saved and the waiting message is unchanged.

---

### User Story 3 - Release a queue that is on hold (Priority: P2)

The user stopped a turn while two messages waited. The queue says it is on hold. The user sends a
correction first, then releases the queue, and the waiting messages go out in order.

**Why this priority**: Without it, stopping a turn would leave waiting messages stuck. It only matters
once stories 1 and 2 exist.

**Independent Test**: Queue two messages, stop the turn, check nothing is sent, release the queue, and
check both messages are answered in order.

**Acceptance Scenarios**:

1. **Given** messages wait, **When** the user stops the turn, **Then** the queue is unchanged, says it is
   on hold and that **Send queued** releases it, and none of it is sent.
2. **Given** a queue on hold and an idle session, **When** the user presses **Send queued**, **Then** the
   first message is sent at once and each of the others when the turn before it ends.
3. **Given** a queue on hold and an idle session, **When** the user sends a new message, **Then** it is
   answered first and the queue stays on hold, unchanged.
4. **Given** a queue on hold, **When** the user edits, removes or takes back a message, **Then** it works
   as in story 2 and the rest stays on hold.
5. **Given** a queue on hold after the session's agent stopped, **When** the user opens the session,
   **Then** the queue is shown on hold, says that it cannot be released while the agent is not running and
   that sending a message resumes the session, and offers no **Send queued**.
6. **Given** that session, **When** the user sends a message and the agent resumes, **Then** that message
   is answered first, the queue stays on hold, and **Send queued** is offered and releases it.

---

### User Story 4 - Read a permission request in full (Priority: P2)

The agent asks to write a long file. The card shows the start of the input and says it is cut. The user
opens the whole input, reads it, and then answers.

**Why this priority**: It is a safety gap, since the user approves something they cannot read. It is rarer
than the first two stories and independent of them.

**Independent Test**: Raise a permission request whose input is longer than the preview, open it in full,
check the end of the input is readable, then answer it.

**Acceptance Scenarios**:

1. **Given** a pending request whose card shows a cut preview of its input, **When** the user looks at the card, **Then** it says
   the input is cut and offers to show all of it.
2. **Given** that card, **When** the user opens the whole input, **Then** the complete input is shown,
   unchanged, and the request still waits for an answer.
3. **Given** the whole input is open, **When** the user goes back to the card, **Then** every answer it
   offered is still available and a note they had typed is kept.
4. **Given** a request whose preview is complete, **When** the user looks at the card, **Then** nothing to
   open is offered.
5. **Given** the request was answered in another window or withdrawn, **When** the user asks for the whole
   input, **Then** they are told that it is no longer waiting.

---

### Edge Cases

- **Empty input**: an edit with only spaces and no picture cannot be saved (story 2, scenario 9). An empty
  queue shows no list.
- **Edit into a command that cannot be sent**: an edit that turns a message into a command the composer
  refuses is refused with the same reason, and the waiting message keeps its text.
- **Stop at the moment the turn ends**: no error is shown and a later turn is never interrupted by it.
  Messages still waiting go on hold, as for any stop.
- **Two windows edit the same message**: the last save wins, and both windows show it, except that a save
  is refused when the message's pictures changed since that edit began: the user is told why and the typed
  text is kept. A refused save changes nothing: the choice of pictures made against the old set is never
  applied to the new one, and the message stays as the other window saved it and may still be sent.
- **Another window changes a message while it is being edited**: what the user typed stays; the list shows
  the message's new state.
- **Two sessions at once** (Principle II): a stop, an edit or a release in one never reaches another. An
  edit in progress stays with its session when the user switches to another and back.
- **Connection lost**: stop, queue and full-input controls are unavailable while disconnected. After the
  connection returns, the turn's state and the queue are shown as they are then, without a reload.
- **An action fails** (the service does not answer): the user is told, and the waiting message, the draft
  and the typed text are kept.
- **Taking back gets no answer**: the service may already have removed the message. When the message is
  still in the queue, the composer is unchanged. When it is not, its text is put in the composer, after any
  draft typed there meanwhile, and the user is told that it may have been sent or removed elsewhere, and
  which pictures were not returned.
- **The background service restarts with messages waiting**: with **Save terminal history** on, they are
  shown again, on hold. With it off, the queue is empty afterwards, as the service does today, and the user
  is not told.
- **Very long messages and long queues**: a waiting message shows in shortened form in the list and in full
  while edited. A long queue scrolls and does not push the composer or the transcript off the screen.
  Where a view is too short for the list beside what stays (the coordinator desk on a phone 667 px high,
  under a waiting item), the card keeps its header and the list shows once the item is answered.
- **Very large permission input**: it can be read to its end, and the page stays usable.
- **The full input cannot be loaded**: the card says so, offers to try again, and still says that the
  preview is cut.
- **A reader**: sees the queue, the hold and the interrupted notice, and can open a cut request in full,
  but has no control to stop, edit, remove, take back or release.
- **A phone-width window**: every control of this feature is reachable.
- **Browsers** (Principle VI): everything here behaves the same in Chromium, Firefox and Safari.

## Requirements *(mandatory)*

### Functional Requirements

**Stopping a turn**

- **FR-001**: While a structured session has a turn in progress, the web client MUST offer a **Stop**
  control in that session, wherever its composer is shown. While no turn is in progress it MUST NOT.
- **FR-002**: Pressing **Stop** MUST interrupt the turn in progress and keep the session: the next message
  is answered in the same session with its earlier conversation.
- **FR-003**: From the press until the turn ends, the session MUST show in words that stopping was asked
  for.
- **FR-004**: A turn that ended because it was stopped MUST be marked in the transcript as interrupted, in
  every window and after a reload, and told apart from a turn that finished or failed.
- **FR-005**: When a stop has not taken effect after 10 seconds the session MUST say so and offer to stop
  again and to stop the session. Stopping the session ends its agent and keeps the session, its
  conversation and its waiting messages, on hold; the next message resumes it. The session MUST NOT be
  stopped unless the user chooses it. The notice MUST clear when the turn ends. In a coordinator's own
  session the notice MUST offer only to stop again: that session is replaced by a new one when it ends, so
  stopping it would lose the conversation and the waiting messages.
- **FR-006**: A stop MUST affect only the turn the user saw in progress. Repeated stops, or stops from
  several windows, MUST interrupt it once. A stop for a turn that already ended MUST show no error.

**The queue**

- **FR-007**: The web client MUST show the messages waiting in a session's queue by its composer, in
  delivery order, each with its text (shortened when long) and the names of its pictures.
- **FR-008**: The queue shown MUST follow every change, made in any window or by the service, without a
  reload, and MUST be complete when a session is opened or the connection returns.
- **FR-009**: The user MUST be able to edit a waiting message: change its text and drop any of its
  pictures. The message keeps its place and is sent as edited.
- **FR-010**: The user MUST be able to remove a waiting message; it is then never sent.
- **FR-011**: The user MUST be able to take a waiting message back into the composer, with its text and
  pictures, when the composer is empty. When it is not, the control MUST be unavailable and say why.
- **FR-012**: When the message was already sent or removed, an edit, a removal or a take-back MUST change
  nothing and MUST tell the user that it was already sent or removed. After a refused edit the text the
  user typed MUST remain available to them.
- **FR-013**: An edit that leaves nothing to send, or that makes the message a command the session cannot
  take, MUST be refused with the reason and MUST leave the waiting message unchanged. So MUST an edit of a
  message whose pictures changed since the edit began: a save never sends a picture its user did not keep.
- **FR-014**: While the queue is on hold, the web client MUST say so in words; a queue whose session's
  agent is not running is on hold. While the agent is running, it MUST offer **Send queued**, which releases
  the queue once, however many windows press it. While the agent is not running, it MUST NOT offer it and
  MUST say why the queue cannot be released and that sending a message resumes the session.

**Permission requests**

- **FR-015**: A pending permission request that shows a preview of its input, when that preview is cut,
  MUST say that it is cut and MUST let the user open the whole input, complete and unchanged, before
  answering. A question card shows its questions instead of a preview and is not affected.
- **FR-016**: Opening or closing the whole input MUST NOT answer the request, remove an answer the card
  offers, or lose a note the user typed.
- **FR-017**: When the request is no longer waiting, or its input cannot be loaded, the web client MUST
  tell the user which of the two it is.

**Across the feature**

- **FR-018**: A reader MUST see the queue, its hold and the interrupted notice and MAY open a cut request
  in full. A reader MUST NOT be offered stop, edit, remove, take back or **Send queued**, and such a
  request made for a reader MUST be refused.
- **FR-019**: While disconnected, the controls of this feature MUST be unavailable. A failed action MUST be
  reported and MUST NOT lose a draft, text being edited or a waiting message's text. The pictures of a
  take-back whose answer never arrives may be lost; the user MUST be told which.
- **FR-020**: Every action of this feature MUST affect only the session it was made in.
- **FR-021**: The controls of this feature MUST be usable by keyboard and by a screen reader, readable in
  the light and dark themes without relying on colour alone, available in every language the client offers,
  and reachable at phone width.
- **FR-022**: Terminal sessions MUST be unchanged and MUST NOT show any control of this feature.
- **FR-023**: The user guide's web client page MUST describe stopping a turn, the queue with its hold, and
  opening a cut permission request, in the same change.
- **FR-024**: An end-to-end test against a real background service MUST cover each of these: a stopped turn
  marked as interrupted with the next message answered in the same session; an edited message sent with its
  new text; a removed message never sent; a held queue released and its messages answered in order; an edit of an already sent message refused with the user told; a
  cut permission request opened in full and then answered.

### Key Entities

- **Turn state**: whether a session's turn is in progress, and whether a stop was asked for or is overdue.
- **Waiting message**: one entry of a session's queue: its text, its pictures and its place. It stops being
  one when it is sent, removed or taken back.
- **Queue**: a session's waiting messages in order, and whether they are on hold.
- **Permission request**: what the agent asks to do: a preview of its input, whether that preview is cut,
  and the whole input while the request waits.

## Success Criteria *(mandatory)*

### Measurable Outcomes

- **SC-001**: A user stops a running turn with one press, and the session shows that it was asked for
  within 1 second.
- **SC-002**: In every end-to-end run, the message sent after a stop is answered in the same session, with
  no session ended or started.
- **SC-003**: In every end-to-end run, an edited waiting message reaches the agent once with its new text,
  and a removed one never reaches it.
- **SC-004**: A change to the queue shows in every connected window of the session within 1 second.
- **SC-005**: Every attempt to edit, remove or take back a message that was already sent tells the user so;
  none fails silently.
- **SC-006**: Every permission request whose card shows a cut input preview can have that input read to
  its last character before it is answered.
- **SC-007**: All acceptance scenarios pass on Chromium, Firefox and Safari's engine.

## Assumptions

- The background service's rules for the queue, the hold and interrupting a turn stay as
  specs/941-structured-prompt-input defines them, and its rules for permission requests as
  specs/942-structured-permission-prompts does. This feature adds one rule to them: the refusal of an edit
  made against pictures that have since changed (FR-013), because an edit names the pictures it keeps by
  their position.
- **Send queued** is not named in the issue. It is in scope because a stop puts waiting messages on hold,
  and without it they could never be sent from the web client.
- The stop has no keyboard shortcut of its own; the control is reachable by keyboard. Escape already closes
  lists and dialogs in the web client, and Ctrl+C copies text there.
- A reader may open a cut request in full because it is information of the session they already read, as the
  preview is.
- "Stop the session" offered after an overdue stop is the next step specs/941-structured-prompt-input
  FR-015 names. The web client has no such action yet; the service already does. It is not **End session**,
  which removes the session and its waiting messages.
- This feature departs from 941 FR-012 in one way: the web client offers the stop control without
  interrupt keys (next point).
- Pictures can be dropped from a waiting message but not added. To add one, the user takes the message back.

## Out of Scope

- Terminal sessions, where Ctrl-C already reaches the agent.
- Any change to how the agent tools interrupt a session.
- Reordering waiting messages, or sending one ahead of the others.
- The coordinator's queue of tasks, which is a different queue with its own actions.
- Stopping a single background subagent.
- Stopping work the agent starts by itself, as when a background command ends: it answers no message, so it is
  not a turn (Terms).
- Showing the whole text of other content the transcript cuts, such as tool results.
