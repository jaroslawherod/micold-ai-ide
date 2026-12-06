# Feature Specification: Structured is the default session kind

**Feature Branch**: `claude/project-thread-qhnep7`
**Created**: 2026-12-06
**Status**: Draft
**Input**: Issue #2225 — "every sessions should start in structured mode" / "also the one that are started by mcp".
**Supersedes**: `specs/938-structured-session-mode` FR-001 (terminal as the default kind for new sessions).

## User Scenarios & Testing *(mandatory)*

### User Story 1 - New sessions from the app start structured (Priority: P1)

A user opens a new session from any place in the app — the New session dialog, a worktree created
from an issue, the Alt+N shortcut, the demo seed — and gets a structured session without choosing
anything.

**Why this priority**: The structured view is the experience the owner wants for every session; the
app's own entry points are the most used.

**Independent Test**: Create a session from each app entry point with no kind chosen and observe
that each new session is structured.

**Acceptance Scenarios**:

1. **Given** the New session dialog, **When** the user creates a Claude Code session without
   touching the kind, **Then** the session is structured.
2. **Given** an issue, **When** the user creates a worktree from it and its session starts, **Then**
   the session is structured.
3. **Given** the app is open, **When** the user presses Alt+N, **Then** the new session is
   structured.
4. **Given** a fresh demo workspace, **When** the demo seed creates its sessions, **Then** each
   Claude Code session it creates is structured.

---

### User Story 2 - Sessions started by agents and clients start structured (Priority: P1)

An agent starts a session through the MCP tools (create a session, create a worktree), or a client
(web, orchestrator, API caller) asks for a session without naming a kind; the session is structured.

**Why this priority**: The owner named MCP-started sessions explicitly; these entry points today
fall back to terminal.

**Independent Test**: Call each programmatic entry point with no kind and check the created
session's kind.

**Acceptance Scenarios**:

1. **Given** an agent connected over MCP, **When** it creates a session, **Then** the session is
   structured.
2. **Given** an agent connected over MCP, **When** it creates a worktree that starts a session,
   **Then** that session is structured.
3. **Given** a client creating a session through the daemon or the client API with the kind
   omitted, **When** the request is served, **Then** the session is structured.
4. **Given** a client that explicitly asks for a terminal session, **When** the request is served,
   **Then** the session is terminal.

---

### User Story 3 - Existing sessions keep their kind (Priority: P2)

A user with sessions saved before this change restarts the app or resumes a session; each session
comes back as the kind it was recorded with.

**Why this priority**: Changing the default must not convert users' existing terminal sessions.

**Independent Test**: Save a terminal and a structured session, restart, check both kinds hold.

**Acceptance Scenarios**:

1. **Given** a saved terminal session, **When** the app restores it, **Then** it is terminal.
2. **Given** a saved structured session, **When** the app restores it, **Then** it is structured.
3. **Given** a resumed session that starts a new session record without a recorded kind, **When**
   it starts, **Then** it is structured.

---

### User Story 4 - The web picker offers structured only (Priority: P3)

A web user creating a session sees no Terminal choice: sessions are structured.

**Why this priority**: The owner asked for "structured only for now" in the web UI.

**Independent Test**: Open the web new-session flow and confirm no terminal option is shown and the
created session is structured.

**Acceptance Scenarios**:

1. **Given** the web new-session flow, **When** it is shown, **Then** it offers no Terminal choice,
   and any text it shows is translated in every supported web locale.

### Edge Cases

- A session for an AI CLI other than Claude Code cannot be structured (938 FR-003): with no kind
  given, it starts as terminal instead of being refused; an explicit structured request for it is
  still refused with a reason.
- A session recorded before 938 has no kind field: it is restored as terminal (938 FR-001's rule for
  old records stands).
- An explicit terminal request from the desktop dialog or an API caller is honoured.

## Requirements *(mandatory)*

### Functional Requirements

- **FR-001**: Every new Claude Code session MUST be structured unless the request explicitly asks
  for terminal. This replaces 938 FR-001's default for new sessions.
- **FR-002**: FR-001 MUST hold for each entry point: the New session dialog, worktree from issue,
  Alt+N, the demo seed, the daemon's create-session request with no kind, the client API's
  create-session request with no mode, a resumed session without a recorded kind, and the MCP
  create-session and create-worktree tools.
- **FR-003**: A request that explicitly asks for terminal MUST create a terminal session, from the
  desktop dialog and the daemon and client API.
- **FR-004**: A restored session MUST keep its recorded kind; a record with no kind MUST restore as
  terminal.
- **FR-005**: A new session for an AI CLI that cannot run structured MUST start as terminal when no
  kind is given, and MUST be refused with a reason when structured is explicitly requested.
- **FR-006**: The web new-session flow MUST NOT offer a Terminal choice; every new web string MUST
  be translated in every supported web locale.
- **FR-007**: The MCP create-session and create-worktree tools MAY accept an optional kind; when
  omitted, FR-001 applies.
- **FR-008**: Each entry point in FR-002 MUST be covered by an end-to-end test that creates a
  session through it with no kind given and asserts the session is structured.

### Key Entities

- **Session kind**: terminal or structured; chosen at creation, persisted, restored unchanged.

## Success Criteria *(mandatory)*

### Measurable Outcomes

- **SC-001**: 100% of the FR-002 entry points create a structured Claude Code session when no kind
  is given, each shown by its own end-to-end test (at least 9 tests).
- **SC-002**: 0 previously saved sessions change kind after upgrade.
- **SC-003**: An explicit terminal request yields a terminal session in 100% of tested entry points
  that accept one.
- **SC-004**: The web new-session flow shows 0 Terminal choices.

## Assumptions

- "Every session" means every new Claude Code session; other AI CLIs keep terminal (FR-005), since
  structured mode exists only for Claude Code (938 FR-003).
- Desktop keeps an explicit Terminal choice; only the web picker hides it ("structured only for
  now" was said of the web picker).
- Switching an existing session's kind stays out of scope (#943).
