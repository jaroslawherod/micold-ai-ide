# Feature Specification: Arrow keys step through the composer's input history

**Feature Branch**: `claude/project-thread-zoutmr`

**Created**: 2026-12-23

**Status**: Closed 2026-12-23 — shipped in the single PR of branch `claude/project-thread-zoutmr`

**Input**: GitHub issue #2376 "Web client composer: arrow keys should navigate the input history": "In the composer, Up and Down do nothing for history. Like a shell or the Claude Code CLI, they should step through the messages the user sent before, so a previous prompt can be recalled, edited and sent again."

## Clarifications

### Session 2026-12-23

The issue's open questions, each settled from the repository _(agent-resolved)_:

- Q: Where does the history come from? → A: The session's transcript, from the messages sent to that session. It is already read again after a reload and is the same in every window and browser; a copy stored in one browser would have neither property and would keep prompts there after the session is gone.
- Q: Is there a size limit? → A: None of its own. The history reaches back as far as the transcript the client holds.
- Q: Is the history shared between a project's sessions? → A: No. Constitution, Principle II: no session may leak state into another.
- Q: What happens during IME composition? → A: The arrows belong to the IME, as Enter already does; the history does not move.
- Q: What happens when a recalled message is changed in the large editor, or by choosing from the slash command list? → A: It is an edit like typing (FR-008): browsing goes on and the draft can still be reached. Cancel in the large editor changes nothing. _(agent-resolved: docs/user-guide/web-client.md, *Large editor*: Done "puts the text back in the box")_

## User Scenarios & Testing *(mandatory)*

Terms used below:

- **History**: the texts of the messages sent to this session, oldest to newest (FR-002, FR-003).
- **Draft**: what the prompt field held when the user first pressed Up. It may be empty.
- **Browsing**: from the Up that recalls a message until the draft is back or a message is sent.
- **Text nobody sent**: a transcript line in the user's name that is one of these, and only these: a subagent's line (including the prompt it was given); the interruption note (starting `[Request interrupted by user`); a line starting `<local-command-`, `<bash-`, `<task-notification>`, `<system-reminder>`, `<command-name>` or `<command-message>`; the summary written after a compaction (starting `This session is being continued from a previous conversation`).
- **Line**: a line as displayed, so a long paragraph that wraps has several.

### User Story 1 - Recall a sent message and send it again (Priority: P1)

A user wants to repeat or adjust a prompt sent earlier. With the keyboard in the prompt field they press Up until the prompt they want is there, change it if needed, and send it. Down brings them forward again.

**Why this priority**: This is the request. Without it a prompt must be copied from the transcript by hand.

**Independent Test**: In a session, send "a" and then "b", press the arrows and read the field after each press.

**Acceptance Scenarios**:

1. **Given** "a" then "b" were sent and the field is empty, **When** the user presses Up, Up, Down, **Then** the field shows "b", "a", "b".
2. **Given** the oldest message is shown, **When** the user presses Up, **Then** the field does not change.
3. **Given** a recalled message, **When** the user edits it and presses Enter, **Then** the edited text is sent, the field empties, and the next Up shows the text just sent.
4. **Given** "a" then "b" were sent, **When** the page is reloaded and the transcript has loaded, **Then** Up shows "b" and Up again shows "a".
5. **Given** two sessions with different messages, **When** the user presses Up in one of them, **Then** only that session's messages are ever shown.
6. **Given** a message was sent with a picture, **When** it is recalled, **Then** the field shows its text and no picture is attached.
7. **Given** nothing was sent to the session yet, **When** the user presses Up, **Then** the field does not change.
8. **Given** a sent message of several lines followed by older ones, **When** the user presses Up repeatedly, **Then** each press shows the next older message, without stopping to walk through the lines of the one just recalled.

---

### User Story 2 - The unsent draft is never lost (Priority: P1)

A user who has started typing looks up an earlier prompt, and then wants what they were typing back.

**Why this priority**: Without it, one stray press of Up destroys typed text, which is worse than having no history.

**Independent Test**: Type a draft, press Up and then Down, and compare the field with the draft.

**Acceptance Scenarios**:

1. **Given** "a" then "b" were sent and the field holds the one-line draft "dr", **When** the user presses Up, Up, Down, Down, **Then** the field ends on "dr".
2. **Given** the draft is shown, **When** the user presses Down, **Then** the field does not change.
3. **Given** pictures are attached to the draft, **When** the user browses and returns to the draft, **Then** the same pictures are still attached.
4. **Given** the draft "dr", and "b" recalled and changed to "b2", **When** the user presses Up and then Down, **Then** the field shows "b2"; **and when** they press Down again, **Then** it shows "dr".
5. **Given** a three-line draft with the caret on the first line, **When** the user presses Up, Down, Up, **Then** the field shows the newest sent message, then the draft with the caret at its end, then the same draft with the caret one line higher.
6. **Given** a picture is attached to the draft "dr" and "b" is recalled, **When** the user sends it and it is accepted, **Then** "b" is sent with that picture, the field and the attached pictures empty, and Down does not bring back "dr".
7. **Given** "b" is recalled over the draft "dr", **When** the user sends it and it is refused, **Then** the field still shows "b"; **and when** they press Down, **Then** it shows "dr".
8. **Given** "a" then "b" were sent and "b" is recalled over an empty draft, **When** a message "c" arrives from another window and the user presses Up, then Down, then Down, **Then** the field shows "a", "b" and the empty draft; **and when** they then press Up, **Then** it shows "c".

---

### User Story 3 - Arrows keep their other jobs (Priority: P1)

A user writing a prompt of several lines moves the caret with Up and Down, as in any text field. The slash command list keeps the arrows while it is open.

**Why this priority**: Breaking caret movement would make the field worse for everybody who writes long prompts.

**Independent Test**: Write a three-line draft, press Up from the last line, and check that the caret moves and the text stays.

**Acceptance Scenarios**:

1. **Given** a three-line draft with the caret on the last line, **When** the user presses Up twice, **Then** the caret moves to the first line and the text does not change; **and when** they press Up again, **Then** the newest sent message is shown.
2. **Given** a draft without line breaks that wraps over several displayed lines, with the caret on the last of them, **When** the user presses Up, **Then** the caret moves up a line and the text does not change.
3. **Given** a recalled message of three lines in which the user has moved the caret to the first line, **When** they press Down, **Then** the caret moves down a line and the text does not change.
4. **Given** the slash command list is open, **When** the user presses Up or Down, **Then** the highlight moves and the text does not change.
5. **Given** the last message sent was `/compact`, **When** the user presses Up twice, **Then** `/compact` is shown with the command list closed, and the second press shows the message before it.
6. **Given** an IME is composing in the field, **When** the user presses Up or Down, **Then** the history does not move.
7. **Given** sent messages exist and the field is empty, **When** the user presses Up with Shift, Ctrl, Alt or Meta held, **Then** no message is recalled.

### Edge Cases

- **IME**: arrows pressed while composing choose among the IME's candidates; the history does not move.
- **Modifiers and selection**: Shift, Ctrl, Alt or Meta with an arrow, or an arrow while text is selected, does what it did before this feature.
- **Where a line wraps**, one caret position is both the end of a line and the start of the next, and a browser does not say which. There Up and Down always move the caret first; the press after that acts on the history if the caret is then on the first (last) line. The start and the end of the text are never such a place.
- **Repeats**: the same text sent several times in a row is one step.
- **Texts nobody sent**: the kinds listed under *Terms* appear in the transcript in the user's name although the agent or its CLI wrote them. They are not in the history.
- **A message too long for the transcript to show whole** is left out, even when it was sent from this composer, so that a cut text is never sent again by mistake.
- **A message arrives while browsing** (another window, another member, a coordinator): what the field shows and the next steps do not shift. The new message is there the next time the user starts browsing.
- **Sending in progress**: between Send and the answer, Up and Down leave the text alone, so that a refused prompt is still in the field.
- **Disconnected, or the transcript ended**: the messages the client already holds can still be recalled; sending stays unavailable as today.
- **Transcript not loaded yet**: Up does nothing.
- **Large editor and slash command list while browsing**: text put in the field by either is an edit to the recalled message, as if typed (FR-008).
- **Browsers**: Chromium, Firefox and Safari move the caret differently when there is no line above or below. The history behaves the same in all three.

## Requirements *(mandatory)*

### Functional Requirements

- **FR-001**: With the keyboard in the prompt field, Up MUST show the next older message of the history and Down the next newer one, ending on the draft. Past the oldest message, and past the draft, the text MUST NOT change.
- **FR-002**: The history MUST hold the text, exactly as sent, of every message sent to this session that its transcript holds whole. It MUST NOT hold messages of another session, or any text nobody sent (*Terms*). Equal neighbours count as one.
- **FR-003**: A message sent from this composer, short enough for the transcript to hold whole, MUST be the newest in the history from the moment the field empties, even if the transcript does not show it yet, and MUST NOT appear twice once it does.
- **FR-004**: The history MUST be available after a reload as soon as the transcript has loaded.
- **FR-005**: Up MUST act on the history only when nothing is selected and the caret is on the first line; Down only while browsing, when nothing is selected and the caret is on the last line. An empty field counts as both. A caret where a displayed line wraps counts as on neither (*Edge Cases*). In every other case, except the one FR-006 names, the caret MUST move as it did before this feature.
- **FR-006**: Each step MUST put the caret at the end of the text shown. Until the user edits the recalled message or moves the caret in it after that step, Up and Down MUST keep stepping through the history whatever its number of lines. A restored draft is not a recalled message: once it is back, FR-005 applies to it.
- **FR-007**: The draft MUST be kept while browsing and restored unchanged when Down returns to it. Browsing MUST NOT add, remove or change attached pictures; whatever is sent while browsing takes the attached pictures with it, as any send does.
- **FR-008**: An edit to a recalled message MUST be kept while the user steps to other messages and back, until browsing ends. It MUST NOT change the message in the transcript.
- **FR-009**: Sending while browsing MUST send the text shown. Once it is accepted, browsing ends and the kept draft is dropped with it; if it is refused, the text stays in the field and the draft can still be reached with Down.
- **FR-010**: The arrows MUST NOT act on the history while the slash command list shows commands, while an IME is composing, while a modifier key is held, or while a message is being sent.
- **FR-011**: A text put in the field by the history MUST NOT open the slash command list; typing afterwards opens it as usual.
- **FR-012**: The messages shown while browsing MUST NOT shift when other messages arrive.
- **FR-013**: The user guide and the client's shortcut sheet MUST name the two keys and what they do.

### Key Entities

- **History**: the ordered texts sent to one session, derived from its transcript. It is not stored anywhere else.
- **Browsing state**: the draft, the position in the history and the edits made on the way. It lives only while the composer is open; it does not survive a reload or a switch to another session, as the draft does not today.

## Success Criteria *(mandatory)*

### Measurable Outcomes

- **SC-001**: From an empty field, any of the last 10 messages sent can be put back in it with at most 10 key presses and without the pointer.
- **SC-002**: In every acceptance scenario of User Story 2, the text and the pictures of the draft are the same before and after browsing.
- **SC-003**: Every acceptance scenario gives the same result in Chromium, Firefox and Safari.
- **SC-004**: With 1,000 messages in the history, a press of Up shows its message with no delay a user can notice (under 100 ms).

## Assumptions

- A transcript does not say who sent a message, so the history includes what another member or a coordinator sent to the same session. This matches what the user sees in the transcript.
- Texts nobody sent are recognised by the forms listed under *Terms*, since the transcript carries no mark for them. Another text the CLI writes in the user's name, in a form not listed, can appear in the history. No server change is part of this feature.
- If the transcript is reopened before it shows a prompt just sent, and the same text was sent earlier too, that prompt can be missing from the history until it appears there (an exception to FR-003). The same holds for a prompt the transcript does not show yet while it shows one sent after it.
- A message whose line breaks were sent as CR LF is shown with plain line breaks, as a text field turns them into (FR-002 "exactly as sent" otherwise holds).
- A message of the user's own that starts with one of the listed forms is left out of the history, even when sent from this composer (an exception to FR-003).
- Someone who may only view a session has no composer, so nothing changes for them.
- Sending a recalled message gives up the draft typed before it (FR-009), as a shell does.

### Out of Scope

- Searching the history (Ctrl+R), and choosing from a list of past messages.
- Recalling attached pictures.
- History in the large editor or in any other text field.
- Keeping an unsent draft across a reload or a switch of session.
- An on-screen control for touch-only devices without arrow keys.
