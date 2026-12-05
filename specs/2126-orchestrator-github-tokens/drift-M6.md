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

## Held tokens (T051, T052, T054)

- Capability `held-tokens/1` (not `work-order/1`) gates `get_held_tokens`: a daemon of M5a/M5b takes
  work orders but cannot answer `ClientMsg::HeldTokensList`. The answer is
  `OperationResult::HeldTokens { tokens: [HeldToken {name, project, task}] }` over the conversation
  (the pattern of the other per-daemon reads), not a new `DaemonMsg`. Protocol 103 -> 104.
- The client asks `get_held_tokens` and shows the held list (with the "moved" note) when it answers;
  on `unsupported` it shows the old per-daemon block and a "needs a newer daemon" note; on any other
  failure the old block, which reports its own load failure. The client reads no capability.

## Files beyond the task lines

- `apps/client/src/features/session/errors.ts`: the `github_tokens_moved` reason's key.
- `apps/client/tests/i18n/refusal-reasons.test.ts`: lists the new reason.
- `crates/micold-daemon/src/credential_config.rs`: `task_env` takes `rewrite_ssh`.
- `crates/micold-daemon/src/orchestrator/projects.rs`: `location_order`.
- `crates/micold-daemon/src/task_tokens.rs`: `refresh` keeps a task's socket.
- `crates/micold-daemon/tests/orchestrator/task_tokens_git.rs`: `task_env`'s new argument.
- `crates/micold-daemon/tests/orchestrator/ws_session_token.rs`: T057a and the held-tokens tests.
- `crates/micold-daemon/tests/orchestrator/ws_settings.rs`: the per-daemon token on an older daemon; the refusal for a capable one.
- `crates/micold-daemon/src/orchestrator_link/mod.rs`: announces `held-tokens/1`.
- `packages/protocol/src/{api.ts,real/RealOrchestratorApi.ts,mock/index.ts}`, `packages/protocol/tests/{api.test.ts,real/settings.test.ts}`: `getHeldTokens`, mock `setHeldTokens`.
- `crates/micold-core/tests/{schema_hash.rs,protocol_roundtrip.rs}`: the protocol 104 pins.

## Migration step 1 (T050, T053, T057)

- Orchestrator-driven over a conversation, in the unreleased protocol 104 (no second bump):
  `ClientMsg::MigrationStart` -> `OperationResult::MigrationUpload {upload}` (or `MigrationDone`
  once confirmed) -> `ClientMsg::MigrationAck {ack}` -> `OperationResult::MigrationComplete` ->
  `ClientMsg::MigrationConfirmed` -> `OperationOk(Ack)`; `ClientMsg::MigrationFailed {code}` keeps
  the files. Not new `DaemonMsg` variants: the answers ride `OperationResult` like the other reads.
  The daemon announces `migration/1` (the orchestrator's verdict capability is not consulted: an
  older orchestrator never sends `MigrationStart`, so the daemon uploads nothing to it).
- The marker `migration.pending` and the record `migration-1.confirmed` live in the daemon's GitHub
  tokens directory beside the token file, not in `<data_dir>` itself
  (`crates/micold-daemon/src/migration_files.rs`).
- The upload's projects come from the daemon's catalog (`welcome_payload`): `remote_url` is
  `https://github.com/<owner>/<repo>` from `github_repo`, `default_branch` is not sent; a project
  still being cloned is left out.
- The orchestrator imports under a per-service lock (two daemons on one repository extend the same
  placements), records `migrations(imported)` then `confirmed` (migration 0006, both dialects,
  seeds `v0006.sql`), audits `daemon.migrated`, and maps the token only to uploaded projects that
  have no mapping yet: a mapping the user chose is never replaced.
- The watcher (`InProcess::migrate_linked`, spawned in `serve_all` with the token store) polls the
  registry every second rather than waiting on `shared.changed()`, whose `Notify` has one waiter
  (the feed). A daemon is run once per link; going offline makes the next link run again.
- Sessions in flight: step 1 adopts nothing on the daemon (it keeps `projects.json` and every
  session), so no session is touched; no separate test drives a running session.

### Files beyond the task lines (migration)

- `crates/micold-core/src/protocol/{messages.rs,version.rs}`, `crates/micold-core/tests/schema_hash.rs`.
- `crates/micold-daemon/src/{lib.rs,server.rs,state.rs,orchestrator_link/mod.rs}`: handlers, `migration_dir`, capability.
- `crates/micold-daemon/src/orchestrator/{mod.rs,directory.rs,tokens.rs,db/mod.rs,db/daemon_migrations.rs}`.
- `crates/micold-daemon/tests/orchestrator/{ws_migration.rs,ws_support.rs,main.rs}`: `older_daemon_with` drops `migration/1`.

## Migration notice (T055)

- No client read of the migration ledger: the notice is derived from the token list. A token whose
  name starts with `daemon-` is a moved one (the import names it `daemon-<id>`, a rename keeps the
  prefix); the notice names it and its mapped projects. Dismissal is kept in the browser under
  `localStorage` key `micold.migrationNoticesSeen` (token names), so "once" is per browser, not per
  user. A token the user named `daemon-…` themselves is announced too, once.
- Files: `apps/client/src/features/settings/MigrationNotice.tsx` (new),
  `OrchestratorGithubTokens.tsx`, `apps/client/src/i18n/{en,pl}.json`,
  `apps/client/src/i18n/localeStore.ts` (`browserStorage` exported),
  `apps/client/tests/settings/migrationNotice.test.tsx`.
- Docs (T056): `docs/user-guide/orchestrator-mode.md`, `docs/user-guide/daemon-configuration.md`.
