# Feature Specification: Role rules and audit for worktree and session lifecycle commands

**Feature Branch**: `feat/1738_triage-web-lifecycle`

**Created**: 2026-12-08

**Status**: Draft

**Input**: Issue #1738 (part of #1722): the orchestrator refuses worktree and session lifecycle
commands to roles below the required one, and writes each of them to the audit log.

## Context

The orchestrator relays four lifecycle commands from a client to a daemon: **create a worktree**,
**start a session** (in the project or in a worktree), **restart an interrupted task** (which
starts its session again on a restarted daemon) and **stop a session**. Today any signed-in
user whose daemon is visible may send them, a viewer included, and none of them is written to the
audit log (only enrollment, GitHub tokens and upstream credentials are). The orchestrator's role
model (specs/orchestrator/spec.md FR-019) has three roles: owner, operator ("daemons and
sessions") and viewer ("read only"). The web client's lifecycle screens are shipped (#2061, #2198)
and already show the orchestrator's "not permitted" refusal as a message; this feature changes only
what the orchestrator allows and records.

## Clarifications

### Session 2026-12-08

- Q: A worktree creation's client disconnects before the daemon answers (today the socket's
  in-flight create task is dropped with it); is the command still audited? → A: Yes, exactly one
  entry: the outcome is awaited and audited even after the client has gone; if the orchestrator can
  no longer learn it, the entry says "failed". _(agent-resolved: specs/1738-lifecycle-authz-audit/spec.md#SC-003, crates/micold-daemon/src/orchestrator/ws.rs#CreateWorktree)_
- Q: What target does a failed or refused start-session name, when no session exists? → A: The
  daemon and the requested location (project or worktree); the session id is added only when one
  was started. _(agent-resolved: specs/1738-lifecycle-authz-audit/spec.md#FR-005)_
- Q: May an operator stop a session another user started? → A: Yes; the role model has no
  per-user ownership of sessions, operator covers "daemons and sessions". _(agent-resolved: specs/orchestrator/spec.md#FR-019)_

## User Scenarios & Testing *(mandatory)*

### User Story 1 - A viewer cannot change worktrees or sessions (Priority: P1)

An owner invites a colleague as a viewer so they can watch work in progress. The viewer opens the
web client, tries to create a worktree, start a session or stop a running one, and is refused with
a message that says they are not permitted. Nothing changes on the daemon.

**Why this priority**: viewer is the default role of an added user (FR-019); without this rule
every invited user can start and stop work on the owner's machines.

**Independent Test**: connect as a viewer and send each lifecycle command; each is refused as not
permitted and no worktree or session appears or disappears. Connect as an operator and as an owner;
each command is relayed as before.

**Acceptance Scenarios**:

1. **Given** a viewer connected to the orchestrator and a visible online daemon, **When** they
   create a worktree, **Then** the request is refused as not permitted and the daemon creates no
   worktree.
2. **Given** a viewer, **When** they start a session, **Then** it is refused as not permitted and
   no session starts.
3. **Given** a viewer and a running session, **When** they stop it, **Then** it is refused as not
   permitted and the session keeps running.
4. **Given** an operator or an owner, **When** they create a worktree, start a session, restart a
   task or stop a session, **Then** the command is relayed to the daemon as today.
5. **Given** a viewer whose refusal reaches the web client, **When** the client shows it, **Then**
   the user sees the existing "not permitted" message (no client change needed).
6. **Given** a viewer and a task its daemon's restart interrupted, **When** they restart the task,
   **Then** it is refused as not permitted and the task stays interrupted.
7. **Given** a user whose role is changed from operator to viewer while connected, **When** they
   next send a lifecycle command, **Then** it is judged under the new role.

---

### User Story 2 - Lifecycle commands appear in the audit log (Priority: P2)

An owner reviewing the audit log can see who created which worktree, and who started or stopped
which session, on which daemon, and whether it worked.

**Why this priority**: FR-020 of the orchestrator spec requires every change to a session or a
worktree to be audited; it is the record an owner relies on after the fact.

**Independent Test**: as an operator, create a worktree, start a session and stop it; the audit log
holds three new entries naming the actor, the action, the daemon and the worktree or session, and
the outcome. As a viewer, try one; the log holds one entry with the outcome "refused".

**Acceptance Scenarios**:

1. **Given** an operator, **When** a worktree is created, **Then** one audit entry names the actor,
   the action "create worktree", the daemon, project and branch of the new worktree, and the
   outcome "ok".
2. **Given** an operator, **When** a session is started, **Then** one audit entry names the actor,
   the action "start session", the daemon and the new session, and the outcome "ok".
3. **Given** an operator, **When** a session is stopped, **Then** one audit entry names the actor,
   the action "stop session", the daemon and the session, and the outcome "ok".
4. **Given** a viewer, **When** a lifecycle command is refused for their role, **Then** one audit
   entry records it with the outcome "refused".
   An operator's command to a daemon they may not see is likewise recorded as "refused".
5. **Given** an operator, **When** the daemon fails the command (offline, unknown project, git
   error), **Then** one audit entry records it with the outcome "failed" and no entry says "ok".
6. **Given** a session started with an initial prompt, **When** its audit entry is written,
   **Then** the entry does not contain the prompt text.

7. **Given** two operators signed in as different users, **When** each starts a session, **Then**
   the two audit entries name the two users, not only their role.
8. **Given** an operator, **When** they restart an interrupted task, **Then** one audit entry names
   the actor, the action "restart task", the daemon and the task, and the outcome.

### Edge Cases

- The audit log cannot be written (database down): the command's result is still answered to the
  client as it would have been, and the failed write is logged by the orchestrator; a lifecycle
  command is never undone or refused because its audit entry could not be stored.
- A worktree creation runs for minutes (setup): its audit entry is written when the outcome is
  known, not when the request arrives. If the client disconnects first, the entry is still written
  once the outcome is known, or with the outcome "failed" when the orchestrator can no longer learn
  it.
- Order of checks: the role rule comes first, then the existing daemon-visibility rule. A viewer
  learns nothing about a daemon (offline, invisible) beyond "not permitted".
- A lifecycle command from an operator addressed to a daemon they may not see is refused as today
  (daemon visibility), and is audited with the outcome "refused".
- A create-worktree refused because the same connection already has one in flight ("busy") is
  audited with the outcome "refused".
- Two sessions or tabs of the same user send lifecycle commands at once: each command is judged
  and audited on its own; one entry per command.
- Browsers: the refusal and the audit are decided by the orchestrator, so they are the same
  whichever supported browser sends the command.
- Commands other than the four lifecycle ones (sending a prompt, answering a permission, terminal
  input, renaming, project setup, review) keep today's rules; they are not part of this feature.

## Requirements *(mandatory)*

### Functional Requirements

- **FR-001**: The orchestrator MUST refuse create-worktree, start-session, restart-task and
  stop-session from a
  connection whose current role is viewer, with the existing typed refusal "not permitted", and
  MUST NOT relay a refused command to the daemon.
- **FR-002**: The orchestrator MUST relay those four commands from an operator or an owner, subject
  to the existing daemon-visibility rule.
- **FR-003**: The role rule MUST be checked against the connection's role at the time of each
  request, so a role change takes effect on the next command without reconnecting.
- **FR-004**: The role rule MUST be applied before the daemon-visibility rule, so a refused viewer
  is told only "not permitted".
- **FR-005**: Each create-worktree, start-session, restart-task and stop-session MUST append exactly
  one audit entry naming the actor, the action, the target (daemon plus the worktree's project and
  branch, the session — or, when none was started, the requested project or worktree — or the
  task) and the outcome: ok, refused (by role, by daemon visibility, or
  busy) or failed (the daemon or the relay failed it).
- **FR-006**: An audit entry MUST NOT contain a session's initial prompt or any other text the user
  typed.
- **FR-007**: A failure to append an audit entry MUST NOT change the reply to the client or undo
  the command; the orchestrator MUST log the failure.
- **FR-008**: The actor of a lifecycle audit entry MUST name the signed-in user of the connection
  when one is known, and fall back to the connection's role only when no user is known.

### Key Entities

- **Lifecycle command**: create worktree, start session, restart task, stop session; each with the role it
  requires (operator) and the audit action it writes.
- **Audit entry**: the existing append-only record of actor, time, action, target and detail; the
  outcome goes in the detail.

## Success Criteria *(mandatory)*

### Measurable Outcomes

- **SC-001**: For each of the 4 lifecycle commands, a viewer is refused 100% of the time and the
  daemon receives none of the refused commands.
- **SC-002**: For each of the 4 lifecycle commands, an operator and an owner succeed exactly as
  before this feature.
- **SC-003**: Every lifecycle command leaves exactly one audit entry,
  and an owner can tell from the log alone who did what to which worktree or session and whether
  it worked.
- **SC-004**: No audit entry contains the text of a prompt.

## Assumptions

- The required role is operator for all four commands: the role model calls operator "daemons
  and sessions" and viewer "read only" (specs/orchestrator/spec.md FR-019).
- The client API has no delete-worktree or delete-session request today; deleting is out of scope,
  a lifecycle command added later gets the same role rule and audit.
- Refusals of lifecycle commands, whatever their cause, are audited because
  specs/1722-rn-client-k8s/spec.md FR-020 asks for every refusal to be logged; daemon-side failures are audited with the outcome "failed" because orchestrator FR-020
  asks for the outcome.
- Today the orchestrator names a connection's changes by its role only; FR-008 makes lifecycle
  entries name the user. Whether the existing token and upstream entries follow is a plan choice.
- Tests are written and seen failing first (constitution I); that is how the work is built, not a
  requirement of the feature.
- No web client change is needed: it already shows the "not permitted" refusal. The orchestrator
  user guide's description of roles and of the audit log is updated to list these commands
  (constitution VII).
- Hiding lifecycle actions from a viewer in the client (orchestrator spec, story 5 of the composer)
  is a separate client concern and out of scope.
