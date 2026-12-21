# Feature Specification: Default session renames and deletes worktrees through the tool server

**Feature Branch**: `feat/2327_constitution-let-a-default-project-root-session`

**Created**: 2026-12-10

**Status**: Draft

**Input**: User description: "Constitution: let a Default (project-root) session rename and delete
worktrees through the tool server" (GitHub issue #2327). Principle III of the constitution says a
Default session "MUST NOT rename, modify, or remove a worktree by any means, the tool server
included", so the agent tools `rename_worktree` and `delete_worktree` refuse a Default session with
`refused_by_policy`. That blocks the Default session, where an orchestrator or supervisor runs: it
cannot remove the finished worktrees of the sessions it started, and the user deletes each one by
hand in the app. Wanted: amend Principle III (with a version bump) so a Default session MAY rename
and delete a worktree through the application's tool server, keep the ban on any other means, keep
the delete confirmation and the existing guards, update the enforcing code, tests, gate text and
docs, and cover the Default-session path with integration tests.

## User Scenarios & Testing *(mandatory)*

### User Story 1 - An orchestrator in the Default session cleans up finished worktrees (Priority: P1)

An assistant running in the project folder (the Default session) starts work in worktrees of its
own and, once that work is merged, deletes those worktrees with `delete_worktree`. The user is asked
in the app, as for any worktree deletion, and on approval the worktree (and, unless the assistant
asked to keep it, its branch) is removed. The user no longer deletes each finished worktree by hand.

**Why this priority**: This is the problem the issue reports: the supervisor cannot clean up after
itself, and the manual cleanup falls on the user.

**Independent Test**: From a Default session, call `delete_worktree` on an existing worktree with no
live sessions, approve the dialog, and check the worktree is gone from the project and from every
window; decline it, and check nothing changed.

**Acceptance Scenarios**:

1. **Given** a Default session and a worktree `W` with no live sessions, **When** the session calls
   `delete_worktree` for `W` and the user approves, **Then** `W` is removed exactly as a deletion from
   a worktree session would remove it, and the call succeeds.
2. **Given** the same request, **When** the user declines or does not answer in time, **Then** the
   call fails as declined (`refused_by_policy`, declined by the user) or `needs_confirmation`
   respectively, and `W` is untouched.
3. **Given** a worktree `W` with a live session, **When** a Default session calls `delete_worktree`
   for `W` without `stop_sessions`, **Then** the call is refused naming the live sessions, the user
   is not asked, and `W` is untouched; with `stop_sessions` the same rules as for a worktree caller
   apply.
4. **Given** a Default session, **When** it calls `delete_worktree` for `default` (the project
   folder), **Then** the call is refused as it is for every caller, and nothing changes.
5. **Given** a worktree `H` the user created by hand in the app (its recorded parent is not a
   session of the caller), **When** a Default session calls `delete_worktree` for `H`, **Then** the
   request goes through the same checks and the same delete dialog as for a worktree it made (FR-016):
   a Default session may target every worktree of the project, and the dialog is the user's safeguard.

---

### User Story 2 - The Default session renames a worktree (Priority: P2)

An assistant in the Default session gives a worktree a new display name with `rename_worktree`,
for example to mark a worktree as finished or to match its issue.

**Why this priority**: Same restriction, smaller impact than deletion: a wrong name is cosmetic,
while a worktree that cannot be removed piles up.

**Independent Test**: From a Default session, call `rename_worktree` on an existing worktree and
check the new name appears in the sidebar of every window while the folder and branch stay the same.

**Acceptance Scenarios**:

1. **Given** a Default session and a worktree `W`, **When** the session calls `rename_worktree` for
   `W` with a valid new name, **Then** `W` shows the new name, its folder and branch are unchanged,
   and the call succeeds under the same rules as for a worktree caller: no dialog, as a rename from
   a worktree session today; only deletion asks the user.
2. **Given** a Default session, **When** it calls `rename_worktree` for `default` or with an empty
   name, **Then** the call is refused exactly as it is for any other caller.

---

### User Story 3 - The rules say what the tools do (Priority: P3)

A contributor or reviewer reading the constitution, the isolation and lifecycle gate, and the
agent-tools user guide finds the same rule the tool server applies: a Default session may create,
rename and delete worktrees through the application's tool server only, and never by any other
means.

**Why this priority**: The constitution governs every later change; text that contradicts the code
misleads reviewers and future features.

**Independent Test**: Read Principle III, the gate, the version line and the user guide, and compare
them with the tool server's behaviour for a Default caller.

**Acceptance Scenarios**:

1. **Given** the amended constitution, **When** a reader looks up Principle III, **Then** it permits
   a Default session to create, rename and delete a worktree through the application's tool server,
   still forbids doing so by a `git worktree` command, a script or a file operation, and still
   forbids modifying a worktree in any other way.
2. **Given** the amended constitution, **When** a reader checks the version line and the sync
   impact report, **Then** the version is bumped per Governance, the amendment date is updated, and
   the rationale is recorded.
3. **Given** the user guide, **When** a user reads what a session in the project folder can do,
   **Then** it says such a session can rename and delete worktrees, with the delete dialog, and no
   longer says it is refused.

---

### Edge Cases

- A Default session deletes a worktree that hosts the session that created it, or any other
  session: the live-session guard (`stop_sessions`) applies unchanged.
- Two Default sessions ask to delete the same worktree: once one request is approved and the
  worktree is removed, the other request's dialog closes by itself and that request fails with not
  found; nothing else is removed. How the two dialogs queue follows the existing dialog rules.
- A Default session deletes a worktree while a worktree session renames it: whichever finishes
  first wins; a rename after the removal fails with not found, and a deletion after the rename
  removes the worktree under its new name.
- A Default session deletes a worktree whose session is running a turn: the live-session guard
  refuses it without `stop_sessions`; with `stop_sessions` the session is stopped first, as for a
  worktree caller.
- The delete dialog appears in every open app window, desktop and web client alike; the first answer
  from any window counts and the dialog closes in the others. With no window open, or no answer
  within 60 seconds, the request fails with `needs_confirmation` and nothing changes.
- An empty or `default` target, or an empty new name, is refused without asking the user.
- A Default session targets a worktree of another project: it is reported as not found, as today.
- A Default session targets a worktree that does not exist: not found, as today; the user is not
  asked.
- The confirmation dialog for a Default caller names the caller as the project folder (`default`)
  rather than a worktree, and lists what the deletion would lose, as for any worktree deletion.
- A Default session is not inside any worktree, so its request is never a request to delete its own
  worktree; the self-deletion flow ("the session ends") never applies to it.
- The tool-server permission does not extend to shell access: a Default session that runs
  `git worktree remove` or deletes a worktree folder directly is still in breach of Principle III;
  the application does not gain a new way to stop that, but the rule text and agent guidance keep
  forbidding it.

## Clarifications

### Session 2026-12-10

- Q: Which worktrees may a Default session rename and delete: every worktree it can see, or only
  worktrees whose recorded parent is `default`? → A: Every worktree of the project. A caller's
  targets are its address scope (spec 1857 FR-015, spec 1945 FR-001), which for a Default caller is
  the whole project; a worktree caller may already delete any worktree in its neighbourhood, not
  only its children, and changing visibility is out of scope. The delete dialog is the safeguard.
  _(agent-resolved: crates/micold-daemon/src/mcp/tools.rs#Scope)_
- Q: Should a rename from a Default session ask the user first? → A: No. Rename proceeds without a
  dialog for every caller (`decide` returns `Proceed`; `ConfirmedOp` has no rename), the issue asks
  to "keep the user confirmation for delete" only, and adding a rename dialog is out of scope.
  _(agent-resolved: crates/micold-core/src/mcp/policy.rs#decide; issue #2327 Wanted)_

## Requirements *(mandatory)*

### Functional Requirements

- **FR-001**: The tool server MUST let a Default session call `delete_worktree`; the request MUST go
  through the same checks, the same user confirmation and the same removal as a request from a
  worktree session.
- **FR-002**: The tool server MUST let a Default session call `rename_worktree`, under the same
  checks as a request from a worktree session, and without a confirmation dialog.
- **FR-003**: A Default session's `delete_worktree` request MUST still wait for the user's approval;
  a declined request MUST fail as declined by the user and an unanswered one with
  `needs_confirmation`, leaving the worktree untouched in both cases.
- **FR-004**: The existing guards MUST hold for a Default caller exactly as for any caller: a
  worktree with live sessions is refused unless `stop_sessions` is given, `default` cannot be renamed
  or deleted, an empty name is refused, and a worktree outside the project is not found.
- **FR-005**: A refusal that applies before confirmation MUST still be decided before the user is
  asked, so a request that would be refused never shows a dialog.
- **FR-006**: A Default session's `rename_worktree` or `delete_worktree` request MUST never be
  refused because of where the caller runs, and no refusal of these two tools MUST cite Principle
  III.
- **FR-007**: Every other operation's policy MUST stay as it is: the change is limited to
  `rename_worktree` and `delete_worktree` for a Default caller.
- **FR-008**: The audit log MUST record a Default session's rename and delete requests and their
  outcomes as it records them for worktree callers.
- **FR-009**: Principle III of the constitution MUST be amended so a Default session MAY create,
  rename and delete a worktree through the application's tool server (`create_worktree`,
  `rename_worktree`, `delete_worktree`), with the rationale that the application performs the
  operation after its own checks and, for deletion, the user's confirmation; it MUST keep forbidding
  a Default session to create, rename or remove a worktree by any other means (a `git worktree`
  command, a script, a file operation) and to modify a worktree in any other way. The rationale
  sentence that justifies the old ban ("Renaming and removing stay forbidden ...") MUST be replaced
  by the new rationale, so no text in the principle argues against the exception.
- **FR-010**: The constitution's version MUST be bumped per its Governance section (a material
  expansion of existing guidance: MINOR, 3.0.0 to 3.1.0) and its last-amended date updated, and a
  3.1.0 Sync Impact Report MUST be added to `.specify/memory/constitution-history.md` listing the
  amended principle and every dependent file checked.
- **FR-011**: The isolation and lifecycle gate MUST state that the Default-session exception,
  including renaming and deleting through the tool server, is covered by integration tests.
- **FR-012**: The spec-kit templates and any other file that restates Principle III's Default
  exception MUST be consistent with the amended text.
- **FR-013**: The user guide for agent tools MUST say a session in the project folder can rename and
  delete worktrees through the tools, with the delete dialog, and MUST no longer say it is refused.
- **FR-014**: Integration tests MUST cover, through the running tool server: a Default session
  deleting a worktree after approval, the same request declined (worktree untouched), the
  live-session guard for a Default caller, the `default` guard for a Default caller, and a Default
  session renaming a worktree, and two Default sessions deleting the same worktree (one removal, the
  other not found).
- **FR-015**: The project's test suite MUST verify the new rule, and no test MUST still expect a
  Default caller to be refused these two tools.
- **FR-016**: A Default session MAY rename and delete every worktree of its project, whoever made
  it or whatever its recorded parent: the target set is the caller's existing address scope, which for
  a Default caller is the whole project, with the delete dialog as the user's safeguard (see User
  Story 1, scenario 5). No parent-based restriction is added.

### Key Entities

- **Default session**: a session that runs in the project's own root folder, presented as
  `default`; it is not bound to any worktree.
- **Worktree operation request**: a `rename_worktree` or `delete_worktree` call, with its caller's
  location, its target worktree and, for deletion, the user's answer.
- **Policy decision**: what the tool server decides before acting: proceed, ask the user, or refuse
  with a category and a reason.

## Success Criteria *(mandatory)*

### Measurable Outcomes

- **SC-001**: An assistant in the project folder can remove a finished worktree with one tool call
  and one user approval, with no manual deletion in the app.
- **SC-002**: 0 of the Default-session rename and delete requests that pass the existing guards are
  refused because of where the caller runs.
- **SC-003**: 100% of Default-session delete requests that the user declines or does not answer leave
  the worktree as it was.
- **SC-004**: The constitution, the gate, the templates and the user guide contain no statement that
  a Default session may not rename or delete a worktree through the tool server, and all of them
  still forbid doing so by any other means.
- **SC-005**: Each Default-session scenario in FR-014 has a passing integration test.

## Out of scope

- Changing `create_worktree` or any other tool's policy for a Default caller (only
  `rename_worktree` and `delete_worktree` change).
- Adding a confirmation dialog to `rename_worktree` for worktree callers, or changing the dialog's
  timing or the 60-second limit.
- Changing which worktrees and sessions a Default or worktree session can see.
- Preventing, at run time, a Default session from removing a worktree by shell commands or file
  operations; that stays a rule, not an enforcement mechanism.
- The self-deletion flow of a worktree session ("the session ends").

## Assumptions

- The version bump is MINOR (3.1.0): the amendment widens an existing exception rather than
  removing or redefining the principle, as the 1.7.0 amendment that added the create exception did.
- Renaming from a worktree session proceeds without a dialog today; a Default session's rename
  follows the same rule (see Clarifications).
- The issue's note that sessions deleting their own worktree time out waiting for the app's
  confirmation describes an unanswered dialog, which the existing `needs_confirmation` handling
  covers; changing confirmation timing is out of scope.
- The application cannot stop an assistant from running shell commands that remove a worktree; the
  ban on other means stays a rule enforced by the constitution, review and agent guidance, as it is
  today for creation.
- The audit log, the confirmation dialog and the removal itself need no new behaviour beyond
  accepting a Default caller; they already handle worktree callers.
