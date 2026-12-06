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
- **A location's task ends on the daemon** (review A F2): the daemon ends a `location:` task when
  the last session in its `cwd` leaves the catalog by any route (deleted by any client, its
  worktree deleted, its project forgotten, a dead session removed), unless a `location` order for it
  is still waiting for its `SessionCreate` (a short wait, per client conversation, settled by that
  create's outcome). A create that fails leaves the location empty and ends it the same way. The
  orchestrator's `EndTask` stays an explicit signal, safe to repeat: for a location task the daemon
  ends it only when the location is empty and no create waits. `end_session` sends it after the
  delete, a failed create after its refusal; neither reads a catalogue snapshot any more, and the
  orchestrator keeps a location's hand-over note after it (a session may still be there, FR-010). A stopped
  session (its process exited) keeps its row and can be started again, so it keeps the task.
- **No order without a token** (review A F4): a project with no token mapped gets no `location`
  order, so its sessions' git keeps the user's own credentials and helpers. A plain folder that is
  no git repository answers a `location` order `Ack` and holds nothing (review A F3). The provider
  of a create is checked before any order is sent (review A F1).
- **Shells** (`DaemonState::shell_env_for`): a terminal in a task's location gets the task's git
  environment. With a token held and `[git] ssh_to_https` on, `credential_config::task_env` now
  carries the SSH-to-HTTPS `insteadOf` pairs too, so `git submodule update` of an SSH URL in a
  session uses the task's token (the drift-M5b.md gap is closed). Pushes stay on SSH (review A F8):
  `url.<ssh form>.pushInsteadOf=<ssh form>` for both GitHub SSH forms keeps a push to an SSH origin
  on the user's key; an HTTPS origin pushes over HTTPS with the task's token, as before
  (`scoped_credential::git_env::git_env_for_task`; the sandbox's `git_env` is unchanged).

## Per-daemon token retirement (T051/T054, part)

- `get_github_tokens`, `set_github_tokens`, `set_github_token` for a daemon announcing
  `work-order/1` and `task-token/1`, on an orchestrator with its token store, are refused with
  reason `github_tokens_moved` (not `unsupported` with a `message_key`: the client maps refusal
  reasons to its own keys, `refusal.githubTokensMoved`, en and pl); FR-013 and US4-3 now say so.
  An older daemon keeps them, and so do a daemon with no task sockets (a Windows build announces
  `work-order/1` but not `task-token/1`) and every daemon of an orchestrator with no token store
  (JSON registry): nothing could be handed to them instead (review A F5, F6). `get_held_tokens`
  answers `unsupported` there too, so the client keeps the per-daemon block.

## Held tokens (T051, T052, T054)

- Capability `held-tokens/1` (not `work-order/1`) gates `get_held_tokens`: a daemon of M5a/M5b takes
  work orders but cannot answer `ClientMsg::HeldTokensList`. The answer is
  `OperationResult::HeldTokens { tokens: [HeldToken {name, project, task}] }` over the conversation
  (the pattern of the other per-daemon reads), not a new `DaemonMsg`. Protocol 104 -> 105 (main took 104 for #2174 while M6 was open), then 105 -> 106 (main took 105 for #2175 M15).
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
- `crates/micold-core/tests/{schema_hash.rs,protocol_roundtrip.rs}`: the protocol 106 pins.
- `apps/client/src/features/settings/HeldTokens.tsx`: the daemon's held-tokens list (T052).
- `apps/client/src/features/settings/DaemonSettingsSection.tsx`: shows `HeldTokens`, falls back to the per-daemon block on `unsupported`.
- `apps/client/src/i18n/{en,pl}.json`: the held-tokens and `github_tokens_moved` strings.
- `apps/client/tests/settings/heldTokens.test.tsx`: the list and its `unsupported` fallback.
- `crates/micold-core/src/client_api/classify.rs`: classifies the new `get_held_tokens` request.
- `crates/micold-daemon/src/orchestrator/ws.rs`: routes `get_held_tokens` to `Directory::held_tokens`.
- `packages/protocol/schema/client-api.schema.json`, `packages/protocol/src/generated/client-api.ts`: `get_held_tokens` and `held_tokens` regenerated (`api-types.sh`).
- `crates/micold-daemon/migrations/{sqlite,postgres}/0008_daemon_migrations.sql`: the `daemon_migrations` table migration step 1 records into (T050).
- Part 5 (review fixes): `crates/micold-core/src/scoped_credential/git_env.rs` (`git_env_for_task`), `crates/micold-core/src/work_order.rs` (`TaskId::is_location`), `crates/micold-daemon/src/{state.rs,server.rs,work_orders.rs}` (location waits and ends), `crates/micold-daemon/tests/orchestrator/ws_migration.rs` (running session, no task token).

## Migration step 1 (T050, T053, T057)

- Orchestrator-driven over a conversation, in the unreleased protocol 106 (no second bump):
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
  placements), records `migrations(imported)` then `confirmed` (migration 0008, both dialects,
  seeds `v0008.sql`), audits `daemon.migrated`, and maps the token only to uploaded projects that
  have no mapping yet: a mapping the user chose is never replaced.
- The watcher (`InProcess::migrate_linked`, spawned in `serve_all` with the token store) polls the
  registry every second rather than waiting on `shared.changed()`, whose `Notify` has one waiter
  (the feed). A daemon is run once per link; going offline makes the next link run again.
- Sessions in flight: step 1 adopts nothing on the daemon (it keeps `projects.json` and every
  session), so no session is touched; `ws_migration::a_running_session_survives_the_migration`
  drives a session with a live shell through the migration (review B F3).
- The migration runs only with a daemon announcing `task-token/1` too (review A F5): one without
  task sockets would lose its token file and never be handed the token back.
- A renamed token (`daemon-<id>-<id>`, then `-2`, `-3`…) keeps its counter whole and is cut
  before it, so a long daemon id still gives distinct names with the `daemon-` prefix the notice
  reads (review A F7).
- `contracts/migration.md` is updated to this exchange (review B F4): `ClientMsg` requests and
  `OperationResult` answers, not `DaemonMsg`, and the capability condition above.
- T049's "property test" is the seeded 500-case generator `a_retried_upload_changes_nothing` in a
  plain `#[test]`: `proptest` is no dev-dependency of micold-core, and one is not added for one
  test (review B F2).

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
  `apps/client/src/platform/storage.ts`'s `browserStorage` (main moved it there; M6 first exported it from `localeStore.ts`),
  `apps/client/tests/settings/migrationNotice.test.tsx`.
- Docs (T056): `docs/user-guide/orchestrator-mode.md`, `docs/user-guide/daemon-configuration.md`.

## Merge of main 4e241b222 (#2175 M15 session env allowlist, #2174 M3a/M3b/M4a)

- Main took protocol 105 (M15) and migrations 0006, 0007 (`project_env_allowlist`,
  `env_notices`). M6 moves to protocol 106 (`version.rs`, `schema_hash.rs`, `protocol_roundtrip.rs`,
  `MOCK_PROTOCOL_VERSION`, `contracts/client-api.md`) and its migration to
  `0008_daemon_migrations.sql`, both dialects. Fixtures: `v0006.sql` is main's; M6's seed row is
  now `v0008.sql`, main's `v0007.sql` rows plus the confirmed migration.
- Session task env with M15's explicit environment: the task's git environment (`GIT_CONFIG_*`
  credential helper and SSH->HTTPS `insteadOf` with `pushInsteadOf`, `MICOLD_TASK_*`) reaches a
  session, a shell and a setup script through `passed_env_for` as daemon-set variables, not through
  the allowlist; those names are reserved (`GIT_CONFIG_*`, `MICOLD_*`, `GIT_SSH_COMMAND`,
  `GIT_ASKPASS`, `GIT_TERMINAL_PROMPT`), so no allowlist entry can override or duplicate them.
  M6's private `shell_env_for` (include vars + task env) was dropped for main's public one, which
  adds the same task env plus the allowlisted variables.
- A `location` order now carries its project's `env_allowlist` (`build_location_order`, as
  `build_work_order` does; the clone order stays empty as on main), `begin_location_task` passes it
  to `begin_session_task`, and the vacancy end of a location's task drops its `task_allowlist`
  entry too, so an ended task's names do not reach a later session in that directory. Tests:
  core `a_location_order_carries_the_projects_allowlist`, daemon
  `state::location_wait_tests::a_locations_allowlist_lasts_as_long_as_its_task` (red without the
  drop: "the ended task's allowlist outlived it").
- Pushes stay on SSH, but under M15 a session no longer inherits `SSH_AUTH_SOCK`: an SSH push from
  a session needs it in the daemon's or the project's allowlist. That is M15's policy, unchanged.
- Client: main replaced the settings dialog with the Settings page (Daemons, Integrations, Tokens);
  `DaemonGithubTokens` (held tokens) takes the place of `GithubTokens` in `DaemonTokens`. The
  held-tokens and migration-notice tests render through `tests/support/settings.tsx`; the
  `needsNewer` note is found under `settings-tokens-d1`. `MigrationNotice.tsx` imports
  `browserStorage` from `platform/storage.ts`.
