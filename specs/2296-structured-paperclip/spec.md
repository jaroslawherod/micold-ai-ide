# Feature Specification: Structured mode, Paperclip-style

**Feature Branch**: `claude/project-thread-v88w7g`

**Created**: 2026-12-09

**Status**: Closed 2026-12-09 — shipped in PRs #2303, #2304, #2307, #2308, #2315 and the close PR

**Input**: User description: "redesign structured mode to be more user friendly make it look more like paperclip" (issue #2296)

Mockups: [mockups/current.png](mockups/current.png) (today) and [mockups/intended.png](mockups/intended.png) (intended; composer after the user's reference screenshot). Both are static HTML in `mockups/`, drawn from the current code and this spec. They show layout and hierarchy, not final colours: colours stay on the app's theme tokens.

## User Scenarios & Testing *(mandatory)*

### User Story 1 - Read the session as a conversation (Priority: P1)

A structured session's transcript reads like a chat: my prompts sit apart from the agent's replies, each reply is plain readable text, and the "You / Assistant · Tool call" caption lines are gone.

**Why this priority**: today every entry carries a small role caption and looks the same, so the eye has no landmarks. This is most of what "user friendly" means here.

**Independent Test**: open a mock session with a prompt, a reply and a tool call; the prompt and the reply are visibly distinct and no role caption text ("You", "Assistant") is drawn on them.

**Acceptance Scenarios**:

1. **Given** a transcript with a user entry and an assistant text entry, **When** it is shown, **Then** the user entry is in an end-aligned bubble and the assistant entry is start-aligned beside an avatar mark, each exposing an accessible name for its role.
2. **Given** consecutive assistant entries (text, tool calls), **When** shown, **Then** they form one group under one avatar, not one avatar each.
3. **Given** a right-to-left locale, **When** shown, **Then** the alignment mirrors.

---

### User Story 2 - Tool calls as compact cards (Priority: P1)

A tool call and its result show as one collapsed card: tool name, a one-line summary of its input, and a status mark (running, done, failed). Opening it shows the input and the result as written.

**Why this priority**: tool calls are most of a transcript; today each call and each result is two "Show details" lines with no hint of what ran.

**Independent Test**: push a tool call, then its result, through the mock; one card appears, running then done; it opens to the details.

**Acceptance Scenarios**:

1. **Given** a tool call with no result yet, **When** shown, **Then** its card shows a running mark; **When** the matching result arrives, **Then** the same card shows done, or failed when the result is an error.
2. **Given** a collapsed card, **When** the user opens it, **Then** the input and the result are shown in monospace, and a truncated result says so.
3. **Given** a result whose call is not drawn (older than the window), **When** shown, **Then** it is a card of its own, never dropped.

---

### User Story 3 - A run header that says what is going on (Priority: P2)

The top of the session shows the session title with a status pill (running, idle, waiting for your answer, ended, disconnected; idle added by BUG-2514) and one line of figures: tokens, cost, tool-call count, subagents.

**Why this priority**: state and cost are now a faint line at the top of the scroll; useful but not blocking reading.

**Independent Test**: in the mock, a live session with a turn in progress shows "Running" and one without shows "Idle" (BUG-2514); a pending permission prompt changes it to "Needs your answer"; a closed transcript shows "Ended".

**Acceptance Scenarios**:

1. **Given** a live transcript, **When** shown, **Then** the header holds the status pill and the usage figures and stays visible while the transcript scrolls.
2. **Given** a held permission prompt, **When** shown, **Then** the pill reads "Needs your answer".
3. **Given** a lost or refused connection, **When** shown, **Then** the pill and the existing notice both say so.
4. **Given** a live transcript of a session with no turn in progress (finished, or restored after a daemon restart or resume) and no held prompt, **When** shown, **Then** the pill reads "Idle", not "Running" (BUG-2514).

---

### User Story 4 - A calmer composer (Priority: P2)

The composer is one bar, modelled on [mockups/reference-composer.png](mockups/reference-composer.png): a round "+" button at the start (opens a menu: attach file, slash commands, mode, effort, expand editor), a wide fully rounded pill text field with placeholder text, a row of quiet icon buttons inside the pill at its end (attach file, slash commands, expand editor), and outside the pill at its end a split Send button: the send arrow, with a small dropdown chevron for send options beside it only when more than one option exists (today only "Send", so the chevron is hidden). "Show raw events" moves out of the transcript's top into a "Raw events" toggle in the header.

**Why this priority**: the composer works; this is polish and consistency.

**Independent Test**: type and send a prompt by Enter; attach, expand, slash commands, mode, effort and Send still work from the new layout.

**Acceptance Scenarios**:

1. **Given** the composer, **When** shown, **Then** it has the round "+" button, the pill field, the in-pill icon buttons and the split Send button in that order, each icon with an accessible name and tooltip, and the send hint shown only while the input is focused.
2. **Given** the "Raw events" header toggle, **When** toggled, **Then** the transcript reopens with raw lines as before.
3. **Given** the Send button, **When** only one send option exists (today), **Then** the chevron is hidden and the arrow sends as before; **Given** a second option is added later, **Then** the chevron opens a menu of the options.

---

### User Story 5 - Subagent runs and permission prompts in the flow (Priority: P3)

A subagent run shows as a group line ("Explore · 14 entries · running") that folds open; a permission prompt shows as an attention-coloured card on its tool call.

**Why this priority**: it restyles what exists; behaviour is already tested.

**Independent Test**: the existing background-subagent and permission scenarios pass, and the group line and the card carry the new look.

**Acceptance Scenarios**:

1. **Given** a run with entries, **When** folded, **Then** its group line shows type, entry count and running or ended state, and its permission prompts remain visible.
2. **Given** a held prompt, **When** shown, **Then** the card is visually distinct from ordinary tool cards and its buttons keep their names.

---

### Edge Cases

- Empty transcript, opening, disconnected, refused, closed: each keeps its notice and shows under the new look, with no avatar.
- A transcript of thousands of entries: the 200-entry window ("Show earlier entries") and follow-bottom behaviour are unchanged; cards must not make opening slower than today (#2249).
- Long tool input or result, very long unbroken lines, and non-Latin text: a card summary truncates on one line; the open card wraps or scrolls, never widens the pane.
- Thinking and raw entries: shown as muted, collapsed notes; raw entries only with the raw toggle.
- Two sessions open in two panes or tabs (Principle II): each header and card state is its own.
- Duplicate tool-call blocks (the agent repeats a block) and results without calls: one card, no duplicates.
- Chromium, Firefox, WebKit (Principle VI): layout, focus and truncation match; phone width keeps a bubble at most 90% wide.
- Light, dark and high-contrast themes; pseudo-locale and a long Polish string do not clip a status pill or a card summary.

## Requirements *(mandatory)*

### Functional Requirements

- **FR-001**: Entries MUST be drawn as a conversation: user entries end-aligned in a bubble, assistant entries start-aligned in a group with one avatar mark per run of consecutive assistant entries, without role caption lines. Each keeps an accessible role name.
- **FR-002**: A tool call and its result MUST be one card with the tool name, a one-line input summary and a status (running, done, failed), collapsed by default, openable to the input and result in monospace. An AskUserQuestion call MUST be drawn as a question card, not a tool row and never as JSON: the same card as its permission prompt (header chip, text, selectable option chips with descriptions, single and multi select, Answer and Decline) while a prompt for the call is pending, one card and not a row plus a card; with no pending prompt the same card read-only, saying "Awaiting your answer" while running, "No answer" once its turn ended, and its result text once there is one (BUG-2487).
- **FR-003**: A result with no drawn call, and a call that never gets a result, MUST still be shown. A call with no result that a turn outcome follows (a restart or resume, an interrupt) MUST read as "no result", never as running (BUG-2487).
- **FR-004**: The session MUST show a header with title, a status pill (running, idle, needs your answer, ended, disconnected) and usage figures (tokens, cost, tool calls, subagents); it MUST stay in view while the transcript scrolls. "Running" MUST mean a turn is in progress: the session's state in the client's snapshot is `working`; a live session in any other state with no held prompt reads "idle" (BUG-2514).
- **FR-005**: The composer MUST have, in order: a round "+" menu button, a fully rounded pill input with in-pill icon buttons (attach file, slash commands, expand), and a split Send button (send arrow, plus a send-options chevron only when more than one option exists); [mockups/reference-composer.png](mockups/reference-composer.png) is a reference for the look only. The send options are those the client API exposes today: only "Send" (the daemon queues a message sent while a turn is open). The daemon has `TurnInterrupt` and queue-release messages, but the client API calls neither, and FR-012 forbids a protocol or orchestrator change, so "Interrupt and send" and "Send queued" are out of scope. The chevron therefore MUST be hidden whenever only one option exists (today: always) and shows when a second option is added later; mode and effort move into the "+" menu; every existing composer behaviour (Enter to send, Alt+Enter, command list, pictures, drop, large editor, refusals, failures) MUST be unchanged.
- **FR-006**: "Show raw events" MUST become a "Raw events" toggle in the header with the same effect.
- **FR-007**: Subagent runs MUST show as a group line (type, entry count, state) that folds open, with permission prompts visible while folded; a permission prompt MUST be an attention-styled card whose actions are unchanged.
- **FR-008**: Every new or changed string MUST be a catalog message in every shipped locale; nothing is hard-coded, and layout MUST mirror in right-to-left locales.
- **FR-009**: All colours, radii and spacing MUST come from the theme tokens, in light, dark and high-contrast; status MUST never rely on colour alone (an icon or word accompanies it).
- **FR-010**: Everything MUST be keyboard-operable with a visible focus ring; cards and the pill have accessible names and states (expanded, busy).
- **FR-011**: The stream, window, follow-bottom, merge and spawn-tree logic MUST NOT change; the redesign is presentation over the same entries. Existing `testID`s on transcript, composer and prompt elements MUST keep working.
- **FR-012**: The settings screens MUST NOT be touched (issue #2277 owns them), and no protocol, daemon or orchestrator change is made.
- **FR-013**: Every milestone MUST ship Playwright e2e tests (mock build) for what it changes, passing in Chromium, Firefox and WebKit, and update `e2e/screenshots` where the visual pass covers the view.

### Key Entities

- **Conversation group**: consecutive entries of one role, drawn under one avatar.
- **Tool card**: a call joined to its result by tool-use id, with a status of running, done or failed.
- **Run status**: running, idle, needs your answer, ended or disconnected, derived from the connection, the held prompts, the transcript's end and the session's state (BUG-2514).

## Success Criteria *(mandatory)*

### Measurable Outcomes

- **SC-001**: In a 30-entry mock transcript with 10 tool calls, the transcript shows 10 cards and 0 "Show details" caption lines, and at most 1 avatar per run of consecutive assistant entries.
- **SC-002**: A user finds the session's state, cost and the pending question from the header alone, without scrolling, in every screenshot of the visual pass.
- **SC-003**: Opening a 2,000-entry transcript takes no longer than today (the #2249 e2e budget still passes).
- **SC-004**: No axe-style accessibility violation (names, contrast of text and status) is added in light, dark and high-contrast.
- **SC-005**: All existing transcript, composer, permission and subagent e2e tests pass unchanged apart from selectors for removed caption text.
- **SC-006**: Every new message exists in `en` and `pl` and the pseudo-locale e2e passes.

## Assumptions

- **A1 (Paperclip reading)**: the prompt does not say which Paperclip parts to copy. "Paperclip" is read as the open-source `paperclipai/paperclip` agent-orchestration web app. Its README has no UI description, so "look like Paperclip" is read as the common look of such a run view: a status header, a chat-style transcript, compact collapsible tool-call cards, quiet neutral surfaces and clean typography. We copy no assets, logo or code. The mockups are our reading; see A7.
- **A2**: "Structured mode" is the structured-session transcript and its composer (`features/transcript`, the session header in `features/session/SessionContent.tsx`); terminal sessions are out of scope.
- **A3**: the Material 3 theme tokens stay; Paperclip's look is reached with surfaces, borders, radii and layout, not a new palette.
- **A4**: the title, breadcrumb and session menu in `SessionContent` stay; the status pill and figures join them.
- **A5**: no new data is needed: tool name and input come from the existing entry text, and the card's status from call and result entries; if the entry text does not allow a one-line summary, the card shows the tool name alone.
- **A6 (composer reference)**: the user supplied a dark composer screenshot ("make it more look like this"). Mapping to Micold: "+" = menu (attach file, slash commands, mode, effort, expand); upload icon = attach file; "/" icon = slash command list; expand = large editor; Send dropdown = send options, limited to what the client API exposes today (only "Send"; the chevron is hidden, see FR-005). Without a Micold backend, so dropped: text formatting (A), emoji, sticker and record/voice buttons; they may return later as separate issues. The screenshot's colours are the dark theme; the composer still uses theme tokens in every theme.
- **A7 (clarifications resolved by default, no objection from the user)**: Paperclip's run/issue detail view is the model; raw events sit behind a "Raw events" toggle in the header; user messages are end-aligned bubbles.

## Out of Scope

- The settings screens (#2277), the terminal view, overview and sidebar.
- New stream data, protocol or daemon changes, and new agent features (cost limits, task boards, org charts as in Paperclip's orchestration side).
- A new colour scheme or logo.

## Open Questions

None. The three earlier questions are resolved by default in A7.

**Bugfix**: 2026-12-23 — [BUG-2514] The header pill read "Running" for a session with no turn in progress; FR-004 and US3 gain an "idle" status.
