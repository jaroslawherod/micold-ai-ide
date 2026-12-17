# Feature Specification: Mapped MCP upstreams in every session of a project

**Feature Branch**: `feat/2630_mapped-mcp-upstreams-do-not-reach-sessions-outside`

**Created**: 2026-12-16

**Status**: Closed 2026-12-17 — shipped in PRs #2651, #2653, #2655 (closed in #2687)

**Input**: GitHub issue #2630, "Mapped MCP upstreams do not reach sessions outside work orders; no
restart that refreshes MCP config".

## Background

An upstream credential (an MCP server with its secret, registered under Settings > Tokens, #2175)
can be enabled for a project (#2277 US5). The project's sessions are then meant to reach that server
through the credential relay as `micold-<name>`, holding only the relay's address and a relay token,
never the secret. Today a relay token belongs to a work-order task and one upstream, and every
session of that task's location shares it.

A session the user starts from the app gets its location's task (#2126 M6), which carries the
project's upstreams since #2175 M17 (plan research R1). What fails: a mapping added or removed
never reaches a location that is already running, a location created while its project mapped
nothing gets no task at all, so its sessions' MCP configuration lists only the `micold` tool server,
and the AI CLI loads its MCP servers once, at start, while a crash restart deliberately keeps what
the session started with. The web client has no restart control; the daemon's manual restart
re-runs the binding as a fresh start and resumes the conversation, but nothing re-orders the
location first. Sessions the daemon starts on its own (run groups, review sends, worktree-definition
starts) and sessions an agent creates from a work-order session or from a location with no task
never pass through a location order, so they too start with `micold` only (plan research R7).

## Clarifications

### Session 2026-12-16

- Q: Which measurable outcome checks FR-014 (relay calls while the orchestrator link is down)? → A:
  A new SC-006: with the link cut until the held credentials lapse, every relay call from an
  app-started session fails with a reason naming the lapse, and the first call after the link
  returns succeeds without a restart. _(agent-resolved: specs/2126-orchestrator-github-tokens/spec.md#FR-009, the per-task holding and lease this feature reuses)_
- Q: What does issue item 3, "forget a session", mean (wording not confirmed with the reporter)? →
  A: The existing session delete, extended so that deleting the last session of a location ends its task and releases its upstream
  holdings (FR-012, ledger D5);
  no new control. Kept as an assumption until the reporter confirms. _(agent-resolved: specs/014-forget-project/spec.md#Feature Specification, "forget" is used for projects only; ledger D1)_
- Q: How long does a binding skip notice stay on a session? → A: Until the session's next start or
  restart with refresh, which replaces it; a fully bound start clears it. _(agent-resolved: this spec#Key Entities, "why the last start left out", and US3 scenario 4)_

## User Scenarios & Testing *(mandatory)*

### User Story 1 - A mapped upstream reaches a session started from the app (Priority: P1)

A user registers an MCP server under Settings > Tokens, enables it for a project, and starts a new
session in that project from the app. The session can call the server's tools, which appear as
`mcp__micold-<name>__*`, with the secret held by the relay and never given to the session.

**Why this priority**: This is the defect itself: without it, enabling an upstream for a project
does nothing for the sessions users actually start.

**Independent Test**: Map one upstream to a project, start a session there from the app, and check
that the session's MCP configuration names `micold-<name>` pointing at the relay with a token (no
secret), and that a tool call through it reaches the upstream with the credential applied.

**Acceptance Scenarios**:

1. **Given** an upstream `github` mapped to project P and a daemon linked to the orchestrator that
   holds it, **When** the user starts a session in P from the app, **Then** the session's MCP
   configuration contains a `micold-github` entry addressed to the relay with its location task's relay token,
   and the session's tool list includes `mcp__micold-github__*` tools.
2. **Given** the same setup, **When** the session calls a `micold-github` tool, **Then** the relay
   forwards it to the upstream's URL with the credential's own header, and the orchestrator's audit
   records the hand-over naming the credential and the project, never the value.
3. **Given** project Q with no mapped upstream, **When** the user starts a session in Q, **Then**
   its MCP configuration lists only `micold`, as today.
4. **Given** a session started by a work order in P, **When** it starts, **Then** it gets the same
   `micold-<name>` entries as before this feature (no regression, no duplicate entries).

---

### User Story 2 - Restart a session with a configuration refresh (Priority: P2)

A user enables an upstream for a project while a session there is running. They restart the session
with a configuration refresh: the session comes back on the same conversation, with its history,
and now has the new server.

**Why this priority**: Without it, a mapping only helps sessions started after it, and users lose
their conversation to pick it up.

**Independent Test**: Start a session in P, then map an upstream to P, then restart the session
with refresh; check that the conversation continues (an earlier message is still in its history)
and that the new `micold-<name>` server is in its MCP configuration.

**Acceptance Scenarios**:

1. **Given** a running session in P started before upstream `jira` was mapped to P, **When** the
   user restarts it with refresh, **Then** the session resumes the same conversation and its MCP
   configuration and allowed tools now include `micold-jira`.
2. **Given** a session in P whose upstream was unmapped since it started, **When** the user
   restarts it with refresh, **Then** the unmapped server is gone from its configuration and its
   old relay token no longer works.
3. **Given** a session that started without the tool server (for example, the tool server was off
   in Settings), **When** the user turns the tool server on and restarts it with refresh, **Then**
   the session is bound like a fresh start, rather than staying unbound as a crash restart does.
4. **Given** a session whose process crashes, **When** supervision restarts it, **Then** it keeps
   its binding as it started, as today: a session unbound at start stays unbound, and a bound one
   keeps its relay entries following its location's holdings (a crash restart is not a refresh;
   ledger D7).

---

### User Story 3 - A skipped binding says why in the app (Priority: P2)

When a session cannot get some or all of its MCP servers, the user sees the reason on that session
in the app, not only in the daemon log.

**Why this priority**: The original report took log digging to diagnose; a visible reason lets the
user fix the cause themselves (rename a conflicting server, wait for the relay, restart with
refresh).

**Independent Test**: Provoke each skip reason in turn and check that the session shows a notice
naming the reason and, where relevant, the affected server names or file.

**Acceptance Scenarios**:

1. **Given** a mapped upstream and a relay that cannot be reached, **When** a session in the
   project starts, **Then** the session starts without the relay entries and the app shows that the
   credential relay is unavailable, naming the affected upstreams (names only).
2. **Given** the user's own configuration already defines a server named `micold`, **When** a
   session starts, **Then** the app shows that the name is taken and in which file.
3. **Given** a session that was not bound when it started, **When** it is restarted after a crash,
   **Then** the app shows that it stays unbound because it was not bound at start, and that a
   restart with refresh binds it.
4. **Given** a session that starts fully bound, **When** it starts, **Then** no notice is shown.

---

### User Story 4 - Deleting a session leaves nothing behind (Priority: P3)

When the user deletes a session, its MCP configuration file and skip notice are removed. When it was
the last session of its location, the location's task ends: its relay tokens stop working and the
credential values held for it are dropped from the daemon's memory.

**Why this priority**: Clean-up and least privilege; the delete control already exists and already
removes the tool-server binding and ends a vacant location's task; this pins it for upstreams.

**Independent Test**: Start two sessions in one location of a mapped project, record the relay
token, delete one and check the token still works for the other, then delete the other and check
that the token is refused by the relay and both configuration files are gone.

**Acceptance Scenarios**:

1. **Given** the only bound session of a location in a mapped project, **When** the user deletes
   it, **Then** the location's relay tokens are refused from then on, its configuration file no
   longer exists, and no credential value is held for the location.
2. **Given** two sessions in one location, **When** the user deletes one, **Then** its configuration
   file is gone and the other keeps using the shared relay token.
3. **Given** the last session of a work-order location is deleted, **When** the delete completes,
   **Then** the location's task ends as today.

---

### Edge Cases

- The daemon is not linked to an orchestrator, or its orchestrator holds no upstream credentials:
  sessions start with `micold` only and no notice is shown (nothing was mapped).
- The orchestrator cannot be reached when a session is started from the app: the create fails or
  proceeds exactly as it does today (the location order is part of the create); nothing new waits.
  A session the daemon starts at a location with no task gets no upstream entries and no notice,
  because the daemon does not know anything is mapped.
- A session started without passing through a location order (a run group, a review send, a
  worktree-definition start, an agent's session created from a work-order session or from a location
  with no task): it starts with `micold` only and no notice; a restart with refresh gives it the
  project's upstreams (FR-007).
- An upstream credential's value is replaced while sessions run: running sessions in mapped projects
  use the new value on their next call, as work-order tasks do.
- An upstream is unmapped from a project or removed while sessions run: running sessions in that
  project lose access on their next call (the relay refuses their token), as work-order tasks do.
- Two app-started sessions in different locations of the same project: each location's task has its
  own relay tokens; deleting one session does not affect the other. Sessions of one location keep
  sharing that task's tokens, as today; deleting one of them leaves the shared tokens working until
  the location's task ends.
- The orchestrator link drops while sessions run: once the held credentials' lease runs out, relay
  calls from app-started sessions fail with a named reason, and work again when the link returns, as
  for work-order tasks.
- A session in a mapped project that is also inside a work-order location: it gets each upstream
  once, never two `micold-<name>` entries for the same name.
- An upstream whose saved value is missing: it is left out with a warning, as for work orders.
- A restart with refresh of a session that is not running: it starts the session with a fresh
  binding and resumes its conversation if it has one.
- The AI CLI does not support MCP servers: no binding, reason shown, as today.
- Browsers: the skip notice and the restart-with-refresh control behave the same on Chromium,
  Firefox and Safari (Principle VI); nothing in this feature depends on the browser.

## Out of scope

- Applying a new mapping to a running session without a restart (the AI CLI loads MCP servers only
  at start).
- A new "forget session" control distinct from delete (see Assumptions).
- Giving the upstreams automatically, at start, to sessions the daemon starts without a location
  order (run groups, review sends, worktree-definition starts, an agent's session created from a
  work-order session or a location with no task); they get them by restart with refresh (ledger D6,
  follow-up issue).
- Upstream credentials on a daemon with no orchestrator link.
- Changes to how upstream credentials are registered or mapped (#2175, #2277).

## Requirements *(mandatory)*

### Functional Requirements

- **FR-001**: When a session starts (not a crash restart) in a project with mapped upstream
  credentials, on a daemon linked to the orchestrator that holds them, the system MUST add one
  `micold-<name>` relay entry per mapped upstream to that session's MCP configuration, whether
  the session was started by a work order, from the app, or by an agent from a session that holds
  its location's task. Sessions started without a location order are covered by FR-007 (ledger D6).
- **FR-002**: The entries of FR-001 MUST contain only the relay's address and a relay token, scoped
  to the session's task (its location's task for an app-started session) and that upstream, and
  shared by the sessions of that task as today (FR-005; ledger D5). No credential value MAY be
  written to any file, argument, environment variable or log on the daemon.
- **FR-003**: The upstreams a session gets MUST be exactly those mapped to its project at the time
  of the start, resolved by the same rules as for work orders (same mapping, same skipping of an
  upstream with no saved value).
- **FR-004**: Each hand-over of a credential to a daemon for a session MUST be recorded in the
  orchestrator's audit log as for work orders, naming the credential and the project, never the
  value.
- **FR-005**: A session started by a work order MUST keep receiving its upstreams as today, and no
  session MAY receive two entries for the same upstream name.
- **FR-006**: A replaced credential value, an unmapping and a removal MUST reach sessions started
  from the app the same way they reach work-order tasks: a replaced value is used on the next call;
  an unmapped or removed credential is refused on the next call.
- **FR-007**: The user's restart of a session (restart with refresh) MUST resolve the session's
  upstream entries and relay tokens afresh, as a new start does (FR-001 to FR-003), while keeping
  what the manual restart already does: a fresh binding of the tool server and allowed tools, and
  resuming the same conversation with its history. The control MUST be reachable from the session
  in the app and say that it refreshes the session's configuration.
- **FR-008**: A restart with refresh MUST keep binding a session that was unbound at its previous
  start when nothing now prevents it (as the manual restart does today). A crash restart MUST keep
  its current behaviour (keep what it started with).
- **FR-009**: A refresh MUST withdraw the relay tokens and entries the session held before for
  upstreams no longer mapped; those tokens MUST be refused afterwards.
- **FR-010**: When a session starts without some or all of its MCP servers, the app MUST show the
  reason on that session: relay unavailable (with the upstream names), name taken (with the file),
  unbound at start, and each other existing skip reason (disabled, unsupported CLI, tool server
  unavailable, write failed). The daemon log keeps its line. The notice is replaced at the session's
  next start or restart with refresh, and a fully bound start clears it.
- **FR-011**: A skip reason shown under FR-010 MUST name upstreams and files only, never a token or
  a credential value.
- **FR-012**: Deleting a session MUST remove its MCP configuration file and its skip notice; deleting
  the last session of a location MUST end the location's task, which revokes its relay tokens and
  drops the credential values held for it (ledger D5).
- **FR-013**: The daemon's session start MUST NOT add a call to the orchestrator: a start uses what
  the daemon already holds. A start from the app keeps today's dependence on the location order and
  no more; a restart with refresh MAY wait on its location order, and fails with a named reason when
  the orchestrator refuses it.
- **FR-014**: When the held credentials of an app-started session lapse because the orchestrator
  link is down, its relay calls MUST fail with a reason naming the lapse (never the value), and MUST
  succeed again once the link returns, as for work-order tasks.
- **FR-015**: The user guide MUST describe that mapped upstreams reach every session of the project,
  how to pick up a new mapping with a restart with refresh, and what each skip reason means.

### Key Entities

- **Upstream credential**: an MCP server URL with its secret and auth header, stored by the
  orchestrator (#2175). Has a name, unique per tenant.
- **Project mapping**: which upstream credentials a project's sessions may reach (#2277 US5).
- **Location task upstream holding**: per location task, the upstreams its last order carried, each
  with one relay token shared by the location's sessions; the credential values live only in the
  daemon's memory.
- **Binding skip notice**: a session-scoped, user-visible record of why the last start left out
  some or all MCP servers.

## Success Criteria *(mandatory)*

### Measurable Outcomes

- **SC-001**: For a project with N mapped upstreams, 100% of sessions started from the app list all
  N `micold-<name>` servers in their MCP configuration, including sessions whose location had no task before the mapping, once
  restarted with refresh.
- **SC-002**: A user who maps an upstream to a project while a session runs can use the new server
  from that same conversation after one restart with refresh, with all earlier messages still in its
  history.
- **SC-003**: No credential value appears in any daemon file, log line or session notice in any of
  the acceptance scenarios (checked by searching for the value).
- **SC-004**: Every skip reason of FR-010 is visible on the session in the app within the time the
  session takes to start, with no need to read the daemon log.
- **SC-005**: After a session is deleted, its MCP configuration file is gone; after the last session
  of a location is deleted, the location's relay tokens are refused on 100% of attempts, and while
  another session of the location remains they keep working.
- **SC-006**: With the orchestrator link cut until an app-started session's held credentials lapse,
  100% of its relay calls fail with a reason naming the lapse and no credential value, and the
  first call after the link returns succeeds without restarting the session.

## Assumptions

- Item 3 of the issue ("forget a session", wording unconfirmed) is resolved as the existing session
  delete: no new control. Repo vocabulary uses "forget" only for projects (specs/014-forget-project);
  delete already withdraws the tool-server credential and binding file and ends a vacant location's
  task, which releases that task's upstream holdings (FR-012, ledger D5).
- Upstream credentials exist only on an orchestrator; a daemon with no orchestrator link has no
  mapped upstreams, and its sessions are unaffected.
- The orchestrator requires a daemon to announce relay support before it hands over credentials, as
  for work orders; a daemon without it keeps today's refusal message for per-project upstreams.
- "Restart with refresh" is the user's existing manual restart of a session, which already re-runs
  the binding and resumes the conversation, extended with the upstream entries and exposed to the web client (a client API request and one menu item; the daemon gains no second restart
  control); a crash restart by supervision stays as it is.
- The audit actor for a hand-over to an app-started session is `orchestrator`, as for every location
  order today (plan research R8).
- The CLI resumes a conversation by its existing resume mechanism; providers that cannot resume
  start a new conversation on refresh, as their manual restart does today.
