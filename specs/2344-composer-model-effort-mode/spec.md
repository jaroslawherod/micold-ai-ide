# Feature Specification: Composer model, effort and permission controls

**Feature Branch**: `feat/2344_web-client-composer-needs-model-selection-effort`

**Created**: 2026-12-10

**Status**: Draft

**Input**: Issue #2344, "Web client: composer needs model selection, effort and permission controls"
(follow-up of #2340, PR #2343). The web client's prompt composer must expose model selection,
reasoning effort and permission mode as visible controls. Today spec 2296 FR-005 puts mode and
effort only inside the "+" menu (chips open in a row below the bar), and the web client has no
model picker: the daemon supports setting a model, but the web client never calls it, and 2296
FR-012 forbids a protocol or orchestrator change. Placement needs a design from the reporter.

**Amends**: [specs/2296-structured-paperclip/spec.md](../2296-structured-paperclip/spec.md) FR-005
(where mode and effort live) and, for this feature only, FR-012 (no client API or orchestrator
change). Every other 2296 requirement stands.

## Clarifications

### Session 2026-12-10

- Q: Where and how should the composer show the Model, Effort and Mode controls (FR-002)? → A: An
  always visible row of three compact chips (Model, Effort, Mode) directly under the pill bar,
  left-aligned, wrapping at narrow widths, with the existing choice-chip look _(decided by user)_

## User Scenarios & Testing *(mandatory)*

### User Story 1 - See and change the model from the composer (Priority: P1)

A user working in a structured session in the web client sees which model the session uses, right
at the composer, and switches it (for example from the CLI default to Opus) without leaving the
transcript. Later turns run on the chosen model; the choice survives a reload and a session
restart.

**Why this priority**: The web client has no way at all to choose a model today; the desktop app
and the daemon already support it. This is the only part of the issue that adds a missing
capability rather than moving an existing one.

**Independent Test**: Open a structured session in the web client, pick "Opus" in the model
control, send a prompt, and confirm the model control shows Opus in a second window's composer
and after a page reload.

**Acceptance Scenarios**:

1. **Given** a structured session on the CLI default model, **When** the user opens the composer,
   **Then** the model control shows "Default" without opening any menu.
2. **Given** the model control, **When** the user opens it, **Then** it offers Default, Sonnet,
   Opus and Haiku, and the session's current choice is marked.
3. **Given** an idle session, **When** the user picks Opus, **Then** the control shows Opus once
   the change is accepted, and the next turn runs on Opus.
4. **Given** a turn is running, **When** the user picks another model, **Then** the choice is
   accepted and applies from the next turn; the running turn is not interrupted.
5. **Given** the session's choice is a model name that is not one of the offered shortcuts (set
   elsewhere, for example in the desktop app), **When** the composer shows, **Then** the control
   shows that name and lists it as the current option.
6. **Given** the CLI refuses the model or the request fails, **When** the user picks it, **Then**
   the composer shows why in the same way as a refused effort or mode change, and the control
   keeps showing the session's actual choice.

---

### User Story 2 - Effort and permission mode visible at all times (Priority: P2)

A user sees the session's reasoning effort and permission mode in the composer without opening the
"+" menu, and changes either one in a single step.

**Why this priority**: Both controls already exist; this story only makes them visible. It removes
the extra step and the hidden state 2296 FR-005 introduced, which the issue reports as the defect.

**Independent Test**: Open a structured session; without touching the "+" menu, read the current
effort and mode, change each, and confirm the session row reflects the change.

**Acceptance Scenarios**:

1. **Given** a structured session, **When** the composer shows, **Then** the effort control and the
   mode control are visible with their current values, with no menu opened.
2. **Given** the mode control, **When** the user picks Bypass, **Then** the existing Bypass
   confirmation appears first, unchanged.
3. **Given** the "+" menu, **When** the user opens it, **Then** it no longer has Mode and Effort
   entries; attach, slash commands and expand stay.
4. **Given** the Auto-unavailable notice shows, **When** the user re-picks the current mode, **Then**
   the request is sent again, as today.

---

### User Story 3 - Changes made elsewhere show at once (Priority: P3)

A user with the same session open in two windows (or in the desktop app and the web client)
changes the model, effort or mode in one; the other window's composer shows the new value without
a reload.

**Why this priority**: Principle II (native multi-session): every client shows the same session
state. Effort and mode already follow the session row; the model must too.

**Independent Test**: Open one session in two browser windows, change the model in one, and check
the other updates within 2 seconds.

**Acceptance Scenarios**:

1. **Given** two windows on one session, **When** the model changes in one, **Then** the other's
   model control shows the new choice without a reload.
2. **Given** a failure message shown for a model change, **When** the model changes from elsewhere,
   **Then** the stale failure message goes away (as the mode control does today).

### Edge Cases

- **Disconnected or closed stream**: all three controls are disabled while the composer is
  disabled, as the effort and mode chips are today.
- **A request in flight**: a control is disabled until its own request answers; the other two stay
  usable.
- **Two clients change the model at once**: the last change the daemon accepts wins, and both
  windows converge on the session row's value.
- **A model the CLI does not know**: the CLI's refusal reason is shown; the session's choice is
  unchanged.
- **A session with no model choice stored** (older sessions): shown as Default.
- **Narrow viewports (phone width) and browser differences** (Principle VI): the controls stay
  reachable and readable at 360 px width in Chromium, Firefox and WebKit; they wrap rather than
  overflow or clip the input.
- **A terminal session**: the composer is not shown for it today; nothing changes there.

## Requirements *(mandatory)*

### Functional Requirements

- **FR-001**: The composer of a structured session MUST show three controls, each displaying its
  current value without opening any menu: model, reasoning effort and permission mode.
- **FR-002**: The controls MUST be an always visible row of three compact chips (Model, Effort,
  Mode, in that order) directly under the pill bar, left-aligned, wrapping onto further lines at
  narrow widths rather than overflowing, with the existing choice-chip look the effort and mode
  chips use today.
- **FR-003**: The model control MUST offer Default (the CLI's own default) and the model shortcuts
  the app already accepts (Sonnet, Opus, Haiku), plus the session's current choice when it is any
  other name. Entering a free-form model name is out of scope.
- **FR-004**: Picking a model MUST set the session's model choice: it persists, applies to later
  turns (deferred past a running turn, never interrupting it), is used on every later launch of
  the session, and is the same choice the desktop app shows for that session.
- **FR-005**: A refused or failed model change MUST show its reason in the composer the way a
  refused effort or mode change does, and the model control MUST keep showing the session's actual
  choice.
- **FR-006**: The session's model choice MUST reach every web client viewing the session, and a
  change from any client MUST show in the others without a reload.
- **FR-007**: The effort and mode controls MUST keep every behaviour they have today (values
  offered, Bypass confirmation, Auto-unavailable re-pick, refusal and failure messages, disabled
  while not connected); only where they are shown changes.
- **FR-008**: The "+" menu MUST drop its Mode and Effort entries; its other entries and every other
  composer behaviour 2296 FR-005 lists (Enter to send, Alt+Enter, command list, pictures, drop,
  large editor, refusals, failures, split Send) MUST be unchanged.
- **FR-009**: The client API MAY change only by adding (a) a request to set a session's model and
  (b) the session's model choice on the session row; the orchestrator forwards the request to the
  daemon's existing set-model handling. No daemon behaviour changes, and no existing request or
  field changes meaning. This replaces 2296 FR-012's "no protocol or orchestrator change" for this
  feature only; 2296 FR-012's settings-screens rule stands.
- **FR-010**: The user guide section on the web composer MUST describe the three controls
  (Principle VII).

### Key Entities

- **Session model choice**: the model a user chose for a session: the CLI default, or a model
  name. Already stored by the daemon per session; this feature makes it visible to web clients and
  settable from them.
- **Offered model**: one option of the model control: Default, one of the app's model shortcuts,
  or the session's current non-shortcut name.

## Success Criteria *(mandatory)*

### Measurable Outcomes

- **SC-001**: From an open structured session, a user changes the model, the effort or the mode in
  at most 2 clicks or taps each, with no menu to open first.
- **SC-002**: A user can read the session's current model, effort and mode at a glance: all three
  are visible in the composer at viewport widths from 360 px up.
- **SC-003**: A model chosen in the web client is still the session's choice after a page reload
  and after the session restarts, in 100% of tries.
- **SC-004**: A change made in one window shows in a second window on the same session within 2
  seconds.
- **SC-005**: Every existing composer behaviour listed in 2296 FR-005 still passes its existing
  tests.

## Out of Scope

- Free-form model name entry, and offering the model list the CLI reports at runtime (the web client
  does not receive it today).
- Model selection for terminal sessions or at session creation.
- Any daemon change, settings screen change (#2277 owns those), or a new send option.

## Assumptions

- The model shortcuts offered are the ones the app accepts today when the CLI reports no models
  (Sonnet, Opus, Haiku); their labels follow the existing effort and mode label style.
- The daemon already persists the model choice per session, defers a change past a running turn,
  and reports a CLI refusal; this feature relies on that behaviour unchanged.
- The desktop app's model picker is unaffected.
- No mockup exists for the controls; the placement and look in FR-002 were decided by the user in
  clarification (2026-12-10).
