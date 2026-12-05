# Drift in M5b (per-task token hand-over)

What M5b built differs from plan.md and contracts/work-order.md here; later milestones read this.

## For sub-epic E (#2175: M15 env allowlist, M16 MCP relay)

- **The holding API is `crates/micold-daemon/src/task_tokens.rs`.** `TaskTokens::hold(task, project,
  Option<&HandedToken>) -> TaskEnv`, `end`, `update(name, value, tasks)`, `revoke(name, tasks)`,
  `renew()` (called for every frame from the orchestrator in `orchestrator_link/dial.rs::steady_link`),
  `answer_at`, `held()` (rows without values, for FR-017), `env_of`. The state owns one:
  `DaemonState::task_tokens()`, with `begin_session_task` (hold plus the session's git environment)
  and `end_task` (hold, socket and environment together). M16 should add its upstream grants as a
  second kind of value inside `Holding` rather than a second map, so lease, sweep and `end` stay one
  path; the socket protocol is one line (`get\n`) answered `token <value>\n` or `error <message>\n`:
  add a request word per kind.
- **The session git environment is `credential_config::task_env(base, daemon_exe, &TaskEnv)`**, the
  one named place. It returns `GIT_CONFIG_*` (reset helpers, helper for `base`), `GIT_TERMINAL_PROMPT`,
  `MICOLD_TASK_ID`, `MICOLD_TASK_SOCK`. M15 must list exactly these names as daemon-set (not
  user-allowlistable); `DaemonState::ai_cli_env_for` and the launch path in `state.rs` append the
  entries of the task whose worktree is the session's `cwd` (`task_session_env`). Shells started in
  such a worktree do not get them yet: M15's `session_env` should take the task env for both.
- **The SC-003 scan helper** is in `tests/orchestrator/task_tokens_git.rs`
  (`no_process_environment_or_argument_list_holds_a_token_value`: reads `/proc/*/environ` and `cmdline`);
  M16's scan should lift it into `tests/orchestrator/` support rather than copy it.
- **The fake GitHub is now a library**: `micold_e2e::fake_github::{start, seed_repo, Running}` with a
  `private_git` mode (the binary has `--private-git`); the daemon's dev-dependencies include
  `micold-e2e`. M16's fake upstream can sit beside it.

## Contract differences

- **Capability.** A new `task-token/1` (`CAP_TASK_TOKEN`), announced by the daemon, gates the token
  field of an order, `WorkOrderKind::Clone`, and `TokenUpdate`/`TokenRevoke`/`EndTask`. A daemon with only
  `work-order/1` (M5a) is sent worktree orders with no token and the old `ProjectAddUrl`. The
  protocol is 103 (origin/main was 102 when M5b started); `MIN_COMPATIBLE_PROTOCOL_VERSION` stays 97.
- **No `WorkOrderAck`, no `ListHeldTokens`/`HeldTokens`** yet (as in M5a): an order is answered as the
  operation it is. `TaskTokens::held()` exists for FR-017 (M6's held-tokens view, T052).
- **Order kinds.** `WorkOrderKind::Clone` carries `repository_url` and no branch (`branch` and
  `dir_name` are `serde(default)` now). A clone order's `project_identity` must be the identity of its
  URL (`project_mismatch` otherwise). A `worktree` order never holds a token; a `session` order holds
  its token (or none) for the task and the session's `cwd`.
- **Project identity check** (the must-do of drift-M5a.md): `work_orders::accept` compares
  `order.project_identity` with the daemon's identity for the order's `project` path and refuses
  `project_mismatch`; a path the catalog does not list is left to the operation.
- **Helper, not askpass.** The daemon-side helper is the existing `micold-daemon git-credential`,
  which reads `MICOLD_TASK_SOCK` first and then ignores the configuration file entirely (never a
  global token, FR-011). The `gh` shim does the same in `gh_shim::resolve`; when the socket denies,
  `gh` runs without a token (its message does not name the token: the shim hides `gh-token`'s stderr).
- **Clone.** The clone's git child gets `-c credential.helper=` plus the helper for the clone's base
  and the two task variables (`credential_config::task_git_child`, `repo_clone::CloneAuth::Task`);
  no file, no global config. The holding ends when the clone ends (`server::add_project_url`).
- **Old path kept while there is nothing to hand over.** The orchestrator sends the clone order only
  when it has a token value to hand over to a daemon with `task-token/1`; with no token store, no
  token for the owner, or an old daemon it sends the old `ProjectAddUrl`, which still uses the
  daemon's own token file or `gh` until M6 retires them. So "fails cleanly without a token" is the
  daemon's own old behaviour (class `needs_credential`) for a daemon with no credentials of its own.
- **Lease.** `LEASE_SECS = 60`, renewed by any frame from the orchestrator; there is no separate
  keepalive message.
- **Update and revoke.** The orchestrator records hand-overs (`orchestrator/handovers.rs`, names and
  ids only, kept 30 minutes) and, on a token replace or remove in `ws.rs`, sends `TokenUpdate` or
  `TokenRevoke` to the daemons holding it. A mapping change of a project does not reach running work.
- **Audit.** `token.handed` (`projects::HANDED`): token name, project identity, never the value.
  Request and removal rows are M1's (`token.added/replaced/removed/mapped`).
- **Worktree orders and session orders from the orchestrator.** The orchestrator still sends no
  session order (`create_worktree` has none): sessions with a token are covered at the daemon's wire
  (T048). The orchestrator hands tokens only for clones until a path starts sessions from orders.

## Left for M7 (T058) and M6

- **Kind e2e for clone with token (T048e).** `crates/micold-e2e/tests/tokens` cannot run in the
  cloud. M7's T058 already names clone: run add-by-URL against the kind stack's fake GitHub with
  `--private-git` (the chart's `ci/tokens.yaml` needs the flag) and assert from its log that the org
  token (not a per-daemon one) cloned.
- **Leftover MINOR tests from drift-M5a.md** (two projects/removed/unparseable for `TokenService`,
  golden JSON of orders, non-repo, existing worktree, capability race) are still not done.
