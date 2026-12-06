# Feature Specification: Web client: finish desktop parity follow-ups

**Feature Branch**: `claude/project-thread-sz5kvf`

**Created**: 2026-12-06

**Status**: Draft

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

1. **Given** a project, **When** the sidebar lists its default worktree, **Then** the row reads
   "default worktree" (Polish equivalent in pl), not the project name. (M1)
2. **Given** a session in a non-default worktree is open or just started, **When** the sidebar
   renders, **Then** that worktree is expanded and the session shown selected; other non-default
   worktrees stay collapsed. (M1)
3. **Given** a viewport under 600 px, **When** the user picks a worktree in the modal drawer and
   the drawer closes, **Then** the new-session button opens on that worktree. (M1)
4. **Given** `?session=<id>` names a session absent from the first snapshot, **When** later
   snapshots include it, **Then** it is selected and was never dropped. (M1)

### User Story 2 - Switching sessions keeps terminals (Priority: P2)

1. **Given** a session with a live terminal, **When** the user opens another session and returns,
   **Then** the terminal and its text are still there. (M2)
2. **Given** a dialog is open over a terminal, **Then** no terminal text draws above its
   backdrop. (M2)
3. **Given** a terminal refusal with a code, **When** the daemon needs an update, **Then** the
   client shows a needs-update note, not "Connection lost". (M2)

### User Story 3 - Navigation and settings gaps (Priority: P3)

1. **Given** the settings route on a narrow viewport, **Then** it offers a drawer to navigate. (M3)
2. **Given** a `Choice` control, **Then** it exposes its checked state to assistive tech. (M3)
3. **Given** the daemon's editability is unknown, **Then** the start-script group offers no Edit. (M3)
4. **Given** a session started from an issue, **Then** the first-prompt prefill substitutes
   `{issue_body}`. (M3)
5. **Given** no daemon online, **When** the user presses Alt+N, **Then** the shortcut is handled
   without error; typed `?` and Alt+N inside a terminal reach the terminal. (M3)

### User Story 4 - Transcript accuracy (Priority: P3)

1. **Given** the CLI crashed mid-turn, **Then** no subagent is shown as running. (M4)
2. **Given** a background subagent, **Then** it is not shown finished before it is. (M4)
3. **Given** a prefilled prompt equal to the existing one, **Then** it is not duplicated. (M4)

## Requirements *(mandatory)*

### Functional Requirements

- **FR-001**: The default worktree row MUST read "default worktree" in en and pl (M1).
- **FR-002**: The worktree of the open or just started session MUST be expanded in the sidebar (M1).
- **FR-003**: A worktree picked in the modal drawer MUST persist after the drawer closes (M1).
- **FR-004**: A `?session=` id absent from the first snapshot MUST NOT be dropped (M1).
- **FR-005**: Switching sessions MUST NOT remount kept terminals (M2).
- **FR-006**: Terminal text MUST NOT draw above a dialog backdrop (M2).
- **FR-007**: Terminal refusals MUST carry `{code, reason?}`; needs-update shows a needs-update
  note; transcripts are keyed by session id (M2).
- **FR-008**: The settings route MUST have a drawer; `Choice` MUST expose `aria-checked`; Edit
  appears only once editability is known (M3).
- **FR-009**: `{issue_body}` MUST be substituted in the first-prompt prefill; Alt+N and `?` keys
  behave per User Story 3 (M3).
- **FR-010**: Subagent state MUST be accurate after a crash and for background subagents; the
  prefill duplicate check MUST work; unused `attentionSessions` is removed (M4).
- **FR-011**: Every new string MUST be in both `en.json` and `pl.json`; every milestone MUST ship
  an e2e test that fails without its change.

### Key Entities

- **Worktree row**: sidebar entry of a project's worktree, default or not.
- **Session selection**: the `?session=` id plus the worktree it lives in.

## Edge Cases

- No worktrees or sessions: empty states unchanged.
- Several sessions start concurrently in different worktrees: only the open session's worktree is
  auto-expanded; user collapse choices survive until the open session changes.
- A project literally named "default worktree": the row still reads the label.
- Browsers: behaviour identical in Chromium and Firefox; Alt+N matched on the physical key.
- Daemon offline or `?session=` never appears: the client shows its existing not-found state.

## Out of Scope

- Session start on the kind stack (#2190 / PR #2191).
- Desktop app features not listed in the issue.

## Success Criteria *(mandatory)*

- **SC-001**: In the e2e flow create-worktree, start-session, the selected session is visible under
  an expanded worktree whose default sibling reads "default worktree".
- **SC-002**: Each milestone's e2e test fails on the pre-change code and passes after.
- **SC-003**: No hard-coded user-facing string is added outside the i18n catalogs.
