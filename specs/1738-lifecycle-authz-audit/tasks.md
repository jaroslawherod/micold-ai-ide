# Tasks: Role rules and audit for worktree and session lifecycle commands

**Input**: Design documents from `specs/1738-lifecycle-authz-audit/`

**Prerequisites**: plan.md, spec.md, research.md, data-model.md, contracts/lifecycle-audit.md,
quickstart.md

**Tests**: required (constitution I, Test-First). Each test task is written and seen failing before
the implementation task it covers.

**Organization**: by user story; each story is testable on its own.

## Format: `[ID] [P?] [Story] Description`

- **[P]**: can run in parallel (different files, no dependency on an unfinished task)
- **[Story]**: US1, US2

## Path Conventions

- Orchestrator source: `crates/micold-daemon/src/orchestrator/`
- Orchestrator integration suite: `crates/micold-daemon/tests/orchestrator/`
- Commands: `scripts/build-lock.sh cargo test -p micold-daemon --lib orchestrator::<module>` (unit),
  `scripts/build-lock.sh cargo test -p micold-daemon --test orchestrator ws_lifecycle`
  (integration), per [quickstart.md](quickstart.md)

---

## Phase 1: Setup

**Purpose**: the new module and the new suite exist and compile.

- [ ] T001 [P] Create `crates/micold-daemon/src/orchestrator/lifecycle.rs` with a module doc (role
  rule and audit of the four lifecycle requests, #1738) and an empty `#[cfg(test)] mod tests`, and
  register it with `mod lifecycle;` (crate-visible as the other orchestrator modules) in
  `crates/micold-daemon/src/orchestrator/mod.rs`
- [ ] T002 [P] Create `crates/micold-daemon/tests/orchestrator/ws_lifecycle.rs` and add
  `mod ws_lifecycle;` to `crates/micold-daemon/tests/orchestrator/main.rs`. Add the suite's
  helpers, reusing existing ones (no copies): `start(role)` = `Api::start_with_tokens` with
  `StaticAuthenticator::new(role)` and a linked daemon `d1` (as `ws_project_prompt.rs` and
  `ws_upstreams.rs` do), request builders for `create_worktree`, `create_session`, `end_session`,
  `restart_task` (the `create_worktree` JSON shape of `ws_project_prompt.rs:68`), and
  `rows(&api)` = `ws_upstreams::audit_rows(api.orchestrator.dir.path())` filtered to the four
  actions

---

## Phase 2: Foundational (blocks both stories)

**Purpose**: recognise a lifecycle request. Both the role rule (US1) and the audit (US2) key on it.

- [ ] T003 Write failing unit tests in `crates/micold-daemon/src/orchestrator/lifecycle.rs`:
  `LifecycleCommand::of` returns `CreateWorktree{daemon,project,branch}`,
  `StartSession{daemon,project,location}`, `StopSession{daemon,session}`,
  `RestartTask{daemon,task}` for `RequestBody::{CreateWorktree, CreateSession, EndSession,
  RestartTask}` and `None` for every other request (at least `SendPrompt`, `ListDaemons`,
  `DeleteProject`); `action()` is `worktree.create`, `session.start`, `session.stop`,
  `task.restart` respectively (data-model.md *LifecycleCommand*)
- [ ] T004 Implement `LifecycleCommand` (`of`, `action`) in
  `crates/micold-daemon/src/orchestrator/lifecycle.rs`; `of` destructures `CreateSession` with
  `prompt: _` so the prompt is never kept (FR-006). T003 passes

**Checkpoint**: lifecycle requests are recognised; nothing in `ws.rs` uses it yet.

---

## Phase 3: User Story 1 - A viewer cannot change worktrees or sessions (Priority: P1) 🎯 MVP

**Goal**: the orchestrator refuses the four lifecycle requests to a viewer with
`refused`/`not_permitted`, before the daemon-visibility rule, and relays them for operator and
owner as today.

**Independent Test**: `ws_lifecycle` as viewer: each request refused `not_permitted`, nothing
reaches the daemon; as operator and owner: each relayed as before.

### Tests for User Story 1 (write first, see them fail)

- [ ] T005 [P] [US1] Unit test in `crates/micold-daemon/src/orchestrator/authz.rs` (beside the
  `may_write_settings` tests): `may_change_lifecycle` is true for `Role::Owner` and
  `Role::Operator`, false for `Role::Viewer` (FR-001, FR-002)
- [ ] T006 [P] [US1] Integration tests in `crates/micold-daemon/tests/orchestrator/ws_lifecycle.rs`:
  (a) a viewer sends each of the 4 requests: each reply is `{"type":"error","code":"refused",
  "reason":"not_permitted"}`, and no worktree is created, no session starts, the running session
  keeps running (list them after), the interrupted task stays listed by `list_interrupted_tasks`
  (US1 scenarios 1-3, 6; SC-001), while a viewer's `list_daemons` and `send_prompt` keep today's
  replies (other commands unchanged, spec edge case); (b) a viewer naming a daemon it cannot see still gets
  `not_permitted` (FR-004); (c) operator and owner: create worktree, start session, stop session
  and restart task get the same replies as before (US1 scenario 4; SC-002); (d) role changed
  operator → viewer with `StaticAuthenticator::set_role` on an open socket: the next lifecycle
  request is refused (US1 scenario 7, FR-003). For the restart, reuse the interrupted-task setup
  of `crates/micold-daemon/tests/orchestrator/ws_stateless_restart.rs:66-90` (extract a shared
  helper there rather than copying it). That setup must run as owner (`add_org_token` is
  owner-only), so the helper starts with the owner role and the test then calls
  `StaticAuthenticator::set_role(Role::Viewer | Role::Operator)` before the restart request

### Implementation for User Story 1

- [ ] T007 [P] [US1] Add `pub fn may_change_lifecycle(role: Role) -> bool` (operator or owner) to
  `crates/micold-daemon/src/orchestrator/authz.rs`, and revise its module doc ("D1: every
  signed-in user who can see a daemon may drive its sessions") to name the lifecycle exception
  (research R1). T005 passes
- [ ] T008 [US1] In `Connection::request` in `crates/micold-daemon/src/orchestrator/ws.rs`, for
  `Some(cmd) = LifecycleCommand::of(&request.body)`, ask `authz::may_change_lifecycle(self.role())`
  before `refuse_drive` and before the `CREATES_IN_FLIGHT` check; on no, reply
  `ServerMessage::refused(id, authz::NOT_PERMITTED, …)` without reading the daemon list or
  relaying. T006 passes
- [ ] T009 [US1] User guide `docs/user-guide/orchestrator-mode.md`: in the roles text (near *Manage
  people*, line ~215), say that creating a worktree, starting or stopping a session and restarting
  an interrupted task need the operator or owner role, and that a viewer is refused "not
  permitted" (research R6, constitution VII)

**Checkpoint**: US1 complete; viewers can no longer change worktrees or sessions.

---

## Phase 4: User Story 2 - Lifecycle commands appear in the audit log (Priority: P2)

**Goal**: every lifecycle request leaves exactly one audit row with actor, action, target and
outcome, written when the outcome is known; no prompt text; an audit failure changes nothing.

**Independent Test**: `ws_lifecycle` as operator: create, start, stop leave three `outcome=ok`
rows naming `user:test-user`; as viewer, one try leaves one `outcome=refused by=role` row.

### Part A: start, stop, restart and every refusal (split for milestone M2)

- [ ] T010 [P] [US2] Failing unit tests in `crates/micold-daemon/src/orchestrator/lifecycle.rs`:
  `target(started)` per command exactly as contracts/lifecycle-audit.md *Target*
  (`daemon=<d> project=<p> branch=<b>`; `daemon=<d> project=<p> location=<l>` plus
  ` session=<id>` only when `started` is `Some`; `daemon=<d> session=<s>`; `daemon=<d> task=<t>`);
  `Outcome::detail` for `Ok`, `Refused{by: Role|Visibility|Busy}`, `Failed{reason}` exactly as
  data-model.md *Outcome* (`outcome=ok`, `outcome=refused by=role reason=not_permitted`,
  `outcome=refused by=visibility reason=not_permitted`, `outcome=refused by=busy reason=busy`,
  `outcome=failed reason=<reason>`); a `CreateSession` with a distinctive prompt yields no target
  or detail containing it (FR-006, SC-004); `actor(Some(user), role)` is `user:<id>` and
  `actor(None, Role::Viewer)` is `client:viewer` (FR-008)
- [ ] T011 [US2] Failing unit test in `crates/micold-daemon/src/orchestrator/lifecycle.rs`:
  with a `TokenService` on a temporary SQLite store, `LifecycleAudit::write` appends exactly one
  row with the given actor, action, target and detail, called from inside a tokio runtime
  (the append runs in `spawn_blocking`, research R2)
- [ ] T012 [US2] Implement in `crates/micold-daemon/src/orchestrator/lifecycle.rs`: `Outcome`
  (`Ok`, `Refused { by }`, `Failed { reason }`) with `detail()`; `LifecycleCommand::target`;
  `actor(user: Option<&UserId>, role: Role)`; `LifecycleAudit { tokens: Arc<TokenService>, actor:
  String }` (`Clone + Send + 'static`) with `async fn write(&self, cmd, started, outcome)` that runs
  `TokenService::audit` in `spawn_blocking` and awaits it. The failure reason is the `ApiError`'s
  `reason`, else its `code` name, never `ApiError.message`. In
  `crates/micold-daemon/src/orchestrator/tokens.rs`, make `audit()`'s warn line action-neutral
  ("audit row not written"). T010 and T011 pass
- [ ] T013 [US2] Failing integration tests in
  `crates/micold-daemon/tests/orchestrator/ws_lifecycle.rs`: (a) operator starts a session (with a
  distinctive prompt), stops it, restarts an interrupted task: rows `session.start`
  (`… session=<id>`, `outcome=ok`), `session.stop`, `task.restart`, each actor `user:test-user`,
  and no row field contains the prompt (US2 scenarios 2, 3, 6, 8; scenario 7's two users cannot be shown here, `StaticAuthenticator` signs in only `test-user`: the row naming `user:test-user` rather than the role plus T010's `actor` test cover it); (b) a viewer's 4 refused
  requests leave 4 rows `outcome=refused by=role reason=not_permitted` (scenario 4); (c) an
  operator naming a daemon it cannot see: one row `by=visibility`; (d) an operator starting a
  session in an unknown project: the error reply is unchanged, one row `outcome=failed`, no `ok`
  row (scenario 5); (e) exactly one row per request throughout (SC-003). Rows for
  `worktree.create` ok, failed and busy are asserted in T018, not here
- [ ] T014 [US2] Failing integration test in `crates/micold-daemon/tests/orchestrator/ws_lifecycle.rs`
  for FR-007: the `start_with_tokens` seed opens the store (which migrates it) and installs
  `CREATE TRIGGER … BEFORE INSERT ON audit_log BEGIN SELECT RAISE(FAIL, 'audit down'); END`; the
  orchestrator's start does not undo it (the sqlx migrator applies only versions not yet recorded
  in `_sqlx_migrations`). An operator's start session, stop session and restart task then get the
  same replies and effects as without the trigger (the session starts and stops, the task
  restarts). Then the test drops the trigger through a second store handle and sends one more
  start session: exactly one row appears for it, so the test is red until T015 writes rows and
  shows the failed appends did not break the connection. The warn line comes from the existing
  `TokenService::audit` failure path; the suite has no log capture, so it is not asserted
- [ ] T015 [US2] In `crates/micold-daemon/src/orchestrator/ws.rs`: add
  `Connection::lifecycle_actor()` (`lifecycle::actor(self.user.as_ref(), self.role())`) and build a
  `LifecycleAudit` per lifecycle request from the directory's `github_token_store()` (none: log at
  `debug`, write nothing). Await `write` at each outcome point for `create_session`,
  `end_session`, `restart_task`, and for the role and visibility refusals of all four requests: role
  refusal (`Refused{by: Role}`), `refuse_drive` refusal (`Refused{by: Visibility}`), a failed daemon
  list (`Failed{reason: "internal"}`), and after each directory call (`Ok`, with the new session id
  for `create_session`, or `Failed`) before its `?`. T013 and T014 pass
- [ ] T016 [US2] User guide `docs/user-guide/orchestrator-mode.md`: in the audit text, list the
  actions `session.start`, `session.stop`, `task.restart` with their outcome (ok, refused, failed),
  that a refused worktree creation is recorded too, that the actor is the signed-in user, and that
  no prompt is recorded (research R6). `worktree.create` ok and failed rows are documented by T021

### Part B: the worktree create, audited once even after its socket closes (split for milestone M3)

- [ ] T017 [P] [US2] Failing unit test in `crates/micold-daemon/src/orchestrator/lifecycle.rs`:
  an armed `AuditGuard` dropped inside a tokio runtime leaves exactly one row
  `outcome=failed reason=outcome_unknown` (poll the store until it appears, bounded); a guard
  consumed by `AuditGuard::write(outcome)` leaves only that row (data-model.md *LifecycleAudit*)
- [ ] T018 [P] [US2] Failing integration tests in
  `crates/micold-daemon/tests/orchestrator/ws_lifecycle.rs`: (a) operator creates a worktree: one
  row `worktree.create` `daemon=d1 project=<p> branch=<b>` `outcome=ok` (US2 scenario 1);
  (b) a third create while `CREATES_IN_FLIGHT` (2) are in flight: reply `busy`, one row
  `by=busy reason=busy`; (c) create in an unknown project: one row `outcome=failed`, no `ok` row;
  (d) the client closes the socket before the daemon answers: the worktree is still created and exactly one row
  `outcome=ok` appears (clarification 1, SC-003); (e) with the T014 audit-down trigger installed,
  a create gets the same reply and the worktree is created (FR-007 on the detached path). No test
  of the busy limit exists today, so (b) is the first. To hold a create in flight for (b) and (d),
  stall it with a `.git/hooks/reference-transaction` hook in the project repository, as
  `crates/micold-daemon/tests/orchestrator/ws_stateless_restart.rs:136-146` does; extract that
  hook set-up into a shared helper there rather than copying it. That hook stalls only the first
  try (a marker file lets later ones pass), so give the helper a stall-every-time mode with a
  configurable sleep, so that two creates are held at once for (b)
- [ ] T019 [US2] Implement `LifecycleAudit::guard(cmd) -> AuditGuard` in
  `crates/micold-daemon/src/orchestrator/lifecycle.rs`: armed until `AuditGuard::write` consumes
  it; dropped armed, it writes `Failed{reason: "outcome_unknown"}` on a `std::thread::spawn`
  thread, not joined (research R3). T017 passes
- [ ] T020 [US2] In the `RequestBody::CreateWorktree` arm of `Connection::request` in
  `crates/micold-daemon/src/orchestrator/ws.rs`: audit the busy refusal (`Refused{by: Busy}`);
  run the create in a `tokio::spawn`ed task that owns a `LifecycleAudit` and an armed guard,
  awaits `directory.create_worktree`, writes the outcome through the guard and sends the reply to
  the sink (ignored when closed); put a waiter on its `JoinHandle` into `terminals.creates` so the
  busy limit is unchanged and a socket close aborts only the waiter. Update the `creates` field doc
  (`ws.rs:284`). Keep the role and visibility refusal rows T015 added for this request. T018
  passes
- [ ] T021 [US2] User guide `docs/user-guide/orchestrator-mode.md`: add `worktree.create` to the
  audit text, with its outcome (ok, refused including busy, failed) and that it is recorded when the
  daemon answers, even if the browser has closed (research R6)

**Checkpoint**: US2 complete; every lifecycle request leaves exactly one row.

---

## Phase 5: Polish & cross-cutting

- [ ] T022 Run every command of `specs/1738-lifecycle-authz-audit/quickstart.md` and `mise run
  gate`; record the results in quickstart.md (close unit)

---

## Dependencies & Execution Order

- Setup (T001-T002) → Foundational (T003-T004) → US1 (T005-T009) → US2 Part A (T010-T016) →
  US2 Part B (T017-T021) → Polish (T022).
- US2 depends on US1 only for the role-refusal row (T015 writes it at the check T008 adds).
- Part B depends on Part A (`LifecycleAudit`, `Outcome`).
- Within a phase: each test task before the implementation task that makes it pass.

## Parallel Opportunities

- T001 and T002 (different files).
- T005 and T007 are the authz unit pair; T005 with T006 (different files).
- T010 with T013's suite set-up (different files); T011 follows T010 in the same file.
- T017 alongside T018 (different files).

## Implementation Strategy

1. MVP = Setup + Foundational + US1: viewers are refused. Ship it (M1).
2. Add the audit for start, stop, restart and all refusals (M2).
3. Add the detached, socket-independent worktree create and its audit (M3).
4. The close unit runs the quickstart and the gate (T022).

No existing suite sends a lifecycle request as a viewer (checked: `ws_project_prompt.rs` and
`ws_upstreams.rs` use `Role::Viewer` only for owner-only requests; `ws_project_delete.rs`,
`ws_auth.rs`, `ws_signin.rs`, `client_enroll_api.rs` and
`apps/client/e2e/stack/signin.spec.ts` send none of the four), so US1 changes no existing test.

## Milestones

Each milestone merges to `main` on its own, through one PR (speckit-autopilot).

### M1 — Viewers are refused lifecycle commands 🎯 MVP

- **Tasks**: T001–T009
- **Deliverable**: on `main`, a viewer sending `create_worktree`, `create_session`, `end_session`
  or `restart_task` is refused `not_permitted` before daemon visibility and nothing is relayed;
  operator and owner are relayed as before; the user guide says so.
- **Satisfies**: US1 acceptance scenarios 1–7; FR-001, FR-002, FR-003, FR-004; SC-001, SC-002
- **Verify**: `scripts/build-lock.sh cargo test -p micold-daemon --lib orchestrator::authz`,
  `scripts/build-lock.sh cargo test -p micold-daemon --lib orchestrator::lifecycle` and
  `scripts/build-lock.sh cargo test -p micold-daemon --test orchestrator ws_lifecycle`
- **Depends on**: —
- **Tier**: full

### M2 — Start, stop, restart and refusals in the audit log

- **Tasks**: T010–T016
- **Deliverable**: on `main`, each `create_session`, `end_session` and `restart_task`, and every
  role or visibility refusal of the four requests, leaves exactly one audit row naming the user,
  the action, the target and the outcome, with no prompt text; a failed append changes nothing.
- **Satisfies**: US2 acceptance scenarios 2–8 (scenario 4 for all four requests; scenario 7 by
  T010's `actor` unit test plus rows naming `user:test-user`); FR-005 (except
  `worktree.create` ok/failed/busy rows), FR-006, FR-007, FR-008; SC-003 (partial: all but
  `worktree.create`), SC-004. The `failed reason=internal` detail of a failed daemon list is covered
  by T010's detail test only, not by the integration suite
- **Verify**: `scripts/build-lock.sh cargo test -p micold-daemon --lib orchestrator::lifecycle` and
  `scripts/build-lock.sh cargo test -p micold-daemon --test orchestrator ws_lifecycle`
- **Depends on**: M1
- **Tier**: full

### M3 — Worktree creation audited once, even after the socket closes

- **Tasks**: T017–T021
- **Deliverable**: on `main`, each `create_worktree` leaves exactly one row (`ok`, `failed`, or
  `refused by=busy`), written when the daemon answers even if the client has disconnected.
- **Satisfies**: US2 acceptance scenario 1; FR-005 (create), SC-003; clarification 1 (D5)
- **Verify**: `scripts/build-lock.sh cargo test -p micold-daemon --lib orchestrator::lifecycle` and
  `scripts/build-lock.sh cargo test -p micold-daemon --test orchestrator ws_lifecycle`
- **Depends on**: M2
- **Tier**: full

T022 (Polish) changes no code: it is left to the close unit.
