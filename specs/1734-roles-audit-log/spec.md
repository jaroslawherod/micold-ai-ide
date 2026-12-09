# Feature Specification: Roles and the append-only audit log

**Feature Branch**: `1734-roles-audit-log`

**Created**: 2026-12-08

**Status**: Draft

**Input**: GitHub issue #1734 (child of epic #1722, milestone M3). Covers FR-019R and FR-020 of `specs/1722-rn-client-k8s/spec.md` (and the orchestrator spec's FR-019, FR-020).

## Context

Dependencies, checked 2026-12-08: #1733 (sign-in, invites) and #1732 (client WebSocket API, classification table) are closed and merged, so this feature builds on them. #1727 (MCP actions) is still open: auditing MCP actions is deferred until it lands (see Out of scope).

Groundwork already on main, which this feature builds on and does not respecify:

- `Role` (owner, operator, viewer; viewer default) and the owner-only helpers `may_manage_users`, `may_write_settings`, `may_manage_enrollment` in `crates/micold-daemon/src/orchestrator/authz.rs`.
- The `classify` table in `micold-core` marks every client request kind `Read`, `Write` or `SettingsWrite` (exhaustive match, schema-checked).
- `/api/ws` authenticates a first frame, re-reads the user's current role before each message, and closes the socket when its access token expires or the user is removed (`revalidate`).
- User invite, role change and removal operations (`user_ops.rs`, `users.rs`) that already write audit entries; sign-in and refusal entries from `auth_http.rs`; token and upstream changes audited.
- `audit_log` table with triggers refusing UPDATE, DELETE and TRUNCATE, and `AuditStore::append` / `recent` / `by_actor` (#1948).

What is missing, and what this feature delivers:

1. A `Write` request is today refused only when the daemon is not visible to the user; a viewer can still drive sessions. Role enforcement before routing is absent.
2. Session and worktree changes (create, end, rename, send prompt, permission answer, terminal input, and the other `Write` kinds) are not written to the audit log.
3. There is no API for the owner to read the audit log.
4. The append-only guarantee rests on triggers only; the issue also asks for no UPDATE/DELETE grant on the table for the application's database role.
5. The acceptance behaviours (downgrade applies on the next message, socket closes at token expiry) are implemented but not proven against this feature's acceptance list end to end.

## User Scenarios & Testing *(mandatory)*

### User Story 1 - A viewer can look but not change (Priority: P1)

A user with the viewer role can list daemons, sessions and read transcripts, but every request that changes something is refused before it is routed to any daemon. An operator can do everything a viewer can plus drive sessions (every `Write`), but cannot change settings, enrollment or users.

**Why this priority**: it is the security boundary of the whole role model; without it the roles are decorative.

**Independent Test**: sign in as each role, send one request of every classified kind, and compare the outcome against the role matrix (FR-001, FR-002).

**Acceptance Scenarios**:

1. **Given** a viewer's socket, **When** it sends any request classified `Write` or `SettingsWrite`, **Then** it receives a refusal (`not_permitted` / forbidden) and nothing reaches a daemon, and no store changes except the one audit entry for the refusal.
2. **Given** a viewer's socket, **When** it sends any `Read` request, **Then** it is served as today.
3. **Given** an operator's socket, **When** it sends a `Write` request for a daemon it can see, **Then** it is served; **When** it sends a `SettingsWrite`, a user-management or an audit-read request, **Then** it is refused.
4. **Given** an owner's socket, **When** it sends any request, **Then** it is authorized (daemon visibility still applies to `Write`).
5. **Given** a new request kind added to the protocol, **When** the test suite runs, **Then** it fails unless the kind has a role outcome, so no kind is authorized by accident.

---

### User Story 2 - Every changing action leaves one audit entry (Priority: P1)

Every changing action, sign-in, refusal, invite and role change writes exactly one append-only entry naming the actor, the target and the outcome, and never the typed text.

**Why this priority**: FR-020 and the accountability the owner relies on.

**Independent Test**: perform one of each changing action (allowed and refused), then read the log and assert one entry each, with no prompt, terminal input or answer text anywhere in it.

**Acceptance Scenarios**:

1. **Given** an authorized `Write` request, **When** it completes or fails, **Then** one entry records actor (the signed-in user id), action (the request kind), target (session or daemon id) and outcome (`ok` or the failure reason).
2. **Given** a request refused for the user's role, **When** it is refused, **Then** one entry records the refusal with the same fields.
3. **Given** `send_prompt`, `terminal_input` or a permission answer with text, **When** it is audited, **Then** the entry contains no data derived from the request body (text, length or hash).
4. **Given** the existing sign-in, refusal, invite, role-change, removal, token and upstream entries, **When** this feature ships, **Then** they remain exactly one entry per action (no duplicates from the new path).
5. **Given** a failure to write the audit entry for a changing action, **When** the action has not yet been performed, **Then** the action is not performed and the client sees an internal error (fail closed); the failure is logged without the payload.

---

### User Story 3 - The owner reads the audit log (Priority: P2)

The owner can read the audit log through the API, newest first, paged by sequence, optionally filtered by actor. Nobody else can.

**Why this priority**: the log is useless unless it can be read, but it is not needed to enforce roles.

**Independent Test**: as owner read a page and the next page; as operator and viewer attempt the same and are refused (and the refusal is itself audited).

**Acceptance Scenarios**:

1. **Given** the owner, **When** it requests the audit log with a limit, **Then** it gets at most that many entries (capped), newest first, with a cursor for the next page.
2. **Given** an actor filter, **When** the owner requests it, **Then** only that actor's entries are returned.
3. **Given** an operator or viewer, **When** it requests the audit log, **Then** it is refused and no entry content is returned.
4. **Given** an empty log, **When** the owner reads it, **Then** it gets an empty page, not an error.

---

### User Story 4 - Role changes and expiry take effect on open sockets (Priority: P2)

A role downgrade applies to an open socket on its very next message, and a socket closes when its access token expires.

**Why this priority**: closes the window in which a demoted or removed user keeps acting.

**Independent Test**: open a socket as an operator, downgrade it to viewer from an owner socket, then send a `Write` on the first socket: refused. Let a token expire: the socket closes.

**Acceptance Scenarios**:

1. **Given** an open operator socket, **When** the owner downgrades that user to viewer, **Then** the next `Write` on that socket is refused with no reconnect; the same holds across several sockets of one user.
2. **Given** an open socket, **When** its access token expires and no renewal arrives, **Then** the socket closes with the authentication close code.
3. **Given** an open socket, **When** the user is removed, **Then** the socket closes.

---

### User Story 5 - The audit table cannot be altered by the application (Priority: P3)

The database role the orchestrator runs as has INSERT and SELECT on `audit_log` only, in addition to the existing triggers.

**Why this priority**: defence in depth; the triggers already stop casual edits.

**Independent Test**: on Postgres, as the orchestrator's role, UPDATE and DELETE and TRUNCATE on `audit_log` are refused (a permission error with a separate runtime role, the trigger exception otherwise).

**Acceptance Scenarios**:

1. **Given** the schema migrated on Postgres, **When** the orchestrator's role runs UPDATE, DELETE or TRUNCATE on `audit_log`, **Then** each is refused (a permission error where a separate runtime role exists, the trigger's exception otherwise).
2. **Given** a deployment where the orchestrator runs as the table owner, **When** it is used, **Then** the triggers remain the guarantee and the deployment docs state this together with the REVOKE SQL for a separate role (see FR-009).

### Edge Cases

- Empty or missing role (a user row with no role): treated as viewer, never owner.
- Concurrency: several sockets for one user, a role change racing a request: the request is authorized under the role read at its own start; the next request sees the new role.
- Audit store unavailable (database down): changing actions fail closed; read requests keep working; the failure does not leak the entry.
- A refused request flood: every refusal still yields exactly one entry (no sampling, no rate limiting in the log).
- A `Write` for a daemon the user cannot see: refused as today, and audited as a refusal.
- Browser differences (Principle VI): none; this is server-side, the client only shows the refusal text it already renders.
- High-frequency terminal input: one entry per terminal open, never per keystroke; a database outage does not freeze an open terminal's input (its opening was audited), and `close_terminal` is exempt from fail-closed so a terminal can always be closed.
- Typed text containing secrets or very long text: never stored, so no truncation rules are needed.
- Extremely large audit page requests: the limit is capped server-side.

## Clarifications

### Session 2026-12-08

- Q: Is the trigger guarantee enough when the migrating role owns `audit_log`, or must deployments use a separate runtime role (FR-009)? → A: The triggers are the guarantee; a revoke migration applies only when a separate runtime role is configured, and the trigger fallback is documented. _(agent-resolved: specs/1734-roles-audit-log/spec.md#User Story 5 scenario 2, #Context (triggers of #1948))_
- Q: Should this feature fix the MCP actor convention now (FR-011)? → A: Yes: the actor is the string `session:<id>`; no MCP code path is added (#1727 is out of scope). _(agent-resolved: specs/1734-roles-audit-log/spec.md#Out of scope)_

- Q: With one connection pool for migrating and running, is a revoke migration/setting possible (FR-009)? → A: No; the docs give the operator SQL and a Postgres test applies it; triggers stay the guarantee. _(plan-phase finding, spec reworded: research D4)_

## Requirements *(mandatory)*

### Functional Requirements

- **FR-001** (FR-019R): Every API request MUST be authorized by the signed-in user's global role before it is routed: viewer may issue `Read` requests only; operator may additionally issue `Write` requests (subject to daemon visibility); owner may issue every request, and only the owner may issue `SettingsWrite`, user-management and audit-read requests.
- **FR-002**: The role outcome of every request kind MUST be derived from the `classify` table in one place (an owner-only read such as the audit read uses the existing owner-only class, as `list_enrollment_tokens` does); a kind with no outcome MUST fail a test. The role and the classification, not the kind name, decide.
- **FR-012**: The read-like kinds `open_transcript`, `close_transcript` and `report_view`, today classified as changes, MUST be reclassified as reads so a viewer can follow a live transcript; `open_terminal`, `terminal_input` and `terminal_resize` stay changes (a terminal can type), and `get_startup_script` stays as classified.
- **FR-003**: A refused request MUST return a refusal naming the reason, MUST reach no daemon, MUST change no store other than appending its one audit entry, and MUST NOT disclose data.
- **FR-004** (FR-020): Every changing action (every `Write` and `SettingsWrite` request that is allowed, and every one that is refused; the audit unit for a terminal is its `open_terminal` and `close_terminal`, not each `terminal_input` or `terminal_resize` frame, and an allowed owner-only read (`list_enrollment_tokens`, `list_audit_log`) writes no entry, though its refusal does; a refused `terminal_input` or `terminal_resize` frame writes no entry: the refused `open_terminal` is the audited event, an exception to one entry per refusal in FR-003, SC-003 and the flood edge case), every sign-in, refusal, invite and role change MUST write exactly one audit entry with actor, target and outcome.
- **FR-005**: An audit entry MUST NOT contain typed text: prompt text, terminal input, permission-answer text, tokens or secrets.
- **FR-006**: The audit entry for an allowed changing action MUST be written before the action runs; if it cannot be written the action MUST NOT run.
- **FR-007**: The audit log MUST be append-only: the application has no statement that updates or deletes an entry, and the database refuses one.
- **FR-008**: The owner MUST be able to read the audit log through the API: newest first, page size capped, a cursor by sequence, an optional actor filter. No other role MAY.
- **FR-009**: On Postgres the triggers of #1948 (UPDATE, DELETE, TRUNCATE) are the append-only guarantee, because the orchestrator migrates and runs as one role. For a deployment that runs the orchestrator as a role other than the table owner, the deployment docs MUST give the GRANT and REVOKE SQL that leaves that role INSERT and SELECT only, and MUST state the trigger fallback; a Postgres test applies that SQL.
- **FR-010**: A role change MUST apply to every open socket of that user on its next message; a socket MUST close when its access token expires or its user is removed.
- **FR-011**: MCP actions (#1727) MUST be audited with the MCP session as actor once #1727 lands; until then no MCP audit path exists. This feature fixes the convention now: the actor is a string `session:<id>` (the MCP session id), accepted by `AuditStore::append` as any actor string; no MCP code path is added.

### Key Entities

- **Role**: owner, operator or viewer; one per user; viewer by default.
- **Audit entry**: sequence number, time, actor, action, target, outcome detail; never typed text.
- **Role outcome**: the allow/refuse result of a (role, classification) pair.

## Success Criteria *(mandatory)*

- **SC-001**: For every request kind and every role, the outcome matches the role matrix in 100% of cases in the test.
- **SC-002**: Performing one of each changing action writes exactly one entry each, and a scan of the log for the typed test strings finds none.
- **SC-003**: A viewer's change attempts are all refused and reach no daemon and change no store except the audit entry of each refusal.
- **SC-004**: After a downgrade the user's next change on an open socket is refused without a reconnect, every time.
- **SC-005**: A socket whose access token has expired is closed no later than 5 seconds after expiry, with no further request served on it.
- **SC-006**: The owner reads the full log page by page; operator and viewer read none of it.
- **SC-007**: No test or code path can update or delete an audit entry.

## Assumptions

- Roles are global per user; per-daemon grants are deferred by the issue.
- Daemon visibility (`may_drive`) stays as a second check on `Write`.
- The audit read API is a new request kind on `/api/ws` (and not a new HTTP endpoint), so it falls under the same classification table.
- The existing `actor` string (`client:<role>`) is replaced by the signed-in user id for the new entries.

## Out of scope

- Per-daemon grants and finer roles than owner, operator, viewer.
- Auditing MCP actions beyond fixing the actor convention (#1727 is open).
- Audit export, retention, deletion or redaction tools.
- Client UI for reading the audit log (a follow-up unless the issue's client scope says otherwise).
- Recovering a lost owner.
