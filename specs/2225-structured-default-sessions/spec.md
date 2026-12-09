# Feature Specification: Structured is the default session kind

**Feature Branch**: `claude/project-thread-qhnep7`
**Created**: 2026-12-06
**Status**: Closed 2026-12-07 — shipped in PRs #2228, #2229, #2230
**Amended**: 2026-12-09 — #2309 (`specs/2309-state-survives-pod-loss/spec.md`) clarified FR-004: a Claude Code conversation the daemon finds on its own volume (a project added again, a stateless daemon relisted) is a *new* session to the catalog and becomes structured in Auto, not terminal; other CLIs stay terminal.
**Input**: Issue #2225 — "every sessions should start in structured mode" / "also the one that are started by mcp".
**Supersedes**: `specs/938-structured-session-mode` FR-001 (terminal as the default kind for new sessions).

## Clarifications

### Session 2026-12-06

- Q: Does the Auto permission mode FR-008 relies on already exist? → A: Yes, #2206's Auto mode with its fallback flag; reuse it _(agent-resolved: crates/micold-daemon/src/catalog.rs#set Auto-fallback, crates/micold-daemon/tests/structured_permission_mode.rs)_
- Q: What does a non-Claude CLI or plain shell get with `structured` omitted? → A: non-structured; explicit `true` refused _(agent-resolved: specs/938-structured-session-mode/spec.md#FR-003)_
- No other critical ambiguities: wire shape, entry points, restore rule and web dialog were settled in spec review rounds 1-2 (ledger D3-D9).

## User Scenarios & Testing *(mandatory)*

### User Story 1 - New sessions from the web app start structured (Priority: P1)

A user opens a new Claude Code session from any place in the web app — the New session dialog, the
New session button (FAB), the new-session keyboard shortcut, a worktree created from an issue — and
gets a structured session without choosing anything.

**Why this priority**: The structured view is the experience the owner wants for every session; the
app's own entry points are the most used.

**Independent Test**: Create a Claude Code session from each web entry point and observe that each
new session is structured.

**Acceptance Scenarios**:

1. **Given** the New session dialog, **When** the user creates a Claude Code session, **Then** the
   session is structured.
2. **Given** the New session button, **When** the user creates a Claude Code session from it,
   **Then** the session is structured.
3. **Given** the web app is open, **When** the user presses the new-session shortcut, **Then** the
   new session is structured.
4. **Given** an issue, **When** the user creates a worktree from it and its session starts, **Then**
   the session is structured.

---

### User Story 2 - Sessions started by agents and clients start structured (Priority: P1)

An agent starts a session through the MCP tools (create a session, create a worktree), the
orchestrator starts one, or an API client asks for a Claude Code session without saying whether it
is structured; the session is structured.

**Why this priority**: The owner named MCP-started sessions explicitly; these entry points today
fall back to terminal.

**Independent Test**: Call each programmatic entry point without the structured flag and check the
created session's kind.

**Acceptance Scenarios**:

1. **Given** an agent connected over MCP, **When** it creates a session without `structured`,
   **Then** the session is structured.
2. **Given** an agent connected over MCP, **When** it creates a worktree that starts a session,
   without `structured`, **Then** that session is structured.
3. **Given** an agent connected over MCP, **When** it creates a session with `structured: false`,
   **Then** the session is a terminal Claude Code session.
4. **Given** a client creating a Claude Code session through the client API with `structured`
   omitted, **When** the request is served, **Then** the session is structured.
5. **Given** a client that sends `structured: false`, **When** the request is served, **Then** the
   session is a terminal Claude Code session.
6. **Given** the orchestrator creates a new session (through the client API create path, or a work order carrying a session definition at its first
   start), **When** the session is new, **Then** it is structured. Resuming or restarting an
   existing session keeps its recorded kind (FR-004).
7. **Given** a Claude Code session created by default (structured), **When** it starts, **Then** it
   runs in the Auto permission mode (the existing #2206 mode), never Bypass.
8. **Given** a Claude Code session created with explicit `structured: false`, **When** it starts,
   **Then** it behaves as terminal Claude Code does today.

---

### User Story 3 - Existing sessions keep their kind (Priority: P2)

A user with sessions saved before this change restarts the app; each session comes back as the kind
it was recorded with.

**Why this priority**: Changing the default must not convert users' existing terminal sessions.

**Independent Test**: Save a terminal and a structured session, restart, check both kinds hold.

**Acceptance Scenarios**:

1. **Given** a saved terminal session, **When** the app restores it, **Then** it is terminal.
2. **Given** a saved structured session, **When** the app restores it, **Then** it is structured.

---

### User Story 4 - The web dialog has no structured checkbox (Priority: P3)

A web user creating a session no longer sees a "structured" checkbox: Claude Code sessions from the
web are always structured. The plain-shell kind (`terminal`, a shell with no AI CLI) stays
available.

**Why this priority**: The owner asked for "structured only for now" in the web UI.

**Independent Test**: Open the web New session dialog and check its controls and, in each supported
locale, its text.

**Acceptance Scenarios**:

1. **Given** the web New session dialog, **When** it is shown, **Then** it has no structured
   checkbox and still offers the plain-shell kind.
2. **Given** the dialog shows any new text, **When** the app runs in any supported web locale,
   **Then** that text is translated in that locale.

### Edge Cases

- A session for an AI CLI other than Claude Code cannot be structured (938 FR-003): with
  `structured` omitted it starts as terminal instead of being refused; an explicit
  `structured: true` for it is still refused with a reason.
- A plain-shell session (`kind: "terminal"`) is never structured; `structured` omitted gives a
  plain shell, explicit `structured: true` is refused as today.
- A session recorded before 938 has no kind field: it is restored as terminal (938's rule for old
  records stands).
- Concurrency: two clients (two browser tabs, or an agent and a user) creating sessions at the same
  time each get a structured session; the default is decided per request, holds no shared state,
  and one request's explicit `structured: false` does not affect another's.
- Browser differences: the dialog, FAB and shortcut behave the same in every supported browser; the
  shortcut's key combination is whatever the app already binds, unchanged by this feature.
- If a structured session fails to start, the failure is shown to the user or caller; the session
  is never silently started as terminal instead.
- A non-boolean `structured` value (string, number, null) is rejected with a reason, not coerced.
- An older client that still sends `structured: false` by default gets terminal sessions; that is
  the explicit choice it sent.

## Requirements *(mandatory)*

### Functional Requirements

- **FR-001**: Every new Claude Code session MUST be structured unless the request explicitly sends
  `structured: false`. The default MUST be decided in the core create path, so every caller of it
  inherits it; a core-level test creating a session with `structured` omitted MUST assert it is
  structured. This replaces 938 FR-001's default for new sessions.
- **FR-002**: FR-001 MUST hold for each entry point: (1) web New session dialog, (2) web New
  session button, (3) web new-session shortcut, (4) worktree from issue, (5) client API
  create-session with `structured` omitted, (6) MCP create_session, (7) MCP create_worktree,
  (8) orchestrator-started new sessions (work orders carrying a session definition).
- **FR-003**: `structured` MUST be optional on the wire: omitted means structured for Claude Code;
  explicit `false` MUST create a terminal Claude Code session.
- **FR-004**: Only newly created sessions get the default. A restored, resumed or restarted session
  MUST keep its recorded kind; a record with no kind MUST restore as terminal. _(#2309: a Claude Code
  conversation adopted by discovery has no catalog record, so it is created as structured in Auto;
  restarting an interrupted task on a Claude location does the same.)_
- **FR-005**: A new session for an AI CLI that cannot run structured, or a plain-shell session, MUST
  start non-structured when `structured` is omitted, and MUST be refused with a reason when
  `structured: true` is sent.
- **FR-006**: The web New session dialog MUST NOT show a structured checkbox and MUST keep the
  plain-shell kind; every new web string MUST be translated in every supported web locale.
- **FR-007**: The MCP create_session and create_worktree tools MUST accept an optional boolean
  `structured`, documented in their schemas; omitted applies FR-001, `false` gives terminal.
- **FR-008**: A Claude Code session made structured by default MUST start in the Auto permission
  mode (the existing #2206 mode), never Bypass, and a test MUST assert it. A Claude Code session
  created with explicit `structured: false` MUST keep today's terminal behaviour, unchanged by this
  feature.
- **FR-007a**: The MCP `send_session_input`, `read_session_output` and `interrupt_session` tools MUST
  work on a structured session (D23): a send is one user message (delivered, or queued behind the
  open turn, as the transcript's composer does), a read returns the last lines of its transcript as
  plain text (sent messages prefixed `> `, the assistant's text, `[tool <name>]` per tool call),
  and an interrupt asks the CLI to stop the open turn after the same confirmation as for a
  terminal; a structured session with no turn in progress is refused as a conflict. Their policy,
  confirmation and refusals are otherwise unchanged; terminal sessions are unchanged.
- **FR-009**: Each of the 8 entry points in FR-002 MUST be covered by an automated test that creates a
  session through it with `structured` omitted and asserts the session is structured; existing
  tests that assert the old terminal default MUST be updated.

### Key Entities

- **Session kind**: plain shell, terminal Claude Code, or structured Claude Code; chosen at
  creation, persisted, restored unchanged.

## Success Criteria *(mandatory)*

### Measurable Outcomes

- **SC-001**: 100% of the 8 FR-002 entry points create a structured Claude Code session when
  `structured` is omitted, each shown by its own test (at least 8 tests, plus the FR-001
  core-level test).
- **SC-002**: 0 previously saved sessions change kind after upgrade.
- **SC-003**: Explicitly choosing `structured: false` yields a terminal Claude Code session in 100%
  of the entry points that accept the choice (client API and both MCP tools).
- **SC-004**: The web New session dialog shows 0 structured checkboxes.
- **SC-005**: 0 default-structured sessions start in Bypass permission mode; they start in Auto.

## Assumptions

- "Every session" means every new Claude Code session; other AI CLIs and the plain shell stay
  non-structured (FR-005), since structured mode exists only for Claude Code (938 FR-003).
- There is no desktop app any more; only the web UI and programmatic clients are in scope.
- There is no demo seed that creates sessions; it is not an entry point.

## Out of Scope

- Switching an existing session's kind (#943).
- Converting saved terminal sessions to structured.
- A web UI control for choosing a terminal Claude Code session (API `structured: false` only).
- Structured mode for AI CLIs other than Claude Code.
- Changing the new-session shortcut's key binding.

## Notes for planning (non-normative)

The default is expected to be decided in the core create path so every caller inherits it. Code entry points:
web `NewSessionDialog.tsx`, `NewSessionFab.tsx`, `shortcuts.ts` `newSession`; client API
`client_api/messages.rs` (structured default, permission default); orchestrator
`orchestrator/directory.rs` create sites (~:180, :601, :3474, :3631) and the structured/Terminal
check (~:1162); `catalog.rs` (~:950, hard-codes Terminal); `state.rs` (~:6236); `ops.rs` (~:726,
:996) used by `mcp/tools.rs` (~:1123, :2129); tests asserting the old default in
`ws_structured.rs` (~:599, :628).
