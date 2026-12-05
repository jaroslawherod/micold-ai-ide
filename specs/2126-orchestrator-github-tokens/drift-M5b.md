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
  one named place. It returns `GIT_CONFIG_*` (reset helpers, helper for `base`; no SSH rewrite), `GIT_TERMINAL_PROMPT`,
  `MICOLD_TASK_ID`, `MICOLD_TASK_SOCK`, `MICOLD_TASK_HOST` (the token's forge host, which the `gh` shim checks). M15 must list exactly these names as daemon-set (not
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
  ids only; kept until the task ends, a clone's 30 minutes) and, on a token replace or remove in `ws.rs`, sends `TokenUpdate` or
  `TokenRevoke` to the daemons holding it. A mapping change of a project does not reach running work.
- **Audit.** `token.handed` (`projects::HANDED`): token name, project identity, never the value.
  Request and removal rows are M1's (`token.added/replaced/removed/mapped`).
- **Worktree orders and session orders from the orchestrator (part 2, T048f-T048i).** The
  orchestrator's `create_worktree` now hands the project's token in the work order to a daemon with
  `task-token/1` (`TokenService::work_order_handed`, same audit row and `handovers` note as a clone,
  the note forgotten when the create returns). The daemon holds it per task, keyed by the worktree's
  directory (`begin_session_task`): a session order keeps it for the session; a worktree order
  holds it only when it carries a token (without one nothing changes: the daemon's own credentials
  apply) and `ops::create_unparented_worktree` ends it when the create returns; a failed create with
  a session also ends it. The orchestrator still sends no session order itself.
- **The worktree create's git.** The commands that reach a remote (`worktree add` in its five forms
  and `submodule update --init --recursive`) run through `micold_core::git::GitCli::with_extras`:
  leading `-c` pairs and extra environment on those commands only. Core takes strings, not a token
  type, and writes no config file. The environment is `credential_config::task_env` (the helper
  reads the task's socket); `git submodule`'s child clones inherit both, so the private submodule is
  fetched with the task's token. The create runs no `git fetch` of its own: a remote branch is
  tracked from the refs already there.
- **SSH submodule URLs.** With a token, the create also gets `-c url.<base>/.insteadOf=git@github.com:`
  and `...=ssh://git@github.com/` (`credential_config::ssh_rewrites`; `<base>` is
  `https://github.com` unless the daemon is pointed elsewhere, as the tests do). Without a token
  nothing is rewritten. This rewrite is not applied to the session's own shell: its environment
  carries the credential helper only, so a session's `git submodule update` of an SSH URL still
  needs the user's own rewrite (`[git] ssh_to_https` covers the per-daemon token).
- **A refused operation before the create** (not ready, not a repository) leaves a held worktree
  order's token until the 60 s lease lapses; nothing is served from it and nothing is written.

## Left for M7 (T058) and M6

- **Kind e2e for clone with token (T048e).** `crates/micold-e2e/tests/tokens` cannot run in the
  cloud. M7's T058 already names clone: run add-by-URL against the kind stack's fake GitHub with
  `--private-git` (the chart's `ci/tokens.yaml` needs the flag) and assert from its log that the org
  token (not a per-daemon one) cloned.
- **Leftover MINOR tests from drift-M5a.md** (two projects/removed/unparseable for `TokenService`,
  golden JSON of orders, non-repo, existing worktree, capability race) are still not done.

## Review fixes (round 1)

- Socket path: `<runtime dir>/micold-tasks-<uid>/<pid>-<n>/t<k>/sock`, about 55 bytes under
  `/run/user/1000`; a longer root is refused with a message, never bound. `sweep` removes only
  directories of dead pids (and strays), so a start never kills another daemon's sockets.
- The worktree-create SSH rewrites (`-c url.<base>/.insteadOf=git@github.com:`) are for a task with a
  token and `[git] ssh_to_https` on; the session environment has none.
- A task ends through `work_orders::TaskEnd` (a drop guard) on every way out, by its own id; a second
  order for a directory a live task is in is refused (`a task is already running in ...`). The
  orchestrator also sends `EndTask` after every worktree order. A session order's task still lives
  until `EndTask`: no orchestrator path sends session orders yet (M6), which must send it when the
  session ends.

## Files beyond the task lines

One reason per path (`plan-drift.sh` reads this list):

- `Cargo.lock`: the daemon's new dev-dependency on `micold-e2e` (fake GitHub as a library).
- `crates/micold-core/src/git.rs`: `GitCli::with_extras`, the per-command `-c` pairs and environment of a worktree create (T048g).
- `crates/micold-core/src/protocol/messages.rs`: `ClientMsg::{TokenUpdate, TokenRevoke, EndTask}` (T048b).
- `crates/micold-core/src/protocol/version.rs`: `PROTOCOL_VERSION` 103 for those messages.
- `crates/micold-core/src/work_order.rs`: the order's token, the `clone` kind, `CAP_TASK_TOKEN`.
- `crates/micold-core/tests/attach_discovery.rs`: pins the protocol version number.
- `crates/micold-core/tests/documentation_is_not_read.rs`: pins the protocol version number.
- `crates/micold-core/tests/protocol_roundtrip.rs`: round-trips the new messages.
- `crates/micold-core/tests/schema_hash.rs`: the wire schema hash and version pin after the bump.
- `crates/micold-daemon/Cargo.toml`: dev-dependency `micold-e2e`.
- `crates/micold-daemon/src/lib.rs`: declares `task_tokens` and `work_orders` wiring.
- `crates/micold-daemon/src/ops.rs`: the create no longer ends tasks itself (the guard does).
- `crates/micold-daemon/src/orchestrator/directory.rs`: orders carry the token, `EndTask` after an order, update/revoke fan-out.
- `crates/micold-daemon/src/orchestrator/handovers.rs`: the record of which daemon holds which token.
- `crates/micold-daemon/src/orchestrator/mod.rs`: declares `handovers`.
- `crates/micold-daemon/src/orchestrator/tokens.rs`: `work_order_handed` and `clone_order` choose the token.
- `crates/micold-daemon/src/orchestrator/ws.rs`: a replace or remove reaches the holders.
- `crates/micold-daemon/src/orchestrator_link/dial.rs`: every orchestrator frame renews the leases.
- `crates/micold-daemon/src/orchestrator_link/mod.rs`: announces `task-token/1` (Unix only).
- `crates/micold-daemon/src/project_clone.rs`: a clone runs with its task's credential.
- `crates/micold-daemon/src/repo_clone.rs`: `CloneAuth::Task` for the clone's git child.
- `crates/micold-daemon/src/server.rs`: handles the new messages; the guard of an order's task; the start sweep.
- `crates/micold-daemon/src/state.rs`: `task_tokens`, the session environment by directory, `begin_session_task`, `end_task`.
- `crates/micold-daemon/src/work_orders.rs`: holds the token for an order, `TaskEnd`.
- `crates/micold-daemon/tests/one_session_per_worktree.rs`: T048 and the refused-order tests at the wire.
- `crates/micold-daemon/tests/orchestrator/main.rs`: wires the new test modules.
- `crates/micold-daemon/tests/orchestrator/task_tokens_git.rs`: T042-T044 with real git.
- `crates/micold-daemon/tests/orchestrator/ws_support.rs`: an older daemon announces no `task-token/1`.
- `crates/micold-daemon/tests/orchestrator/ws_worktree_token.rs`: T048f-T048h over `/api/ws`.
- `crates/micold-e2e/src/bin/micold-fake-github.rs`: `--private-git` flag.
- `crates/micold-e2e/src/fake_github.rs`: the fake GitHub as a library with a private mode.
- `crates/micold-e2e/src/lib.rs`: exports `fake_github`.
