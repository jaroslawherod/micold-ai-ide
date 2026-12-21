# Feature Specification: Audit of worktree and session lifecycle commands

**Feature Branch**: `feat/1738_triage-web-lifecycle`

**Created**: 2026-12-08

**Status**: Draft

**Input**: Issue #1738 (part of #1722): the orchestrator writes each worktree and session
lifecycle command to the audit log. The role rule the issue also asked for was delivered by #1736
(be316f946); this spec was rescoped to the audit trail (ledger D10).

## Context

The orchestrator relays four lifecycle commands from a client to a daemon: **create a worktree**,
**start a session** (in the project or in a worktree), **restart an interrupted task** (which
starts its session again on a restarted daemon) and **stop a session**. The role rule is already
on `main` (#1736): every write request, these four included, is refused to a viewer with
`error {code: "forbidden"}` ("a viewer may not change sessions") before the daemon-visibility
rule, and operators and owners are relayed (the existing write-request check). **None of the four is written to the audit log** today (only enrollment, GitHub
tokens, upstream credentials and project changes are). This feature adds that record, including
for the refusals the existing rules make. The web client's lifecycle screens are shipped (#2061,
#2198); no client change is needed.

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

### Session 2026-12-17

- Q: #1736 landed the role rule on `main`; does #1738 still own it? → A: No. The role rule
  (former User Story 1, FR-001..FR-004, SC-001, SC-002) is satisfied by #1736 with the typed
  refusal `forbidden`, not `not_permitted`; this feature only audits it. _(user, owner decision option A: ledger D10; evidence #1736 be316f946, crates/micold-daemon/src/orchestrator/ws.rs Access::Write)_

## User Scenarios & Testing *(mandatory)*

### User Story 1 - A viewer cannot change worktrees or sessions (satisfied by #1736)

Delivered by #1736 (be316f946), not by this feature: a viewer who creates a worktree, starts,
restarts or stops a session is refused with `error {code: "forbidden"}` ("a viewer may not change
sessions"), before the daemon-visibility rule, and nothing reaches the daemon; operators and owners
are relayed as before; a role change applies to the next request. It is kept here as context:
this feature must not alter it, and records its refusals (US2 scenario 4, FR-005).

---

### User Story 2 - Lifecycle commands appear in the audit log (Priority: P1)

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
4. **Given** a viewer, **When** a lifecycle command is refused for their role (`forbidden`, #1736),
   **Then** one audit entry records it with the outcome "refused".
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
- Order of checks (unchanged, #1736): the role rule comes first, then the existing
  daemon-visibility rule. A viewer learns nothing about a daemon beyond `forbidden`; the audit row
  of such a refusal names the role as the cause.
- A lifecycle command from an operator addressed to a daemon they may not see is refused as today
  (daemon visibility), and is audited with the outcome "refused".
- A create-worktree refused because the same connection already has one in flight ("busy") is
  audited with the outcome "refused".
- Two sessions or tabs of the same user send lifecycle commands at once: each command is judged
  and audited on its own; one entry per command.
- Browsers: the refusal and the audit are decided by the orchestrator, so they are the same
  whichever supported browser sends the command.
- Commands other than the four lifecycle ones (sending a prompt, answering a permission, terminal
  input, renaming, project setup, review) keep today's rules and are not audited by this feature,
  though a viewer's refusal of them stays as #1736 made it.

## Requirements *(mandatory)*

### Functional Requirements

- **FR-001..FR-004** (role rule: viewer refused the four commands, operator and owner relayed,
  judged at the time of each request, role before visibility): **satisfied by #1736**, with the
  refusal `error {code: "forbidden"}`. No work here; this feature MUST NOT change them.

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

- **Lifecycle command**: create worktree, start session, restart task, stop session; each with the
  audit action it writes.
- **Audit entry**: the existing append-only record of actor, time, action, target and detail; the
  outcome goes in the detail.

## Success Criteria *(mandatory)*

### Measurable Outcomes

- **SC-001, SC-002** (a viewer is refused every lifecycle command, an operator and an owner
  succeed as before): **satisfied by #1736**; this feature keeps them true (its tests still pass).
- **SC-003**: Every lifecycle command leaves exactly one audit entry,
  and an owner can tell from the log alone who did what to which worktree or session and whether
  it worked.
- **SC-004**: No audit entry contains the text of a prompt.

## Assumptions

- The role rule is #1736's: owner and operator may change, a viewer may not, for every write
  request, refused with `forbidden` (code: `authz::may_change` in `ws.rs`, see plan.md). Role and visibility checks are not
  moved or re-implemented here; the audit observes their refusals (spec orchestrator FR-019).
- The client API has no delete-worktree or delete-session request today; deleting is out of scope,
  a lifecycle command added later gets the same audit.
- Refusals of lifecycle commands, whatever their cause, are audited because
  specs/1722-rn-client-k8s/spec.md FR-020 asks for every refusal to be logged; daemon-side failures are audited with the outcome "failed" because orchestrator FR-020
  asks for the outcome.
- Today the orchestrator names a connection's changes by its role only; FR-008 makes lifecycle
  entries name the user. Whether the existing token and upstream entries follow is a plan choice.
- Tests are written and seen failing first (constitution I); that is how the work is built, not a
  requirement of the feature.
- No web client change is needed. The orchestrator user guide's audit-log description is updated to
  list these commands (constitution VII); its roles text already covers the refusal (#1736).
- Hiding lifecycle actions from a viewer in the client is a separate client concern and out of
  scope.
