# Cycle Log: #2126 orchestrator-owned GitHub tokens

Append only. Newest last. Each entry's `red` block is the evidence that the test failed before the
implementation.

## Baseline

- `origin/main` at `3de3c6054` (design PR #2131 merged, green main CI).

## M1 — T001–T015, recorded after the fact (review B round 1, F2)

M1's tests and code were written together per behaviour and no red run was recorded at the time.
Red was proven afterwards, as below, by running the new tests against the `origin/main`
implementation.

### Client and protocol jest (T004, T005, T013) — red proven

- red: the M1 test files at HEAD `3043115105`, with every M1 source file of `apps/client/src` and
  `packages/protocol` (`schema`, `src`) checked out at `3de3c6054` and the two new components
  removed; `pnpm test -- tests/i18n/catalog.test.ts tests/settings/orchestratorTokens.test.tsx
  packages/protocol/tests/real/githubTokens.test.ts packages/protocol/tests/api.test.ts` →
  11 failed, 12 passed (the passes are the pre-existing cases of `api.test.ts`):
  - catalog: `have every key of the orchestrator's GitHub tokens section in English and Polish` —
    `Expected: >= 26, Received: 0`.
  - `RealOrchestratorApi GitHub tokens` (3 cases) — `api.listGithubTokens is not a function`,
    `api.addGithubToken is not a function`, `api.removeGithubToken is not a function`.
  - `mock GitHub tokens` — `api.orchestrator.listGithubTokens is not a function`.
  - `orchestrator GitHub tokens` (6 cases: add, Polish, remove-confirm, duplicate, replace,
    forbidden) — the section's module is absent and the API has no `addGithubToken`.
- green: the same command at HEAD passes.

### Rust tests (T001, T002, T003, T006, T007) — exception: compile red only

- `tests/orchestrator/github_tokens.rs`, `github_tokens_authz.rs`, the `github_token_store` and
  `project_registry` unit tests and the `Registry::claim_within` tests name symbols that do not
  exist at `3de3c6054` (`git grep` there finds none of `ListGithubTokens`, `choose_project_token`,
  `claim_within`, `MIN_COMPATIBLE_PROTOCOL_VERSION`, `may_write_settings`, `github_token_store`).
  Against the `origin/main` implementation they fail to compile, which is red for a new API but
  not a behavioural failure. A behavioural red would need stubs of every new type written only to
  fail; the exception is accepted for M1 and later milestones record red before green.
- green: `cargo test -p micold-daemon --test orchestrator github_tokens` 4 passed (review B verify
  run); core unit tests pass in the gate.

### Playwright (T014) — not run locally

- `apps/client/e2e/settings-tokens.spec.ts`: the cloud proxy blocks the Playwright browser download
  (cdn.playwright.dev). CI's client e2e job runs it.

## M1 review A round 1 fixes

- tests (`crates/micold-daemon/src/orchestrator/tokens.rs`):
  `a_removal_is_audited_even_when_its_value_file_cannot_be_deleted` (F1),
  `a_temporary_left_by_an_interrupted_save_is_deleted_at_open` (F2).
- red: `scripts/build-lock.sh cargo test -p micold-daemon --lib orchestrator::tokens` with
  `TokenService::open` and `remove` as at `3043115105` → 2 passed, 2 failed:
  - F1: `remove` returned `Err` (`called Result::unwrap() on an Err value`): the value path is a
    directory, the delete failed and no `token.removed` row was written.
  - F2: `assertion failed: !temporary.exists()`.
- green: `open` calls `ValueFiles::remove_temporaries`; `remove` audits, then deletes the file and
  logs a failure → 4 passed.
- F2's racing-replace half (delete the file just written when `set_owner` finds no row) and F3
  (`SqlTokenStore::insert` as one `INSERT … ON CONFLICT (tenant_id, name) DO NOTHING`, so a
  concurrent Postgres add gets `duplicate_name`): no deterministic test without a hook between
  two statements; the existing duplicate-name tests (`no_log_line_carries_a_value`,
  `github_tokens.rs`) cover the single-writer path and stay green.

## M2 — T016–T021

### T016 orchestrator reads with the project's token — red, then green

- red: `tests/orchestrator/ws_github_api.rs` with `ApiOptions::github_api` plumbed (no routing):
  `cargo test -p micold-daemon --test orchestrator -- ws_github_api` → 2 failed:
  - `the_five_reads_are_answered_from_github_with_the_projects_token` — `list_issues` answered
    `"error"`, not `"issues"` (the read was relayed to the daemon, which has no GitHub source).
  - `each_refusal_names_the_token_and_never_its_value` — reason `no_access`, expected
    `no_github_token`.
- green: after T019/T020 the same command passes (2 passed), and `ws_github`, `ws_review_pr`,
  `ws_changes` (the relay path without a token store) still pass.

### T017 local mode keeps `gh` — characterization

- `github_reads_local::local_mode_reads_issues_through_the_daemons_own_gh` passed before the
  change (with the red run above) and after it.

### T018 client texts — red, then green

- red: `pnpm --filter ./apps/client test -- tests/i18n/github-token-refusals.test.ts` → 7 failed
  (each of `no_github_token`, `github_token_ambiguous`, `token_refused` mapped to
  `refusal.unknown`; no en or pl text).
- green: `pnpm --filter ./apps/client test -- tests/i18n` → 105 passed.

### Review A round 1 fixes (part 2)

- F1 red: `ws_github_api::the_repository_is_the_one_the_daemon_chose_not_the_identity` (override,
  SSH alias, `origin` off GitHub) → failed `no_github_remote` on the override case;
  `project_identity_row::the_project_row_carries_the_github_repository_the_daemon_reads` and
  `protocol_roundtrip::a_project_row_without_a_github_repository_decodes_with_none` did not compile
  (no `github_repo`). Green after `ProjectSnapshot.github_repo`: `cargo test -p micold-daemon --test
  orchestrator github` 13 passed, `--test project_identity_row` 3 passed.
- F2: `github_api::tests::only_the_failed_requests_status_decides_the_refusal` (404 then 502 →
  `github_failed`); under the old first-refusal latch it reads `no_access`. Written with the fix.
- Review B F1: the test daemon's GitHub source is injected as `None`, so a read relayed to it is
  refused whatever `gh` the host has. PATH is left alone: it is process-wide in a test binary
  whose other tests run `git` in parallel.

## M4 — project registry and mapping control (T028–T034)

- red (88482f0): `project_registry::registry_tests` (core: entry, git identity, `pick_daemon`) did
  not compile (no `ProjectEntry`, `GitIdentity`, `Placement`, `pick_daemon`);
  `orchestrator::project_registry::*` and `store_migrations::the_m1_mapping_moves_into_the_registry_without_loss`
  failed (`unknown_type` for `list_project_registry`; no `project_registry` table);
  `apps/client` `orchestratorProjects.test.tsx` failed (no `orchestrator-project-*` row).
- green: `cargo test -p micold-core --lib project_registry` 11 passed; `cargo test -p micold-daemon
  --test orchestrator -- project_registry github_tokens store_migrations` 35 passed; client jest
  `tests/settings` 30 passed, protocol project 176 passed, i18n 105 passed. The Playwright SC-001
  test could not run in the cloud container (browser download blocked); CI runs it.

## M5a — work orders and session from a work order (T035–T041)

- red/green written together per behaviour (Rust compile-red: `work_order` did not exist,
  `LinkVerdict::Accepted` was a unit variant). Red proven for the routing: with
  `takes_work_orders` forced false, `ws_work_orders::worktrees_come_from_work_orders_and_an_older_daemon_works_the_old_way`
  failed (`reason` Null, the ambiguous project got `worktree_created`).
- green: `cargo test -p micold-core --lib work_order` (8), `announce` and `registry` version tests;
  `cargo test -p micold-daemon --test one_session_per_worktree work_order` (T037);
  `--test orchestrator ws_work_orders` (T036/T041); dial and version-mismatch tests moved to
  `MIN_COMPATIBLE_PROTOCOL_VERSION - 1`.

## M5b — per-task token hand-over, clone and worktree orders (T042–T048i)

Round 1 (code written with its tests; the red-first evidence for the original build is recorded
per task, and where there is none, the exception and its reason).

- T042–T044 (two-project socket test, environ scan): tests written with code. Exception: the
  tests need the daemon's `TaskTokens`, the helper and the fake GitHub library to compile, so the
  red state is a compile error, not a failing assertion; they were written in the same step as
  T045 and run green there (`cargo test -p micold-daemon --test orchestrator task_tokens_git`).
- T045–T047 (`task_tokens.rs`, helper, shim, `task_env`, user guide): tests written with code, same
  exception; green: `cargo test -p micold-daemon --lib task_tokens`, `--test gh_shim`.
- T048, T048a–T048e (clone by URL with the orchestrator's token): tests written with code
  (compile-red, `fake_github` library and `WorkOrderKind::Clone` did not exist); green:
  `--test orchestrator ws_clone_token` (4 tests), `--test one_session_per_worktree` T048.
- T048f–T048i (worktree create with a private SSH submodule, jaro's failure): tests written with
  code (compile-red: `GitCli::with_extras`); green: `--test orchestrator ws_worktree_token` (3).
  The failing-without-a-token case reproduces jaro's `git_failed`.

Review fixes (round 1, A and B), red first:

- A F1: `task_tokens::tests::real_task_ids_under_a_run_user_sized_root_fit_a_socket_path` red:
  `hold` failed `InvalidInput: path must be shorter than SUN_LEN` (real UUID ids under a root of
  `/run/user/1000/micold-tasks-1000` length); green after the short `<pid>-<n>/t<k>` layout.
- A F8: `ids_that_differ_only_by_an_unsafe_character_get_sockets_of_their_own` red (`a.b` and `a_b`
  got one socket); green with the numbered directory.
- A F5: `the_sweep_spares_a_live_process_and_removes_a_dead_one` red (`sweep` removed
  every directory, the live process's too; the count assertion failed); green with the pid-owner check.
- A F2: `credential_config::tests::a_task_environment_rewrites_no_ssh_url` red (`task_env` carried the
  `url.<base>/.insteadOf=git@github.com:` pairs); green with `git_env_with_helper_rewriting(.., false)`;
  `ssh_rewrites_follow_the_setting_and_the_host_is_bare` written with the code (the `[git] ssh_to_https` flag).
- A F6: `gh_shim::a_task_token_is_not_given_for_an_origin_on_another_host` red (printed the token
  and `evil.example`); green with `MICOLD_TASK_HOST`; `a_task_token_is_given_for_an_origin_on_the_tasks_host`
  written with the code.
- A F3: `one_session_per_worktree::a_session_order_that_is_refused_leaves_no_token_held` red (a
  session order with a missing CLI left its holding); green with `work_orders::TaskEnd`.
  `handovers::a_hand_over_lasts_until_its_task_ends` written with the code.
- A F4: `an_order_for_a_directory_a_live_task_is_in_cannot_end_that_task` red (the second order was
  refused by git with `A worktree folder named 'same' already exists`, not by name of the live task); green: refused `a task is already running in ...`, the first
  task's holding and environment intact.
- A F7: one `#[cfg(unix)]` on the announcement; no behaviour test (Linux-only project, compile-time).
- B F3: `ws_clone_token::a_changed_token_is_told_to_the_daemon_with_its_work_and_to_no_other` written
  with the counter `TaskTokens::messages` (coverage of behaviour that already held, so no red);
  `ws_worktree_token` now asserts no socket directory is left after the order and its `EndTask`.
- B F1, F2, F4: documentation (this section, drift-M5b.md, T048's wording).

## M6 — migration, per-daemon retirement, session orders (T049–T057c)

- T057a red: `ws_session_token::sessions_in_two_projects_hold_their_own_tokens_until_the_last_one_ends`
  failed with `hold_location` short-circuited (`left: []`, no task held); green with the location
  order. The core `a_location_order_*` tests and `holding_a_task_again_keeps_its_socket_*` were
  written with their code (compile-time red: the kind and `refresh` did not exist).
- T057b: `a_shell_in_a_tasks_location_gets_its_git_environment_and_ssh_rewrite` (compile-time red:
  `shell_env_for` did not exist).
- T051 red: `ws_session_token::a_daemons_held_tokens_match_its_holdings_and_carry_no_value` and
  `an_older_daemon_cannot_report_held_tokens` were written in part 1 and kept `#[ignore]` (the
  request did not parse: `unknown type get_held_tokens`); green in part 2 with the request, the
  daemon's `HeldTokensList` answer and the `held-tokens/1` capability, ignore removed.
- T052 red: `apps/client/tests/settings/heldTokens.test.tsx`, 4 of 4 failing (no
  `settings-held-tokens-d1`, no keys, `setHeldTokens` not on the mock); green with
  `HeldTokens.tsx` (`DaemonGithubTokens`) and the en and pl strings.
- Part 3, T050, T053, T057 (migration step 1): exception, no red run. `ws_migration` (5 cases),
  `store_migrations` (chain to v0006, renumbered v0008 at the merge of main) and the daemon lib `migration` tests were written after the
  code in that part; they pass on it and were not run against a tree without it.
- Part 4, T055 red: `apps/client/tests/settings/migrationNotice.test.tsx` failed 2 of 3 with the
  notice left out of `OrchestratorGithubTokens.tsx` (`Unable to find an element with testID:
  settings-migration-notice`; the "nothing without a moved token" case passes either way); green
  with `MigrationNotice.tsx` and the en and pl strings (3 of 3, with `orchestratorTokens` and the
  i18n catalog tests: 122 passed).
- Part 5 (round-1 fixes of reviews A and B), red runs on the unfixed tree:
  - B F1, migration step 1 stubbed out (`migration::plan` returns an empty plan,
    `migration_files::{start, confirm}` answer `MigrationDone`/`Ack`, `InProcess::migrate` returns
    at once, `TokenService::import_migration` fails, the two `0006_daemon_migrations.sql` moved
    away): core `migration::tests` 5 of 6 failed (`a_retried_upload_changes_nothing` passes on an
    empty plan, as a property of "no change on retry" must); daemon lib `migration_files` 2 of 2
    and `daemon_migrations` 1 of 1 failed; `ws_migration` failed 4 of the 5 part-3 cases (each
    timed out waiting for the token file to go; `an_older_daemon_keeps_its_token_file` passes
    either way, it asserts that nothing happens). `store_migrations` passed with 0006 gone: its
    chain test reads the shipped migrations, so it has no red for this change. Stubs restored.
  - A F7: `renamed_names_of_a_long_daemon_id_stay_distinct_and_keep_their_prefix` failed (a
    63-character id renamed to `-ddd…`, no `daemon-` prefix); green with the counter kept whole.
  - A F8: `a_task_with_a_token_fetches_ssh_over_https_but_pushes_over_ssh` failed (`left:
    "https://github.com/o/r.git"`, the push URL of an SSH origin); green with `pushInsteadOf`.
  - A F5: `ws_migration::a_daemon_without_task_tokens_keeps_its_token_file` failed (token file
    deleted); A F6: `ws_settings::the_per_daemon_github_token_stays_where_no_hand_over_can_replace_it`
    failed (`github_tokens_moved` with no token store).
  - A F1, F4, F3: `ws_session_token::no_task_is_held_for_a_refused_create_an_unmapped_project_or_a_plain_folder`
    failed at each assertion in turn (later ones probed with the earlier made non-fatal): a refused
    create held the task (`true`), an unmapped project held one (`true`), a plain folder's create
    was refused (`work order refused: no project at …`).
  - A F2: `ws_session_token::a_locations_task_ends_when_its_last_session_leaves_the_daemon_by_any_route`
    timed out waiting for the task to end after a delete on the daemon.
  - B F3: `ws_migration::a_running_session_survives_the_migration` is coverage of behaviour that
    already held (step 1 touches no session), so no red.
  - A F2, follow-on: with `EndTask` now sent on every `end_session`, the orchestrator forgot the
    location's hand-over note while a session was still there.
    `sessions_in_two_projects_hold_their_own_tokens_until_the_last_one_ends` now replaces the org
    token after the first of two sessions ends; it failed (`the replaced token reaches the
    location's task: nothing within 20s`) and passes with the note kept for location tasks.
  - Green: core `migration`, `scoped_credential`, `work_order`; daemon lib (500 pass, only the known
    `ssh-keygen` case fails in this container); `--test orchestrator` (all); `one_session_per_worktree`.
- Part 6 (review A round 2 fixes), red first with `DaemonState::expire_location_waits_at` stubbed
  to do nothing and the old waits code:
  - A F2: `state::location_wait_tests::a_wait_ends_when_its_client_disconnects` failed at
    `the task outlived its client` (`deregister` left the wait, so the task outlived `EndTask`);
    `an_expired_wait_ends_a_vacant_locations_task` failed at `the expired wait kept the task`
    (nothing re-ran the vacancy check past the deadline). Both pass with the waits dropped on
    disconnect and on the supervisor tick. The `refuse_not_ready` route now settles its wait too;
    it needs a project whose clone is not ready, which no test fixture provides, so no red.
  - A F1: an interleaving of two threads; no deterministic red. Fixed by construction: the
    vacancy check holds `task_session_env` from snapshot to removal, reads the waits before the
    catalog, and `begin_location_task` sets its wait before it begins the task.
  - Green: daemon lib (502 pass, only the known `ssh-keygen` case fails); `--test orchestrator ws_`
    147 pass; clippy `-D warnings` daemon all targets and fmt clean.

## M15 (#2175, sub-epic E: explicit session environment and allowlist)

Written honestly: M15 went in as one commit (3b34888, `feat(2126): start sessions and setup scripts with an
explicit environment`), tests and code together, so there is no red-first history for the milestone's
own behaviours. What each test is and how it was seen:

- T101/T102 `session_env::build`, `is_reserved_env_name`, `check_name`, `normalize_allowlist`
  (`crates/micold-core/src/session_env.rs` tests): written with the code; seen green only
  (`cargo test -p micold-core --test main`, `session_env`).
- T103/T104 per spawn site (`crates/micold-daemon/tests/session_env.rs`; `startup_script.rs` whose old
  expectation, a start script's exports reaching a session, was changed to the new rule): written with
  the code; green only (the old `startup_script.rs` expectation was rewritten to the new rule, a
  deliberate change recorded in drift-M15.md, not seen failing first).
- T104a/T105 reserved names on `update_project`, the work order and `daemon_config` V16, the `0006`
  migration chain, `SessionSummary.env_received` (`tests/orchestrator/project_registry.rs`,
  `daemon_config/tests.rs`, `store_migrations.rs` through the new `v0006.sql`): written with the code;
  green only.
- T106/T107 notice files and messages (`crates/micold-daemon/src/env_notice.rs` tests): written with the
  code; green only.
- T107a/T108 client (`apps/client/tests/settings/orchestratorProjects.test.tsx`,
  `daemons.test.tsx`, `session/sessionHeader.test.tsx`, `e2e/settings-allowlist.spec.ts`): written with the
  components; jest green only; the Playwright spec was not run here (no browsers), CI runs it.

Review fixes (round 1, A and B):

- A-F1: `tests/orchestrator/ws_env_notice.rs::a_notice_not_yet_seen_survives_an_orchestrator_restart_until_the_owner_dismisses_it`.
  **Red seen**: with the store not attached to `Shared` (the old in-memory behaviour) the restart
  assertion failed, `left: []` against the kept names. Green with `env_notices` (migration `0007`,
  `db/env_notices.rs`) written before the acknowledgement. `db::env_notices` lib test (reopen, replace,
  dismiss, tenant) written with the store; green only.
- A-F3: the respawn path now records `env_received`, the removal paths drop it. No new test: the paths
  need a live PTY session; checked by reading and covered by the existing session-summary tests.
- A-F4: `tests/startup_script.rs` stand-in selects the allowlisted values only; the base comes from
  `spawn_shell` (`apply_session_base`). The file's tests stay green (the stand-in change is a test edit).
- A-F5: `db::projects::tests::a_kept_allowlist_that_is_not_a_list_applies_none` written with the fix
  (the behaviour is unchanged, a warning naming the project is new; green only).
- B-F1: `env_allowlist_edit::tests` (sorted write, reserved or malformed refused with the file
  untouched, empty removes the key) and `tests/orchestrator/ws_env_notice.rs::the_daemon_wide_allowlist_is_saved_in_the_daemon_configuration_and_refuses_reserved_names`
  (client request to the daemon's file, refusals, `not_editable`): written with the code; the first run
  of the unit tests failed on the test's own configuration text (no `schema = 1`), fixed in the test;
  jest `daemonEnvAllowlist.test.tsx`, `daemons.test.tsx` (dismiss, local-mode notice) and
  `packages/protocol/tests/real/daemons.test.ts` written with the client code; green only.
- Found by the full workspace run, not by review: `store_migrations::two_starters_on_one_database_apply_each_migration_once`
  failed once (`duplicate column name: env_allowlist`, migration `0006` raced by two starters; red seen
  there); green after `lost_the_race` also takes `duplicate column` (six reruns green). The same run
  failed `client_api::classify` for the three new request kinds, fixed by listing them in the test.
- B-F5: `setup::tests::a_setup_run_gets_only_the_basics_and_the_allowlisted_variables` calls
  `run_blocking` itself; written after the code it checks (pre-existing behaviour), green only. The
  structured spawn has no equivalent test: it needs a provider CLI on `PATH`; `apply_session_base` on the
  structured `Command` is covered in `tests/session_env.rs`.

## M16 (#2175, sub-epic E: credential relay for MCP tools)

Written with the code, not before it (the unit hit its context cap twice); every behaviour has a test
that ran green against the final code and the e2e below covers each change with real components.

- T110/T111 core `upstream_credentials` (8 unit tests: name, URL rule, auth, value never in Debug or
  serialisation); `WorkOrder.upstreams`, `CAP_MCP_RELAY`; `plan_relay` and `RelayUnavailable` (core tests).
- T113-T116, T118 daemon relay: `tests/mcp_relay.rs` against a real relay, real `ureq` and a real-socket
  fake upstream (plan tests a to g, 403, 401, 502, redirect, replace in flight, revoke, SC-018 scan).
- T115a/T112a daemon: `tests/upstream_holdings.rs` (entries hold a token and a name, never the value; end
  drops them; update and revoke reach only the named upstream of the named tasks; renewal).
- T112/T112a orchestrator: `tests/orchestrator/ws_upstreams.rs` over `/api/ws` with real linked
  daemons: no value in any reply or file, audit rows, viewer and operator forbidden, only the mapped
  project's daemon is handed the credential, a daemon without `mcp-relay/1` is refused
  `upstream_unsupported` for a project with credentials.
- T116a/T117 client: jest `upstreamCredentials.test.tsx`, `catalog.test.ts` (refusal lines in en and pl),
  protocol `githubTokens.test.ts` (wire and mock), Playwright `e2e/settings-upstreams.spec.ts` (password
  field, cleared after saving, mapping, refusal, 300 px geometry); run in chromium here, CI runs all three.
- Found by the first ws run: the request kinds must be listed in `classify.rs` `KINDS` (unknown_type
  until then), and the checked-in schema regenerated.
## M6 merge of main 4e241b222

- `state::location_wait_tests::a_locations_allowlist_lasts_as_long_as_its_task` red with the
  `task_allowlist` drop left out of the vacancy end ("the ended task's allowlist outlived it"),
  green with it. Core `a_location_order_carries_the_projects_allowlist` was written with its line
  (no red run).

## M7 — kind e2e of B (T058–T061)

Kind-only tests: no cluster here, so no red run is possible locally (the Rust compile-red exception
of M1 applies: a test that needs kind is red where it cannot run). The new tests are written to fail
on a wrong token: `only_own` asserts every git request of a repository carries its own token and
that there were some (a clone of a private repository without a token fails at the fake with 401,
which `cloned_project` reports as a failed clone). Unit-tested pieces (`fake_github` private
repositories and `git_token`, `e2e_link` announce flags) have their own red-green tests in M7
part 1 (94e158c1a). CI's kind job is the first run; failures print `Api::diagnostics()`.

### M7 review round 1 fixes

- A-F3 `ws_migration::a_daemon_that_relinks_between_two_polls_is_migrated_again` (relink inside one
  poll of `migrate_linked`): red with `registry.rs` and `directory.rs` as of c517cd251^ (the
  `token_file_gone` wait of the second daemon timed out, 21 s), green with the c517cd251 change
  (`ws_migration`: 8 passed). The relink change itself (c517cd251, found by the first kind run) had
  no red run when made; this test is its evidence.
- `orchestrator_link::capability_tests::unset_announces_everything_and_a_list_announces_only_that`
  (the `MICOLD_LINK_CAPABILITIES` knob, added for A-F2): red with the knob ignored, green with it.
- Git forge rewrite (`git_env.rs`, `project_clone::forge_base`): the unit test
  `a_task_on_another_forge_rewrites_github_urls_to_it` and `forge_base_from` tests cover it; no red
  run was recorded when written (found by kind round 2). Re-run now: `git_env` 10 passed.
- A-F1 (`b_flow` real fetch via `terminal_input` `git fetch origin`), A-F2 (`pairs` with the real
  daemon `local-2`), A-F4 (`.expect`-style assert on the confirmed id): kind-only, no local red run;
  they fail where the token is wrong, a request count does not grow, or the daemon errors.

## M17 (#2175): a session's location order carries the project's upstream credentials

- Behaviour: `create_session` on a project with a mapped upstream credential holds the credential with the location's task, so the session's AI CLI gets relay entries (US12 scenario 1).
- Red: `ws_session_token::a_session_holds_its_projects_upstream_credentials_with_its_location_task` failed on `origin/main` code: `left: []`, `right: ["metrics"]` (`hold_location` built the order with `location_order` only, never `with_upstreams`).
- Green: `hold_location` attaches `with_upstreams` and holds the location when there are upstreams even with no GitHub token. Test passes.
- The kind e2e (`tests/tokens/relay.rs`) and the fake upstream (`fake_upstream.rs`, two unit tests written with it) run in CI only; kind is not available in the authoring container.

## Close of #2175 (sub-epic E)

- Worktree order ordering: `ws_upstreams::a_refused_worktree_order_hands_over_no_token_first`. Red: a `token.handed` audit row existed after the refusal. Green: `require_relay` first in `work_order`.
- Test strength (verification-E E-3, E-4, E-5), each seen red against a deliberate mutant, green restored: structured base env now read from a real `env` run (mutant without `env_clear` fails); redirect fake points at the same upstream, so `max_redirects(5)` fails `an_upstream_401_names_the_credential_and_a_redirect_is_refused`; `a_lapsed_lease_fails_naming_it_until_the_orchestrator_is_heard_from` fails with the lease arm removed.

## M8 — Jira settings in the registry (T062–T066)

Written behaviour by behaviour with the code in one pass (the Rust compile-red exception of M1: a
test that names a field or variant not yet there cannot compile), then each integration test proved
red against the build with the behaviour switched off:

- `ws_project_settings::a_jira_edit_reaches_the_next_work_order_and_the_daemon_applies_it` (T062,
  T066): red with the daemon's apply in `work_orders::accept` skipped (panicked at
  `ws_project_settings.rs:76`, the daemon held no connection after the order), green with it.
- `ws_migration::step_two_brings_the_jira_settings_and_the_daemon_keeps_its_files`,
  `a_cut_in_step_two_resumes_with_no_duplicate`, `step_two_never_replaces_settings_the_registry_holds`
  (T062, SC-010): red with `migration/2` left out of the daemon's announcement (each timed out
  waiting for "step 2 is recorded confirmed"), green with it. Log: 0 passed, 4 failed (all four
  tests above), then `--test orchestrator` 47 passed for `ws_migration`, `ws_project_settings`,
  `github_tokens_authz`, `store_migrations`, `project_registry`.
- Core unit tests, `migration_files` step 2 and `db::projects::jira_of`: written with the code, green
  on first run; red runs recorded in review round 1 (below, review B F1).
- Client: `tests/settings/projectSettings.test.tsx` (jest) written with the editor, green on first
  run; red runs recorded in review round 1 (below). `e2e/settings-project-config.spec.ts`
  (Playwright) not run here: the cloud proxy blocks the browser download, CI runs it.
- Kind: `tokens::settings::a_jira_edit_reaches_the_daemon_with_the_next_work_order` (T066) is
  kind-only; it fails where the order carries no Jira settings (`not_connected` stays) and CI's kind
  job is its first run.

### M8 review round 1 (code-review A F1-F9, conformance B F1)

Red runs by switching each M8 behaviour off (review B F1), then restoring it (green):

| Behaviour switched off | Tests red | Green after restore |
|---|---|---|
| Client `fieldsOf` ignores the stored Jira settings | jest `projectSettings.test.tsx`: 3 failed, 4 passed (shows what the registry holds; saves an edit ... Jira in one patch; clears ... only when the user cleared them) | 7 passed |
| Client `patchOf` never sends `jira` | jest: 3 failed, 4 passed (saves an edit ... Jira in one patch; says why a save is refused; clears ... only when the user cleared them) | 7 passed |
| Core `ProjectJira::check` accepts anything unparsed | `cargo test -p micold-core --lib -- jira project_registry`: 3 failed (`jira_settings_are_checked_and_normalized_by_the_daemons_rules`, `a_daemon_project_without_jira_has_no_settings`, `migration::step_two_imports_each_projects_jira_settings_once`), 50 passed | ok |
| Core step 2 import stores no Jira (`jira_imports`) | `migration::`: 3 failed (`step_two_imports_each_projects_jira_settings_once`, `step_two_adds_no_entry_and_no_placement`, `step_two_fills_each_missing_part_and_replaces_none`), 7 passed | 10 passed |
| Core `build_work_order` sets no `jira` | `work_order::`: 1 failed (`every_order_carries_the_projects_jira_settings`), 15 passed | ok |
| Daemon step 2 upload carries no Jira (`start_settings`) | `migration_files::tests::step_two_uploads_jira_settings_and_deletes_nothing` failed | ok |
| Daemon `db::projects::jira_of` returns none | `kept_jira_settings_that_do_not_parse_apply_none` failed | ok |

New behaviours for review A's findings, each test written first and red for the stated reason:

- A F1, client saves Jira only when changed: jest `saves no Jira settings when only other fields
  changed` red (`Expected path: not "jira"`, received `{"baseUrl": null, "connection": null}`) and
  `clears a blank author, and Jira settings only when the user cleared them` red; 2 failed, 5
  passed. Green: `patchOf(fields, stored)` omits `jira` when the four Jira fields equal the stored
  ones; 7 passed, `tsc --noEmit` clean.
- A F2, F3, F9 (and F5 core side), step 2 imports Jira only, per part, each step its own data:
  `migration::step_two_adds_no_entry_and_no_placement` (panicked at the one-entry assertion: an
  unknown project was added), `step_two_fills_each_missing_part_and_replaces_none` (a base-URL-only
  entry got no connection), `each_step_carries_only_its_own_data` (step 1 Jira not refused); 3
  failed, 7 passed. Green: `jira_imports` and `refusal`; 10 passed. The orchestrator integration
  tests `ws_migration::a_cut_in_step_two_resumes_with_no_duplicate` (its seed now runs step 1 first)
  and `step_two_never_replaces_settings_the_registry_holds` (now: the edited part is kept, the
  missing connection filled) updated to the amended contract; `--test orchestrator -- ws_migration
  ws_project_settings`: 12 passed.
- A F4, a refused order applies no Jira: `one_session_per_worktree::a_refused_work_order_applies_no_jira_settings`
  red (`order 1 applied Jira`: an order for a path the daemon does not list left a connection).
  Green: `apply_jira` runs after the order's own checks and only for a listed project; the
  `work_order` filter: 4 passed.
- A F5, daemon refuses an unknown migration format: `migration_files::tests::an_unknown_format_is_refused_and_starts_no_step`
  red (`Ok(MigrationUpload { format: 1, ... })` for format 3). Green: `start_step`; 4 passed.

## M8 review round 2

- A2 F1, F2, Jira applies only once the order is held, location orders use the `listed` flag:
  `one_session_per_worktree::an_order_applies_jira_only_once_it_is_held` red (`left: Some(JiraConnection
  { site: "https://acme.atlassian.net", ... }), right: None`, message `location held`: a location
  order refused for `a task is already running` had applied Jira). Green: `apply_jira` runs after
  `begin_session_task`/`begin_location_task` succeed (a refusal after the hold ends the task) and
  takes `listed` from `accept`; 33 passed in `one_session_per_worktree`.
- B2 F1, F2: prose only (drift-M8.md, ws_project_settings.rs comments, migration.md re-wrap).

## M9 (stateless daemon)

### Part 1: files and adoption (T067, T070 daemon half)

- `stateless::tests` (4 cases) written against stubs (`due` false, `retire` removes nothing): red, `2 passed; 2 failed` (the two that expect deletion: `step_2_confirmed_outside_local_mode_leaves_no_project_or_settings_file`, `a_daemon_that_confirmed_under_m8_and_is_upgraded_deletes_them_at_its_first_start`); the two that expect files kept pass on the stub, as they must (not-yet-stateless, local mode). Green after `due` = orchestrated and step 2 recorded, `retire` removes the files.
- `a_stateless_daemon_writes_no_catalog_even_when_it_gains_a_project`: red `["projects"]` left in the data dir (the per-project state directory); green once `retire` removes `projects/*.json`.
- `stateless_order::a_stateless_daemon_serves_an_order_for_a_project_it_does_not_list`: red, `OperationError NotFound "unknown project: this daemon's catalog does not hold it"`; green after `DaemonState::adopt_ordered_project`. `an_order_for_a_folder_that_is_no_repository_adopts_nothing` and `local_mode_keeps_its_catalog_and_adopts_nothing_from_an_order` pass from the start (they guard the fix, Constitution IV).

### Part 2: the task book (T068, T070 orchestrator half, core only)

- `task_book::tests` (4 cases) written against stubs (every method a no-op): red, `2 passed; 2 failed` (`a_changed_boot_id_interrupts_running_tasks_and_hands_back_the_pending_ones`, `a_restart_makes_a_task_pending_once`); the other two assert "nothing changes" and pass on the stub, as they must. Green with the implementation.

### Part 3: wiring, client API, client, e2e (T068, T069, T071, T073)

- `ws_stateless_restart::a_running_task_is_interrupted_by_a_restart_and_restarted_with_a_fresh_token`: red, first for the stand (no origin, `served` None: fixed in the test), then `unknown_type: no request type 'list_interrupted_tasks'`; green once the book is wired (hold_location, link.rs `observe_boot`), the requests exist and `restart_task` re-sends the location order (the replaced token reaches the daemon only through Restart).
- `ws_stateless_restart::a_worktree_order_cut_by_a_restart_is_sent_again`: red, `{"code":"daemon_unreachable","message":"offline"}` (a dropped link is offline at once, so the cut is made with a `reference-transaction` hook that stalls and fails the first `git worktree add`, then the link is dropped and dialled again with another `boot_id`); then red `daemon_unreachable` again with the order sent once, green after the bounded retry in `worktree()` (`await_restart`, `TaskBook::take_resend`).
- `task_book::tests::a_pending_order_cut_by_a_restart_is_sent_again_once` written with the code (`restarted` flag, `take_resend`, `interrupted_again`).
- `apps/client/tests/settings/interruptedTasks.test.tsx`: red, `Unable to find an element with testID settings-interrupted-d1` and the missing en/pl keys; green with `InterruptedTasks.tsx`. `packages/protocol/tests/real/daemons.test.ts` covers the two wire requests.
- T073 (`crates/micold-e2e/tests/tokens/stateless.rs`) and the Playwright spec (`settings-interrupted.spec.ts`) were written, compiled and linted but not run: the cloud has no kind cluster and the proxy blocks the Playwright browser download; CI runs them.
- Gate (cargo test --workspace, nextest missing): `ws_projects::worktrees_are_created_from_a_new_and_an_existing_branch`, `ws_projects::a_failed_clone_refuses_work_and_is_removed_with_its_files` and `ws_worktree_token::without_a_token_the_private_submodule_fails_the_create` red (`nothing within 20s`: the retry waited 60 s after any error, a refusal included); green after `link_was_cut` limits the retry to a cut link (`DaemonUnreachable`, `ended: DaemonOffline`); the existing refusal tests are the regression guard.

### Part 3: CI fixes and review A F1

- `stateless::tests::a_daemon_with_step_2_confirmed_but_not_step_1_keeps_its_files`: red (`!retire_if_due(..)` false: a stale step 2 record deleted the files), green with `due` requiring both records.
- `task_book::tests::a_failed_restart_does_not_leave_a_pending_re_send_behind` (review A F1): red (`take_resend` true after `interrupted_again`), green with `restarted = false` there.
- Kind `tokens` (`cloned_project`), Playwright stack specs and the session probe changed to the stateless restart; not runnable here, CI runs them. `local-stack-session-probe.test.sh`: 39 ok, a new flow red-by-construction (`STUB_KEPT_SESSION=1`).

### Part 4: placed projects listed again after a restart

- `ws_stateless_restart::a_restarted_daemon_with_an_empty_catalog_lists_its_placed_projects_again`: red (`never listed again` after 20 s: the restarted daemon's own catalog stayed empty; the orchestrator's cached view hid it, so the test reads the daemon's state), green with `link.rs` `relist_placed` and `InProcess::relist_placed`.
- Playwright `idle.spec.ts` and `stack.spec.ts` expect the `demo` project header back and the seeded session gone; not runnable here, CI runs them.
