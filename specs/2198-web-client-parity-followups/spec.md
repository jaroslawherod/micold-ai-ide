# Feature Specification: Web client: finish desktop parity follow-ups

**Feature Branch**: `claude/project-thread-sz5kvf` (the thread branch the autopilot run for #2198 works on; the spec directory carries the issue number)

**Created**: 2026-12-06

**Status**: Closed 2026-12-06 — shipped in PRs #2200, #2201, #2204, #2212, #2221, #2224. FR-010 partially met: two edge cases open (see below and the ledger's Follow-ups). US4 scenario 3 (prefill once) is a regression guard only: the daemon already sent the prompt once, so no fix shipped.

**Input**: Issue #2198 (follow-ups of #2061 and #2174, *Follow-ups not done* in
`specs/2061-web-desktop-parity/autopilot.md` and `specs/2174-web-client-usability/autopilot.md`).
Owner priority: the flow "create a worktree, start a session in it, make changes and push" works
and is clear first (M1). Explicit owner ask: the sidebar's default worktree row is labelled
"default worktree" instead of repeating the project name. Session start on the kind stack is fixed
by PR #2191 and is out of scope.

Milestone tags (M1-M4) trace each requirement to the issue's milestones.

## Clarifications

### Session 2026-12-06

- Q: Should the default-worktree label also change in the Overview and the picker? → A: Wherever
  the client names the project's default worktree row; one shared label. _(agent-resolved)_
- Q: Does "a worktree picked in the drawer" keep its choice until the user picks another? → A: Yes,
  until the user opens a session elsewhere or reloads. _(agent-resolved)_

## User Scenarios & Testing *(mandatory)*

### User Story 1 - Worktree to session flow is clear (Priority: P1)

A user creates a worktree, starts a session in it, and sees the session selected under that
worktree, which is expanded and labelled so it is distinguishable from the default one.

**Why this priority**: It is the owner's most-used flow and the one that must be clear first.

**Independent Test**: With the mock API, create a worktree, start a session in it, and check the
sidebar.

**Acceptance Scenarios**:

1. **Given** a project, **When** the client shows its default worktree (sidebar, Overview, worktree
   picker), **Then** each place reads "default worktree" (Polish equivalent in pl), not the project
   name. (M1)
2. **Given** a session in a non-default worktree is open or just started, **When** the sidebar
   renders, **Then** that worktree is expanded and the session shown selected; other non-default
   worktrees stay collapsed. (M1)
3. **Given** a viewport under 600 px, **When** the user picks a worktree in the modal drawer and
   the drawer closes, **Then** the new-session button opens on that worktree. (M1)
4. **Given** `?session=<id>` names a session absent from the first snapshot, **When** later
   snapshots include it, **Then** it is selected and was never dropped. (M1)
5. **Given** two sessions start concurrently in different worktrees, **When** the user opens one,
   **Then** only its worktree is auto-expanded; **When** the user collapses it manually, **Then** it
   stays collapsed until the open session changes. (M1)

### User Story 2 - Switching sessions keeps terminals (Priority: P2)

A user moves between sessions without losing terminal state, and dialogs and daemon errors read
correctly.

**Why this priority**: Losing terminal scrollback on every switch breaks the core working loop,
but only after the worktree flow of Story 1 is clear.

**Independent Test**: With the mock API and a mock terminal socket, open a session's terminal, type
text, switch to another session and back, then open a dialog and trigger a needs-update refusal.

**Acceptance Scenarios**:

1. **Given** a session with a live terminal showing text, **When** the user opens another session
   and returns, **Then** the terminal shows the same scrollback and the same process without
   reconnecting. (M2)
2. **Given** a terminal is visible, **When** the user opens a dialog over it, **Then** no terminal
   text draws above the dialog backdrop. (M2)
3. **Given** a terminal connection, **When** the daemon refuses it with a needs-update reason,
   **Then** the client shows a needs-update note, not "Connection lost"; each other refusal reason
   shows its own message. (M2)
4. **Given** two sessions with terminals, **When** the user switches between them, **Then** each
   session shows only its own transcript, never the other's. (M2)

### User Story 3 - Navigation and settings gaps (Priority: P3)

A user can navigate settings on a narrow screen, use assistive tech and keyboard shortcuts, and
start sessions from issues with a complete prefill.

**Why this priority**: Gaps that block some users but not the main flow.

**Independent Test**: With the mock API, load settings at 400 px, inspect `Choice` controls,
simulate an unknown-editability daemon, start a session from an issue, and press the shortcuts.

**Acceptance Scenarios**:

1. **Given** the settings route, **When** the viewport is narrower than 600 px, **Then** a drawer
   button opens a drawer to navigate between settings sections. (M3)
2. **Given** a `Choice` control, **When** assistive tech reads it, **Then** the selected option
   reports checked and the others unchecked. (M3)
3. **Given** the daemon's editability is not yet known, **When** the start-script group renders,
   **Then** it offers no Edit action; **When** editability becomes known and true, **Then** Edit
   appears. (M3)
4. **Given** an issue with a body, **When** the user starts a session from it, **Then** the
   first-prompt prefill contains the issue body in place of `{issue_body}`. (M3)
5. **Given** no daemon online, **When** the user presses Alt+N, **Then** the new-session dialog
   does not open and a toast says no daemon is online. (M3)
6. **Given** a terminal has focus, **When** the user types `?` or Alt+N, **Then** the keys reach the
   terminal and open no help overlay or new-session dialog. (M3)

### User Story 4 - Transcript accuracy (Priority: P3)

A user reads a transcript that shows subagent and prompt state truthfully.

**Why this priority**: Misleading transcript state is confusing but harmless to work already done.

**Independent Test**: With the mock API, feed transcripts with a crashed turn, a background
subagent and a duplicate prefill, and check the rendered state.

**Acceptance Scenarios**:

1. **Given** a subagent is running, **When** the CLI exits mid-turn, **Then** no subagent is shown
   as running. (M4)
2. **Given** a background subagent, **When** its parent turn ends, **Then** the subagent is still
   shown running until it reports finished. (M4)
3. **Given** the composer holds some text, **When** a prefill identical to it arrives, **Then**
   exactly one copy remains. (M4)

## Requirements *(mandatory)*

### Functional Requirements

- **FR-001**: Every place the client names a project's default worktree (sidebar, Overview,
  worktree picker) MUST show the shared "default worktree" label, in en and pl (M1).
- **FR-002**: The worktree of the open or just started session MUST be expanded in the sidebar;
  other worktrees keep their collapse state, and a user's manual collapse is kept until the open
  session changes (M1).
- **FR-003**: A worktree picked in the modal drawer MUST persist after the drawer closes, until the user opens a session elsewhere or reloads (M1).
- **FR-004**: A `?session=` id absent from the first snapshot MUST NOT be dropped (M1).
- **FR-005**: After switching away from a session and back, its terminal MUST show the same
  scrollback, once, and the same process; the stream resumes from where it left off, without
  repeated or lost output (M2). A hidden terminal need not hold its connection open.
- **FR-006**: Terminal text MUST NOT draw above a dialog backdrop (M2).
- **FR-007**: A terminal on a needs-update daemon MUST show the needs-update note and each other
  refusal reason its own message; two sessions' transcripts MUST never mix (M2).
- **FR-008**: The settings route MUST offer a drawer under 600 px; `Choice` MUST report its checked
  state to assistive tech; Edit MUST appear only once editability is known (M3).
- **FR-009**: `{issue_body}` MUST be substituted in the first-prompt prefill. With no daemon
  online, Alt+N MUST open no dialog and show a toast saying so. `?` and Alt+N typed in a focused
  terminal MUST reach the terminal and open no overlay or dialog (M3).
- **FR-010**: After a CLI crash no subagent MUST show as running; a background subagent MUST stay
  running until it finishes; a prefill identical to the composer's text MUST leave exactly one
  copy (M4).
- **FR-011**: Every new string MUST be in both `en.json` and `pl.json`; every milestone MUST ship
  an e2e test that fails without its change.

### Key Entities

- **Worktree row**: sidebar entry of a project's worktree, default or not.
- **Session selection**: the `?session=` id plus the worktree it lives in.

## Edge Cases

- **Open (not handled, follow-up):** a background subagent still shows running when the CLI exits while idle, or when a background call is refused with an error.

- No worktrees or sessions: empty states unchanged.
- Several sessions start concurrently in different worktrees: see User Story 1, scenario 5.
- A project literally named "default worktree": the row still reads the label.
- Browsers: behaviour identical in Chromium, Firefox and Safari/WebKit (Principle VI). Alt+N is
  matched on the physical key (`KeyN`) even where Option produces a dead-key character such as
  "˜" in Safari; the dialog-over-terminal and drawer behaviours hold in WebKit; the e2e tests run
  on all three projects.
- Daemon offline or `?session=` never appears: the client stays on the Overview, as today (a notice only for a session that was listed and then dropped).

## Out of Scope

- Session start on the kind stack (#2190 / PR #2191).
- Desktop app features not listed in the issue.

## Implementation notes (for plan and tasks, not requirements)

- State that must survive a session switch (sidebar expansion, picked worktree, kept terminals)
  lives in stores outside the page, since the router remounts it per `?session=` entry; the
  needs-update note comes from the snapshot's daemon status; transcripts are already keyed by
  session id, so FR-007's second clause is guarded by a test.

## Success Criteria *(mandatory)*

- **SC-001**: In the e2e flow create-worktree, start-session, the selected session is visible under
  an expanded worktree whose default sibling reads "default worktree".
- **SC-002**: Each milestone's e2e test fails on the pre-change code and passes after.
- **SC-003**: No hard-coded user-facing string is added outside the i18n catalogs.
