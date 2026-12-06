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
