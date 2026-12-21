# Feature Specification: MCP tools across daemons

**Feature Branch**: `feat/1727_triage-mcp-across-daemons`

**Created**: 2026-12-08

**Status**: Draft

**Input**: Issue #1727, part of epic #1722 ("an orchestrator for every daemon"). The MCP tools list,
read, start and type into the sessions and worktrees of every daemon serving the caller's project,
via the orchestrator; refs are daemon-qualified. The scope never widens beyond the project. Each
daemon has a setting hiding its sessions from other daemons' agents. Confirmations for actions on
another daemon's session reach the user in the app as today. Covers FR-008 and FR-009 of
`specs/orchestrator/spec.md`.

## Background

Each daemon runs its own tool server for the AI sessions it hosts. Today a session's credential
limits every answer to that session's project on that daemon, so an agent in a host session cannot
see, start or type into a session of a container daemon serving the same project. The orchestrator
(issues #1723 to #1726) already knows every daemon, routes requests and aggregates lists with
daemon-qualified refs; this feature lets the tools use it.

## User Scenarios & Testing *(mandatory)*

### User Story 1 - An agent lists and reads sessions of every daemon of its project (Priority: P1)

The user runs one project with worktrees on the host daemon and on a container daemon. In a host
session they ask the agent to resume every interrupted session. The agent lists the sessions of
both daemons, each naming its daemon, and reads the output of any of them.

**Why this priority**: It is the gap that started the epic: "all sessions" silently meant "some
sessions".

**Independent Test**: With a host and a container daemon serving one project, `list_sessions` from a
host session returns the sessions of both, each naming its daemon; `read_session_output` on a
container session returns its output.

**Acceptance Scenarios**:

1. **Given** sessions on a host and a container daemon of one project, **When** an agent calls
   `list_sessions`, **Then** it gets the sessions of both, each naming its daemon, with refs it can
   pass back unchanged to the other tools.
2. **Given** a daemon of the project that is offline, **When** an agent lists sessions, **Then** the
   answer names that daemon as offline instead of leaving its sessions out silently.
3. **Given** a session on another daemon of the project, **When** an agent reads its output or
   details, **Then** it gets them as it would for a session on its own daemon.
4. **Given** the same for worktrees, **When** an agent calls `list_worktrees`, **Then** it gets the
   worktrees of every daemon of the project, each naming its daemon.

---

### User Story 2 - An agent acts on a session of another daemon, with the user's confirmation (Priority: P1)

The agent starts a session and types into a session on another daemon. Any action that asks the
user today asks the user in the app, exactly as for a session on the agent's own daemon.

**Why this priority**: Reading is only half of "resume every session"; acting across daemons must
not weaken the confirmation the user relies on.

**Independent Test**: `send_session_input` to a session on another daemon shows the same
confirmation in the app as to one on the agent's own daemon, and acts only after the user agrees.

**Acceptance Scenarios**:

1. **Given** the user's setting asks for confirmation of input, **When** an agent sends input to a
   session on another daemon, **Then** the app asks the user, with a prompt naming the target daemon,
   and the input reaches the session only after the user agrees.
2. **Given** the user declines or nobody answers, **When** the confirmation ends, **Then** nothing is
   sent and the agent gets the same refusal as for a session on its own daemon.
3. **Given** the caller's daemon is set to "Confirm each send" and the target's daemon to "Auto"
   (or the reverse), **When** an agent sends input across them, **Then** the caller's daemon's
   setting decides, as it governs that agent's access today.
4. **Given** the deciding setting is "Off", **When** an agent reads or types into a session of
   another daemon, **Then** the call is refused with today's error for that setting.
5. **Given** a worktree ref of another daemon, **When** an agent calls `start_session` on it,
   **Then** the session starts on that daemon and the answer carries its daemon-qualified ref.
6. **Given** a session on another daemon, **When** an agent stops, interrupts or deletes it,
   **Then** the action asks for confirmation exactly when the same action on its own daemon would.

---

### User Story 3 - A daemon hides its sessions from other daemons' agents (Priority: P2)

The user does not want agents of other daemons to see the sessions of one daemon (for example a
container with sensitive work). They turn on a setting of that daemon.

**Why this priority**: The widening of scope needs a way back; the user keeps control per daemon.

**Independent Test**: With the setting on for the container daemon, `list_sessions` from a host
session omits its sessions, and `send_session_input` to one of them returns the same `not_found` as
for a session that does not exist.

**Acceptance Scenarios**:

1. **Given** the setting is on for a daemon, **When** an agent of another daemon lists sessions or
   worktrees, **Then** that daemon's sessions and worktrees are not listed.
2. **Given** the setting is on, **When** an agent of another daemon acts on one of its sessions by
   ref, **Then** the answer is `not_found`, indistinguishable from a missing session.
3. **Given** the setting is on, **When** an agent of that same daemon lists sessions, **Then** it
   still sees its own daemon's sessions as before.
4. **Given** the setting is on and the daemon is offline, **When** an agent lists sessions, **Then**
   the daemon is not named (naming it would reveal it).

---

### User Story 4 - The scope stays the caller's project (Priority: P1)

A target in a different project, on any daemon, is out of reach.

**Why this priority**: The widening must not become a leak across projects.

**Independent Test**: A session or worktree of another project, on the agent's daemon or another,
is `not_found` for every tool.

**Acceptance Scenarios**:

1. **Given** a session of another project on another daemon, **When** an agent acts on it by ref,
   **Then** the answer is `not_found`.
2. **Given** daemons serving several projects, **When** an agent lists, **Then** only the sessions of
   its own project appear.

### Edge Cases

- No orchestrator is reachable (a daemon running alone): the tools behave as today, on the agent's
  own daemon, without error; the answer does not claim other daemons were checked.
- A non-hidden daemon goes offline between listing and acting: the action fails with a clear error
  naming the daemon as unreachable; the outcome of a request cut mid-flight is reported as unknown.
  An action on a hidden daemon is `not_found` whether it is online or offline.
- A ref names a daemon the caller's project does not use, or one that does not exist: `not_found`.
- A ref without a daemon qualifier (from an older agent): resolves on the agent's own daemon, as
  today.
- Two sessions with the same local id on two daemons: refs stay distinct through the daemon
  qualifier.
- Several agents on several daemons act on one session at once: the owning daemon serializes them
  in arrival order, as for two windows today.
- Confirmation reaches whatever client windows receive confirmations today; the web client is out of
  scope until M2 to M4, and the app's behaviour does not differ by browser or platform.
- Confirmation while the app is closed or no window holds the project: the action is refused as
  today (`needs_confirmation`), never run silently.
- A daemon that has not been updated cannot join the orchestrator; it is shown as needing an update;
  list answers name it with the reason "needs update" (its opt-out is unknown, so it is always named), and its sessions are
  not listed for others.

## Clarifications

### Session 2026-12-08

- Q: Does the opt-out default to off (visible) or on (hidden)? → A: Off (visible): the issue names
  it an opt-out and the epic's purpose is cross-daemon visibility. _(agent-resolved: specs/orchestrator/spec.md#FR-008, FR-009)_
- Q: Does the opt-out also hide the daemon's worktrees? → A: Yes; FR-007 now covers worktrees, so a
  hidden daemon is never named or inferable. _(agent-resolved: specs/1727-mcp-across-daemons/spec.md#FR-003, FR-007)_
- Q: Whose cross-session setting governs cross-daemon reads and input? → A: The caller's daemon's,
  as it governs that agent's access today (FR-010, US2 scenario 3). _(agent-resolved: specs/1727-mcp-across-daemons/spec.md#FR-010)_

## Requirements *(mandatory)*

### Functional Requirements

- **FR-001** (FR-008): The tools `list_sessions`, `get_session`, `read_session_output`,
  `start_session`, `send_session_input`, `list_worktrees` and the other session and worktree tools
  MUST see and act on the sessions and worktrees of every daemon serving the caller's project.
- **FR-002**: Every session and worktree a tool returns MUST name its daemon, and every ref it
  returns MUST be daemon-qualified so it can be passed back unchanged.
- **FR-003**: A list answer MUST name each daemon of the project it could not ask, and why (for
  example offline), except a daemon hidden by FR-007.
- **FR-004** (FR-008): The scope MUST NOT widen beyond the caller's project: a target outside it, on
  any daemon, MUST be `not_found`.
- **FR-005** (FR-009): An action on a session on another daemon that asks for the user's
  confirmation MUST reach the user in the app, with the same prompt, timeout and refusal outcomes as
  for a session on the agent's own daemon, and the prompt MUST name the target daemon.
- **FR-006**: An action on a session on another daemon MUST run only after the same checks (caller
  authorized, target in scope, confirmation given) as one on the caller's own daemon.
- **FR-007** (FR-009): Each daemon MUST have a setting that hides its sessions and worktrees from
  agents of other daemons. While it is on, those sessions and worktrees MUST NOT be listed, read or acted on by them, an action
  MUST return the same `not_found` as for a missing session, and the daemon MUST NOT be named in
  list answers.
- **FR-008**: The setting of FR-007 MUST NOT change what agents of the daemon itself see, and MUST
  be settable per daemon in its configuration.
- **FR-009**: When no orchestrator is reachable the tools MUST keep today's behaviour on the
  caller's own daemon.
- **FR-010**: The cross-session setting of the caller's daemon (Auto, Confirm each send, Off) MUST
  govern an agent's reads and input to other daemons' sessions, with today's refusal when Off. It is
  independent of FR-007: a session hidden by FR-007 stays `not_found` whatever this setting says.
- **FR-011**: `start_session` on a worktree ref of another daemon MUST start the session on that
  daemon and return a daemon-qualified ref. Creating a worktree stays on the caller's daemon
  (cross-daemon `create_worktree` is out of scope).

### Key Entities

- **Daemon-qualified ref**: `(daemon id, local ref)` of a session or worktree, from the
  orchestrator's contract (#1723).
- **Caller's project**: the project of the calling session, as the orchestrator's catalog names it.
- **Cross-daemon opt-out**: a per-daemon setting hiding that daemon's sessions from agents of other
  daemons.
- **Unreachable daemon note**: a name and reason in a list answer for a daemon that could not be
  asked.

## Success Criteria *(mandatory)*

### Measurable Outcomes

- **SC-001**: From one host session, a single `list_sessions` call returns the sessions of every
  daemon of the project (host and container), so "resume every interrupted session" needs no manual
  step per daemon.
- **SC-002**: In every test of an offline daemon, the daemon is named in the answer; in none is it
  silently missing.
- **SC-003**: With the opt-out on, 100% of list, read and act attempts from other daemons yield no
  session data, and acts yield an answer identical to a missing session's.
- **SC-004**: Every cross-daemon action that asks for confirmation today asks it in the app; none
  runs without it.
- **SC-005**: Zero tool answers contain a session or worktree of another project.
- **SC-006**: The existing tool tests pass unchanged for an agent whose project has one daemon.

## Assumptions

- The orchestrator, daemon links and daemon-qualified refs of #1723 to #1726 exist; this feature
  consumes them and adds no new transport.
- "Same project" is the project as each daemon's catalog names it, until the orchestrator spec
  settles a project id (see `specs/orchestrator/spec.md`, edge cases).
- The opt-out defaults to off (agents of the project see every daemon), because the epic's purpose
  is cross-daemon visibility and the issue calls the setting an opt-out.
- The opt-out applies to sessions and to the daemon's worktrees: a hidden session could be inferred
  from its worktree, and a daemon whose worktrees were listed would be named.
- The orchestrator learns each daemon's opt-out when it joins and keeps it while the daemon is
  offline, so a hidden offline daemon is never named.

## Out of scope

- Creating a worktree on another daemon.
- Widening beyond the caller's project; authorization by users and roles (#1733, #1734).
- The orchestrator's network API, web client and mTLS (milestones M2 to M4).
- A UI in the app for the setting beyond what the daemon configuration offers (follow-up if wanted).
- Changing what the confirmation asks or how the app renders it, except naming the daemon.
