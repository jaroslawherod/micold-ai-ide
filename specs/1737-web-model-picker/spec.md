# Feature Specification: Web composer model picker

**Feature Branch**: `feat/1737_triage-web-composer`

**Created**: 2026-12-08

**Status**: Draft

**Input**: Issue #1737 (rewritten at triage 2026-12-07), part of #1722: "A model picker in the web
structured-session composer, beside the effort and permission-mode chips. It shows the session's
current model and lists the models the daemon's Claude Code accepts. A change applies to the next
prompt." Same gap as #2250 ("Web client: structured sessions have no model selector").

## Context

The desktop app is retired (#1959); its model switching (feature 943, FR-013 to FR-018) is the
parity target that `specs/2061-web-desktop-parity/` carries for the web client. The daemon already
stores a structured session's model choice, asks a running Claude Code to change model, and reports
the answer. What is missing is everything between the daemon and the person at the web composer:
the web client cannot see a session's model choice, cannot see which models Claude Code offers, and
cannot ask for a change. The rest of the composer (send, paste, permission prompts, slash commands,
effort chip, permission-mode chip) shipped under #2061, #2174, #2198, #2206 and #2208 and is not in
scope.

**Ownership**: this feature owns the gap. #2250 is closed as a duplicate of #1737 when this feature
merges; its extra ask (a model choice when creating a session) is in this feature (FR-012).

**#1736 (read-only viewers)**: not a blocker. The picker follows the same "may act on this session"
rule as the effort and permission-mode chips (FR-008); when #1736 makes the composer read-only for
viewers, the picker follows with no work of its own.

## Clarifications

### Session 2026-12-09

- Q: Does this feature add a model choice to the web New session dialog (#2250's extra ask)? → A: Yes,
  in this feature: the dialog offers Default/`sonnet`/`opus`/`haiku`/a typed name for a structured
  Claude Code session, stored before launch; #2250 closes with this feature (FR-012, SC-005).
  _(decided by user)_
- Q: Should `/model` in the web composer open the picker and `/model <name>` pick? → A: No, left out;
  `/model` and `/effort` are handled together in follow-up #2333 (FR-013). _(decided by user)_
- Q: What does the New session dialog offer, and what happens when Claude Code refuses the picked
  model at the first launch? → A: The dialog offers the shortcut names and a typed name (no session
  exists yet, so no reported list); a refusal at launch is the daemon's existing handling of a stored
  choice, reused unchanged, and shows as in FR-006. _(agent-resolved:
  specs/1737-web-model-picker/spec.md#Edge Cases (No models reported), #Assumptions (feature 943
  reused unchanged); apps/client/src/features/session/NewSessionDialog.tsx:22-90 (structured-only
  options))_

## User Scenarios & Testing *(mandatory)*

### User Story 1 - See and change a session's model (Priority: P1)

A user working in a structured Claude Code session in the web client sees, beside the effort and
permission-mode chips, which model the session uses. They open the picker, choose another model,
and their next prompt is answered by that model, without the session restarting or losing its
conversation.

**Why this priority**: it is the whole of the remaining scope of #1737 and #2250; without it a web
user cannot change model at all.

**Independent Test**: open a structured session in the web client, read the model chip, pick a
different model, send a prompt, and confirm the chip shows the new model and the transcript marks
the change.

**Acceptance Scenarios**:

1. **Given** a structured session whose model choice is Default, **When** its composer is shown,
   **Then** a model chip beside the effort chip reads that the session uses the default model.
2. **Given** a structured session with a chosen model `opus`, **When** its composer is shown,
   **Then** the model chip names `opus`.
3. **Given** an idle running session, **When** the user picks another model, **Then** the chip shows
   the new model once Claude Code accepts it, the transcript shows a marker at that point, and the
   next prompt runs on the new model.
4. **Given** a session in the middle of a turn, **When** the user picks another model, **Then** the
   turn is not interrupted and the change applies from the next turn.
5. **Given** a session that is not running, **When** the user picks a model, **Then** the choice is
   kept and the session's next launch uses it.
6. **Given** the picker is open, **When** the user looks at the options, **Then** they see Default,
   each model Claude Code reported for the session, and a way to type a model name.
7. **Given** the New session dialog for a structured Claude Code session, **When** the user picks
   `opus` and creates the session with a first prompt, **Then** that first prompt runs on `opus` and
   the session's model chip names `opus`.

---

### User Story 2 - A refused model is shown, not swallowed (Priority: P1)

A user picks or types a model Claude Code refuses (an unknown name, one their account cannot use).
They see Claude Code's reason, the chip goes back to the model the session still uses, and the
session keeps running.

**Why this priority**: an acceptance criterion of #1737; a silent refusal leaves the user believing
the next prompt runs on a model it does not.

**Independent Test**: type a model name the CLI refuses and confirm the refusal reason is shown next
to the chip and the chip names the previous model.

**Acceptance Scenarios**:

1. **Given** an idle running session on `sonnet`, **When** the user picks a model Claude Code
   refuses, **Then** the composer shows Claude Code's reason and the chip still names `sonnet`.
2. **Given** a busy session, **When** the user picks a model that Claude Code refuses once the turn
   ends, **Then** the refusal and its reason appear in the transcript and the chip returns to the
   previous model.
3. **Given** the user types a name that is blank, contains whitespace, starts with `-` or is longer
   than 128 bytes, **When** they confirm it, **Then** it is refused before it reaches Claude Code,
   with a message saying why, and nothing changes.
4. **Given** the daemon is unreachable, **When** the user picks a model, **Then** the composer shows
   that the change failed and the chip keeps the previous model.

---

### User Story 3 - Every client sees the change (Priority: P2)

Two windows (or two people) view the same session. A model change made in one shows in the other
without a reload.

**Why this priority**: an acceptance criterion of #1737 and Principle II (multi-session,
multi-client); lower than P1 because a single viewer already gets the full value from Story 1.

**Independent Test**: open the session in two browser contexts, change the model in one, confirm the
other's chip updates.

**Acceptance Scenarios**:

1. **Given** two clients viewing the same session, **When** one changes the model and Claude Code
   accepts it, **Then** the other client's chip shows the new model within 1 second.
2. **Given** two clients pick different models one after another, **When** both are answered,
   **Then** every client shows the same model, the one picked last that Claude Code accepted.

---

### Edge Cases

- **No models reported**: Claude Code has not reported a model list (the session has never launched,
  or the CLI reported no models): the picker offers Default, the shortcut names
  Claude Code always accepts (`sonnet`, `opus`, `haiku`) and a typed name.
- **Chosen model not in the list**: the session's choice is a name the current list does not hold
  (typed earlier, or the list changed): the chip still names it, and the picker shows it as the
  current option.
- **Empty or invalid typed name**: refused in the client with a reason (Story 2, scenario 3); the
  daemon refuses it too if it arrives.
- **Picks in quick succession**: several picks before the first is answered end with every client
  showing the last accepted one (Story 3, scenario 2); a stale answer never overwrites a later pick.
- **Pick while the change is pending**: the chip is disabled while its own change is in flight, as
  the effort chip is.
- **Terminal session**: the composer of a terminal session has no model chip (the composer of a
  terminal session is not this composer); a model change sent for a terminal session through the
  API is kept for its next structured launch and answered with the daemon's existing refusal text.
- **Other agent than Claude Code**: a structured session of another CLI shows no model chip. This is
  new: the composer shows the effort and permission-mode chips for every structured session today,
  and does not know the session's CLI; changing those two chips is out of scope.
- **Daemon offline or restarted**: the chip shows the persisted choice once the session is listed
  again; a pick against an offline daemon fails visibly (Story 2, scenario 4).
- **Viewer without the right to act** (#1736): the chip is shown, read-only.
- **Browsers**: the chip, its menu, the typed-name field and the refusal message behave the same on
  Chromium, Firefox and WebKit (Principle VI), including keyboard use of the menu.
- **Narrow layout (phone)**: the model chip fits the composer's chip row with the effort and
  permission-mode chips, as they do today, without overflowing the composer.

## Requirements *(mandatory)*

### Functional Requirements

- **FR-001**: The composer of a structured Claude Code session MUST show a model chip beside the
  effort and permission-mode chips naming the session's model choice: Default, or the chosen name.
- **FR-002**: Opening the chip MUST offer Default, the models Claude Code last reported for the
  session (or, when it reported none, `sonnet`, `opus` and `haiku`), and a way to type a model name.
  The current choice MUST be marked. A reported `default` entry MUST merge into the Default option,
  never show twice. Each reported model MUST show its display name when Claude Code gave one (else
  its name) and its description when given.
- **FR-003**: Choosing an option MUST send the choice to the session's daemon, which MUST apply it
  from the session's next turn without ending the Claude Code process, interrupting a turn in
  progress, or losing the conversation.
- **FR-004**: The choice MUST be persisted with the session and used on every later launch, as the
  daemon already does for a choice made through MCP or the retired desktop app.
- **FR-005**: An accepted change MUST be shown in every client viewing the session within 1 second
  of Claude Code accepting it, both in the chip and as a marker in the transcript.
- **FR-006**: A change Claude Code refuses MUST leave the session's model unchanged, show Claude
  Code's reason (next to the chip for an idle session's change, in the transcript for a change
  deferred past a running turn), and keep the session running.
- **FR-007**: A typed name that is blank, contains whitespace, starts with `-` or is over 128 bytes
  MUST be refused in the client with a reason, and MUST be refused by the daemon if it arrives.
- **FR-008**: The chip MUST be enabled exactly when the effort chip is (the user may act on the
  session) and disabled while its own change is in flight; a failed request MUST be shown, as the
  effort chip shows its failures.
- **FR-009**: The chip MUST NOT appear for a terminal session or for a structured session of a CLI
  other than Claude Code.
- **FR-010**: When picks race, every client MUST end showing the last pick Claude Code accepted.
- **FR-011**: The web client's mock backend MUST support the model change and model list, so the
  composer's e2e tests run without a daemon.
- **FR-012**: The web New session dialog MUST offer a model choice when it creates a structured
  Claude Code session, beside its permission-mode choice: Default (preselected), `sonnet`, `opus`,
  `haiku`, and a typed name validated as in FR-007. The choice MUST be stored with the session before
  it launches, so its first turn (including a first prompt sent from the dialog) runs on that model.
  The dialog MUST NOT offer it for a terminal session or for another CLI than Claude Code.
- **FR-013**: `/model` is NOT handled by the web composer in this feature: its command list keeps
  leaving out the app's own commands. Handling `/model` and `/effort` together is follow-up #2333.
- **FR-014**: Playwright e2e tests MUST cover: the chip shows the current model; a pick updates it;
  a refusal is shown with its reason and the chip keeps the previous model; a second browser context
  sees the change; a model picked in the New session dialog is the new session's model. They MUST
  run on Chromium, Firefox and WebKit.

### Key Entities

- **Model choice**: what the user chose for a session: Default, or a model name (non-blank, no
  whitespace, not starting with `-`, at most 128 bytes). Persisted with the session; already held by
  the daemon.
- **Reported models**: the models Claude Code listed for the session when it started; each has a
  name the picker offers and may have a display name and a description. Absent until the session's CLI has reported.
- **Model change answer**: accepted (with the model Claude Code resolved) or refused (with Claude
  Code's reason).

## Success Criteria *(mandatory)*

### Measurable Outcomes

- **SC-001**: A user changes a session's model in at most 2 interactions for a listed model (open
  the chip, pick), and in at most 3 for a typed name.
- **SC-002**: After an accepted change, 100% of clients viewing the session show the new model
  within 1 second.
- **SC-003**: 100% of refused changes show the refusal reason to the user who made them; none leaves
  the chip naming a model the session does not use.
- **SC-004**: The e2e scenarios of FR-014 pass on all three browser engines.
- **SC-005**: After this feature merges, #1737 and #2250 can both be closed: no web structured
  Claude Code session lacks a way to choose its model at creation, see it, and change it.

## Assumptions

- The daemon's model switching (feature 943: storing the choice, asking Claude Code, answering,
  restoring a refused deferred choice) is correct and is reused unchanged; this feature carries it to
  the web client.
- The model list is the one Claude Code reports when a session starts; models are not looked up
  anywhere else.
- "The right to send" is whatever enables the effort and permission-mode chips today; #1736 changes
  that rule for all chips at once.
- The model marker in the transcript already exists for the desktop's transcript entries; the web
  transcript shows it if it does not already.
- Labels and messages are added to the web client's message catalog in every shipped language, as
  for the effort chip.

## Out of scope

- Effort and permission-mode chips, send, paste, permission prompts, slash commands (already shipped).
- Model choice for terminal sessions in the web client.
- Model pricing, usage or capability information in the picker.
- Changing the model of another agent CLI than Claude Code.
- Hiding the effort and permission-mode chips for structured sessions of other CLIs.
- `/model` and `/effort` as app commands in the web composer (FR-013; follow-up #2333).
