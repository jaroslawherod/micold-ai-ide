# Tasks: Audit of worktree and session lifecycle commands

**Input**: Design documents from `specs/1738-lifecycle-authz-audit/`

**Prerequisites**: plan.md, spec.md, research.md, data-model.md, contracts/lifecycle-audit.md,
quickstart.md

**Tests**: required (constitution I, Test-First). Each test task is written and seen failing before
the implementation task it covers.

**Organization**: one story (US2); US1, the role rule, is satisfied by #1736 and has no tasks
(ledger D10).

## Format: `[ID] [P?] [Story] Description`

- **[P]**: can run in parallel (different files, no dependency on an unfinished task)
- **[Story]**: US2

## Path Conventions

- Orchestrator source: `crates/micold-daemon/src/orchestrator/`
- Orchestrator integration suite: `crates/micold-daemon/tests/orchestrator/`
- Commands: `scripts/build-lock.sh cargo test -p micold-daemon --lib orchestrator::<module>` (unit),
  `scripts/build-lock.sh cargo test -p micold-daemon --test orchestrator ws_lifecycle`
  (integration), per [quickstart.md](quickstart.md)

---

## Phase 1: Setup

**Purpose**: the new module and the new suite exist and compile.

- [x] T001 [P] Create `crates/micold-daemon/src/orchestrator/lifecycle.rs` with a module doc (audit
  of the four lifecycle requests, #1738) and an empty `#[cfg(test)] mod tests`, and
  register it with `mod lifecycle;` (crate-visible as the other orchestrator modules) in
  `crates/micold-daemon/src/orchestrator/mod.rs`
- [x] T002 [P] Create `crates/micold-daemon/tests/orchestrator/ws_lifecycle.rs` and add
  `mod ws_lifecycle;` to `crates/micold-daemon/tests/orchestrator/main.rs`. Add the suite's
  helpers, reusing existing ones (no copies): `start(role)` = `Api::start_with_tokens` with
  `StaticAuthenticator::new(role)` and a linked daemon `d1` (as `ws_project_prompt.rs` and
  `ws_upstreams.rs` do), request builders for `create_worktree`, `create_session`, `end_session`,
  `restart_task` (the `create_worktree` JSON shape of `ws_project_prompt.rs:68`), and
  `rows(&api)` = `ws_upstreams::audit_rows(api.orchestrator.dir.path())` filtered to the four
  actions

---

## Phase 2: Foundational

**Purpose**: recognise a lifecycle request. The audit keys on it.

- [x] T003 Write failing unit tests in `crates/micold-daemon/src/orchestrator/lifecycle.rs`:
  `LifecycleCommand::of` returns `CreateWorktree{daemon,project,branch}`,
  `StartSession{daemon,project,location}`, `StopSession{daemon,session}`,
  `RestartTask{daemon,task}` for `RequestBody::{CreateWorktree, CreateSession, EndSession,
  RestartTask}` and `None` for every other request (at least `SendPrompt`, `ListDaemons`,
  `DeleteProject`); `action()` is `worktree.create`, `session.start`, `session.stop`,
  `task.restart` respectively (data-model.md *LifecycleCommand*)
- [x] T004 Implement `LifecycleCommand` (`of`, `action`) in
  `crates/micold-daemon/src/orchestrator/lifecycle.rs`; `of` destructures `CreateSession` with
  `prompt: _` so the prompt is never kept (FR-006). T003 passes

**Checkpoint**: lifecycle requests are recognised; nothing in `ws.rs` uses it yet. The role rule
is #1736's and is not touched.

---

## Phase 3: User Story 2 - Lifecycle commands appear in the audit log (Priority: P1)

**Goal**: every lifecycle request leaves exactly one audit row with actor, action, target and
outcome, written when the outcome is known; no prompt text; an audit failure changes nothing.

**Independent Test**: `ws_lifecycle` as operator: create, start, stop leave three `outcome=ok`
rows naming `user:test-user`; as viewer, one try leaves one `outcome=refused by=role` row.

### Part A: start, stop, restart and every refusal (milestone M1)

- [x] T005 [P] [US2] Failing unit tests in `crates/micold-daemon/src/orchestrator/lifecycle.rs`:
  `target(started)` per command exactly as contracts/lifecycle-audit.md *Target*
  (`daemon=<d> project=<p> branch=<b>`; `daemon=<d> project=<p> location=<l>` plus
  ` session=<id>` only when `started` is `Some`; `daemon=<d> session=<s>`; `daemon=<d> task=<t>`);
  `Outcome::detail` for `Ok`, `Refused{by: Role|Visibility|Busy}`, `Failed{reason}` exactly as
  data-model.md *Outcome* (`outcome=ok`, `outcome=refused by=role reason=forbidden`,
  `outcome=refused by=visibility reason=not_permitted`, `outcome=refused by=busy reason=busy`,
  `outcome=failed reason=<reason>`); a `CreateSession` with a distinctive prompt yields no target
  or detail containing it (FR-006, SC-004); `actor(Some(user), role)` is `user:<id>` and
  `actor(None, Role::Viewer)` is `client:viewer` (FR-008)
- [x] T006 [US2] Failing unit test in `crates/micold-daemon/src/orchestrator/lifecycle.rs`:
  with a `TokenService` on a temporary SQLite store, `LifecycleAudit::write` appends exactly one
  row with the given actor, action, target and detail, called from inside a tokio runtime
  (the append runs in `spawn_blocking`, research R2)
- [x] T007 [US2] Implement in `crates/micold-daemon/src/orchestrator/lifecycle.rs`: `Outcome`
  (`Ok`, `Refused { by }`, `Failed { reason }`) with `detail()`; `LifecycleCommand::target`;
  `actor(user: Option<&UserId>, role: Role)`; `LifecycleAudit { tokens: Arc<TokenService>, actor:
  String }` (`Clone + Send + 'static`) with `async fn write(&self, cmd, started, outcome)` that runs
  `TokenService::audit` in `spawn_blocking` and awaits it. The failure reason is the `ApiError`'s
  `reason`, else its `code` name, never `ApiError.message`. In
  `crates/micold-daemon/src/orchestrator/tokens.rs`, make `audit()`'s warn line action-neutral
  ("audit row not written"). T005 and T006 pass
- [x] T008 [US2] Failing integration tests in
  `crates/micold-daemon/tests/orchestrator/ws_lifecycle.rs`: (a) operator starts a session (with a
  distinctive prompt), stops it, restarts an interrupted task: rows `session.start`
  (`… session=<id>`, `outcome=ok`), `session.stop`, `task.restart`, each actor `user:test-user`,
  and no row field contains the prompt (US2 scenarios 2, 3, 6, 8; scenario 7's two users cannot be shown here, `StaticAuthenticator` signs in only `test-user`: the row naming `user:test-user` rather than the role plus T005's `actor` test cover it); (b) a viewer's 4 refused
  requests (replies unchanged: `error`/`forbidden`) leave 4 rows `outcome=refused by=role
  reason=forbidden` (scenario 4); (c) an
  operator naming a daemon it cannot see: one row `by=visibility`; a viewer naming one: the
  reply is `forbidden` and one row `by=role`; an owner starting a session: one `ok` row; a role
  downgraded operator → viewer on the open socket (`StaticAuthenticator::set_role`): the next
  request leaves one `by=role` row; (d) an operator starting a
  session in an unknown project: the error reply is unchanged, one row `outcome=failed`, no `ok`
  row (scenario 5); (e) exactly one row per request throughout (SC-003). Rows for
  `worktree.create` ok, failed and busy are asserted in T013, not here
- [x] T009 [US2] Failing integration test in `crates/micold-daemon/tests/orchestrator/ws_lifecycle.rs`
  for FR-007: the `start_with_tokens` seed opens the store (which migrates it) and installs
  `CREATE TRIGGER … BEFORE INSERT ON audit_log BEGIN SELECT RAISE(FAIL, 'audit down'); END`; the
  orchestrator's start does not undo it (the sqlx migrator applies only versions not yet recorded
  in `_sqlx_migrations`). An operator's start session, stop session and restart task then get the
  same replies and effects as without the trigger (the session starts and stops, the task
  restarts). Then the test drops the trigger through a second store handle and sends one more
  start session: exactly one row appears for it, so the test is red until T010 writes rows and
  shows the failed appends did not break the connection. The warn line comes from the existing
  `TokenService::audit` failure path; the suite has no log capture, so it is not asserted
- [x] T010 [US2] In `crates/micold-daemon/src/orchestrator/ws.rs`: add
  `Connection::lifecycle_actor()` (`lifecycle::actor(` the user read through `self.user.lock()` as `ws.rs` does elsewhere (a `std::sync::Mutex<Option<UserId>>`, poison ignored)`, self.role())`) and build a
  `LifecycleAudit` per lifecycle request from the directory's `github_token_store()` (none: log at
  `debug`, write nothing). Await `write` at each outcome point for `create_session`,
  `end_session`, `restart_task`, and for the role and visibility refusals of all four requests: role
  refusal (`Refused{by: Role}`), `refuse_drive` refusal (`Refused{by: Visibility}`), a failed daemon
  list (`Failed{reason: "internal"}`), and after each directory call (`Ok`, with the new session id
  for `create_session`, or `Failed`) before its `?`. T008 and T009 pass
- [x] T011 [US2] User guide `docs/user-guide/orchestrator-mode.md`: in the audit text, list the
  actions `session.start`, `session.stop`, `task.restart` with their outcome (ok, refused, failed),
  that a refused worktree creation is recorded too, that the actor is the signed-in user, and that
  no prompt is recorded (research R6). `worktree.create` ok and failed rows are documented by T016

### Part B: the worktree create, audited once even after its socket closes (milestone M2)

- [ ] T012 [P] [US2] Failing unit test in `crates/micold-daemon/src/orchestrator/lifecycle.rs`:
  an armed `AuditGuard` dropped inside a tokio runtime leaves exactly one row
  `outcome=failed reason=outcome_unknown` (poll the store until it appears, bounded); a guard
  consumed by `AuditGuard::write(outcome)` leaves only that row (data-model.md *LifecycleAudit*)
- [ ] T013 [P] [US2] Failing integration tests in
  `crates/micold-daemon/tests/orchestrator/ws_lifecycle.rs`: (a) operator creates a worktree: one
  row `worktree.create` `daemon=d1 project=<p> branch=<b>` `outcome=ok` (US2 scenario 1);
  (b) a third create while `CREATES_IN_FLIGHT` (2) are in flight: reply `busy`, one row
  `by=busy reason=busy`; (c) create in an unknown project: one row `outcome=failed`, no `ok` row;
  (d) the client closes the socket before the daemon answers: the worktree is still created and exactly one row
  `outcome=ok` appears (clarification 1, SC-003); (e) with the T009 audit-down trigger installed,
  a create gets the same reply and the worktree is created (FR-007 on the detached path). No test
  of the busy limit exists today, so (b) is the first. To hold a create in flight for (b) and (d),
  stall it with a `.git/hooks/reference-transaction` hook in the project repository, as
  `crates/micold-daemon/tests/orchestrator/ws_stateless_restart.rs:341-350` does; extract that
  hook set-up into a shared helper there rather than copying it. That hook makes only the first
  try sleep and then fail (`exit 1`; a marker file lets later ones pass), so give the helper a
  stall-every-time mode that sleeps a configurable time and then exits 0 (the create must still
  succeed in (d), so that two creates are held at once for (b)
- [ ] T014 [US2] Implement `LifecycleAudit::guard(cmd) -> AuditGuard` in
  `crates/micold-daemon/src/orchestrator/lifecycle.rs`: armed until `AuditGuard::write` consumes
  it; dropped armed, it writes `Failed{reason: "outcome_unknown"}` on a `std::thread::spawn`
  thread, not joined (research R3). T012 passes
- [ ] T015 [US2] In the `RequestBody::CreateWorktree` arm of `Connection::request` in
  `crates/micold-daemon/src/orchestrator/ws.rs`: audit the busy refusal (`Refused{by: Busy}`);
  run the create in a `tokio::spawn`ed task that owns a `LifecycleAudit` and an armed guard,
  awaits `directory.create_worktree`, writes the outcome through the guard and sends the reply to
  the sink (ignored when closed); put a waiter on its `JoinHandle` into `terminals.creates` so the
  busy limit is unchanged and a socket close aborts only the waiter. Update the `creates` field doc
  (`ws.rs:445`). Keep the role and visibility refusal rows T010 added for this request. T013
  passes
- [ ] T016 [US2] User guide `docs/user-guide/orchestrator-mode.md`: add `worktree.create` to the
  audit text, with its outcome (ok, refused including busy, failed) and that it is recorded when the
  daemon answers, even if the browser has closed (research R6)

**Checkpoint**: US2 complete; every lifecycle request leaves exactly one row.

---

## Phase 4: Polish & cross-cutting

- [ ] T017 Run every command of `specs/1738-lifecycle-authz-audit/quickstart.md` and `mise run
  gate`; record the results in quickstart.md (close unit)

---

## Dependencies & Execution Order

- Setup (T001-T002) → Foundational (T003-T004) → US2 Part A (T005-T011) → US2 Part B
  (T012-T016) → Polish (T017).
- Part B depends on Part A (`LifecycleAudit`, `Outcome`).
- Within a phase: each test task before the implementation task that makes it pass.

## Parallel Opportunities

- T001 and T002 (different files).
- T005 with T008's suite set-up (different files); T006 follows T005 in the same file.
- T012 alongside T013 (different files).

## Implementation Strategy

1. Setup + Foundational + Part A: start, stop, restart and every refusal audited (M1).
2. Add the detached, socket-independent worktree create and its audit (M2).
3. The close unit runs the quickstart (T017).

No existing suite is affected: the audit adds rows only, and `ws_lifecycle` is new. The viewer
refusal (`forbidden`) is #1736's and its suites are untouched.

## Milestones

Each milestone merges to `main` on its own, through one PR (speckit-autopilot). The first design
cut had three (role rule, audit, detached create); #1736 delivered the role rule (D10), so two
remain.

### M1 — Start, stop, restart and refusals in the audit log

- **Tasks**: T001–T011
- **Deliverable**: on `main`, each `create_session`, `end_session` and `restart_task`, and every
  role or visibility refusal of the four requests, leaves exactly one audit row naming the user,
  the action, the target and the outcome, with no prompt text; a failed append changes nothing;
  the viewer's `forbidden` reply is unchanged.
- **Satisfies**: US2 acceptance scenarios 2–8 (scenario 4 for all four requests; scenario 7 by
  T005's `actor` unit test plus rows naming `user:test-user`); FR-005 (except
  `worktree.create` ok/failed/busy rows), FR-006, FR-007, FR-008; SC-003 (partial: all but
  `worktree.create`), SC-004. The `failed reason=internal` detail of a failed daemon list is covered
  by T005's detail test only, not by the integration suite
- **Verify**: `scripts/build-lock.sh cargo test -p micold-daemon --lib orchestrator::lifecycle` and
  `scripts/build-lock.sh cargo test -p micold-daemon --test orchestrator ws_lifecycle`
- **Depends on**: —
- **Tier**: full

### M2 — Worktree creation audited once, even after the socket closes

- **Tasks**: T012–T016
- **Deliverable**: on `main`, each `create_worktree` leaves exactly one row (`ok`, `failed`, or
  `refused by=busy`), written when the daemon answers even if the client has disconnected.
- **Satisfies**: US2 acceptance scenario 1; FR-005 (create), SC-003; clarification 1 (D5)
- **Verify**: `scripts/build-lock.sh cargo test -p micold-daemon --lib orchestrator::lifecycle` and
  `scripts/build-lock.sh cargo test -p micold-daemon --test orchestrator ws_lifecycle`
- **Depends on**: M1
- **Tier**: full

T017 (Polish) changes no code: it is left to the close unit.
