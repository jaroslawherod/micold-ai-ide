# Drift in M15 (explicit session environment and allowlist)

What M15 built differs from plan.md and contracts/work-order.md here; later milestones read this.

- **One base for every spawn.** `supervisor::apply_session_base(target)` (clear, the basics of the daemon's
  environment from `session_env::build`, then `apply_env_hygiene`) replaces `apply_env_hygiene` at the
  terminal (`spawn_ai_cli`, `spawn_shell`), structured and setup (`setup::run_blocking`) spawns. What the
  daemon adds afterwards is chosen in one place, `DaemonState::passed_env_for(cwd)` (the task's git
  environment of `credential_config::task_env`, plus the allowlisted variables); a shell and a setup
  script in a task's worktree now get the task environment too (the M5b drift note). M16 adds its relay
  variables to `passed_env_for`.
- **Basics are a little wider than FR-044 lists**: `COLORTERM` (an existing test pins that a session keeps
  the colour depth) and the four provider configuration locations `CLAUDE_CONFIG_DIR`, `CODEX_HOME`,
  `COPILOT_HOME`, `PI_CODING_AGENT_DIR` (`session_env::PROVIDER_DIRS`): the daemon consults them itself to
  find a provider's sessions and sign-in, so a session must see the same place; they are locations, not
  credentials, and stay reserved against the allowlist. `XDG_DATA_HOME` is not passed (it would let a
  micold build run in a session write the live state).
- **Existing tests that encoded the old rule** (`startup_script.rs`: a start script's exports reached
  sessions) now say they reach a session only when allowlisted; `PATH` carries the script's addition as a basic.
- **Effective allowlist** = `session.env_allowlist` of the daemon configuration plus the allowlist of the
  task started in that worktree (`DaemonState::begin_session_task` gained the `env_allowlist` argument and
  keeps it beside the task environment, dropped by `end_task`). Reserved names are dropped again there.
- **Refusal on a work order** is an `OperationError` of kind `refused` whose message starts with
  `env_reserved:` or `env_name_invalid:` (as `project_mismatch` does), not a `WorkOrderAck`: M5a/b have no
  ack message (drift-M5b.md).
- **Upgrade notice.** No `attention.rs` item: the daemon sends `DaemonMsg::EnvNotice { names }` to every
  client that connects while `<data_dir>/env-notice.pending` exists, until `ClientMsg::EnvNoticeAck`;
  then the marker `env-notice` is written and the pending file removed (`env_notice.rs`). The only
  client of the daemon protocol in this tree is the orchestrator's conversation (the desktop GUI is
  retired; local mode is the orchestrator in the daemon's process, signed in as "Local"), so local-mode
  clients see the notice the same way as any other: `DaemonDetail.env_notice` on the daemon's row in
  Settings (client test in `apps/client/tests/settings/daemons.test.tsx`). Review A-F1: the
  orchestrator now keeps the names per daemon in its registry database (`env_notices`, migration
  `0007`, `db/env_notices.rs`; names only) and acknowledges the daemon only once the row is written,
  so an orchestrator restart before the owner has seen the notice loses nothing
  (`tests/orchestrator/ws_env_notice.rs`). The owner dismisses it with the client request
  `dismiss_env_notice` (a button on the daemon's row); forgetting a daemon drops it too. The notice is
  read from the daemon during the orchestrator's first *operation* on it (it is sent right after the
  `Welcome`), not by a bare `Welcome` read; without a SQL store (the JSON registry) it is kept in memory
  only, as before.
- **Daemon-wide default** (FR-045, review B-F1): shown and edited in the client under the daemon in
  Settings (`DaemonEnvAllowlist.tsx`), through the client requests `get_daemon_env_allowlist` and
  `set_daemon_env_allowlist` (answered `daemon_env_allowlist`), which the orchestrator relays to the
  daemon as `ClientMsg::EnvAllowlistGet` / `EnvAllowlistSet` (answered `OperationResult::EnvAllowlist`;
  same protocol 105, `session-env/1`). The daemon rewrites `session.env_allowlist` in its own
  configuration file (`env_allowlist_edit.rs`, as `startup_edit.rs` does the start script), refusing a
  reserved name (`env_reserved`) or malformed one (`env_name_invalid`) first, and `not_editable` for a
  daemon without a file or a container or pod daemon. The orchestrator checks the names itself before
  asking the daemon. Setting it is `SettingsWrite` (Owner), reading it a read.
- **Windows (review A-F2, declined).** Micold is Linux only (jaro, #1897): no case-insensitive `PATH`
  handling is added, and the Windows basics the first user-guide text listed are removed.
- **Wire.** Protocol 105 (104 → 105, after #2174 took 103 → 104); capability `session-env/1` (`CAP_SESSION_ENV`); `WorkOrder.env_allowlist`;
  `SessionSummary.env_received` (no `skip_serializing_if`: postcard); client API `RegistryProject` and
  `ProjectPatch.env_allowlist`, `Session.env_received`, `DaemonDetail.env_notice`, error codes
  `env_reserved` and `env_name_invalid`; registry migration `0006`.
- **Client.** The allowlist editor is `EnvAllowlistEditor.tsx`; the web mock enforces the rule with a small
  list of its own (a test double): the real check is the orchestrator's `session_env::check_name`.

## Files beyond the tasks (review B-F3)

`scripts/autopilot/plan-drift.sh` compares the diff to the paths the tasks name. Every other changed
file, with its reason (path by path):

- `scripts/api-types.sh` (planned, T102/T105 name it): **run** after the wire changes; the checked-in
  `packages/protocol/schema/client-api.schema.json` and `packages/protocol/src/generated/client-api.ts`
  are its output, not hand-edited. It was run again for the review fixes.
- `contracts/migration.md` (planned): the Sub-epic E section is under `specs/`; amended for `0007`.
- Wire (one protocol bump, 104 → 105): `crates/micold-core/src/protocol/messages.rs` and `protocol/version.rs`
  (the new messages, the bump note), `crates/micold-core/src/work_order.rs` (`WorkOrder.env_allowlist`,
  `CAP_SESSION_ENV`), `crates/micold-core/src/client_api/messages.rs` and `client_api/classify.rs`
  (client requests and answers; classified), `crates/micold-core/src/project_registry.rs` (`ProjectEntry.env_allowlist`),
  `crates/micold-core/src/lib.rs` (the `session_env` module), `client_api/diff.rs` and
  `crates/micold-core/src/attention.rs` (test fixtures that build a `SessionSummary` gain `env_received`), tests that pin the
  wire: `crates/micold-core/tests/schema_hash.rs`, `protocol_roundtrip.rs`, `client_api_vectors.rs`.
- Daemon configuration (`session.env_allowlist`, V16): `crates/micold-core/src/daemon_config/mod.rs`,
  `daemon_config/validate.rs`, `daemon_config/tests.rs`.
- Registry and store: `crates/micold-daemon/migrations/{sqlite,postgres}/0006_project_env_allowlist.sql`
  (project allowlist) and `0007_env_notices.sql` (the notice), the fixtures
  `crates/micold-daemon/tests/fixtures/orchestrator/{sqlite,postgres}/v0006.sql` and `v0007.sql` (the
  chain test requires one per version), `crates/micold-daemon/src/orchestrator/db/projects.rs`
  (the column; an unreadable allowlist is logged and applies none, review A-F5),
  `db/env_notices.rs` (new), `db/mod.rs`, `db/migrate.rs` (a second starter losing the race on `0006`'s
  `ADD COLUMN` got `duplicate column name`, which the retry did not treat as a lost race; found by the
  full run's `two_starters_on_one_database_apply_each_migration_once`), `orchestrator/tokens.rs` (the service holds the store),
  `orchestrator/projects.rs` (the patch checks names), `orchestrator/directory.rs`, `orchestrator/ws.rs`
  and `orchestrator/mod.rs` (requests, the notice kept in the store, `serve_all` attaches it),
  `orchestrator/list.rs` (acknowledge only once kept), `tests/orchestrator/project_registry.rs`,
  `tests/orchestrator/ws_env_notice.rs` (new), `tests/orchestrator/main.rs`.
- Daemon: `crates/micold-daemon/src/env_notice.rs` (new, the notice files), `env_allowlist_edit.rs`
  (new), `lib.rs`, `server.rs` (sends the notice, answers the allowlist messages), `state.rs`
  (allowlist per task, `env_received`, notice, the daemon-wide read and write; the respawn path records
  `env_received` and the removal paths drop it, review A-F3), `supervisor.rs` and `structured.rs`
  (`apply_session_base`), `setup.rs` (the same base; a unit test of `run_blocking`, review B-F5),
  `work_orders.rs` (refuses a reserved name on an order again), `catalog.rs` (`env_received` on the
  summary), `orchestrator_link/mod.rs` (announces `session-env/1`), `startup_edit.rs` (`replace_file`
  shared), `crates/micold-daemon/Cargo.toml` (`session_env` is a test target of its own: it sets a
  process variable), `tests/session_env.rs`,
  `tests/startup_script.rs` (the old rule's expectations; the stand-in no longer rebuilds the base,
  review A-F4).
- Client: `apps/client/src/features/settings/EnvAllowlistEditor.tsx` (shared by the project and the
  daemon), `DaemonEnvAllowlist.tsx` (new), `DaemonSettingsSection.tsx`, `DaemonConnections.tsx` (the
  notice and its dismissal), `OrchestratorProjects.tsx`, `apps/client/src/features/session/SessionContent.tsx`
  (the received names), `apps/client/src/features/session/errors.ts` (two codes), `apps/client/src/i18n/en.json`
  and `pl.json`, tests `apps/client/tests/settings/daemons.test.tsx`, `daemonEnvAllowlist.test.tsx` (new),
  `orchestratorProjects.test.tsx`, `apps/client/tests/session/sessionHeader.test.tsx`,
  `apps/client/e2e/settings-allowlist.spec.ts` (Playwright; not runnable here, CI runs it).
- Protocol package: `packages/protocol/src/api.ts`, `types.ts`, `wire.ts`, `real/RealOrchestratorApi.ts`,
  `mock/index.ts` (a test double that enforces the rule with a list of its own), `tests/api.test.ts`,
  `tests/real/daemons.test.ts`.
- User guide: `docs/user-guide/daemon-configuration.md`, `docs/user-guide/orchestrator-mode.md`.
