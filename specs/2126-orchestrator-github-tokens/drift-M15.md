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
  client that connects while `<data_dir>/env-notice.pending` exists, local or the orchestrator's
  conversation, until `ClientMsg::EnvNoticeAck`; then the marker `env-notice` is written and the pending
  file removed (`env_notice.rs`). The orchestrator keeps the names per daemon in `Shared::env_notices` and
  acknowledges at once (`Conversation::recv`); the owner sees them on the daemon's row in Settings
  (`DaemonDetail.env_notice`). The notice arrives with the orchestrator's next conversation with the daemon.
- **Daemon-wide default** is edited in the daemon configuration file only (`session.env_allowlist`, V16
  refuses reserved and malformed names); the client has no `set_daemon_env_allowlist` and shows a hint
  naming the key. A follow-up if wanted: write it through the daemon's configuration writer like the
  start script (`startup-edit/1`).
- **Wire.** Protocol 104; capability `session-env/1` (`CAP_SESSION_ENV`); `WorkOrder.env_allowlist`;
  `SessionSummary.env_received` (no `skip_serializing_if`: postcard); client API `RegistryProject` and
  `ProjectPatch.env_allowlist`, `Session.env_received`, `DaemonDetail.env_notice`, error codes
  `env_reserved` and `env_name_invalid`; registry migration `0006`.
- **Client.** The allowlist editor is `EnvAllowlistEditor.tsx`; the web mock enforces the rule with a small
  list of its own (a test double): the real check is the orchestrator's `session_env::check_name`.
