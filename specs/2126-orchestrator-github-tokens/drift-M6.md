# Drift in M6 (migration, per-daemon retirement, session orders)

What M6 built differs from plan.md and the contracts here; later milestones read this.

## Session orders (T057a, T057b; the M5b follow-ups)

- **New order kind `location`** (`WorkOrderKind::Location`, `build_location_order`,
  `TokenService::location_order`): the web client creates sessions in locations that exist, so a
  session is not a `session` order (which creates a worktree). Before `SessionCreate` the
  orchestrator sends a `location` order naming the location's directory (empty for the checkout);
  the daemon holds the project's token for the task `location:<location id>` (`TaskId::for_location`)
  keyed by the session's `cwd`, answers `OperationOk(Ack)`, and the session's AI CLI and shells get
  the task's environment. One task per location: a second session re-holds the same task and keeps
  its socket (`TaskTokens::refresh`). The id is derived, so an orchestrator restart still names it.
- **`EndTask` from the orchestrator**: `end_session` sends it when the session was the location's
  last (read from the catalog of that conversation's `Welcome`); a failed create sends it when no
  session was there before. A session that ends by other means (deleted by another client of the
  daemon) leaves the task until the next `end_session` there; recorded for M9's stateless daemon.
- **Shells** (`DaemonState::shell_env_for`): a terminal in a task's location gets the task's git
  environment. With a token held and `[git] ssh_to_https` on, `credential_config::task_env` now
  carries the SSH-to-HTTPS `insteadOf` pairs too, so `git submodule update` of an SSH URL in a
  session uses the task's token (the drift-M5b.md gap is closed).

## Per-daemon token retirement (T051/T054, part)

- `get_github_tokens`, `set_github_tokens`, `set_github_token` for a daemon announcing
  `work-order/1` are refused with reason `github_tokens_moved` (not `unsupported` with a
  `message_key`: the client maps refusal reasons to its own keys, `refusal.githubTokensMoved`, en
  and pl). An older daemon keeps them (`ws_settings` now drives that test through an older daemon).

## Files beyond the task lines

- `apps/client/src/features/session/errors.ts`: the `github_tokens_moved` reason's key.
- `apps/client/tests/i18n/refusal-reasons.test.ts`: lists the new reason.
- `crates/micold-daemon/src/credential_config.rs`: `task_env` takes `rewrite_ssh`.
- `crates/micold-daemon/src/orchestrator/projects.rs`: `location_order`.
- `crates/micold-daemon/src/task_tokens.rs`: `refresh` keeps a task's socket.
- `crates/micold-daemon/tests/orchestrator/task_tokens_git.rs`: `task_env`'s new argument.
- `crates/micold-daemon/tests/orchestrator/ws_session_token.rs`: T057a and the held-tokens tests.
- `crates/micold-daemon/tests/orchestrator/ws_settings.rs`: the per-daemon token on an older daemon; the refusal for a capable one.
