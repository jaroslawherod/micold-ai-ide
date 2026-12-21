# Feature Specification: Web client - transcript read-only for viewers

**Feature Branch**: `feat/1736_triage-web-live-transcript`

**Created**: 2026-12-08

**Status**: Closed 2026-12-15 — shipped in PRs #2313, #2331, #2586, #2589

**Input**: Issue #1736 (part of #1722, milestone M4b, FR-023 viewer part): "A viewer sees no composer
or changing action in the transcript."

## Background (verified against main, 2026-12-08)

- The live structured transcript, live append, reconnect and windowing are already on main (issue
  triage). Only the viewer part of FR-023 remains.
- The issue says every connection acts as Owner. That is stale: since #1733 `/api/ws` signs the user
  in and keeps their role, refreshed before every request (`ws.rs` `role()`).
- The orchestrator already sends the role: the `auth_ok` frame carries `user.role`
  (`ws.rs`, `serve`). The web client ignores it: nothing under `apps/client/src` or
  `packages/protocol/src` reads it.
- The orchestrator checks the role only for settings writes (`Access::SettingsWrite`, owner), enrollment
  and user management. `Access::Write` requests (send prompt, answer permission, set effort and
  permission mode, end and create session, terminal input, create worktree, review and project
  writes) check only that the daemon is visible (`authz::may_drive`); a viewer is served. Its
  module doc states "D1: finer roles are out of scope"; this feature revises D1 for viewers.
- So the work is new behaviour on both sides, not a verification of existing behaviour.

## User Scenarios & Testing *(mandatory)*

### User Story 1 - A viewer reads a session and cannot change it (Priority: P1)

A viewer opens a structured session. The live transcript, session state and changes are visible.
There is no composer and no control that changes the session or its settings.

**Why this priority**: it is the whole issue and a safety property: roles are meaningless if the UI
offers writes the daemon would accept.

**Independent Test**: sign in with an invited viewer identity against the e2e stack, open a running
structured session, assert the transcript shows and no composer or action is present.

**Acceptance Scenarios**:

1. **Given** a viewer on an open structured session, **When** the transcript is shown, **Then** it
   updates live and there is no prompt composer.
2. **Given** the same view, **When** the user looks for interrupt, stop/end, effort, permission-mode
   and model switches, **Then** none is offered (hidden, or visibly disabled with the reason).
3. **Given** a pending permission prompt in the transcript, **When** a viewer sees it, **Then** it
   is shown as information with no allow/deny controls.
4. **Given** an owner or operator on the same session, **When** they open it, **Then** the composer
   and actions appear exactly as today.
5. **Given** a viewer whose role is raised to operator while connected, **When** the next role
   refresh arrives, **Then** the server notifies the connection and the composer and actions appear
   within 5 seconds, without a reload (and vanish again on a demotion), even if the user sends
   nothing.

---

### User Story 2 - The orchestrator refuses a viewer's changing requests (Priority: P1)

A viewer who bypasses the UI (own socket client) is refused every request that changes sessions.

**Why this priority**: UI hiding is not security.

**Independent Test**: a ws test sends each changing request as a viewer and expects the refusal;
the same requests as operator succeed; read requests as viewer succeed.

**Acceptance Scenarios**:

1. **Given** a viewer connection, **When** it sends a session-changing request (send prompt,
   answer permission, set effort, set permission mode, end/create/rename session, terminal
   input/resize, create worktree, project, daemon, review, settings and setup writes), **Then** it
   gets `error {code: "forbidden"}` and nothing runs.
2. **Given** a viewer, **When** it sends a read request (list, subscribe, read session, open and
   close transcript, close terminal/setup, report view), **Then** it is served.
3. **Given** an operator or owner, **When** it sends the same writes, **Then** behaviour is
   unchanged (daemon visibility check still applies).

---

### User Story 3 - Viewer behaviour is covered by a browser test (Priority: P2)

**Independent Test**: a Playwright spec in `apps/client/e2e/stack/` signs in as an invited viewer
and as an owner and compares what the transcript offers.

**Acceptance Scenarios**:

1. **Given** the e2e stack with a running structured session, **When** a viewer signs in and opens
   it, **Then** the transcript is visible, and composer and actions are absent.
2. **Given** the same session, **When** an owner signs in, **Then** they are present.

### Edge Cases

- Role not yet known (before `auth_ok`, or an older orchestrator that omits it): the client treats
  the user as a viewer (fail closed) until the role arrives.
- Role changes mid-session (demotion): the connection already refreshes the role per request; the
  client learns the new role and hides controls; a request in flight is refused `forbidden`.
- A viewer's attempt through a keyboard shortcut or deep link to an action: no effect and no
  request sent.
- Multiple sessions or tabs for one viewer: each follows the role it was told.
- Viewer refused by the daemon (stale UI): the existing error surface shows the refusal; no crash.
- A viewer's own view-state reports (`report_view`, classified Write today) must not break reading:
  see FR-006.
- Browser differences: behaviour is identical in the supported browsers; controls are absent from
  the DOM, not only visually hidden, so assistive tech does not announce them.

## Clarifications

### Session 2026-12-08

- Q: Is `report_view` (a Write kind in `classify.rs`) refused for a viewer? -> A: No, exempt per FR-006: it only records the viewer's own view state and reading must keep working. _(agent-resolved: crates/micold-core/src/client_api/classify.rs, spec.md#FR-006)_
- Q: What role does the client assume before `auth_ok` or when the role is missing or unknown? -> A: Viewer (fail closed), per FR-002. _(agent-resolved: spec.md#FR-002, ws.rs `auth_ok` carries `user.role`)_
- Q: Is `open_terminal`/`get_startup_script` readable by a viewer? -> A: No; both are Write in `classify.rs` (terminal is how a session is driven; script text may hold secrets), so they stay refused per FR-006. _(agent-resolved: crates/micold-core/src/client_api/classify.rs#L141-L172)_
- Q: How is a role change pushed to the client? -> A: Deferred to the plan (Assumptions); the requirement is SC-004 (within 5 s, no user action). _(agent-resolved: spec.md#Assumptions)_

## Requirements *(mandatory)*

### Functional Requirements

- **FR-001**: The client MUST know the signed-in user's role from the server on connect, and be
  told when it changes while connected, so the UI can show or hide controls from it.
- **FR-002**: Until the role is known, or when it is unrecognised, the client MUST behave as a
  viewer.
- **FR-003**: For a viewer the transcript view MUST NOT show the composer.
- **FR-004**: For a viewer the web client MUST NOT offer any control whose request FR-006 refuses:
  interrupt, stop/end, rename, effort, permission-mode and model switches, allow/deny on a
  permission prompt, review edits and send, restart task, dismissing the env notice, session/worktree/project/daemon
  creation and removal, settings writes, and the terminal and setup panes (a read-only notice
  stands in for a terminal session).
- **FR-005**: For an owner or operator the transcript, composer and actions MUST behave as before.
- **FR-006**: The orchestrator MUST refuse a viewer's `Access::Write` request with `error {code:
  "forbidden"}` before it runs, except this viewer-allowed set: `open_transcript`,
  `close_transcript`, `close_terminal`, `close_setup`, and `report_view`
  (reading the transcript and the viewer's own view state); `dismiss_env_notice` changes shared state and is refused. `open_terminal`, `terminal_input`,
  `terminal_resize`, `open_setup`, `get_startup_script` and every other Write kind are refused.
- **FR-007**: The orchestrator MUST keep serving every read request and the viewer-allowed set to a
  viewer. US2, FR-006, FR-007 and SC-002 use this one list.
- **FR-008**: The role check MUST use the role as of the request (the existing per-request
  refresh), so a demotion takes effect on the next request.
- **FR-009**: Owner, operator and viewer MUST each be verified against every request kind the
  orchestrator refuses or allows for viewers, by automated tests.
- **FR-010**: A Playwright test MUST cover a viewer connection against the e2e stack, and an owner
  for contrast.

### Key Entities

- **Role**: owner, operator, viewer (existing). Viewer is read only; operator and owner may drive
  sessions.
- **Caller role (client)**: the role the connection was granted, observable by the UI.

## Success Criteria *(mandatory)*

### Measurable Outcomes

- **SC-001**: In the browser test, a viewer's open session shows 0 composer inputs and 0 changing
  controls (every control of FR-004), and the live transcript still updates.
- **SC-002**: 100% of requests classified as session-changing are refused for a viewer in the
  orchestrator test, and 0 read requests are.
- **SC-003**: An owner's and operator's session view is unchanged: existing composer and action
  tests pass unmodified.
- **SC-004**: A role change reaches the open view within 5 seconds, without a reload or a user action.

## Assumptions

- Operators keep today's full session-driving access; only viewers are restricted. Owner-only
  checks that already exist are untouched.
- The role the server holds for the connection is the source of truth; the notification
  mechanism is a planning decision. Viewers cannot watch terminal sessions or setup output: a
  terminal is how a session is driven (`classify.rs`), so this stays refused; a read-only terminal
  view is a possible follow-up.
- Creating sessions and worktrees counts as changing (Write) and so is refused for a viewer; the UI
  hides those entry points too where they sit in session views.
- Out of scope: per-daemon grants, role administration UI (done in #1733), the React Native client,
  new transcript features (done), desktop app (retired).
