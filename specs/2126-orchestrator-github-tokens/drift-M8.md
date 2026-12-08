# Drift in M8 (Jira settings in the registry)

## Decisions

- **No review settings.** FR-023 names "the Jira and review settings that the daemon keeps per
  project today". The daemon's `settings.json` keeps three per-project maps: `jira_connections`,
  `jira_base_urls` and `setup_commands` (already the orchestrator's since #2061 M6a2b,
  `project_setup`). Review comments and reviewed marks are user data in a per-project review file,
  not settings, and the review options (`review_single_keys`, `suggestion_chips`) are client-wide.
  So M8 moves the Jira settings (connection and link base URL) and adds no `review_settings` column,
  no `review` order field and no review part in the upload. data-model.md, contracts and T063 say so.
- **Migration number 0011**, not 0005: 0005 to 0009 were taken by #2061 and #2175 since the plan,
  and 0010 by #1733 (`local_links`, #2267) while PR #2266 was open (see *Merge of main*).
- **One `jira_settings` JSON column** (`{connection?, base_url?}`), NULL until step 2 or an edit, so
  an order for a project never set carries no `jira` and the daemon keeps its own until then.
- **Step 2 runs right after step 1** in `migrate` with a daemon that announced `migration/2`, under its
  own marker `migration-2.pending` and record `migration-2.confirmed`; the request is
  `MigrationStart { format: Some(2) }` (absent = step 1, so an M6/M7 orchestrator is unchanged). The
  upload carries no token. As amended by review round 1 (A F2, F3, F9): step 2 imports Jira settings
  only, into entries that still place the uploaded path on that daemon (no entry, placement, URL or
  branch is added, so what the user removed after step 1 stays removed), and fills each part
  (connection, base URL) only where the entry lacks it, so a daemon with only a base URL no longer
  keeps a later daemon's connection out. The trade-off: a part a user cleared is filled by a daemon
  that migrates later. A step 1 upload with Jira settings, a step 2 upload with a token and an
  unknown format are refused (`migration::refusal`); the daemon refuses an unknown format too
  (`migration_files::start_step`, A F5).
- **The client saves Jira settings only when the user changed one of their fields** (review A F1):
  stored settings, `{}` included, make every placement daemon replace its own on the next order, so
  saving an unrelated field must not store them. `{}` stays an explicit "remove on every daemon".
- **An order's Jira settings are applied after its own checks** (review A F4): for a project the
  daemon lists, after `worktree_create` (worktree and session orders) or the location checks
  (location orders), so a refused order leaves none behind.
- **Review settings dropped from spec.md** (review B F2): FR-023, FR-026, US8, SC-010 and the
  entities now name the Jira settings only, with a note; for the owner to confirm.
- **No `get_project` request.** `list_project_registry` rows carry every FR-026 field (`jira` added),
  so the client page reads the list.
- **The daemon applies an order's Jira settings** to its own settings for the project before the work, once the order passed its own checks and its task is held (see the F4 bullet below)
  (`DaemonState::apply_project_jira`), so its Jira reads use them; M9 makes this per task.
- **Protocol 108 → 109** for `WorkOrder.jira` and `MigrationStart.format`.

## Files beyond the task lines (T062 to T066)

- `crates/micold-core/src/project_registry.rs` (T063 names it `core/project_registry.rs`):
  `ProjectJira`, `JiraLink`, `ProjectEntry.jira`.
- `crates/micold-daemon/tests/git_identity.rs`, `crates/micold-daemon/tests/one_session_per_worktree.rs`:
  `ClientMsg::WorkOrder.order` is boxed (clippy `large_enum_variant` once the order grew by `jira`),
  so their orders are built with `Box::new`.
- `crates/micold-core/src/work_order.rs` (`WorkOrder.jira`, `CAP_MIGRATION_2`, orchestrator
  capabilities), `crates/micold-core/src/migration.rs` (`FORMAT_2`, `UploadedProject.jira`,
  `KnownProject.jira`, `refusal`, `ProjectImport.jira`), `crates/micold-core/src/client_api/messages.rs`
  (`RegistryProject.jira`, `ProjectPatch.jira`), `crates/micold-core/src/protocol/messages.rs`
  (`MigrationStart.format`), `crates/micold-core/src/protocol/version.rs`,
  `crates/micold-core/tests/schema_hash.rs`, `crates/micold-core/tests/protocol_roundtrip.rs` (the bump).
- `crates/micold-daemon/src/migration_files.rs` (step 2 upload, marker and record),
  `crates/micold-daemon/src/server.rs` (format 2 answer), `crates/micold-daemon/src/orchestrator_link/mod.rs`
  (announces `migration/2`), `crates/micold-daemon/src/orchestrator/migrate_daemon.rs` (format 2
  import), `crates/micold-daemon/src/orchestrator/directory.rs` (`migration_step`),
  `crates/micold-daemon/src/work_orders.rs` and `crates/micold-daemon/src/state.rs`
  (`apply_project_jira`).
- `crates/micold-daemon/migrations/sqlite/0011_project_jira.sql`,
  `crates/micold-daemon/migrations/postgres/0011_project_jira.sql`,
  `crates/micold-daemon/tests/fixtures/orchestrator/sqlite/v0011.sql`,
  `crates/micold-daemon/tests/fixtures/orchestrator/postgres/v0011.sql` (the chain test needs a seed
  per version).
- Tests: `crates/micold-daemon/tests/orchestrator/ws_project_settings.rs`,
  `crates/micold-daemon/tests/orchestrator/ws_migration.rs`,
  `crates/micold-daemon/tests/orchestrator/github_tokens_authz.rs` (US8-3: a viewer's Jira edit is
  `forbidden`), `crates/micold-daemon/tests/orchestrator/main.rs`,
  `crates/micold-daemon/tests/orchestrator/ws_support.rs` (the older daemon drops `migration/2` too),
  `crates/micold-e2e/tests/tokens/settings.rs` and `crates/micold-e2e/tests/tokens/main.rs` (T066 on
  kind).
- `crates/micold-daemon/tests/mcp_create_session.rs` and the `begin_location_task` test calls in
  `crates/micold-daemon/src/state.rs`: main (b04efed2b) does not compile its daemon tests: #2248 added
  the git identity argument and #2222's new test calls and three `state.rs` test calls pass the old
  seven. Fixed here with `None` so the gate can run; not this feature's code.
- Client: `apps/client/src/features/settings/ProjectSettingsEditor.tsx`,
  `apps/client/src/features/settings/OrchestratorProjects.tsx`, `apps/client/src/i18n/en.json`,
  `apps/client/src/i18n/pl.json`, `apps/client/tests/settings/projectSettings.test.tsx`,
  `apps/client/e2e/settings-project-config.spec.ts`, `packages/protocol/src/api.ts`,
  `packages/protocol/src/real/RealOrchestratorApi.ts`, `packages/protocol/src/mock/index.ts` (also
  `MOCK_PROTOCOL_VERSION`), `packages/protocol/schema/client-api.schema.json` and
  `packages/protocol/src/generated/client-api.ts` (regenerated by `scripts/api-types.sh`).
- `docs/user-guide/orchestrator-mode.md` (T065).

## Merge of main (ce3d9030f, then 90d02cb8f; PR #2266 dirty)

Main gained #1733 M1-M4 (#2265, #2267, #2268, #2269), #2261 (#2263) and #2255 (#2264); merged twice
(main moved during the first), not rebased. #2269 conflicted only in the mock's import line.

- **Migration 0010 → 0011.** #2267 shipped `0010_local_links.sql`. `0010_project_jira.sql` became
  `0011_project_jira.sql` (both dialects, content unchanged); main's `v0010.sql` seeds are kept as
  shipped, and M8's seed moved to `v0011.sql`: main's v0010 rows with the project's Jira settings.
  The chain test (`store_migrations.rs`) reads the versions from the directory, so no count changed.
- **One git author editor.** #2263 added `GitAuthorEditor` (its own save and clear, client-side
  checks, the *Git author* strings). M8's `ProjectSettingsEditor` dropped its two author fields, its
  `config.authorName`/`config.authorEmail` strings (en, pl) and `gitIdentity` from its patch, so
  *Save configuration* saves the URL, the branch and (when changed) Jira, and leaves the author to
  #2261's form. FR-026's git author is still on the page, through that editor. The jest test and
  `settings-project-config.spec.ts` now assert the configuration has no author field and the page
  has exactly one; the user guide's *Configuration* bullet points to the *Git author* one.
- **Protocol stays 109**: main is still at 108.
