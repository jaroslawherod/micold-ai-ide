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
