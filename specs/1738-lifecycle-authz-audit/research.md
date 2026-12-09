# Research: role rules and audit of lifecycle commands (#1738)

No NEEDS CLARIFICATION remained after clarify (ledger D1-D7). Each item below records a design
choice the spec left to the plan.

## R1. Where the role rule lives

- **Decision**: a new `authz::may_change_lifecycle(role: Role) -> bool` (operator or owner) in
  `crates/micold-daemon/src/orchestrator/authz.rs`, asked in `ws.rs` `Connection::request` before
  `refuse_drive`, for the four requests `LifecycleCommand::of` recognises. A refusal is the existing
  `ServerMessage::refused(id, authz::NOT_PERMITTED, …)`.
- **Rationale**: `authz.rs` is the one place access rules live (its module doc says so); the
  settings, enrollment and user rules are one-line role predicates there with a unit test each.
  `self.role()` is refreshed before every request (FR-003 already holds via #1733), so a role
  change applies to the next command with no new code. Asking before `refuse_drive` gives FR-004.
- **Alternatives**: a new `Access::Lifecycle` in `micold_core::client_api::classify` (rejected: the
  classifier is shared with the client and says read vs write, not role; the four requests stay
  `Access::Write` so the visibility rule still applies to operators); `ErrorCode::Forbidden` like
  the settings rule (rejected: the spec and the web client use the `refused`/`not_permitted` shape).
- The module doc's "D1: every signed-in user who can see a daemon may drive its sessions" is
  revised to name the lifecycle exception.

## R2. Where the audit entry is written

- **Decision**: through the directory's `TokenService` (`LinkDirectory::github_token_store()`),
  whose `audit(actor, action, target, detail)` already appends to the orchestrator's audit store
  and logs a failed append without failing the caller (FR-007). The append blocks on the store
  (`StoreHandle::block_on`), which answers `Unavailable` from a tokio runtime thread
  (`db/mod.rs`), so it never runs on one: a small owned writer `LifecycleAudit { tokens:
  Arc<TokenService>, actor: String }` (in `lifecycle.rs`, `Clone + Send + 'static`) has
  `async fn write(&self, cmd, started, outcome)`, which runs the append in `spawn_blocking` and
  awaits it before the reply, so a test that reads the store after the reply sees the entry. The
  connection builds one per lifecycle request; the detached create (R3) moves its own copy in.
  `TokenService::audit`'s warn line is made action-neutral ("audit row not written").
- **Rationale**: both orchestrator serve paths in `orchestrator/mod.rs` pass `Some(opened.tokens)`
  to the directory, so every orchestrator with a store audits; project deletion (`projects.rs`)
  already audits through the same service. The test harness `Api::start_with_tokens` plus
  `ws_upstreams::audit_rows` already reads those rows.
- **Alternatives**: a new `ApiOptions::audit` set in `start_authn` (rejected: `start_authn` runs
  only when no authenticator was given, so the second serve path would audit nothing); a new
  `LinkDirectory::audit_store()` method (rejected: one more trait method on every directory fake
  for what the token service already holds).
- A directory with no token store (the `Scripted` test fake) writes no lifecycle row and logs at
  `debug`; the role rule still applies.

## R3. The worktree create outliving its socket (D5)

- **Decision**: the create runs in a detached task (`tokio::spawn`), which awaits
  `directory.create_worktree`, sends the reply to the socket's sink (ignored when closed, as today)
  and writes the audit entry. The socket's `creates` JoinSet holds a waiter task that awaits the
  detached task's `JoinHandle`, so the "busy" limit (`CREATES_IN_FLIGHT`) counts creates as
  today, and closing the socket aborts only the waiter. The outcome is then still learned and
  audited once. If the detached task is dropped before it learns the outcome (a panic, or the
  runtime shutting down), a drop guard it owns (`LifecycleAudit` plus the command, armed until the
  task writes) writes `failed` (reason `outcome_unknown`). `Drop` runs on a runtime thread, where
  the blocking append would fail, so the guard moves the write onto a `std::thread::spawn` thread
  (outside any runtime) and does not join it. The row is best-effort at process exit (the thread
  may not finish); the guard's unit test waits for the row (polls the store) after the drop. The guard is disarmed once the task has written its
  entry, so there is never a second one.
- **Rationale**: today dropping the socket drops the JoinSet, which aborts the future awaiting the
  daemon; the daemon carries on regardless, so the orchestrator loses the outcome and could never
  audit it. Detaching keeps exactly one entry (SC-003) and changes nothing the daemon sees.
  `create_worktree` ends when the daemon answers or its link drops (an error, so `failed`), so a
  detached task is bounded by the link's life.
- **Alternatives**: writing `failed` from a drop guard in the aborted JoinSet task (rejected: the
  entry would say `failed` for a worktree that was in fact created); auditing on request arrival
  (rejected by the spec's edge case: the entry is written when the outcome is known).

## R4. The actor (FR-008)

- **Decision**: a pure `lifecycle::actor(user: Option<&UserId>, role: Role) -> String`:
  `user:<user id>` when the socket's signed-in `UserId` is known (`self.user`), else
  `client:<role>` (today's `actor()`); `Connection::lifecycle_actor()` calls it with the socket's
  user and role. Being pure, both branches are unit-tested. Existing token and
  upstream entries keep `actor()` unchanged.
- **Rationale**: the user id is opaque, never an email (the audit log names no email address,
  orchestrator user guide); the `client:<role>` fallback matches today's rows. Moving token and
  upstream rows to the user too would change assertions in `client_enroll_api.rs` and other suites
  for a change the spec does not ask for; it is recorded as a follow-up.
- **Alternatives**: the user's email or display name (rejected: personal data in an append-only
  log); changing `actor()` for every row now (rejected: scope).

## R5. What is recorded and how

- **Decision**: actions `worktree.create`, `session.start`, `session.stop`, `task.restart`
  (dotted like `token.added`, `project.deleted`). Target and detail as in
  [data-model.md](data-model.md) and [contracts/lifecycle-audit.md](contracts/lifecycle-audit.md).
  The pure part (command, target, detail) is a new module
  `crates/micold-daemon/src/orchestrator/lifecycle.rs` with unit tests; it never reads `prompt`
  (FR-006): `LifecycleCommand::of` destructures `CreateSession` with `prompt: _`.
- **Outcome classes**: `ok`; `refused` with reason `not_permitted` (role), `not_permitted`
  (visibility, the same reason `refuse_drive` sends) told apart in the detail as `by=role` /
  `by=visibility`, or `busy`; `failed` with the error code or refusal reason the directory returned
  (`ApiError.reason`, the daemon's snake_case refusal kind, else the `ApiError.code` name; never
  `ApiError.message`), or `outcome_unknown`.
- **Alternatives**: a structured JSON detail (rejected: existing details are short plain text;
  `MAX_DETAIL_BYTES` 2048 is ample for `key=value` pairs).

## R6. Docs (constitution VII)

- **Decision**: `docs/user-guide/orchestrator-mode.md`: the roles paragraph lists the four commands
  as operator-or-owner and says a viewer is refused "not permitted"; the audit paragraph lists the
  four actions, their outcome and that no prompt is recorded.
